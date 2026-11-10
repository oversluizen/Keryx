//! Bidirectional Video <-> Text Linker & Text-Driven Fragment Selection.
//!
//! Grounded in `SPEC-001` (`TC-KRX-029` & `TC-KRX-033`) and `GL-1015`.

use crate::config::{ShortsConstraintsConfig, TimeScales};
use crate::domain::{build_srt_rows_for_span, RedactionMode, RedactionPlan, RedactionSegment};
pub use crate::domain::{
    ShortDurationFitness, ShortHighlightCandidate, TextDrivenSelection, TranscriptSearchMatch,
};
use crate::error::KeryxError;
use crate::services::{WhisperTranscript, WhisperWord};
use std::collections::BTreeSet;

/// Bidirectional linker connecting video playhead timecodes and spoken sermon text.
pub struct TextVideoLinker;

impl TextVideoLinker {
    /// Formats a second offset as `MM:SS` for transcript table timecode display.
    pub fn format_mm_ss(seconds: f64) -> String {
        let total = seconds.max(0.0).round() as u64;
        let spm = TimeScales::seconds_per_minute();
        format!("{:02}:{:02}", total / spm, total % spm)
    }

    /// Resolves the active segment index at `playhead_sec` (Time -> Text).
    pub fn segment_index_at_time(
        transcript: &WhisperTranscript,
        playhead_sec: f64,
    ) -> Option<usize> {
        if transcript.segments.is_empty() || !playhead_sec.is_finite() {
            return None;
        }
        let segs = &transcript.segments;
        segs.iter()
            .rposition(|s| playhead_sec >= s.start && playhead_sec < s.end)
            .or_else(|| {
                segs.iter()
                    .rposition(|s| playhead_sec >= s.start && playhead_sec <= s.end)
            })
            .or_else(|| segs.iter().rposition(|s| s.start <= playhead_sec))
            .or(Some(0))
    }

    /// Resolves the active [`WhisperWord`] at `playhead_sec` if word timestamps are present.
    pub fn active_word_at_time(
        transcript: &WhisperTranscript,
        playhead_sec: f64,
    ) -> Option<&WhisperWord> {
        if !playhead_sec.is_finite() {
            return None;
        }
        for seg in transcript
            .segments
            .iter()
            .rev()
            .filter(|s| playhead_sec >= s.start && playhead_sec <= s.end)
        {
            if let Some(w) = seg
                .words
                .iter()
                .rfind(|w| playhead_sec >= w.start && playhead_sec < w.end)
                .or_else(|| {
                    seg.words
                        .iter()
                        .rfind(|w| playhead_sec >= w.start && playhead_sec <= w.end)
                })
                .or_else(|| seg.words.iter().rfind(|w| w.start <= playhead_sec))
            {
                return Some(w);
            }
        }
        None
    }

    /// Searches the spoken sermon transcript case-insensitively and returns matching segments with video timecodes.
    pub fn search_text(transcript: &WhisperTranscript, query: &str) -> Vec<TranscriptSearchMatch> {
        let needle = query.trim().to_lowercase();
        transcript
            .segments
            .iter()
            .enumerate()
            .filter(|(_, seg)| needle.is_empty() || seg.text.to_lowercase().contains(&needle))
            .map(|(idx, seg)| TranscriptSearchMatch {
                segment_index: idx,
                segment_id: seg.id,
                start_sec: seg.start,
                end_sec: seg.end,
                text: seg.text.clone(),
            })
            .collect()
    }

    /// Resolves a set of selected transcript indices into a contiguous video span, spoken text, and `.srt` rows.
    pub fn resolve_selection(
        transcript: &WhisperTranscript,
        selected_indices: &BTreeSet<usize>,
        max_chars_per_line: usize,
    ) -> Result<TextDrivenSelection, KeryxError> {
        Self::resolve_selection_with_redactions(
            transcript,
            selected_indices,
            &[],
            max_chars_per_line,
        )
    }

    /// Resolves selected transcript indices while applying any overlapping [`RedactionSegment`]s to range, text and `.srt`.
    pub fn resolve_selection_with_redactions(
        transcript: &WhisperTranscript,
        selected_indices: &BTreeSet<usize>,
        redactions: &[RedactionSegment],
        max_chars_per_line: usize,
    ) -> Result<TextDrivenSelection, KeryxError> {
        if selected_indices.is_empty() {
            return Err(KeryxError::Validation(
                "Selecteer ten minste één zin in de preektekst".to_string(),
            ));
        }
        let first_idx = *selected_indices.iter().next().unwrap();
        let last_idx = *selected_indices.iter().next_back().unwrap();
        if last_idx >= transcript.segments.len() {
            return Err(KeryxError::Validation(format!(
                "Transcript-index {last_idx} valt buiten bereik ({})",
                transcript.segments.len()
            )));
        }
        if last_idx - first_idx + 1 != selected_indices.len() {
            return Err(KeryxError::Validation(
                "Selecteer een aaneengesloten reeks zinnen (geen gaten tussen geselecteerde regels)"
                    .to_string(),
            ));
        }

        let span = &transcript.segments[first_idx..=last_idx];
        let raw_start = span.first().map(|s| s.start).unwrap_or(0.0);
        let raw_end = span
            .last()
            .map(|s| s.end)
            .unwrap_or(raw_start)
            .max(raw_start);
        let clamped_reds: Vec<RedactionSegment> = redactions
            .iter()
            .filter(|r| r.end_sec > raw_start && r.start_sec < raw_end)
            .map(|r| {
                RedactionSegment::new(
                    r.start_sec.max(raw_start),
                    r.end_sec.min(raw_end),
                    r.mode,
                    r.reason.clone(),
                )
            })
            .collect();

        let (start_sec, end_sec, duration_sec, effective_segments, srt_base_sec) =
            if clamped_reds.is_empty() {
                (
                    raw_start,
                    raw_end,
                    (raw_end - raw_start).max(0.0),
                    span.to_vec(),
                    raw_start,
                )
            } else {
                let outer_plan = RedactionPlan::new(raw_start, raw_end, clamped_reds.clone())?;
                let sub_tx = WhisperTranscript {
                    language: transcript.language.clone(),
                    segments: span.to_vec(),
                };
                let redacted_tx = outer_plan.redact_transcript(&sub_tx);
                if redacted_tx.segments.is_empty() {
                    return Err(KeryxError::Validation(
                        "Het geselecteerde fragment bevat na censuur geen gesproken tekst meer"
                            .to_string(),
                    ));
                }
                let s_sec = redacted_tx.segments.first().unwrap().start.max(raw_start);
                let e_sec = redacted_tx
                    .segments
                    .last()
                    .unwrap()
                    .end
                    .min(raw_end)
                    .max(s_sec);
                let inner_reds: Vec<RedactionSegment> = clamped_reds
                    .into_iter()
                    .filter(|r| r.end_sec > s_sec && r.start_sec < e_sec)
                    .map(|r| {
                        RedactionSegment::new(
                            r.start_sec.max(s_sec),
                            r.end_sec.min(e_sec),
                            r.mode,
                            r.reason,
                        )
                    })
                    .collect();
                if inner_reds.is_empty() {
                    (
                        s_sec,
                        e_sec,
                        (e_sec - s_sec).max(0.0),
                        redacted_tx.segments,
                        s_sec,
                    )
                } else {
                    let inner_plan = RedactionPlan::new(s_sec, e_sec, inner_reds)?;
                    let rebased = inner_plan.redact_and_rebase_transcript(&redacted_tx);
                    (
                        s_sec,
                        e_sec,
                        inner_plan.effective_duration_sec(),
                        rebased.segments,
                        0.0,
                    )
                }
            };

        let combined_text = effective_segments
            .iter()
            .map(|s| s.text.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let srt_rows =
            build_srt_rows_for_span(&effective_segments, srt_base_sec, max_chars_per_line);

        Ok(TextDrivenSelection {
            selected_indices: selected_indices.clone(),
            start_sec,
            end_sec,
            duration_sec,
            combined_text,
            srt_rows,
        })
    }

    /// Extracts a [`ShortHighlightCandidate`] (key sermon fragment) directly from selected transcript lines.
    pub fn extract_short_from_text_selection(
        transcript: &WhisperTranscript,
        selected_indices: &BTreeSet<usize>,
        custom_title: Option<&str>,
        constraints: &ShortsConstraintsConfig,
        max_chars_per_line: usize,
    ) -> Result<ShortHighlightCandidate, KeryxError> {
        Self::extract_short_from_text_selection_with_redactions(
            transcript,
            selected_indices,
            &[],
            custom_title,
            constraints,
            max_chars_per_line,
        )
    }

    /// Extracts a [`ShortHighlightCandidate`] while applying [`RedactionSegment`]s to text, `.srt` and range.
    pub fn extract_short_from_text_selection_with_redactions(
        transcript: &WhisperTranscript,
        selected_indices: &BTreeSet<usize>,
        redactions: &[RedactionSegment],
        custom_title: Option<&str>,
        constraints: &ShortsConstraintsConfig,
        max_chars_per_line: usize,
    ) -> Result<ShortHighlightCandidate, KeryxError> {
        let sel = Self::resolve_selection_with_redactions(
            transcript,
            selected_indices,
            redactions,
            max_chars_per_line,
        )?;
        let title = custom_title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| Self::derive_short_title(&sel.combined_text));
        Ok(ShortHighlightCandidate {
            title,
            start_sec: sel.start_sec,
            end_sec: sel.end_sec,
            duration_sec: sel.duration_sec,
            midpoint_sec: sel.start_sec + (sel.end_sec - sel.start_sec) * 0.5,
            fitness: ShortDurationFitness::evaluate(sel.duration_sec, constraints),
            spoken_text: sel.combined_text,
            srt_rows: sel.srt_rows,
        })
    }

    /// Converts selected transcript lines directly into a [`RedactionSegment`] for pastoral censorship.
    pub fn redaction_from_text_selection(
        transcript: &WhisperTranscript,
        selected_indices: &BTreeSet<usize>,
        mode: RedactionMode,
        reason: impl Into<String>,
    ) -> Result<RedactionSegment, KeryxError> {
        let (start_sec, end_sec) = Self::snap_in_out_to_selection(transcript, selected_indices)?;
        let r = reason.into();
        let final_reason = if r.trim().is_empty() {
            "Geselecteerd tekstfragment".to_string()
        } else {
            r
        };
        Ok(RedactionSegment::new(
            start_sec,
            end_sec,
            mode,
            final_reason,
        ))
    }

    /// Returns `(start_sec, end_sec)` of the selected transcript sentences to snap video In/Out points.
    pub fn snap_in_out_to_selection(
        transcript: &WhisperTranscript,
        selected_indices: &BTreeSet<usize>,
    ) -> Result<(f64, f64), KeryxError> {
        let sel = Self::resolve_selection(
            transcript,
            selected_indices,
            TimeScales::seconds_per_minute() as usize,
        )?;
        Ok((sel.start_sec, sel.end_sec))
    }

    fn derive_short_title(text: &str) -> String {
        let words: Vec<&str> = text.split_whitespace().take(10).collect();
        if words.is_empty() {
            "Kernfragment uit de Preek".to_string()
        } else {
            words.join(" ")
        }
    }
}
