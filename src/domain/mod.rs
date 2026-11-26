//! Domain logic for audio restoration, metadata, transcripts, and shorts composition.

pub mod audio_zones;
pub mod beamer_demo_renderer;
pub mod calibration_wizard;
pub mod metadata_builder;
pub mod redaction;
pub mod shorts_compositor;
pub mod state_machine;
pub mod text_video_linker;
pub mod transcript_align;
pub mod video_library;

pub use audio_zones::{AudioZone, AudioZoneDetector, AudioZoneKind};
pub use beamer_demo_renderer::{BEAMER_MONITOR_PREVIEW_H, BEAMER_MONITOR_PREVIEW_W};
pub use calibration_wizard::CalibrationWizardState;
pub use metadata_builder::{ChapterItem, MetadataBuilder};
pub use redaction::{RedactionMode, RedactionPlan, RedactionSegment};
pub use shorts_compositor::ShortsCompositor;
pub use state_machine::{KeryxWorkflow, KeryxWorkflowState, SelectedShort};
pub use text_video_linker::TextVideoLinker;
pub use transcript_align::{QaExchange, SpokenSermonFormatter, TranscriptSection};
pub use video_library::{
    VideoCatalogEntry, VideoFilterStatus, VideoLibraryFilter, VideoWorkflowStatus,
};

use crate::config::ShortsConstraintsConfig;
use crate::services::{WhisperSegment, WhisperTranscriptService, WhisperWord};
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

/// Duration fitness classification for a Short against the 4-platform `30 / 45 / 90 s` standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShortDurationFitness {
    /// Shorter than `hard_min_seconds` (`< 30s`, Red / blocked).
    TooShort,
    /// Between `hard_min_seconds` and `target_min_seconds` (`30..45s`, Orange / warning).
    ShortWarning,
    /// Within `[target_min_seconds, target_optimal_max_seconds]` (`45..=90s`, Green).
    Optimal,
    /// Between optimal max and hard limit.
    AcceptableExtended,
    /// Exceeds `youtube_short_hard_max_seconds` (`> 90s`, Red / blocked).
    TooLong,
}

impl ShortDurationFitness {
    /// Evaluates duration fitness against configured [`ShortsConstraintsConfig`] thresholds.
    pub fn evaluate(duration_sec: f64, constraints: &ShortsConstraintsConfig) -> Self {
        if duration_sec < constraints.hard_min_seconds {
            Self::TooShort
        } else if duration_sec < constraints.target_min_seconds {
            Self::ShortWarning
        } else if duration_sec <= constraints.target_optimal_max_seconds {
            Self::Optimal
        } else if duration_sec <= constraints.youtube_short_hard_max_seconds {
            Self::AcceptableExtended
        } else {
            Self::TooLong
        }
    }

    /// Returns `true` if the Short duration is allowed for 4-platform socials publishing (`30..=90s`).
    pub fn is_publishable(self) -> bool {
        matches!(
            self,
            Self::ShortWarning | Self::Optimal | Self::AcceptableExtended
        )
    }

    /// Returns a human-readable Dutch status label for the studio UI.
    pub fn label_nl(self) -> &'static str {
        match self {
            Self::TooShort => "Te kort (< 30s)",
            Self::ShortWarning => "Kort fragment (30-45s)",
            Self::Optimal => "Optimaal (45-90s)",
            Self::AcceptableExtended => "Verlengd",
            Self::TooLong => "Te lang (> 90s)",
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
    /// Net contiguous duration in seconds.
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

pub(crate) fn build_srt_rows_for_span(
    segments: &[WhisperSegment],
    base_start_sec: f64,
    max_chars_per_line: usize,
) -> Vec<(String, String, String)> {
    let mut rows = Vec::new();
    let limit = max_chars_per_line.max(1);
    for seg in segments {
        let rel_start = (seg.start - base_start_sec).max(0.0);
        let rel_end = (seg.end - base_start_sec).max(rel_start);
        let text_words: Vec<&str> = seg.text.split_whitespace().collect();
        if !seg.words.is_empty() && seg.words.len() == text_words.len() {
            let norm_words = normalize_segment_word_timings(seg);
            let mut group: Vec<&WhisperWord> = Vec::new();
            let mut cur_len = 0usize;
            for w in &norm_words {
                let wlen = w.word.trim().len();
                if group.is_empty() || cur_len + 1 + wlen <= limit {
                    cur_len = if group.is_empty() {
                        wlen
                    } else {
                        cur_len + 1 + wlen
                    };
                    group.push(w);
                } else {
                    push_word_srt_group(&mut rows, &group, base_start_sec);
                    cur_len = wlen;
                    group = vec![w];
                }
            }
            if !group.is_empty() {
                push_word_srt_group(&mut rows, &group, base_start_sec);
            }
            continue;
        }
        let mut lines = Vec::new();
        let mut current = String::new();
        for word in text_words {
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
            rows.push((
                WhisperTranscriptService::format_srt_timestamp(l_start),
                WhisperTranscriptService::format_srt_timestamp(l_end),
                line_text,
            ));
        }
    }
    rows
}

fn normalize_segment_word_timings(seg: &WhisperSegment) -> Vec<WhisperWord> {
    if seg.words.len() <= 1 {
        return seg.words.clone();
    }
    let mut words = seg.words.clone();
    let is_unaligned = |w: &WhisperWord| w.start == seg.start && w.end == seg.end;
    let mut prev_end = seg.start;
    for idx in 0..words.len() {
        if is_unaligned(&words[idx]) {
            let next_start = words[idx + 1..]
                .iter()
                .find(|w| !is_unaligned(w))
                .map(|w| w.start)
                .unwrap_or(seg.end)
                .max(prev_end);
            words[idx].start = prev_end;
            words[idx].end = next_start;
        }
        prev_end = words[idx].end.max(prev_end);
    }
    words
}

fn push_word_srt_group(
    rows: &mut Vec<(String, String, String)>,
    group: &[&WhisperWord],
    base_start_sec: f64,
) {
    if let (Some(first), Some(last)) = (group.first(), group.last()) {
        let l_start = (first.start - base_start_sec).max(0.0);
        let l_end = (last.end - base_start_sec).max(l_start);
        let text = group
            .iter()
            .map(|w| w.word.trim())
            .collect::<Vec<_>>()
            .join(" ");
        rows.push((
            WhisperTranscriptService::format_srt_timestamp(l_start),
            WhisperTranscriptService::format_srt_timestamp(l_end),
            text,
        ));
    }
}
