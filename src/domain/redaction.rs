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
        if in_point_sec < 0.0 || out_point_sec <= in_point_sec {
            return Err(KeryxError::Validation(format!(
                "Invalid outer trim bounds: [{in_point_sec}, {out_point_sec}]"
            )));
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
                    "Redaction segment #{idx} has end_sec ({}) <= start_sec ({})",
                    seg.end_sec, seg.start_sec
                )));
            }
            if seg.start_sec < in_point_sec || seg.end_sec > out_point_sec {
                return Err(KeryxError::Validation(format!(
                    "Redaction segment [{}, {}] falls outside sermon bounds [{in_point_sec}, {out_point_sec}]",
                    seg.start_sec, seg.end_sec
                )));
            }
            if idx > 0 && seg.start_sec < prev_end {
                return Err(KeryxError::Validation(format!(
                    "Redaction segment [{}, {}] overlaps previous segment ending at {prev_end}",
                    seg.start_sec, seg.end_sec
                )));
            }
            prev_end = seg.end_sec;
        }

        Ok(Self {
            in_point_sec,
            out_point_sec,
            segments,
        })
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
        let mute_chain = if muted.is_empty() {
            String::new()
        } else {
            let exprs: Vec<String> = muted
                .iter()
                .map(|(s, e)| format!(",volume=enable='between(t,{s:.2},{e:.2})':volume=0"))
                .collect();
            exprs.join("")
        };

        let kept = self.kept_intervals();
        let mut filter_parts = Vec::new();
        let mut concat_inputs = String::new();

        for (i, (start, end)) in kept.iter().enumerate() {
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

    /// Strips any words or segments overlapping redacted intervals from a [`WhisperTranscript`].
    pub fn redact_transcript(&self, transcript: &WhisperTranscript) -> WhisperTranscript {
        let mut clean_segments = Vec::new();

        for seg in &transcript.segments {
            if seg.end <= self.in_point_sec || seg.start >= self.out_point_sec {
                continue;
            }

            let overlaps_redaction = self
                .segments
                .iter()
                .any(|red| seg.end > red.start_sec && seg.start < red.end_sec);

            if !overlaps_redaction {
                clean_segments.push(seg.clone());
                continue;
            }

            if !seg.words.is_empty() {
                let kept_words: Vec<_> = seg
                    .words
                    .iter()
                    .filter(|w| {
                        !self
                            .segments
                            .iter()
                            .any(|red| w.end > red.start_sec && w.start < red.end_sec)
                    })
                    .cloned()
                    .collect();

                if let (Some(first), Some(last)) = (kept_words.first(), kept_words.last()) {
                    let rebuilt_text = kept_words
                        .iter()
                        .map(|w| w.word.as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    clean_segments.push(WhisperSegment {
                        id: seg.id,
                        start: first.start,
                        end: last.end,
                        text: rebuilt_text,
                        words: kept_words,
                    });
                }
            }
        }

        WhisperTranscript {
            language: transcript.language.clone(),
            segments: clean_segments,
        }
    }
}
