//! Step 1: Video Library Overview, Ingest, Cut, Bidirectional Text <-> Video Selector & Pastoral Redaction.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-019`, `TC-KRX-027`, `TC-KRX-028`, `TC-KRX-029`, `TC-KRX-031` & `TC-KRX-032`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::config::ShortsConstraintsConfig;
use crate::domain::{
    RedactionMode, RedactionPlan, RedactionSegment, ShortHighlightCandidate, TextVideoLinker,
    TranscriptSearchMatch, VideoCatalogEntry, VideoFilterStatus, VideoLibraryFilter,
};
use crate::error::KeryxError;
use crate::services::WhisperTranscript;
use crate::ui::media_preview_worker::Step1MediaUpdate;
use crate::ui::theme::{generate_sample_sermon_waveform, StudioThemeTokens};
use crate::ui::transcript_selector_panel::render_transcript_selector_section;
use crate::ui::video_library_panel::{
    render_redaction_section, render_timeline_scrubber_section, render_video_library_section,
};
use egui::Ui;
use egui_macview::MacTheme;
use std::collections::BTreeSet;
use std::sync::{mpsc, Arc, Mutex};

/// Step 1 State and Controller: Video library, source media ingest, bidirectional text-video selection, and pastoral redaction.
#[derive(Clone)]
pub struct StepIngestCut {
    /// Video library catalog entries.
    pub catalog: Vec<VideoCatalogEntry>,
    /// Active multi-criteria video library filter.
    pub library_filter: VideoLibraryFilter,
    /// Selected row index in the filtered video catalog table.
    pub selected_video_row: BTreeSet<usize>,
    /// Currently loaded YouTube / media video ID.
    pub active_video_id: String,
    /// Relative or absolute path to the sermon transcript file.
    pub script_path: String,
    /// Path to the raw or clipped video file.
    pub video_path: String,
    /// Start boundary in seconds for the trimmed sermon segment.
    pub in_point_sec: f32,
    /// End boundary in seconds for the trimmed sermon segment.
    pub out_point_sec: f32,
    /// Current temporal playhead cursor position in seconds.
    pub playhead_sec: f32,
    /// Total duration of the raw ingested media in seconds.
    pub duration_sec: f32,
    /// Temporal boundary where audio shifts from ClosedMic to OpenMic.
    pub zone_split_sec: f32,
    /// Active normalized 64-bar audio waveform profile for the trim scrubber.
    pub waveform_samples: Vec<f32>,
    /// Filesystem path to the extracted 16:9 playhead frame PNG, if extracted.
    pub playhead_frame_path: Option<String>,
    /// Decoded `(width, height, rgba8)` playhead frame pixels.
    pub playhead_frame_rgba: Option<(u32, u32, Vec<u8>)>,
    /// Uploaded `egui::TextureHandle` for the 16:9 playhead preview cell.
    pub playhead_texture: Option<egui::TextureHandle>,
    /// Clear Dutch status or error message for `ffprobe`/`ffmpeg` inspection.
    pub media_status_nl: String,
    /// Whether an asynchronous `ffprobe`/`ffmpeg` job is currently running.
    pub is_inspecting_media: bool,
    pub(crate) media_rx: Option<Arc<Mutex<mpsc::Receiver<Step1MediaUpdate>>>>,
    /// Synchronized Whisper transcript for bidirectional video <-> text selection.
    pub transcript: WhisperTranscript,
    /// Search query inside the spoken sermon transcript.
    pub transcript_search_query: String,
    /// Selected segment indices in `transcript.segments`.
    pub selected_transcript_segments: BTreeSet<usize>,
    /// Key sermon fragment extracted from text selection awaiting or synced to Step 4.
    pub pending_short_from_text: Option<ShortHighlightCandidate>,
    /// Intermediate pastoral censorship / privacy redaction intervals.
    pub redactions: Vec<RedactionSegment>,
    /// Selected row indices in the redaction table.
    pub selected_redaction_row: BTreeSet<usize>,
    /// Draft start timestamp input string for adding a redaction interval.
    pub draft_redact_start_sec: String,
    /// Draft end timestamp input string for adding a redaction interval.
    pub draft_redact_end_sec: String,
    /// Draft redaction mode index (`0 = Wegknippen (Cut)`, `1 = Dempen (Mute)`).
    pub draft_redact_mode_idx: usize,
    /// Draft pastoral/privacy reason string for adding a redaction interval.
    pub draft_redact_reason: String,
}

impl StepIngestCut {
    /// Constructs a new `StepIngestCut` state with specified paths and time boundaries.
    pub fn new(
        script_path: impl Into<String>,
        video_path: impl Into<String>,
        in_point_sec: f32,
        out_point_sec: f32,
        duration_sec: f32,
    ) -> Self {
        Self {
            catalog: Vec::new(),
            library_filter: VideoLibraryFilter::new(),
            selected_video_row: BTreeSet::new(),
            active_video_id: "YTXGTFGjgu0".to_string(),
            script_path: script_path.into(),
            video_path: video_path.into(),
            in_point_sec,
            out_point_sec,
            playhead_sec: in_point_sec,
            duration_sec,
            zone_split_sec: 0.0,
            waveform_samples: generate_sample_sermon_waveform(),
            playhead_frame_path: None,
            playhead_frame_rgba: None,
            playhead_texture: None,
            media_status_nl: "Gereed voor media-inspectie".to_string(),
            is_inspecting_media: false,
            media_rx: None,
            transcript: WhisperTranscript {
                language: "nl".to_string(),
                segments: Vec::new(),
            },
            transcript_search_query: String::new(),
            selected_transcript_segments: BTreeSet::new(),
            pending_short_from_text: None,
            redactions: Vec::new(),
            selected_redaction_row: BTreeSet::new(),
            draft_redact_start_sec: String::new(),
            draft_redact_end_sec: String::new(),
            draft_redact_mode_idx: 0,
            draft_redact_reason: String::new(),
        }
    }

    /// Returns the filtered and chronologically sorted video catalog.
    pub fn filtered_catalog(&self) -> Vec<VideoCatalogEntry> {
        self.library_filter.apply(&self.catalog)
    }

    /// Sets the workflow status filter on the video library.
    pub fn set_status_filter(&mut self, status: VideoFilterStatus) {
        self.library_filter.status_filter = status;
    }

    /// Sets the text search query on the video library.
    pub fn set_library_search_query(&mut self, query: impl Into<String>) {
        self.library_filter.search_query = query.into();
    }

    /// Loads a video entry from `catalog` by its `video_id` into Step 1 state, loading real transcripts and spawning async media inspection if on disk.
    pub fn load_video_by_id(&mut self, video_id: &str) -> Option<VideoCatalogEntry> {
        let mut entry = self
            .catalog
            .iter()
            .find(|e| e.video_id == video_id)?
            .clone();
        self.reset_and_inspect_loaded_video(&mut entry);
        Some(entry)
    }

    /// Sets the search query for filtering the spoken sermon transcript.
    pub fn set_transcript_search_query(&mut self, query: impl Into<String>) {
        self.transcript_search_query = query.into();
    }

    /// Returns all transcript segments matching `transcript_search_query`.
    pub fn filtered_transcript_matches(&self) -> Vec<TranscriptSearchMatch> {
        TextVideoLinker::search_text(&self.transcript, &self.transcript_search_query)
    }

    /// Selects one or more transcript segment indices, jumps `playhead_sec` to the selection start, and triggers frame update if video exists.
    pub fn select_transcript_segments(&mut self, indices: BTreeSet<usize>) {
        self.selected_transcript_segments = indices;
        if let Ok((start_sec, _)) = TextVideoLinker::snap_in_out_to_selection(
            &self.transcript,
            &self.selected_transcript_segments,
        ) {
            self.playhead_sec = start_sec as f32;
            self.trigger_frame_if_idle();
        }
    }

    /// Synchronizes transcript selection to the segment at the current `playhead_sec`.
    pub fn sync_transcript_to_playhead(&mut self) {
        if let Some(idx) =
            TextVideoLinker::segment_index_at_time(&self.transcript, self.playhead_sec as f64)
        {
            self.selected_transcript_segments.clear();
            self.selected_transcript_segments.insert(idx);
        }
    }

    /// Extracts a [`ShortHighlightCandidate`] (key sermon fragment) from the selected transcript lines.
    pub fn extract_short_from_selected_text(
        &mut self,
    ) -> Result<ShortHighlightCandidate, KeryxError> {
        let tokens = StudioThemeTokens::default();
        let constraints = ShortsConstraintsConfig::default();
        let candidate = TextVideoLinker::extract_short_from_text_selection(
            &self.transcript,
            &self.selected_transcript_segments,
            None,
            &constraints,
            tokens.default_srt_max_chars,
        )?;
        self.pending_short_from_text = Some(candidate.clone());
        Ok(candidate)
    }

    /// Creates a pastoral [`RedactionSegment`] directly from the selected transcript lines.
    pub fn redact_selected_text(
        &mut self,
        mode: RedactionMode,
        reason: impl Into<String>,
    ) -> Result<(), KeryxError> {
        let seg = TextVideoLinker::redaction_from_text_selection(
            &self.transcript,
            &self.selected_transcript_segments,
            mode,
            reason,
        )?;
        self.add_redaction(
            seg.start_sec as f32,
            seg.end_sec as f32,
            seg.mode,
            seg.reason,
        )
    }

    /// Snaps `in_point_sec` to the start timestamp of the selected transcript sentence.
    pub fn snap_in_point_to_selected_text(&mut self) -> Result<f32, KeryxError> {
        let (start_sec, _) = TextVideoLinker::snap_in_out_to_selection(
            &self.transcript,
            &self.selected_transcript_segments,
        )?;
        let candidate_in = start_sec as f32;
        if candidate_in >= self.out_point_sec {
            return Err(KeryxError::Validation(format!(
                "In-punt ({candidate_in:.1}s) moet vóór Uit-punt ({:.1}s) liggen",
                self.out_point_sec
            )));
        }
        self.in_point_sec = candidate_in;
        self.playhead_sec = self.in_point_sec;
        self.trigger_frame_if_idle();
        Ok(self.in_point_sec)
    }

    /// Snaps `out_point_sec` to the end timestamp of the selected transcript sentence.
    pub fn snap_out_point_to_selected_text(&mut self) -> Result<f32, KeryxError> {
        let (_, end_sec) = TextVideoLinker::snap_in_out_to_selection(
            &self.transcript,
            &self.selected_transcript_segments,
        )?;
        let candidate_out = end_sec as f32;
        if candidate_out <= self.in_point_sec {
            return Err(KeryxError::Validation(format!(
                "Uit-punt ({candidate_out:.1}s) moet ná In-punt ({:.1}s) liggen",
                self.in_point_sec
            )));
        }
        self.out_point_sec = candidate_out;
        self.playhead_sec = self.out_point_sec;
        self.trigger_frame_if_idle();
        Ok(self.out_point_sec)
    }

    /// Updates the in-point boundary in seconds.
    pub fn set_in_point(&mut self, val: f32) {
        self.in_point_sec = val;
    }

    /// Updates the out-point boundary in seconds.
    pub fn set_out_point(&mut self, val: f32) {
        self.out_point_sec = val;
    }

    /// Validates and adds an intermediate pastoral redaction / censorship interval.
    pub fn add_redaction(
        &mut self,
        start_sec: f32,
        end_sec: f32,
        mode: RedactionMode,
        reason: impl Into<String>,
    ) -> Result<(), KeryxError> {
        let (s64, e64) = (start_sec as f64, end_sec as f64);
        let mut candidate: Vec<RedactionSegment> = self
            .redactions
            .iter()
            .filter(|seg| {
                (seg.start_sec - s64).abs() > f64::EPSILON
                    || (seg.end_sec - e64).abs() > f64::EPSILON
            })
            .cloned()
            .collect();
        candidate.push(RedactionSegment {
            start_sec: s64,
            end_sec: e64,
            mode,
            reason: reason.into(),
        });
        let plan = RedactionPlan::new(
            self.in_point_sec as f64,
            self.out_point_sec as f64,
            candidate,
        )?;
        self.redactions = plan.segments;
        Ok(())
    }

    /// Removes a redaction segment by index if within bounds.
    pub fn remove_redaction(&mut self, index: usize) {
        if index < self.redactions.len() {
            self.redactions.remove(index);
        }
    }

    /// Builds a validated [`RedactionPlan`] from current outer boundaries and redaction intervals.
    pub fn build_redaction_plan(&self) -> Result<RedactionPlan, KeryxError> {
        RedactionPlan::new(
            self.in_point_sec as f64,
            self.out_point_sec as f64,
            self.redactions.clone(),
        )
    }

    /// Renders Step 1: Video Library, Timeline Scrubber + Live Frame Preview, Interactive Text <-> Video Selector, and Pastoral Redaction.
    pub fn show(&mut self, ui: &mut Ui, theme: &MacTheme, tokens: &StudioThemeTokens) {
        self.poll_media_updates(Some(ui.ctx()));
        if self.is_inspecting_media {
            ui.ctx().request_repaint();
        }
        render_video_library_section(self, ui, theme, tokens);
        ui.add_space(tokens.panel_padding);
        render_timeline_scrubber_section(self, ui, theme, tokens);
        ui.add_space(tokens.panel_padding);
        render_transcript_selector_section(self, ui, theme, tokens);
        ui.add_space(tokens.panel_padding);
        render_redaction_section(self, ui, theme, tokens);
    }
}
