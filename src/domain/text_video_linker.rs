//! Bidirectional Video <-> Text Linker & Text-Driven Fragment Selection.
//!
//! Grounded in `SPEC-001` (`TC-KRX-029`) and `GL-1015`.

use crate::config::{ShortsConstraintsConfig, TimeScales};
use crate::domain::{RedactionMode, RedactionSegment};
use crate::error::KeryxError;
use crate::services::{WhisperSegment, WhisperTranscript, WhisperTranscriptService, WhisperWord};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Single matched transcript segment returned by text search, linked to video timecodes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TranscriptSearchMatch {
    /// Zero-based index into `WhisperTranscript::segments`.
    pub segment_index: usize,
    /// Whisper segment identifier.
    pub segment_id: u32,
    /// Segment start timestamp in seconds.
    pub start_sec: f64,
    /// Segment end timestamp in seconds.
    pub end_sec: f64,
    /// Spoken text of the matched segment.
    pub text: String,
}

/// Duration fitness classification for a Short extracted from a sermon text selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShortDurationFitness {
    /// Shorter than `target_min_seconds` (e.g. `< 60s`).
    TooShort,
    /// Within the optimal target window `[target_min_seconds, target_optimal_max_seconds]` (e.g. `60..=90s`).
    Optimal,
    /// Between optimal max and hard limit `[target_optimal_max_seconds, youtube_short_hard_max_seconds]` (e.g. `90..=180s`).
    AcceptableExtended,
    /// Exceeds `youtube_short_hard_max_seconds` (`> 180s`).
    TooLong,
}

impl ShortDurationFitness {
    /// Evaluates duration fitness against configured [`ShortsConstraintsConfig`] thresholds.
    pub fn evaluate(duration_sec: f64, constraints: &ShortsConstraintsConfig) -> Self {
        if duration_sec < constraints.target_min_seconds {
            Self::TooShort
        } else if duration_sec <= constraints.target_optimal_max_seconds {
            Self::Optimal
        } else if duration_sec <= constraints.youtube_short_hard_max_seconds {
            Self::AcceptableExtended
        } else {
            Self::TooLong
        }
    }

    /// Returns a human-readable Dutch status label for the studio UI.
    pub fn label_nl(self) -> &'static str {
        match self {
            Self::TooShort => "Kort (< 60s)",
            Self::Optimal => "Optimaal (60-90s)",
            Self::AcceptableExtended => "Verlengd (90-180s)",
            Self::TooLong => "Te lang (> 180s)",
        }
    }
}

/// Contiguous video and subtitle range resolved from selected transcript lines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextDrivenSelection {
    /// Selected segment indices in `WhisperTranscript::segments`.
    pub selected_indices: BTreeSet<usize>,
    /// Start timestamp in seconds of the selected span.
    pub start_sec: f64,
    /// End timestamp in seconds of the selected span.
    pub end_sec: f64,
    /// Net contiguous duration in seconds (`end_sec - start_sec`).
    pub duration_sec: f64,
    /// Concatenated spoken sermon text across the contiguous span.
    pub combined_text: String,
    /// Relative `(start_tc, end_tc, text)` SubRip `.srt` subtitle rows for the span.
    pub srt_rows: Vec<(String, String, String)>,
}

/// Key sermon highlight candidate created directly from a text selection for Step 4 Shorts Studio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShortHighlightCandidate {
    /// Derived or custom title for the Short.
    pub title: String,
    /// Video start timestamp in seconds.
    pub start_sec: f64,
    /// Video end timestamp in seconds.
    pub end_sec: f64,
    /// Net clip duration in seconds.
    pub duration_sec: f64,
    /// Midpoint timestamp in seconds for 9:16 preview frame extraction.
    pub midpoint_sec: f64,
    /// Duration fitness classification against Shorts constraints.
    pub fitness: ShortDurationFitness,
    /// Full spoken text of the selected sermon fragment.
    pub spoken_text: String,
    /// Extracted relative `(start_tc, end_tc, text)` `.srt` subtitle rows.
    pub srt_rows: Vec<(String, String, String)>,
}

/// Bidirectional linker connecting video playhead timecodes and spoken sermon text.
pub struct TextVideoLinker;

impl TextVideoLinker {
    /// Formats a second offset as `MM:SS` for transcript table timecode display.
    pub fn format_mm_ss(seconds: f64) -> String {
        let total_secs = seconds.max(0.0).round() as u64;
        let secs_per_min = TimeScales::seconds_per_minute();
        let mins = total_secs / secs_per_min;
        let secs = total_secs % secs_per_min;
        format!("{mins:02}:{secs:02}")
    }

    /// Resolves the active segment index at `playhead_sec` (Time -> Text).
    pub fn segment_index_at_time(
        transcript: &WhisperTranscript,
        playhead_sec: f64,
    ) -> Option<usize> {
        if transcript.segments.is_empty() || !playhead_sec.is_finite() {
            return None;
        }

        if let Some(idx) = transcript
            .segments
            .iter()
            .rposition(|seg| playhead_sec >= seg.start && playhead_sec < seg.end)
        {
            return Some(idx);
        }

        if let Some(idx) = transcript
            .segments
            .iter()
            .rposition(|seg| playhead_sec >= seg.start && playhead_sec <= seg.end)
        {
            return Some(idx);
        }

        // Fallback: latest segment whose start <= playhead_sec, or 0 if before first segment
        transcript
            .segments
            .iter()
            .rposition(|seg| seg.start <= playhead_sec)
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
        for seg in transcript.segments.iter().rev() {
            if playhead_sec >= seg.start && playhead_sec <= seg.end {
                if let Some(word) = seg
                    .words
                    .iter()
                    .rfind(|w| playhead_sec >= w.start && playhead_sec < w.end)
                {
                    return Some(word);
                }
                if let Some(word) = seg
                    .words
                    .iter()
                    .rfind(|w| playhead_sec >= w.start && playhead_sec <= w.end)
                {
                    return Some(word);
                }
                if let Some(word) = seg.words.iter().rfind(|w| w.start <= playhead_sec) {
                    return Some(word);
                }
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

        let span_segments = &transcript.segments[first_idx..=last_idx];
        let start_sec = span_segments.first().map(|s| s.start).unwrap_or(0.0);
        let end_sec = span_segments
            .last()
            .map(|s| s.end)
            .unwrap_or(start_sec)
            .max(start_sec);
        let duration_sec = (end_sec - start_sec).max(0.0);

        let combined_text = span_segments
            .iter()
            .map(|s| s.text.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ");

        let srt_rows = Self::build_srt_rows_for_span(span_segments, start_sec, max_chars_per_line);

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
        let selection = Self::resolve_selection(transcript, selected_indices, max_chars_per_line)?;
        let title = match custom_title.map(str::trim).filter(|s| !s.is_empty()) {
            Some(t) => t.to_string(),
            None => Self::derive_short_title(&selection.combined_text),
        };
        let midpoint_sec = selection.start_sec + selection.duration_sec * 0.5;
        let fitness = ShortDurationFitness::evaluate(selection.duration_sec, constraints);

        Ok(ShortHighlightCandidate {
            title,
            start_sec: selection.start_sec,
            end_sec: selection.end_sec,
            duration_sec: selection.duration_sec,
            midpoint_sec,
            fitness,
            spoken_text: selection.combined_text,
            srt_rows: selection.srt_rows,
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
        let reason_str = reason.into();
        let final_reason = if reason_str.trim().is_empty() {
            "Geselecteerd tekstfragment".to_string()
        } else {
            reason_str
        };
        Ok(RedactionSegment {
            start_sec,
            end_sec,
            mode,
            reason: final_reason,
        })
    }

    /// Returns `(start_sec, end_sec)` of the selected transcript sentences to snap video In/Out points.
    pub fn snap_in_out_to_selection(
        transcript: &WhisperTranscript,
        selected_indices: &BTreeSet<usize>,
    ) -> Result<(f64, f64), KeryxError> {
        let selection = Self::resolve_selection(
            transcript,
            selected_indices,
            TimeScales::seconds_per_minute() as usize,
        )?;
        Ok((selection.start_sec, selection.end_sec))
    }

    fn derive_short_title(text: &str) -> String {
        let trimmed = text.trim();
        let max_words = 10;
        let words: Vec<&str> = trimmed.split_whitespace().take(max_words).collect();
        if words.is_empty() {
            "Kernfragment uit de Preek".to_string()
        } else {
            words.join(" ")
        }
    }

    fn build_srt_rows_for_span(
        segments: &[WhisperSegment],
        base_start_sec: f64,
        max_chars_per_line: usize,
    ) -> Vec<(String, String, String)> {
        let mut rows = Vec::new();
        let limit = max_chars_per_line.max(1);

        for seg in segments {
            let rel_start = (seg.start - base_start_sec).max(0.0);
            let rel_end = (seg.end - base_start_sec).max(rel_start);

            let mut lines = Vec::new();
            let mut current = String::new();
            for word in seg.text.split_whitespace() {
                if current.is_empty() {
                    current.push_str(word);
                } else if current.len() + 1 + word.len() <= limit {
                    current.push(' ');
                    current.push_str(word);
                } else {
                    lines.push(current);
                    current = word.to_string();
                }
            }
            if !current.is_empty() {
                lines.push(current);
            }

            let count = lines.len();
            let seg_dur = (rel_end - rel_start).max(0.0);
            for (idx, line_text) in lines.into_iter().enumerate() {
                let l_start = rel_start + seg_dur * (idx as f64) / (count as f64);
                let l_end = rel_start + seg_dur * ((idx + 1) as f64) / (count as f64);
                let start_tc = WhisperTranscriptService::format_srt_timestamp(l_start);
                let end_tc = WhisperTranscriptService::format_srt_timestamp(l_end);
                rows.push((start_tc, end_tc, line_text));
            }
        }

        rows
    }
}
