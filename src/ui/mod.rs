//! User Interface layer for Keryx Studio.
//!
//! Grounded in AppKit design language via `egui-macview` v0.5.0,
//! adhering to GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300).

pub mod inspector_panel;
pub mod media_preview_worker;
pub mod shorts_highlights;
pub mod sidebar_panel;
pub mod step_audio_zones;
pub mod step_ingest_cut;
pub mod step_shorts_studio;
pub mod step_text_metadata;
pub mod studio_seeder;
pub mod studio_shell;
pub mod studio_shell_state;
pub mod theme;
pub mod transcript_selector_panel;
pub mod video_library_panel;
pub mod youtube_hub;
pub mod youtube_panel;

pub use inspector_panel::{render_inspector_panel, InspectorParams};
pub use media_preview_worker::MediaPreviewWorker;
pub use shorts_highlights::ShortHighlightSlot;
pub use sidebar_panel::render_sidebar_panel;
pub use step_audio_zones::StepAudioZones;
pub use step_ingest_cut::StepIngestCut;
pub use step_shorts_studio::StepShortsStudio;
pub use step_text_metadata::StepTextMetadata;
pub use studio_seeder::{
    load_or_seed_workflow_steps, seed_default_transcript, seed_video_catalog, seed_workflow_steps,
};
pub use studio_shell::{format_tracked_small_caps, StudioShell, StudioTab};
pub use theme::StudioThemeTokens;
pub use transcript_selector_panel::render_transcript_selector_section;
pub use video_library_panel::render_video_library_section;
pub use youtube_hub::{HubEvent, YouTubeHub};

use crate::config::{KeryxConfig, PathsConfig};
use crate::domain::RedactionMode;
use crate::error::KeryxError;
use crate::services::MediaProbeMetadata;
use egui_macview::{
    theme::{MacAppearance, WindowControlsStyle},
    MacTheme,
};
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Decoded `(width, height, rgba8_bytes)` video frame buffer ready for GPU upload.
pub type RgbaFrameBuffer = (u32, u32, Vec<u8>);

/// Result payload emitted by the Step 1 background media worker.
#[derive(Debug, Clone)]
pub enum Step1MediaUpdate {
    /// Complete media probe, 64-bar audio waveform, and decoded 16:9 playhead frame.
    Inspected {
        /// Target video ID for stale-update rejection.
        video_id: String,
        /// Playhead timestamp in seconds at which the frame was extracted.
        extracted_at_sec: f64,
        /// Probed container and stream metadata.
        probe: MediaProbeMetadata,
        /// Extracted 64-bar normalized audio waveform.
        waveform: Vec<f32>,
        /// Output path of the extracted PNG frame.
        frame_path: String,
        /// Decoded `(width, height, rgba8)` frame buffer.
        frame_rgba: RgbaFrameBuffer,
    },
    /// Lightweight single-frame update when scrubbing or clicking a transcript line.
    FrameOnly {
        /// Target video ID for stale-update rejection.
        video_id: String,
        /// Playhead timestamp in seconds at which the frame was extracted.
        extracted_at_sec: f64,
        /// Output path of the extracted PNG frame.
        frame_path: String,
        /// Decoded `(width, height, rgba8)` frame buffer.
        frame_rgba: RgbaFrameBuffer,
    },
    /// Human-readable Dutch error description when `ffmpeg`/`ffprobe` or the media file is missing.
    Error(String),
}

/// Result payload emitted by the Step 4 background 9:16 Short preview worker.
#[derive(Debug, Clone)]
pub enum Step4PreviewUpdate {
    /// Successfully rendered and decoded 9:16 composite Short preview frame.
    Generated {
        /// Output path of the rendered 9:16 PNG frame.
        frame_path: String,
        /// Decoded `(width, height, rgba8)` frame buffer (`1080x1920`).
        frame_rgba: RgbaFrameBuffer,
    },
    /// Human-readable Dutch error description when `ffmpeg` or the media file is missing.
    Error(String),
}

pub(crate) fn try_recv_arc<T>(rx: &Option<Arc<Mutex<mpsc::Receiver<T>>>>) -> Option<T> {
    rx.as_ref()?.lock().ok()?.try_recv().ok()
}

pub(crate) fn recv_timeout_arc<T>(
    rx: &Option<Arc<Mutex<mpsc::Receiver<T>>>>,
    timeout: Duration,
) -> Option<T> {
    rx.as_ref()?.lock().ok()?.recv_timeout(timeout).ok()
}

impl StepIngestCut {
    fn set_playhead_frame(
        &mut self,
        frame_path: String,
        frame_rgba: RgbaFrameBuffer,
        ctx: Option<&egui::Context>,
    ) {
        self.playhead_frame_path = Some(frame_path);
        if let Some(c) = ctx {
            self.playhead_texture = Some(MediaPreviewWorker::upload_rgba_texture(
                c,
                "step1_playhead_frame",
                &frame_rgba,
            ));
        }
        self.playhead_frame_rgba = Some(frame_rgba);
    }

    fn apply_media_update(&mut self, update: Step1MediaUpdate, ctx: Option<&egui::Context>) {
        self.is_inspecting_media = false;
        match update {
            Step1MediaUpdate::Inspected {
                video_id,
                extracted_at_sec,
                probe,
                waveform,
                frame_path,
                frame_rgba,
            } => {
                if video_id != self.active_video_id {
                    return;
                }
                let prev_dur = self.duration_sec;
                self.duration_sec = probe.duration_seconds as f32;
                if self.out_point_sec <= 0.0
                    || (self.out_point_sec - prev_dur).abs() <= 1.0
                    || self.out_point_sec > self.duration_sec
                {
                    self.out_point_sec = self.duration_sec;
                }
                if let Some(cat) = self.catalog.iter_mut().find(|e| e.video_id == video_id) {
                    cat.duration_sec = probe.duration_seconds;
                    cat.out_point_sec = self.out_point_sec as f64;
                }
                self.waveform_samples = waveform;
                self.set_playhead_frame(frame_path, frame_rgba, ctx);
                self.media_status_nl = format!(
                    "Video geladen: {}x{} ({}/{}) — Echte duur: {:.1}s",
                    probe.width,
                    probe.height,
                    probe.video_codec,
                    probe.audio_codec,
                    probe.duration_seconds
                );
                if (self.playhead_sec as f64 - extracted_at_sec).abs() > 0.5
                    && Path::new(&self.video_path).exists()
                {
                    self.spawn_playhead_frame_extract();
                }
            }
            Step1MediaUpdate::FrameOnly {
                video_id,
                extracted_at_sec,
                frame_path,
                frame_rgba,
            } => {
                if video_id != self.active_video_id {
                    return;
                }
                self.set_playhead_frame(frame_path, frame_rgba, ctx);
                self.media_status_nl = format!("Videoframe geladen op {extracted_at_sec:.1}s");
                if (self.playhead_sec as f64 - extracted_at_sec).abs() > 0.5
                    && Path::new(&self.video_path).exists()
                {
                    self.spawn_playhead_frame_extract();
                }
            }
            Step1MediaUpdate::Error(msg) => {
                self.media_status_nl = msg;
            }
        }
    }

    /// Polls non-blocking background worker updates on each UI frame.
    pub fn poll_media_updates(&mut self, ctx: Option<&egui::Context>) {
        if let Some(upd) = try_recv_arc(&self.media_rx) {
            self.apply_media_update(upd, ctx);
        }
        if self.playhead_texture.is_none() {
            if let (Some(c), Some(ref rgba)) = (ctx, &self.playhead_frame_rgba) {
                self.playhead_texture = Some(MediaPreviewWorker::upload_rgba_texture(
                    c,
                    "step1_playhead_frame",
                    rgba,
                ));
            }
        }
    }

    /// Waits up to `timeout` for the active background media inspection/frame job (and any chained playhead frame job) to complete.
    pub fn wait_for_media_updates(&mut self, timeout: Duration, ctx: Option<&egui::Context>) {
        let deadline = std::time::Instant::now() + timeout;
        while self.is_inspecting_media {
            let rem = deadline.saturating_duration_since(std::time::Instant::now());
            if rem.is_zero() {
                break;
            }
            if let Some(upd) = recv_timeout_arc(&self.media_rx, rem) {
                self.apply_media_update(upd, ctx);
            } else {
                break;
            }
        }
    }

    /// Returns `true` when the current transcript selection falls (partly or wholly) outside `[in_point_sec, out_point_sec]`.
    pub fn is_selection_outside_trim(&self) -> bool {
        let (Some(&first), Some(&last)) = (
            self.selected_transcript_segments.iter().next(),
            self.selected_transcript_segments.iter().next_back(),
        ) else {
            return false;
        };
        match (
            self.transcript.segments.get(first),
            self.transcript.segments.get(last),
        ) {
            (Some(s), Some(e)) => {
                (s.start as f32) < self.in_point_sec || (e.end as f32) > self.out_point_sec
            }
            _ => false,
        }
    }

    /// Auto-scrolls the transcript table scroll offset so `segment_idx` is visible in the viewport.
    pub fn auto_scroll_to_segment(&mut self, segment_idx: usize) {
        let matches = self.filtered_transcript_matches();
        if let Some(row_idx) = matches.iter().position(|m| m.segment_index == segment_idx) {
            let tokens = StudioThemeTokens::default();
            let row_top = tokens.table_header_height + (row_idx as f32) * tokens.table_row_height;
            let viewport_h = tokens.transcript_scroll_max_height.max(1.0);
            if row_top < self.transcript_scroll_offset.y
                || row_top + tokens.table_row_height > self.transcript_scroll_offset.y + viewport_h
            {
                self.transcript_scroll_offset.y = (row_top - viewport_h * 0.5).max(0.0);
            }
        }
    }

    /// Persists the active video's Step 1 edits (`in_point_sec`, `out_point_sec`, `zone_split_sec`, `redactions`) in session memory.
    pub fn persist_active_step1_edits_to_catalog(&mut self) {
        if let Some(entry) = self
            .catalog
            .iter_mut()
            .find(|e| e.video_id == self.active_video_id)
        {
            entry.in_point_sec = self.in_point_sec as f64;
            entry.out_point_sec = self.out_point_sec as f64;
            entry.zone_split_sec = self.zone_split_sec as f64;
            entry.redactions = self.redactions.clone();
        }
    }

    /// Records a Dutch error message on `StepIngestCut` and queues it for `MacToastManager`.
    pub fn record_error_nl(&mut self, msg: impl Into<String>) {
        let s = msg.into();
        self.last_action_error_nl = Some(s.clone());
        self.pending_toasts.push(s);
    }

    /// Parses `draft_redact_start_sec` and `draft_redact_end_sec` and adds a pastoral redaction interval, recording a Dutch error on failure.
    pub fn add_redaction_from_inputs(&mut self) -> Result<(), KeryxError> {
        let start = self
            .draft_redact_start_sec
            .trim()
            .parse::<f32>()
            .map_err(|_| {
                let msg = format!(
                    "Ongeldige starttijd voor censuur: '{}'",
                    self.draft_redact_start_sec
                );
                self.record_error_nl(msg.clone());
                KeryxError::Validation(msg)
            })?;
        let end = self
            .draft_redact_end_sec
            .trim()
            .parse::<f32>()
            .map_err(|_| {
                let msg = format!(
                    "Ongeldige eindtijd voor censuur: '{}'",
                    self.draft_redact_end_sec
                );
                self.record_error_nl(msg.clone());
                KeryxError::Validation(msg)
            })?;
        let mode = if self.draft_redact_mode_idx == 0 {
            RedactionMode::SpliceCut
        } else {
            RedactionMode::MuteAudio
        };
        let reason = self.draft_redact_reason.clone();
        self.add_redaction(start, end, mode, reason)
            .inspect(|_| self.last_action_error_nl = None)
            .inspect_err(|e| self.record_error_nl(e.to_string()))
    }
}

/// Top-level eframe application wrapper running the Keryx Studio desktop experience.
pub struct StudioApp {
    /// Inner studio shell containing all tabs, components and layout states.
    pub shell: StudioShell,
}

impl StudioApp {
    /// Constructs a new `StudioApp` during eframe window initialization, loading real catalog & media paths.
    pub fn new(appearance: MacAppearance) -> Self {
        let theme =
            MacTheme::new(appearance).with_window_controls_style(WindowControlsStyle::NativeHost);
        let tokens = StudioThemeTokens::default();
        let paths = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
            .map(|c| c.paths)
            .unwrap_or_else(|_| PathsConfig::default());
        let shell = StudioShell::new_with_paths(theme, tokens, &paths);
        Self { shell }
    }

    /// Starts the live service probes and the silent YouTube connect (desktop entrypoint only).
    ///
    /// Never called from tests: it reads the real keyring and contacts Google.
    pub fn start_background_services(&mut self) {
        match KeryxConfig::load_from_path(Path::new("config/keryx_config.json")) {
            Ok(config) => self.shell.youtube.start(config),
            Err(e) => {
                self.shell.youtube.status_nl = format!("Configuratie niet geladen: {e}");
            }
        }
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.show(ui);
    }
}
