//! Multi-highlight slot management (`1..=3` Shorts per sermon) for [`StepShortsStudio`].
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-021`, `TC-KRX-029`, `TC-KRX-031` & `TC-KRX-033`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::config::TimeScales;
use crate::domain::{ShortDurationFitness, ShortHighlightCandidate};
use crate::services::SocialsPublisher;
use crate::ui::media_preview_worker::{MediaPreviewWorker, Step4PreviewUpdate};
use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::studio_ux_controls::{default_scheduled_mac_date, format_mac_date_iso8601};
use crate::ui::{recv_timeout_arc, try_recv_arc, RgbaFrameBuffer};
use egui_macview::MacDate;
use std::path::Path;
use std::time::Duration;

/// Bound state for a single Short highlight (`1..=3` per sermon) in [`StepShortsStudio`].
#[derive(Clone)]
pub struct ShortHighlightSlot {
    /// Display title of this Short highlight.
    pub title: String,
    /// Start timestamp in seconds within the source sermon video.
    pub start_sec: f32,
    /// End timestamp in seconds within the source sermon video.
    pub end_sec: f32,
    /// Net effective duration in seconds (accounting for interior `SpliceCut` redactions).
    pub duration_sec: f32,
    /// Dutch duration fitness label (`30 / 45 / 90 s` standard).
    pub duration_fitness_label: String,
    /// Word-timed `(start_tc, end_tc, text)` `.srt` subtitle rows for this highlight.
    pub srt_lines: Vec<(String, String, String)>,
    /// Social caption text bound to this highlight.
    pub caption: String,
    /// Path to the extracted 9:16 preview PNG on disk, if generated.
    pub preview_frame_path: Option<String>,
    /// Decoded `(width, height, rgba8)` preview pixels (`1080x1920`).
    pub preview_frame_rgba: Option<RgbaFrameBuffer>,
    /// Uploaded `egui::TextureHandle` for the 9:16 preview card.
    pub preview_texture: Option<egui::TextureHandle>,
    /// Dutch status message for this highlight's 9:16 preview.
    pub preview_status_nl: String,
    /// Horizontal camera crop focus percentage (`0.0..=100.0`) for this highlight.
    pub camera_crop_x_pct: f32,
    /// Human Controle 3 approval state for this highlight.
    pub gate3_approved: bool,
    /// Per-slot publication schedule mode (`0 = Direct`, `1 = Inplannen`, `2 = Concept`) (`REQ-KRX-041-01`).
    pub schedule_mode_idx: usize,
    /// Per-slot structured publication date/time bound to `MacDatePicker` (`REQ-KRX-041-01`).
    pub scheduled_date: MacDate,
}

impl ShortHighlightSlot {
    /// Creates an unpopulated placeholder slot for `title`.
    pub fn empty_with_title(title: String, crop_x_pct: f32) -> Self {
        Self {
            title,
            start_sec: 0.0,
            end_sec: 0.0,
            duration_sec: 0.0,
            duration_fitness_label: "Geen fragment geselecteerd".to_string(),
            srt_lines: Vec::new(),
            caption: String::new(),
            preview_frame_path: None,
            preview_frame_rgba: None,
            preview_texture: None,
            preview_status_nl:
                "Selecteer een kernfragment in Stap 1 en genereer een 9:16 preview-frame"
                    .to_string(),
            camera_crop_x_pct: crop_x_pct,
            gate3_approved: false,
            schedule_mode_idx: 0,
            scheduled_date: default_scheduled_mac_date(),
        }
    }

    /// Creates a new highlight slot from an extracted [`ShortHighlightCandidate`].
    pub fn from_candidate(candidate: &ShortHighlightCandidate, crop_x_pct: f32) -> Self {
        Self {
            title: candidate.title.clone(),
            start_sec: candidate.start_sec as f32,
            end_sec: candidate.end_sec as f32,
            duration_sec: candidate.duration_sec.max(0.0) as f32,
            duration_fitness_label: candidate.fitness.label_nl().to_string(),
            srt_lines: candidate.srt_rows.clone(),
            caption: candidate.spoken_text.clone(),
            preview_frame_path: None,
            preview_frame_rgba: None,
            preview_texture: None,
            preview_status_nl: "Druk op 'Genereer Preview-frame' voor 9:16 weergave".to_string(),
            camera_crop_x_pct: crop_x_pct,
            gate3_approved: false,
            schedule_mode_idx: 0,
            scheduled_date: default_scheduled_mac_date(),
        }
    }
}

impl StepShortsStudio {
    /// Evaluates the current fragment duration against the loaded [`ShortsConstraintsConfig`].
    pub fn current_duration_fitness(&self) -> ShortDurationFitness {
        let dur = self.short_duration_sec.max(0.0) as f64;
        ShortDurationFitness::evaluate(dur, &self.shorts_constraints)
    }

    /// Updates `[short_start_sec, short_end_sec]`, recalculates fitness from config, and resets Controle 3 & stale preview.
    pub fn set_short_range(&mut self, start_sec: f32, end_sec: f32) {
        self.short_start_sec = start_sec.max(0.0);
        self.short_end_sec = end_sec.max(self.short_start_sec);
        self.short_duration_sec = (self.short_end_sec - self.short_start_sec).max(0.0);
        self.duration_fitness_label = self.current_duration_fitness().label_nl().to_string();
        self.clear_preview_and_gate3();
        self.sync_active_slot_from_fields();
    }

    pub(crate) fn clear_preview_and_gate3(&mut self) {
        self.preview_frame_path = None;
        self.preview_frame_rgba = None;
        self.preview_texture = None;
        self.preview_rx = None;
        self.is_generating_preview = false;
        self.gate3_approved = false;
        self.rendered_short_mp4_path = None;
        self.rendered_short_srt_path = None;
        self.uploaded_youtube_short_id = None;
    }

    /// Saves the current top-level `StepShortsStudio` fields into the active highlight slot if present.
    pub fn sync_active_slot_from_fields(&mut self) {
        if let Some(slot) = self.highlights.get_mut(self.selected_short_idx) {
            slot.start_sec = self.short_start_sec;
            slot.end_sec = self.short_end_sec;
            slot.duration_sec = self.short_duration_sec;
            slot.duration_fitness_label = self.duration_fitness_label.clone();
            slot.srt_lines = self.srt_lines.clone();
            slot.caption = self.caption.clone();
            slot.preview_frame_path = self.preview_frame_path.clone();
            slot.preview_frame_rgba = self.preview_frame_rgba.clone();
            slot.preview_texture = self.preview_texture.clone();
            slot.preview_status_nl = self.preview_status_nl.clone();
            slot.camera_crop_x_pct = self.camera_crop_x_pct;
            slot.gate3_approved = self.gate3_approved;
            slot.schedule_mode_idx = self.schedule_mode_idx;
            slot.scheduled_date = self.scheduled_date;
        }
    }

    /// Loads the highlight slot at `idx` (`0..highlights.len()`) into the active `StepShortsStudio` fields.
    pub fn select_short_highlight(&mut self, idx: usize) {
        if self.highlights.len() < self.shorts_titles.len() {
            for i in self.highlights.len()..self.shorts_titles.len() {
                let title = self.shorts_titles[i].clone();
                self.highlights.push(ShortHighlightSlot::empty_with_title(
                    title,
                    self.camera_crop_x_pct,
                ));
            }
        }
        self.sync_active_slot_from_fields();
        self.selected_short_idx = idx;
        self.preview_rx = None;
        self.is_generating_preview = false;
        if let Some(slot) = self.highlights.get(idx).cloned() {
            self.short_start_sec = slot.start_sec;
            self.short_end_sec = slot.end_sec;
            self.short_duration_sec = slot.duration_sec;
            self.duration_fitness_label = slot.duration_fitness_label;
            self.srt_lines = slot.srt_lines;
            self.caption = slot.caption;
            self.preview_frame_path = slot.preview_frame_path;
            self.preview_frame_rgba = slot.preview_frame_rgba;
            self.preview_texture = slot.preview_texture;
            self.preview_status_nl = slot.preview_status_nl;
            self.camera_crop_x_pct = slot.camera_crop_x_pct;
            self.gate3_approved = slot.gate3_approved;
            self.schedule_mode_idx = slot.schedule_mode_idx;
            self.scheduled_date = slot.scheduled_date;
            self.scheduled_iso8601 = format_mac_date_iso8601(slot.scheduled_date);
        }
        if self.preview_frame_rgba.is_none() || self.source_overlay_rgba.is_none() {
            self.refresh_instant_9x16_preview();
        }
    }

    /// Applies a [`ShortHighlightCandidate`] extracted from a sermon text selection into one of `1..=3` highlight slots.
    pub fn apply_short_candidate(&mut self, candidate: &ShortHighlightCandidate) {
        self.sync_active_slot_from_fields();
        let new_slot = ShortHighlightSlot::from_candidate(candidate, self.camera_crop_x_pct);
        let max_slots = TimeScales::max_short_highlights();

        if let Some(pos) = self.highlights.iter().position(|h| {
            h.title == candidate.title
                || (h.duration_sec == 0.0 && h.srt_lines.is_empty())
                || ((h.start_sec - candidate.start_sec as f32).abs() <= 0.5
                    && (h.end_sec - candidate.end_sec as f32).abs() <= 0.5)
        }) {
            self.highlights[pos] = new_slot;
            self.selected_short_idx = pos;
        } else if self.highlights.len() < max_slots {
            self.highlights.push(new_slot);
            self.selected_short_idx = self.highlights.len() - 1;
        } else {
            let replace_idx = self.selected_short_idx.min(max_slots - 1);
            self.highlights[replace_idx] = new_slot;
            self.selected_short_idx = replace_idx;
        }

        self.shorts_titles = self.highlights.iter().map(|h| h.title.clone()).collect();
        if let Some(slot) = self.highlights.get(self.selected_short_idx).cloned() {
            self.short_start_sec = slot.start_sec;
            self.short_end_sec = slot.end_sec;
            self.short_duration_sec = slot.duration_sec;
            self.duration_fitness_label = slot.duration_fitness_label;
            self.srt_lines = slot.srt_lines;
            self.caption = slot.caption;
            self.camera_crop_x_pct = slot.camera_crop_x_pct;
            self.schedule_mode_idx = slot.schedule_mode_idx;
            self.scheduled_date = slot.scheduled_date;
            self.scheduled_iso8601 = format_mac_date_iso8601(slot.scheduled_date);
        }
        let _ = self.generate_midpoint_preview_frame();
        if self.preview_frame_rgba.is_none() {
            self.refresh_instant_9x16_preview();
            self.sync_active_slot_from_fields();
        }
    }

    /// Completely resets Step 4 when switching to a different video in Step 1 (`HIGH-1`).
    pub fn reset_for_video(&mut self, source_video_path: String, initial_titles: Vec<String>) {
        self.selected_short_idx = 0;
        self.shorts_titles = initial_titles;
        self.highlights.clear();
        self.source_video_path = source_video_path;
        self.short_start_sec = 0.0;
        self.short_end_sec = 0.0;
        self.short_duration_sec = 0.0;
        self.duration_fitness_label = "Geen fragment geselecteerd".to_string();
        self.srt_lines.clear();
        self.caption.clear();
        self.clear_preview_and_gate3();
        self.preview_status_nl =
            "Selecteer een kernfragment in Stap 1 en genereer een 9:16 preview-frame".to_string();
        self.whatsapp_share_copied = false;
    }

    /// Formats the WhatsApp announcement share text and copies it to the system clipboard via `egui::Context`.
    pub fn copy_whatsapp_share_text_to_ctx(&mut self, ctx: &egui::Context) -> String {
        let text = self.copy_whatsapp_share_text();
        ctx.copy_text(text.clone());
        text
    }

    /// Formats and marks the WhatsApp / Gemeente-app announcement share text as copied.
    pub fn copy_whatsapp_share_text(&mut self) -> String {
        self.whatsapp_share_copied = true;
        SocialsPublisher::format_whatsapp_share_text(
            &self.build_social_post(),
            "Ds. Jaco Oversluizen",
            "https://www.ebghetbaken.nl",
        )
    }

    /// Controle 3 invariant: requires a valid disk preview when `preview_frame_path` is set, or an instant pure-Rust 9:16 RGBA preview in WASM/Studio (`REQ-KRX-050`), no in-flight preview job, and a publishable duration (`30..=90s`).
    pub fn can_approve_gate3(&self) -> bool {
        let has_real_preview = match &self.preview_frame_path {
            Some(p) => !p.trim().is_empty() && Path::new(p).exists(),
            None => self.preview_frame_rgba.is_some(),
        };
        has_real_preview
            && !self.is_generating_preview
            && self.current_duration_fitness().is_publishable()
    }

    /// Approves Controle 3 if invariant holds; returns `true` if approved.
    pub fn approve_gate3(&mut self) -> bool {
        if self.can_approve_gate3() {
            self.gate3_approved = true;
            self.sync_active_slot_from_fields();
        }
        self.gate3_approved
    }

    fn apply_preview_update(&mut self, update: Step4PreviewUpdate, ctx: Option<&egui::Context>) {
        self.is_generating_preview = false;
        match update {
            Step4PreviewUpdate::Generated {
                frame_path,
                frame_rgba,
            } => {
                if !Path::new(&frame_path).exists() {
                    self.clear_preview_and_gate3();
                    self.preview_status_nl =
                        "Fout: Geëxtraheerd preview-bestand niet gevonden op schijf".to_string();
                    self.sync_active_slot_from_fields();
                    return;
                }
                let (w, h) = (frame_rgba.0, frame_rgba.1);
                self.preview_frame_path = Some(frame_path);
                if let Some(c) = ctx {
                    self.preview_texture = Some(MediaPreviewWorker::upload_rgba_texture(
                        c,
                        "step4_short_preview",
                        &frame_rgba,
                    ));
                }
                self.preview_frame_rgba = Some(frame_rgba);
                self.preview_status_nl = format!("9:16 Preview gerenderd ({w}x{h} px)");
                self.sync_active_slot_from_fields();
            }
            Step4PreviewUpdate::Error(msg) => {
                self.clear_preview_and_gate3();
                self.preview_status_nl = msg;
                self.sync_active_slot_from_fields();
            }
        }
    }

    /// Polls non-blocking background 9:16 preview updates on each UI frame.
    pub fn poll_preview_updates(&mut self, ctx: Option<&egui::Context>) {
        if let Some(upd) = try_recv_arc(&self.preview_rx) {
            self.apply_preview_update(upd, ctx);
        }
        if self.preview_texture.is_none() {
            if let (Some(c), Some(ref rgba)) = (ctx, &self.preview_frame_rgba) {
                self.preview_texture = Some(MediaPreviewWorker::upload_rgba_texture(
                    c,
                    "step4_short_preview",
                    rgba,
                ));
            }
        }
    }

    /// Waits up to `timeout` for the active background 9:16 Short preview job to complete.
    pub fn wait_for_preview_updates(&mut self, timeout: Duration, ctx: Option<&egui::Context>) {
        if let Some(upd) = recv_timeout_arc(&self.preview_rx, timeout) {
            self.apply_preview_update(upd, ctx);
        }
    }
}
