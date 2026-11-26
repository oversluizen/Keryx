//! `StudioShell` state helpers: appearance, content-aware [`StudioSnapshot`] undo/redo, inspector summary.
//!
//! Split from `studio_shell.rs` to keep each module under the GL-1015 eSLOC limit.

use crate::config::{I18nCatalog, StudioLocale};
use crate::domain::RedactionSegment;
use crate::error::KeryxError;
use crate::services::{
    BridgeSessionBundle, HttpTransport, LiveBridgeService, WorkspaceCheckpoint,
    WorkspaceCheckpointService, WORKSPACE_CHECKPOINT_SCHEMA_VERSION,
};
use crate::ui::studio_shell::{StudioShell, StudioTab};
use crate::ui::studio_ux_controls::parse_iso8601_to_mac_date;
use egui_macview::{
    theme::{MacAppearance, MacTheme},
    MacDate,
};
use std::path::Path;

/// Content-aware studio state snapshot managed by `NSUndoManager<StudioSnapshot>` (`REQ-KRX-041-06`).
#[derive(Debug, Clone, PartialEq)]
pub struct StudioSnapshot {
    /// Active workflow tab.
    pub active_tab: StudioTab,
    /// Step 1 trim in-point in seconds.
    pub in_point_sec: f32,
    /// Step 1 trim out-point in seconds.
    pub out_point_sec: f32,
    /// Step 1 pastoral censorship / redaction intervals.
    pub redactions: Vec<RedactionSegment>,
    /// Step 2 two-zone split timestamp in seconds.
    pub zone_split_sec: f32,
    /// Step 4 9:16 horizontal camera focus percentage.
    pub camera_crop_x_pct: f32,
    /// Step 4 scheduled publication date/time.
    pub scheduled_date: MacDate,
}

impl StudioShell {
    /// Captures the current [`StudioSnapshot`] across all 4 studio steps (`REQ-KRX-041-06`).
    pub fn current_snapshot(&self) -> StudioSnapshot {
        StudioSnapshot {
            active_tab: self.active_tab,
            in_point_sec: self.step_ingest.in_point_sec,
            out_point_sec: self.step_ingest.out_point_sec,
            redactions: self.step_ingest.redactions.clone(),
            zone_split_sec: self.step_audio.zone_split_sec,
            camera_crop_x_pct: self.step_shorts.camera_crop_x_pct,
            scheduled_date: self.step_shorts.scheduled_date,
        }
    }

    /// Applies a [`StudioSnapshot`] back onto the 4 studio steps while maintaining gate invariants.
    pub fn apply_snapshot(&mut self, snap: StudioSnapshot) {
        self.active_tab = snap.active_tab;
        if (self.step_ingest.in_point_sec - snap.in_point_sec).abs() > f32::EPSILON
            || (self.step_ingest.out_point_sec - snap.out_point_sec).abs() > f32::EPSILON
            || self.step_ingest.redactions != snap.redactions
        {
            self.step_ingest.in_point_sec = snap.in_point_sec;
            self.step_ingest.out_point_sec = snap.out_point_sec;
            self.step_ingest.redactions = snap.redactions;
            self.step_ingest.persist_active_step1_edits_to_catalog();
            self.step_audio.invalidate_gate1_and_renders();
        }
        if (self.step_audio.zone_split_sec - snap.zone_split_sec).abs() > f32::EPSILON {
            self.step_audio.set_zone_split_sec(snap.zone_split_sec);
            self.step_ingest.zone_split_sec = snap.zone_split_sec;
        }
        self.step_shorts
            .set_camera_crop_x_pct(snap.camera_crop_x_pct);
        self.step_shorts.set_scheduled_mac_date(snap.scheduled_date);
    }

    /// Records the current [`StudioSnapshot`] onto `undo_manager` before mutating studio state.
    pub fn record_studio_snapshot(&mut self) {
        let snap = self.current_snapshot();
        self.undo_manager.push_snapshot(snap);
    }

    /// Switches the active studio localization language (`NL / EN / DE / ES`) at runtime (`REQ-KRX-044-03`).
    pub fn set_locale(&mut self, locale: StudioLocale) {
        self.locale = locale;
        self.i18n = I18nCatalog::for_locale(locale);
    }

    /// Switches the studio appearance mode dynamically and synchronizes egui visuals.
    pub fn set_appearance(&mut self, appearance: MacAppearance, ctx: Option<&egui::Context>) {
        self.theme =
            MacTheme::new(appearance).with_window_controls_style(self.window_controls_style);
        self.appearance_idx = match appearance {
            MacAppearance::Aqua => 0,
            MacAppearance::Anthracite => 1,
            MacAppearance::DarkAqua => 2,
        };
        if let Some(ctx) = ctx {
            self.theme.apply_to_egui(ctx);
        }
    }

    /// Sets the active tab, recording the previous studio snapshot in the undo stack (`REQ-KRX-041-06`).
    pub fn set_active_tab(&mut self, tab: StudioTab) {
        if self.active_tab != tab {
            self.record_studio_snapshot();
            self.active_tab = tab;
        }
    }

    /// Reverts to the previous studio snapshot via the undo manager (`REQ-KRX-041-06`).
    pub fn undo(&mut self) {
        let mut snap = self.current_snapshot();
        if self.undo_manager.undo(&mut snap) {
            self.apply_snapshot(snap);
        }
    }

    /// Re-applies the reverted studio snapshot via the undo manager (`REQ-KRX-041-06`).
    pub fn redo(&mut self) {
        let mut snap = self.current_snapshot();
        if self.undo_manager.redo(&mut snap) {
            self.apply_snapshot(snap);
        }
    }

    /// Formats the active sermon metadata summary and Home-Laptop Live Bridge status for the right-hand Inspector pane.
    pub fn active_sermon_details(&self) -> String {
        match self
            .step_ingest
            .catalog
            .iter()
            .find(|e| e.video_id == self.step_ingest.active_video_id)
        {
            Some(e) => format!(
                "Datum: {}\nSpreker: {}\nTekst: {}\nBron: {}\nBridge: {}\nStatus: {}",
                e.service_date,
                e.speaker,
                e.title_and_scripture(),
                e.video_id,
                self.bridge_url,
                self.bridge_status_nl
            ),
            None => format!(
                "Bron: {}\nBridge: {}\nStatus: {}",
                self.step_ingest.active_video_id, self.bridge_url, self.bridge_status_nl
            ),
        }
    }

    /// Exports the complete 4-step studio state into a serializable [`WorkspaceCheckpoint`] (`REQ-KRX-042-02`).
    pub fn export_workspace_checkpoint(&self) -> WorkspaceCheckpoint {
        let active_tab_index = match self.active_tab {
            StudioTab::IngestCut => 0,
            StudioTab::AudioZones => 1,
            StudioTab::TextMetadata => 2,
            StudioTab::ShortsStudio => 3,
        };
        WorkspaceCheckpoint {
            schema_version: WORKSPACE_CHECKPOINT_SCHEMA_VERSION,
            active_video_id: self.step_ingest.active_video_id.clone(),
            active_tab_index,
            in_point_sec: self.step_ingest.in_point_sec,
            out_point_sec: self.step_ingest.out_point_sec,
            playhead_sec: self.step_ingest.playhead_sec,
            redactions: self.step_ingest.redactions.clone(),
            zone_split_sec: self.step_audio.zone_split_sec,
            closed_mic_lufs: self.step_audio.closed_mic_lufs,
            open_mic_lufs: self.step_audio.open_mic_lufs,
            restored_lufs: self.step_audio.restored_lufs,
            true_peak_db: self.step_audio.true_peak_db,
            gate1_approved: self.step_audio.gate1_approved,
            markdown_text: self.step_text.markdown_text.clone(),
            youtube_title: self.step_text.youtube_title.clone(),
            youtube_description: self.step_text.youtube_description.clone(),
            tags: self.step_text.tags.clone(),
            chapters: self.step_text.chapters.clone(),
            qa_pairs: self.step_text.qa_pairs.clone(),
            gate2_approved: self.step_text.gate2_approved,
            selected_short_idx: self.step_shorts.selected_short_idx,
            short_start_sec: self.step_shorts.short_start_sec,
            short_end_sec: self.step_shorts.short_end_sec,
            camera_crop_x_pct: self.step_shorts.camera_crop_x_pct,
            schedule_mode_idx: self.step_shorts.schedule_mode_idx,
            scheduled_iso8601: self.step_shorts.scheduled_iso8601.clone(),
            caption: self.step_shorts.caption.clone(),
            srt_lines: self.step_shorts.srt_lines.clone(),
            gate3_approved: self.step_shorts.gate3_approved,
        }
    }

    /// Restores a validated [`WorkspaceCheckpoint`] into the 4 studio steps (`REQ-KRX-042-02`).
    pub fn restore_workspace_checkpoint(
        &mut self,
        cp: &WorkspaceCheckpoint,
    ) -> Result<(), KeryxError> {
        cp.validate()?;
        let parsed_date = parse_iso8601_to_mac_date(&cp.scheduled_iso8601)?;
        self.active_tab = match cp.active_tab_index {
            0 => StudioTab::IngestCut,
            1 => StudioTab::AudioZones,
            2 => StudioTab::TextMetadata,
            _ => StudioTab::ShortsStudio,
        };
        self.step_ingest.active_video_id = cp.active_video_id.clone();
        self.step_ingest.in_point_sec = cp.in_point_sec;
        self.step_ingest.out_point_sec = cp.out_point_sec;
        self.step_ingest.playhead_sec = cp.playhead_sec.clamp(0.0, self.step_ingest.duration_sec);
        self.step_ingest.redactions = cp.redactions.clone();
        self.step_ingest.zone_split_sec = cp.zone_split_sec;
        self.step_ingest.persist_active_step1_edits_to_catalog();

        self.step_audio.zone_split_sec = cp.zone_split_sec;
        self.step_audio.closed_mic_lufs = cp.closed_mic_lufs;
        self.step_audio.open_mic_lufs = cp.open_mic_lufs;
        self.step_audio.restored_lufs = cp.restored_lufs;
        self.step_audio.true_peak_db = cp.true_peak_db;
        self.step_audio.gate1_approved = cp.gate1_approved;

        self.step_text.markdown_text = cp.markdown_text.clone();
        self.step_text.youtube_title = cp.youtube_title.clone();
        self.step_text.youtube_description = cp.youtube_description.clone();
        self.step_text.tags = cp.tags.clone();
        self.step_text.chapters = cp.chapters.clone();
        self.step_text.qa_pairs = cp.qa_pairs.clone();
        self.step_text.gate2_approved = cp.gate2_approved;

        self.step_shorts
            .set_short_range(cp.short_start_sec, cp.short_end_sec);
        self.step_shorts.set_camera_crop_x_pct(cp.camera_crop_x_pct);
        self.step_shorts.set_schedule_mode(cp.schedule_mode_idx);
        self.step_shorts.set_scheduled_mac_date(parsed_date);
        self.step_shorts.caption = cp.caption.clone();
        self.step_shorts.srt_lines = cp.srt_lines.clone();
        self.step_shorts.gate3_approved = cp.gate3_approved && self.step_shorts.can_approve_gate3();
        self.step_shorts.sync_active_slot_from_fields();
        Ok(())
    }

    /// Atomically saves the current studio workspace state to `path` via [`WorkspaceCheckpointService`] (`REQ-KRX-042-02`).
    pub fn save_checkpoint_to_path(&self, path: &Path) -> Result<(), KeryxError> {
        let cp = self.export_workspace_checkpoint();
        WorkspaceCheckpointService::save_atomic(&cp, path)
    }

    /// Loads and restores the studio workspace state from `path` via [`WorkspaceCheckpointService`] (`REQ-KRX-042-02`).
    pub fn load_checkpoint_from_path(&mut self, path: &Path) -> Result<(), KeryxError> {
        let cp = WorkspaceCheckpointService::load_checked(path)?;
        self.restore_workspace_checkpoint(&cp)
    }

    /// Exports a full [`BridgeSessionBundle`] containing the active sermon catalog, 4-step checkpoint, and 64-bar audio waveform (`REQ-KRX-051`).
    pub fn export_bridge_session_bundle(
        &self,
        laptop_hostname: impl Into<String>,
    ) -> BridgeSessionBundle {
        BridgeSessionBundle {
            laptop_hostname: laptop_hostname.into(),
            church_name: "Evangelische Baptistengemeente Het Baken".to_string(),
            catalog: self.step_ingest.catalog.clone(),
            active_checkpoint: self.export_workspace_checkpoint(),
            waveform_samples: self.step_ingest.waveform_samples.clone(),
        }
    }

    /// Applies a validated [`BridgeSessionBundle`] fetched from the Home-Laptop Bridge onto all 4 studio steps (`REQ-KRX-051`).
    pub fn apply_bridge_session_bundle(
        &mut self,
        bundle: &BridgeSessionBundle,
    ) -> Result<(), KeryxError> {
        bundle.active_checkpoint.validate()?;
        self.step_ingest.catalog = bundle.catalog.clone();
        self.restore_workspace_checkpoint(&bundle.active_checkpoint)?;
        self.step_ingest.waveform_samples = bundle.waveform_samples.clone();
        self.step_shorts.refresh_instant_9x16_preview();
        self.bridge_connected = true;
        self.bridge_status_nl = format!(
            "Verbonden met Thuis-Laptop '{}' ({} preken gesynchroniseerd)",
            bundle.laptop_hostname,
            bundle.catalog.len()
        );
        Ok(())
    }

    /// Fetches the live session bundle from `self.bridge_url` over `transport` and applies it to the studio (`REQ-KRX-051`).
    pub fn sync_from_laptop_bridge(
        &mut self,
        transport: &dyn HttpTransport,
    ) -> Result<(), KeryxError> {
        let bundle = LiveBridgeService::fetch_session_bundle(transport, &self.bridge_url)?;
        self.apply_bridge_session_bundle(&bundle)
    }
}
