//! Step 2 asynchronous worker coordination on [`StudioShell`] (`WP-1.1 / TC-KRX-038`).
//!
//! Normative References:
//! - SPEC-001 §6 (`REQ-KRX-038-01`..`06`)
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, Zero Disk I/O in `src/ui/`)

use crate::config::{AudioRestorationConfig, KeryxConfig, PathsConfig};
use crate::domain::ShortHighlightCandidate;
use crate::error::KeryxError;
use crate::services::{AudioRestorationWorker, Step2AudioWorkerUpdate};
use crate::ui::step_audio_zones::Step2RequestedAction;
use crate::ui::{recv_timeout_arc, try_recv_arc, StudioShell, StudioTab};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

impl StudioShell {
    /// Synchronizes Steps 2, 3, and 4 from the currently loaded video in Step 1.
    pub fn sync_steps_from_active_video(&mut self) {
        if let Some(entry) = self
            .step_ingest
            .catalog
            .iter()
            .find(|e| e.video_id == self.step_ingest.active_video_id)
        {
            self.step_audio.zone_split_sec = entry.zone_split_sec as f32;
            self.step_audio.invalidate_gate1_and_renders();
            self.step_text.youtube_title =
                format!("{} — {}", entry.title_and_scripture(), entry.speaker);
            self.step_text.gate2_approved = false;
            self.step_text.pending_publish = None;
            self.step_shorts.reset_for_video(
                self.step_ingest.video_path.clone(),
                entry.short_titles.clone(),
            );
        }
    }

    /// Selects a video from the Step 1 library by `video_id` and synchronizes all studio steps.
    pub fn select_video_by_id(&mut self, video_id: &str) {
        if self.step_ingest.load_video_by_id(video_id).is_some() {
            self.sync_steps_from_active_video();
        }
    }

    /// Extracts a key sermon fragment Short from the selected text in Step 1, populates Step 4, and switches to `ShortsStudio`.
    pub fn extract_short_from_selected_text(
        &mut self,
    ) -> Result<ShortHighlightCandidate, KeryxError> {
        let candidate = self.step_ingest.extract_short_from_selected_text()?;
        let _ = self.step_ingest.pending_short_from_text.take();
        self.step_shorts.source_video_path = self.step_ingest.video_path.clone();
        self.step_shorts.apply_short_candidate(&candidate);
        self.set_active_tab(StudioTab::ShortsStudio);
        Ok(candidate)
    }

    fn load_audio_restoration_config(&self) -> (AudioRestorationConfig, PathsConfig) {
        if let Some(ref cfg) = self.youtube.config {
            return (cfg.audio_restoration.clone(), cfg.paths.clone());
        }
        if let Ok(cfg) = KeryxConfig::load_from_path(Path::new("config/keryx_config.json")) {
            return (cfg.audio_restoration, cfg.paths);
        }
        (AudioRestorationConfig::default(), PathsConfig::default())
    }

    /// Spawns a non-blocking background `ffmpeg astats` loudness scan for the active video in `[in_point_sec, out_point_sec]`.
    pub fn spawn_step2_zone_scan(&mut self) {
        let video_path = PathBuf::from(&self.step_ingest.video_path);
        let in_sec = self.step_ingest.in_point_sec as f64;
        let out_sec = self.step_ingest.out_point_sec as f64;
        let (mut rest_cfg, _) = self.load_audio_restoration_config();
        let span = (out_sec - in_sec).max(1.0);
        if span * 0.5 < rest_cfg.min_zone_duration_seconds {
            rest_cfg.min_zone_duration_seconds = (span * 0.5 * 0.5).max(1.0);
        }

        let (tx, rx) = mpsc::channel();
        self.step_audio.worker_rx = Some(Arc::new(Mutex::new(rx)));
        self.step_audio.set_progress(0.5, true);
        self.step_audio.status_nl = "Audio-zones scannen via ffmpeg astats...".to_string();

        thread::spawn(move || {
            let upd = match AudioRestorationWorker::scan_and_detect_zones(
                Path::new("ffmpeg"),
                &video_path,
                in_sec,
                out_sec,
                &rest_cfg,
            ) {
                Ok(rep) => Step2AudioWorkerUpdate::ZoneScanDone(rep),
                Err(e) => Step2AudioWorkerUpdate::Error(e.to_string()),
            };
            let _ = tx.send(upd);
        });
    }

    /// Spawns a non-blocking background job extracting 10s A/B audio preview `.wav` files around `zone_split_sec`.
    pub fn spawn_step2_ab_preview(&mut self) {
        let video_path = PathBuf::from(&self.step_ingest.video_path);
        let video_id = self.step_ingest.active_video_id.clone();
        let in_sec = self.step_ingest.in_point_sec as f64;
        let out_sec = self.step_ingest.out_point_sec as f64;
        let split_sec = self.step_audio.zone_split_sec as f64;
        let closed_lufs = self.step_audio.closed_mic_lufs as f64;
        let open_lufs = self.step_audio.open_mic_lufs as f64;
        let (rest_cfg, _) = self.load_audio_restoration_config();
        let out_dir = std::env::temp_dir().join("keryx_studio_audio_previews");

        let (tx, rx) = mpsc::channel();
        self.step_audio.worker_rx = Some(Arc::new(Mutex::new(rx)));
        self.step_audio.set_progress(0.5, true);
        self.step_audio.status_nl = "10s A/B audio-preview genereren...".to_string();

        thread::spawn(move || {
            let upd = match AudioRestorationWorker::generate_ab_preview_wavs(
                Path::new("ffmpeg"),
                &video_path,
                &video_id,
                in_sec,
                out_sec,
                split_sec,
                closed_lufs,
                open_lufs,
                &rest_cfg,
                &out_dir,
            ) {
                Ok(rep) => Step2AudioWorkerUpdate::AbPreviewReady(rep),
                Err(e) => Step2AudioWorkerUpdate::Error(e.to_string()),
            };
            let _ = tx.send(upd);
        });
    }

    /// Spawns the Controle 1 gated full two-zone sermon MP4 and podcast MP3 restoration into configured directories.
    pub fn spawn_step2_full_restoration(&mut self) {
        let (_, paths) = self.load_audio_restoration_config();
        let clips_dir = PathBuf::from(&paths.temp_clips_dir);
        let podcast_dir = PathBuf::from(&paths.output_podcast_dir);
        self.spawn_step2_full_restoration_in_dirs(&clips_dir, &podcast_dir);
    }

    /// Spawns the Controle 1 gated full two-zone sermon MP4 and podcast MP3 restoration into `clips_dir` and `podcast_dir`.
    pub fn spawn_step2_full_restoration_in_dirs(&mut self, clips_dir: &Path, podcast_dir: &Path) {
        let video_path = PathBuf::from(&self.step_ingest.video_path);
        let video_id = self.step_ingest.active_video_id.clone();
        let in_sec = self.step_ingest.in_point_sec as f64;
        let out_sec = self.step_ingest.out_point_sec as f64;
        let split_sec = self.step_audio.zone_split_sec as f64;
        let closed_lufs = self.step_audio.closed_mic_lufs as f64;
        let open_lufs = self.step_audio.open_mic_lufs as f64;
        let redactions = self.step_ingest.redactions.clone();
        let gate1 = self.step_audio.gate1_approved;
        let (rest_cfg, _) = self.load_audio_restoration_config();
        let clips_out = clips_dir.to_path_buf();
        let pod_out = podcast_dir.to_path_buf();

        let (tx, rx) = mpsc::channel();
        self.step_audio.worker_rx = Some(Arc::new(Mutex::new(rx)));
        self.step_audio.set_progress(0.5, true);
        self.step_audio.status_nl =
            "Twee-zone preek-MP4 en podcast-MP3 restaureren...".to_string();

        thread::spawn(move || {
            let upd = match AudioRestorationWorker::render_restored_sermon_and_podcast(
                Path::new("ffmpeg"),
                &video_path,
                &video_id,
                in_sec,
                out_sec,
                split_sec,
                closed_lufs,
                open_lufs,
                &redactions,
                gate1,
                &rest_cfg,
                &clips_out,
                &pod_out,
            ) {
                Ok(rep) => Step2AudioWorkerUpdate::FullRenderDone(rep),
                Err(e) => Step2AudioWorkerUpdate::Error(e.to_string()),
            };
            let _ = tx.send(upd);
        });
    }

    fn apply_step2_worker_update(&mut self, update: Step2AudioWorkerUpdate) {
        self.step_audio.set_progress(1.0, false);
        match update {
            Step2AudioWorkerUpdate::ZoneScanDone(rep) => {
                self.step_audio.zone_split_sec = rep.zone_split_sec as f32;
                self.step_audio.closed_mic_lufs = rep.closed_mic_lufs as f32;
                self.step_audio.open_mic_lufs = rep.open_mic_lufs as f32;
                self.step_ingest.zone_split_sec = rep.zone_split_sec as f32;
                self.step_audio.invalidate_gate1_and_renders();
                self.step_audio.status_nl = format!(
                    "Audio-zones gedetecteerd: schakelpunt op {:.1}s ({:.1} -> {:.1} LUFS)",
                    rep.zone_split_sec, rep.closed_mic_lufs, rep.open_mic_lufs
                );
            }
            Step2AudioWorkerUpdate::AbPreviewReady(rep) => {
                self.step_audio.preview_a_wav_path =
                    Some(rep.preview_a_raw_wav.to_string_lossy().to_string());
                self.step_audio.preview_b_wav_path =
                    Some(rep.preview_b_restored_wav.to_string_lossy().to_string());
                self.step_audio.status_nl =
                    "10s A/B audio-preview gereed (klik op Beluister A of Beluister B)".to_string();
            }
            Step2AudioWorkerUpdate::FullRenderDone(rep) => {
                let mp4_str = rep.sermon_mp4_path.to_string_lossy().to_string();
                let mp3_str = rep.podcast_mp3_path.to_string_lossy().to_string();
                self.step_audio.restored_sermon_mp4_path = Some(mp4_str.clone());
                self.step_audio.restored_podcast_mp3_path = Some(mp3_str);
                self.step_ingest.video_path = mp4_str.clone();
                self.step_shorts.source_video_path = mp4_str;
                self.step_audio.status_nl =
                    "Twee-zone preek-MP4 & podcast-MP3 succesvol gerestaureerd".to_string();
            }
            Step2AudioWorkerUpdate::Error(msg) => {
                self.step_audio.status_nl = msg.clone();
                self.toast_manager.error(msg);
            }
        }
    }

    /// Polls non-blocking Step 2 background worker updates and dispatches pending UI actions.
    pub fn poll_step2_audio_worker(&mut self) {
        if let Some(action) = self.step_audio.pending_action.take() {
            match action {
                Step2RequestedAction::ScanZones => self.spawn_step2_zone_scan(),
                Step2RequestedAction::GenerateAbPreview => self.spawn_step2_ab_preview(),
                Step2RequestedAction::RenderFullRestoration => self.spawn_step2_full_restoration(),
            }
        }
        if let Some(upd) = try_recv_arc(&self.step_audio.worker_rx) {
            self.apply_step2_worker_update(upd);
        }
    }

    /// Waits up to `timeout` for the active Step 2 background audio worker job to complete.
    pub fn wait_for_step2_audio_worker(&mut self, timeout: Duration) {
        if let Some(upd) = recv_timeout_arc(&self.step_audio.worker_rx, timeout) {
            self.apply_step2_worker_update(upd);
        }
    }
}
