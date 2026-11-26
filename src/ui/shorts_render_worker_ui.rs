//! Step 4 helpers, state invariant validator, and asynchronous 9:16 Short `.mp4` + `.srt` render worker coordination (`WP-1.3 / TC-KRX-040`).
//!
//! Normative References:
//! - SPEC-001 §8 (`REQ-KRX-040-01`..`06`)
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, Zero Disk I/O in `src/ui/`)

use crate::config::{ChurchProfile, KeryxConfig, TimeScales};
use crate::services::{
    PublishSchedule, ShortSocialPost, ShortsRenderRequest, ShortsRenderWorker, SocialPlatform,
    Step4RenderWorkerUpdate,
};
use crate::ui::studio_ux_controls::{format_mac_date_iso8601, is_valid_mac_date};
use crate::ui::{recv_timeout_arc, try_recv_arc, StepShortsStudio, StudioShell};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

impl StepShortsStudio {
    /// Adds a word-bounded subtitle row for the short video.
    pub fn add_srt_line(
        &mut self,
        start: impl Into<String>,
        end: impl Into<String>,
        text: impl Into<String>,
    ) {
        self.srt_lines.push((start.into(), end.into(), text.into()));
        self.sync_active_slot_from_fields();
    }

    /// Appends a tag to the YouTube Shorts tag collection.
    pub fn add_yt_tag(&mut self, tag: impl Into<String>) {
        self.yt_tags.push(tag.into());
    }

    /// Appends a hashtag to the Instagram Reels hashtag collection.
    pub fn add_ig_hashtag(&mut self, hashtag: impl Into<String>) {
        self.ig_hashtags.push(hashtag.into());
    }

    /// Sets the preview frame path and resets `gate3_approved` and any rendered Short paths.
    pub fn set_preview_frame_path(&mut self, path: Option<String>) {
        self.preview_frame_path = path;
        self.gate3_approved = false;
        self.rendered_short_mp4_path = None;
        self.rendered_short_srt_path = None;
        self.uploaded_youtube_short_id = None;
        self.sync_active_slot_from_fields();
    }

    /// Selects the active target social platform tab (0 = Shorts, 1 = Reels/TikTok).
    pub fn set_platform(&mut self, platform: usize) {
        self.selected_platform = platform;
    }

    /// Updates the publication schedule mode (`0 = Direct`, `1 = Inplannen`, `2 = Concept`).
    pub fn set_schedule_mode(&mut self, mode_idx: usize) {
        self.schedule_mode_idx = mode_idx;
        self.sync_active_slot_from_fields();
    }

    /// Updates the horizontal camera crop focus percentage, invalidating any stale preview/render, refreshing the realtime pure-Rust 9:16 Beamer splitscreen preview (`REQ-KRX-050`), and resetting `gate3_approved`.
    pub fn set_camera_crop_x_pct(&mut self, pct: f32) {
        if (self.camera_crop_x_pct - pct).abs() > f32::EPSILON {
            self.camera_crop_x_pct = pct;
            self.clear_preview_and_gate3();
            self.refresh_instant_9x16_preview();
            self.sync_active_slot_from_fields();
        }
    }

    /// Synthesizes both the `640x360` 16:9 Beamer livestream source monitor (with Gold/Cyan/Green crop overlays)
    /// and the `1080x1920` 9:16 vertical Short splitscreen preview in pure Rust (`REQ-KRX-050`).
    pub fn refresh_instant_9x16_preview(&mut self) {
        let Some(profile) = ChurchProfile::load_or_embedded() else {
            return;
        };
        let slide_title = self
            .shorts_titles
            .get(self.selected_short_idx)
            .map(|s| s.as_str())
            .unwrap_or("EBG Het Baken — Preekfragment");
        let subtitle_line = self
            .srt_lines
            .first()
            .map(|(_, _, txt)| txt.as_str())
            .unwrap_or(&self.caption);
        if let Ok((src_rgba, out_rgba)) =
            crate::domain::ShortsCompositor::render_beamer_demo_pair_rgba(
                &profile,
                self.camera_crop_x_pct,
                slide_title,
                subtitle_line,
            )
        {
            self.source_overlay_rgba = Some(src_rgba);
            self.source_overlay_texture = None;
            self.preview_frame_rgba = Some(out_rgba);
            self.preview_texture = None;
            self.preview_status_nl = format!(
                "Live Beamer Splitscreen Actief (16:9 Bron -> 9:16 Short, Camera X-Focus {:.0}%)",
                self.camera_crop_x_pct
            );
        }
    }

    /// Returns the list of enabled target social platforms from the 4 UI toggles.
    pub fn active_platforms(&self) -> Vec<SocialPlatform> {
        [
            (self.publish_yt_shorts, SocialPlatform::YouTubeShorts),
            (self.publish_ig_reels, SocialPlatform::InstagramReels),
            (self.publish_fb_reels, SocialPlatform::FacebookReels),
            (self.publish_tiktok, SocialPlatform::TikTok),
        ]
        .into_iter()
        .filter_map(|(enabled, plat)| enabled.then_some(plat))
        .collect()
    }

    /// Returns the active [`PublishSchedule`] corresponding to `schedule_mode_idx`.
    pub fn active_schedule(&self) -> PublishSchedule {
        match self.schedule_mode_idx {
            0 => PublishSchedule::Immediate,
            1 => PublishSchedule::Scheduled {
                publish_at_iso8601: self.scheduled_iso8601.clone(),
            },
            _ => PublishSchedule::DraftOnly,
        }
    }

    /// Constructs a [`ShortSocialPost`] from the current Step 4 studio controls.
    pub fn build_social_post(&self) -> ShortSocialPost {
        let title = self
            .shorts_titles
            .get(self.selected_short_idx)
            .cloned()
            .unwrap_or_else(|| "Korte Preek-overdenking".to_string());
        ShortSocialPost {
            title,
            caption: self.caption.clone(),
            hashtags: self.ig_hashtags.clone(),
            video_url: "https://media.ebghetbaken.nl/shorts/short_01.mp4".to_string(),
            sermon_youtube_url: "https://youtu.be/YTXGTFGjgu0".to_string(),
            schedule: self.active_schedule(),
            platforms: self.active_platforms(),
        }
    }

    /// Validates internal state invariants of Step 4 (`GL-1015 Regel 12`, `REQ-KRX-GRD-03`, `REQ-KRX-040-06`).
    pub fn validate_invariants(&self) -> Result<(), String> {
        let max_pct = TimeScales::percent_divisor();
        if !self.camera_crop_x_pct.is_finite()
            || !(0.0..=max_pct).contains(&self.camera_crop_x_pct)
        {
            return Err(format!(
                "StepShortsStudio invalid camera_crop_x_pct: {}",
                self.camera_crop_x_pct
            ));
        }
        if self.highlights.len() > TimeScales::max_short_highlights() {
            return Err("StepShortsStudio highlights exceed max_short_highlights".to_string());
        }
        if self.gate3_approved && !self.can_approve_gate3() {
            return Err(
                "StepShortsStudio gate3_approved is true without valid preview/duration"
                    .to_string(),
            );
        }
        if !self.gate3_approved
            && (self.rendered_short_mp4_path.is_some()
                || self.rendered_short_srt_path.is_some()
                || self.uploaded_youtube_short_id.is_some())
        {
            return Err(
                "StepShortsStudio has rendered/uploaded Short state while gate3_approved is false"
                    .to_string(),
            );
        }
        if !is_valid_mac_date(self.scheduled_date)
            || self.scheduled_iso8601 != format_mac_date_iso8601(self.scheduled_date)
            || self
                .highlights
                .iter()
                .any(|h| !is_valid_mac_date(h.scheduled_date))
        {
            return Err("StepShortsStudio invalid MacDate or desynced scheduled_iso8601".to_string());
        }
        Ok(())
    }
}

impl StudioShell {
    /// Spawns a non-blocking Step 4 9:16 Short `.mp4` + `.srt` render job into the configured `output_shorts_dir`.
    pub fn spawn_step4_short_render(&mut self) {
        let out_dir = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
            .map(|c| PathBuf::from(c.paths.output_shorts_dir))
            .unwrap_or_else(|_| std::env::temp_dir().join("keryx_output_shorts"));
        self.spawn_step4_short_render_in_dir(&out_dir);
    }

    /// Spawns a non-blocking Step 4 9:16 Short `.mp4` + `.srt` render job into `output_shorts_dir`.
    pub fn spawn_step4_short_render_in_dir(&mut self, output_shorts_dir: &Path) {
        let Ok(profile) = ChurchProfile::load_from_path(Path::new("config/church_profile.json"))
        else {
            self.step_shorts.preview_status_nl =
                "Fout: Kan config/church_profile.json niet laden".to_string();
            return;
        };

        let req = ShortsRenderRequest {
            video_id: self.step_ingest.active_video_id.clone(),
            slot_index: self.step_shorts.selected_short_idx,
            source_video_path: PathBuf::from(&self.step_shorts.source_video_path),
            start_sec: self.step_shorts.short_start_sec as f64,
            end_sec: self.step_shorts.short_end_sec as f64,
            camera_crop_x_pct: self.step_shorts.camera_crop_x_pct,
            preview_frame_path: self
                .step_shorts
                .preview_frame_path
                .as_ref()
                .map(PathBuf::from),
            gate3_approved: self.step_shorts.gate3_approved,
            srt_lines: self.step_shorts.srt_lines.clone(),
        };
        let constraints = self.step_shorts.shorts_constraints.clone();
        let out_dir = output_shorts_dir.to_path_buf();

        let (tx, rx) = mpsc::channel();
        self.step_shorts.render_rx = Some(Arc::new(Mutex::new(rx)));
        self.step_shorts.is_rendering_short = true;
        self.step_shorts.preview_status_nl =
            "9:16 Short (.mp4 + .srt) renderen via FFmpeg...".to_string();

        thread::spawn(move || {
            let upd = match ShortsRenderWorker::render_approved_short_mp4(
                Path::new("ffmpeg"),
                &req,
                &profile,
                &constraints,
                &out_dir,
            ) {
                Ok(rep) => Step4RenderWorkerUpdate::RenderDone(rep),
                Err(e) => Step4RenderWorkerUpdate::Error(e.to_string()),
            };
            let _ = tx.send(upd);
        });
    }

    fn apply_step4_render_update(&mut self, update: Step4RenderWorkerUpdate) {
        self.step_shorts.is_rendering_short = false;
        match update {
            Step4RenderWorkerUpdate::RenderDone(rep) => {
                let mp4_str = rep.short_mp4_path.to_string_lossy().to_string();
                let srt_str = rep.short_srt_path.to_string_lossy().to_string();
                self.step_shorts.rendered_short_mp4_path = Some(mp4_str.clone());
                self.step_shorts.rendered_short_srt_path = Some(srt_str);
                self.step_shorts.preview_status_nl =
                    format!("9:16 Short gerenderd: {mp4_str}");
            }
            Step4RenderWorkerUpdate::UploadDone(yt_id) => {
                self.step_shorts.uploaded_youtube_short_id = Some(yt_id.clone());
                self.step_shorts.preview_status_nl =
                    format!("YouTube Short geüpload (ID: {yt_id})");
            }
            Step4RenderWorkerUpdate::Error(msg) => {
                self.step_shorts.preview_status_nl = msg.clone();
                self.toast_manager.error(msg);
            }
        }
    }

    /// Polls non-blocking Step 4 background Short render/upload updates and dispatches pending UI requests.
    pub fn poll_step4_render_worker(&mut self) {
        if self.step_shorts.pending_render_short {
            self.step_shorts.pending_render_short = false;
            self.spawn_step4_short_render();
        }
        if let Some(upd) = try_recv_arc(&self.step_shorts.render_rx) {
            self.apply_step4_render_update(upd);
        }
    }

    /// Waits up to `timeout` for the active Step 4 background Short render/upload worker job to complete.
    pub fn wait_for_step4_render_worker(&mut self, timeout: Duration) {
        if let Some(upd) = recv_timeout_arc(&self.step_shorts.render_rx, timeout) {
            self.apply_step4_render_update(upd);
        }
    }
}
