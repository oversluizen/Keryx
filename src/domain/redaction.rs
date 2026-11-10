//! Privacy and pastoral content redaction engine (`TC-KRX-023`).
//!
//! Supports intermediate time-interval censorship inside a sermon stream:
//! - [`RedactionMode::SpliceCut`]: Physically removes both video and audio for the interval
//!   via FFmpeg `trim`/`atrim`/`concat`.
//! - [`RedactionMode::MuteAudio`]: Keeps the video frame timeline continuous while silencing
//!   the audio via `volume=enable='between(t,start,end)':volume=0`.
//! - Automatically strips/redacts matching timestamps from [`WhisperTranscript`] segments
//!   and words so personal or pastoral moments never leak into published text or subtitles.

use crate::error::KeryxError;
use crate::services::{WhisperSegment, WhisperTranscript};
use serde::{Deserialize, Serialize};

/// Mode of censorship/redaction applied to an intermediate time interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RedactionMode {
    /// Completely cuts out video and audio for `[start_sec, end_sec]` and splices remaining parts.
    SpliceCut,
    /// Keeps video continuous but mutes audio (`volume=0`) during `[start_sec, end_sec]`.
    MuteAudio,
}

impl RedactionMode {
    /// Human-readable Dutch label for Studio UI controls.
    pub fn label_nl(&self) -> &'static str {
        match self {
            Self::SpliceCut => "Wegknippen (Cut)",
            Self::MuteAudio => "Dempen (Mute)",
        }
    }
}

/// A single intermediate censorship or pastoral redaction interval.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RedactionSegment {
    /// Start timestamp in seconds within the source media.
    pub start_sec: f64,
    /// End timestamp in seconds within the source media.
    pub end_sec: f64,
    /// Redaction mode (cut vs mute).
    pub mode: RedactionMode,
    /// Pastoral or privacy reason for auditability inside Keryx.
    pub reason: String,
}

impl RedactionSegment {
    /// Creates a new [`RedactionSegment`].
    pub fn new(
        start_sec: f64,
        end_sec: f64,
        mode: RedactionMode,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            start_sec,
            end_sec,
            mode,
            reason: reason.into(),
        }
    }
}

/// Validated redaction plan over `[in_point_sec, out_point_sec]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RedactionPlan {
    /// Outer sermon start boundary in seconds.
    pub in_point_sec: f64,
    /// Outer sermon end boundary in seconds.
    pub out_point_sec: f64,
    /// Chronologically sorted, non-overlapping redaction segments within `[in_point_sec, out_point_sec]`.
    pub segments: Vec<RedactionSegment>,
}

impl RedactionPlan {
    /// Validates and constructs a new [`RedactionPlan`].
    pub fn new(
        in_point_sec: f64,
        out_point_sec: f64,
        mut segments: Vec<RedactionSegment>,
    ) -> Result<Self, KeryxError> {
        if !in_point_sec.is_finite()
            || !out_point_sec.is_finite()
            || in_point_sec < 0.0
            || out_point_sec <= in_point_sec
        {
            return Err(KeryxError::Validation(format!(
                "Ongeldige preekgrenzen: [{in_point_sec}, {out_point_sec}]"
            )));
        }

        if segments
            .iter()
            .any(|s| !s.start_sec.is_finite() || !s.end_sec.is_finite())
        {
            return Err(KeryxError::Validation(
                "Censuurtijden moeten eindige getallen zijn".to_string(),
            ));
        }

        segments.sort_by(|a, b| {
            a.start_sec
                .partial_cmp(&b.start_sec)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let mut prev_end = in_point_sec;
        for (idx, seg) in segments.iter().enumerate() {
            if seg.end_sec <= seg.start_sec {
                return Err(KeryxError::Validation(format!(
                    "Censuursegment #{idx} heeft een eindtijd ({}) die niet groter is dan de starttijd ({})",
                    seg.end_sec, seg.start_sec
                )));
            }
            if seg.start_sec < in_point_sec || seg.end_sec > out_point_sec {
                return Err(KeryxError::Validation(format!(
                    "Censuursegment [{}, {}] valt buiten de preekgrenzen [{in_point_sec}, {out_point_sec}]",
                    seg.start_sec, seg.end_sec
                )));
            }
            if idx > 0 && seg.start_sec < prev_end {
                return Err(KeryxError::Validation(format!(
                    "Censuursegment [{}, {}] overlapt met het vorige segment dat eindigt op {prev_end}",
                    seg.start_sec, seg.end_sec
                )));
            }
            prev_end = seg.end_sec;
        }

        let plan = Self {
            in_point_sec,
            out_point_sec,
            segments,
        };

        if plan.kept_intervals().is_empty() {
            return Err(KeryxError::Validation(
                "Het censuurplan knipt de volledige preekduur weg (0 behouden intervallen)"
                    .to_string(),
            ));
        }

        Ok(plan)
    }

    /// Computes the kept `[start, end]` sub-intervals after splicing out all [`RedactionMode::SpliceCut`] segments.
    pub fn kept_intervals(&self) -> Vec<(f64, f64)> {
        let mut kept = Vec::new();
        let mut cursor = self.in_point_sec;

        for seg in &self.segments {
            if seg.mode == RedactionMode::SpliceCut {
                if seg.start_sec > cursor {
                    kept.push((cursor, seg.start_sec));
                }
                cursor = seg.end_sec;
            }
        }

        if cursor < self.out_point_sec {
            kept.push((cursor, self.out_point_sec));
        }

        kept
    }

    /// Returns all `[start, end]` intervals configured for [`RedactionMode::MuteAudio`].
    pub fn muted_intervals(&self) -> Vec<(f64, f64)> {
        self.segments
            .iter()
            .filter(|s| s.mode == RedactionMode::MuteAudio)
            .map(|s| (s.start_sec, s.end_sec))
            .collect()
    }

    /// Returns the net sermon duration in seconds after removing all [`RedactionMode::SpliceCut`] segments.
    pub fn effective_duration_sec(&self) -> f64 {
        self.kept_intervals().into_iter().map(|(s, e)| e - s).sum()
    }

    /// Builds the deterministic FFmpeg filtergraph expression executing all mutes and splice cuts.
    pub fn build_ffmpeg_redaction_filter(&self) -> String {
        let muted = self.muted_intervals();
        let kept = self.kept_intervals();
        let mut filter_parts = Vec::new();
        let mut concat_inputs = String::new();

        for (i, (start, end)) in kept.iter().enumerate() {
            let mute_chain: String = muted
                .iter()
                .filter(|(ms, me)| *me > *start && *ms < *end)
                .map(|(ms, me)| {
                    let clamped_s = ms.max(*start);
                    let clamped_e = me.min(*end);
                    format!(",volume=enable='between(t,{clamped_s:.2},{clamped_e:.2})':volume=0")
                })
                .collect();

            filter_parts.push(format!(
                "[0:v]trim=start={start:.2}:end={end:.2},setpts=PTS-STARTPTS[v{i}];\
                 [0:a]atrim=start={start:.2}:end={end:.2}{mute_chain},asetpts=PTS-STARTPTS[a{i}]"
            ));
            concat_inputs.push_str(&format!("[v{i}][a{i}]"));
        }

        let count = kept.len();
        filter_parts.push(format!(
            "{concat_inputs}concat=n={count}:v=1:a=1[outv][outa]"
        ));

        filter_parts.join(";")
    }

    /// Maps a source media timestamp `source_sec` into the spliced output timeline (`0.0..=effective_duration_sec`).
    ///
    /// Returns `None` if `source_sec` falls outside `[in_point_sec, out_point_sec]` or inside a [`RedactionMode::SpliceCut`].
    pub fn rebase_timestamp(&self, source_sec: f64) -> Option<f64> {
        if source_sec < self.in_point_sec || source_sec > self.out_point_sec {
            return None;
        }
        let mut accumulated_out = 0.0;
        for (start, end) in self.kept_intervals() {
            if source_sec < start {
                return None;
            }
            if source_sec <= end {
                return Some(accumulated_out + (source_sec - start));
            }
            accumulated_out += end - start;
        }
        None
    }

    /// Strips any words or segments overlapping redacted intervals from a [`WhisperTranscript`].
    pub fn redact_transcript(&self, transcript: &WhisperTranscript) -> WhisperTranscript {
        let mut clean_segments = Vec::new();
        let mut next_id = 1u32;

        for seg in &transcript.segments {
            if seg.end <= self.in_point_sec || seg.start >= self.out_point_sec {
                continue;
            }

            let overlaps_redaction = self
                .segments
                .iter()
                .any(|red| seg.end > red.start_sec && seg.start < red.end_sec);

            if !overlaps_redaction {
                let mut cloned = seg.clone();
                cloned.id = next_id;
                next_id += 1;
                clean_segments.push(cloned);
                continue;
            }

            if !seg.words.is_empty() {
                let mut current_run = Vec::new();
                for w in &seg.words {
                    let word_redacted = self
                        .segments
                        .iter()
                        .any(|red| w.end > red.start_sec && w.start < red.end_sec);
                    if word_redacted {
                        if let (Some(first), Some(last)) = (current_run.first(), current_run.last())
                        {
                            let rebuilt_text = current_run
                                .iter()
                                .map(|item: &crate::services::WhisperWord| item.word.as_str())
                                .collect::<Vec<_>>()
                                .join(" ");
                            clean_segments.push(WhisperSegment {
                                id: next_id,
                                start: first.start,
                                end: last.end,
                                text: rebuilt_text,
                                words: std::mem::take(&mut current_run),
                            });
                            next_id += 1;
                        }
                    } else {
                        current_run.push(w.clone());
                    }
                }
                if let (Some(first), Some(last)) = (current_run.first(), current_run.last()) {
                    let rebuilt_text = current_run
                        .iter()
                        .map(|w| w.word.as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    clean_segments.push(WhisperSegment {
                        id: next_id,
                        start: first.start,
                        end: last.end,
                        text: rebuilt_text,
                        words: current_run,
                    });
                    next_id += 1;
                }
            }
        }

        WhisperTranscript {
            language: transcript.language.clone(),
            segments: clean_segments,
        }
    }

    /// Redacts a [`WhisperTranscript`] and rebases all remaining segment and word timestamps
    /// onto the post-splice output timeline (`0.0..=effective_duration_sec`).
    pub fn redact_and_rebase_transcript(
        &self,
        transcript: &WhisperTranscript,
    ) -> WhisperTranscript {
        let redacted = self.redact_transcript(transcript);
        let mut rebased_segments = Vec::new();

        for mut seg in redacted.segments {
            let clamped_start = seg.start.max(self.in_point_sec);
            let clamped_end = seg.end.min(self.out_point_sec);
            if let (Some(new_start), Some(new_end)) = (
                self.rebase_timestamp(clamped_start),
                self.rebase_timestamp(clamped_end),
            ) {
                seg.start = new_start;
                seg.end = new_end;
                for w in &mut seg.words {
                    if let (Some(ws), Some(we)) = (
                        self.rebase_timestamp(w.start.max(self.in_point_sec)),
                        self.rebase_timestamp(w.end.min(self.out_point_sec)),
                    ) {
                        w.start = ws;
                        w.end = we;
                    }
                }
                rebased_segments.push(seg);
            }
        }

        WhisperTranscript {
            language: redacted.language,
            segments: rebased_segments,
        }
    }
}
