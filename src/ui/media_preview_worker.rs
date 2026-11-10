//! Asynchronous background worker for non-blocking `ffprobe`/`ffmpeg` inspection,
//! real waveform extraction, and `egui::TextureHandle` video frame rendering.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-030` & `TC-KRX-032`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::config::{ChurchProfile, TimeScales};
use crate::domain::ShortsCompositor;
use crate::services::MediaInspector;
use crate::ui::step_ingest_cut::StepIngestCut;
pub use crate::ui::{RgbaFrameBuffer, Step1MediaUpdate, Step4PreviewUpdate};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

/// Spawns off-thread `ffprobe`/`ffmpeg` jobs and uploads decoded RGBA frames into `egui::TextureHandle`.
pub struct MediaPreviewWorker;

impl MediaPreviewWorker {
    fn ensure_temp_frames_dir() -> PathBuf {
        let dir = std::env::temp_dir().join("keryx_studio_frames");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// Resolves the fast sermon `.wav` source only when its probed duration matches `video_duration_sec` within tolerance.
    pub fn resolve_fast_waveform_source_for_duration(
        video_id: &str,
        video_path: &Path,
        video_duration_sec: f64,
    ) -> PathBuf {
        let alt_id = video_id.replace('-', "_");
        if let Some(parent) = video_path.parent().and_then(|p| p.parent()) {
            let audio_dir = parent.join("Audio");
            for cand in [
                audio_dir.join(format!("{video_id}_enhanced_16k.wav")),
                audio_dir.join(format!("{alt_id}_enhanced_16k.wav")),
            ] {
                if cand.exists() {
                    if let Ok(wav_probe) =
                        MediaInspector::probe_media_file(Path::new("ffprobe"), &cand)
                    {
                        if (wav_probe.duration_seconds - video_duration_sec).abs()
                            <= TimeScales::waveform_duration_tolerance_sec()
                        {
                            return cand;
                        }
                    }
                }
            }
        }
        video_path.to_path_buf()
    }

    fn extract_and_decode_playhead_frame(
        video_id: &str,
        vpath: &Path,
        playhead_sec: f64,
    ) -> Result<(String, RgbaFrameBuffer), String> {
        if !vpath.exists() {
            return Err(format!(
                "Fout: Videobestand niet gevonden op schijf: {}",
                vpath.display()
            ));
        }
        let clamped = playhead_sec.max(0.0);
        let out_png =
            Self::ensure_temp_frames_dir().join(format!("playhead_{video_id}_{clamped:.0}s.png"));
        MediaInspector::execute_video_frame_extract(Path::new("ffmpeg"), vpath, clamped, &out_png)
            .map_err(|e| format!("Fout bij videoframe-extractie: {e}"))?;
        let rgba = MediaInspector::decode_image_rgba(&out_png)
            .map_err(|e| format!("Fout bij decoderen videoframe: {e}"))?;
        Ok((out_png.to_string_lossy().to_string(), rgba))
    }

    fn run_step1_inspection(
        video_id: &str,
        vpath: &Path,
        playhead_sec: f64,
    ) -> Result<Step1MediaUpdate, String> {
        if !vpath.exists() {
            return Err(format!(
                "Fout: Videobestand niet gevonden op schijf: {}",
                vpath.display()
            ));
        }
        let probe = MediaInspector::probe_media_file(Path::new("ffprobe"), vpath)
            .map_err(|e| format!("Fout bij ffprobe: {e}"))?;
        let wf_source = Self::resolve_fast_waveform_source_for_duration(
            video_id,
            vpath,
            probe.duration_seconds,
        );
        let waveform = MediaInspector::extract_audio_waveform(
            Path::new("ffmpeg"),
            &wf_source,
            TimeScales::waveform_default_bars(),
        )
        .map_err(|e| format!("Fout bij golfvorm-extractie: {e}"))?;
        let clamped = playhead_sec.clamp(0.0, probe.duration_seconds);
        let (frame_path, frame_rgba) =
            Self::extract_and_decode_playhead_frame(video_id, vpath, clamped)?;
        Ok(Step1MediaUpdate::Inspected {
            video_id: video_id.to_string(),
            extracted_at_sec: clamped,
            probe,
            waveform,
            frame_path,
            frame_rgba,
        })
    }

    /// Spawns a background thread to run `ffprobe`, extract the real 64-bar waveform, and decode the playhead frame.
    pub fn spawn_step1_inspection(
        video_id: String,
        video_path: String,
        playhead_sec: f64,
    ) -> Arc<Mutex<mpsc::Receiver<Step1MediaUpdate>>> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let msg = Self::run_step1_inspection(&video_id, Path::new(&video_path), playhead_sec)
                .unwrap_or_else(Step1MediaUpdate::Error);
            let _ = tx.send(msg);
        });
        Arc::new(Mutex::new(rx))
    }

    /// Spawns a lightweight background thread to extract and decode only the 16:9 video frame at `playhead_sec`.
    pub fn spawn_step1_frame_only(
        video_id: String,
        video_path: String,
        playhead_sec: f64,
    ) -> Arc<Mutex<mpsc::Receiver<Step1MediaUpdate>>> {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let clamped = playhead_sec.max(0.0);
            let msg =
                Self::extract_and_decode_playhead_frame(&video_id, Path::new(&video_path), clamped)
                    .map(|(frame_path, frame_rgba)| Step1MediaUpdate::FrameOnly {
                        video_id,
                        extracted_at_sec: clamped,
                        frame_path,
                        frame_rgba,
                    })
                    .unwrap_or_else(Step1MediaUpdate::Error);
            let _ = tx.send(msg);
        });
        Arc::new(Mutex::new(rx))
    }

    fn run_step4_preview(
        vpath: &Path,
        start_sec: f64,
        end_sec: f64,
        camera_crop_x_pct: f32,
        out_png: &Path,
    ) -> Result<Step4PreviewUpdate, String> {
        if !vpath.exists() {
            return Err(format!(
                "Fout: Videobestand niet gevonden op schijf: {}",
                vpath.display()
            ));
        }
        let profile = ChurchProfile::load_from_path(Path::new("config/church_profile.json"))
            .map_err(|e| format!("Fout bij laden kerkprofiel: {e}"))?;
        let fc = ShortsCompositor::build_single_input_stack_filter_complex(
            &profile,
            "out",
            Some(camera_crop_x_pct),
        );
        let adj_end = if end_sec > start_sec {
            end_sec
        } else {
            start_sec + 1.0
        };
        MediaInspector::execute_short_midpoint_preview(
            Path::new("ffmpeg"),
            vpath,
            &fc,
            start_sec.max(0.0),
            adj_end,
            out_png,
        )
        .map_err(|e| format!("Fout bij genereren 9:16 preview-frame: {e}"))?;
        let frame_rgba = MediaInspector::decode_image_rgba(out_png)
            .map_err(|e| format!("Fout bij decoderen 9:16 preview-frame: {e}"))?;
        Ok(Step4PreviewUpdate::Generated {
            frame_path: out_png.to_string_lossy().to_string(),
            frame_rgba,
        })
    }

    /// Spawns a background thread to render and decode a 9:16 composite Short preview frame at the midpoint of `[start_sec, end_sec]`.
    pub fn spawn_step4_short_preview(
        video_path: String,
        start_sec: f64,
        end_sec: f64,
        camera_crop_x_pct: f32,
    ) -> (String, Arc<Mutex<mpsc::Receiver<Step4PreviewUpdate>>>) {
        let midpoint = start_sec + (end_sec - start_sec).max(0.0) * 0.5;
        let out_png =
            Self::ensure_temp_frames_dir().join(format!("shorts_preview_{midpoint:.0}s.png"));
        let out_str = out_png.to_string_lossy().to_string();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let msg = Self::run_step4_preview(
                Path::new(&video_path),
                start_sec,
                end_sec,
                camera_crop_x_pct,
                &out_png,
            )
            .unwrap_or_else(Step4PreviewUpdate::Error);
            let _ = tx.send(msg);
        });
        (out_str, Arc::new(Mutex::new(rx)))
    }

    /// Uploads a decoded `(width, height, rgba8)` frame buffer into an `egui::TextureHandle`.
    pub fn upload_rgba_texture(
        ctx: &egui::Context,
        name: &str,
        rgba: &(u32, u32, Vec<u8>),
    ) -> egui::TextureHandle {
        let color_image =
            egui::ColorImage::from_rgba_unmultiplied([rgba.0 as usize, rgba.1 as usize], &rgba.2);
        ctx.load_texture(name, color_image, egui::TextureOptions::LINEAR)
    }
}

impl StepIngestCut {
    /// Spawns asynchronous `ffprobe` + 64-bar waveform + 16:9 playhead frame extraction off the UI thread.
    pub fn spawn_media_inspection(&mut self) {
        self.is_inspecting_media = true;
        self.media_status_nl =
            "Bezig met inspecteren van video en golfvorm op de achtergrond...".to_string();
        self.media_rx = Some(MediaPreviewWorker::spawn_step1_inspection(
            self.active_video_id.clone(),
            self.video_path.clone(),
            self.playhead_sec as f64,
        ));
    }

    /// Spawns lightweight asynchronous 16:9 playhead frame extraction at `playhead_sec`.
    pub fn spawn_playhead_frame_extract(&mut self) {
        self.is_inspecting_media = true;
        self.media_status_nl = format!(
            "Bezig met laden van videoframe op {:.1}s...",
            self.playhead_sec
        );
        self.media_rx = Some(MediaPreviewWorker::spawn_step1_frame_only(
            self.active_video_id.clone(),
            self.video_path.clone(),
            self.playhead_sec as f64,
        ));
    }

    /// Triggers lightweight frame extraction at `playhead_sec` when no background job is active and the video file exists.
    pub fn trigger_frame_if_idle(&mut self) {
        if !self.is_inspecting_media && Path::new(&self.video_path).exists() {
            self.spawn_playhead_frame_extract();
        }
    }

    pub(crate) fn reset_and_inspect_loaded_video(
        &mut self,
        entry: &mut crate::domain::VideoCatalogEntry,
    ) {
        if entry.transcript.segments.is_empty() {
            if let Some(loaded_tx) =
                crate::storage::CatalogLoader::load_transcript_for_entry(entry, None)
            {
                entry.transcript = loaded_tx;
            }
        }
        if let Some(last) = entry.transcript.segments.last() {
            if entry.duration_sec < last.end {
                entry.duration_sec = last.end;
            }
            if entry.out_point_sec <= entry.in_point_sec {
                entry.out_point_sec = entry.duration_sec;
                entry.zone_split_sec = entry.duration_sec * 0.5;
            }
        }
        if let Some(cat) = self
            .catalog
            .iter_mut()
            .find(|e| e.video_id == entry.video_id)
        {
            cat.duration_sec = entry.duration_sec;
            cat.out_point_sec = entry.out_point_sec;
            cat.zone_split_sec = entry.zone_split_sec;
        }
        self.active_video_id = entry.video_id.clone();
        self.video_path = entry.video_path.clone();
        self.script_path = entry.script_path.clone();
        self.duration_sec = entry.duration_sec as f32;
        self.in_point_sec = entry.in_point_sec as f32;
        self.out_point_sec = entry.out_point_sec as f32;
        self.playhead_sec = entry.in_point_sec as f32;
        self.zone_split_sec = entry.zone_split_sec as f32;
        self.transcript = entry.transcript.clone();
        self.redactions = entry.redactions.clone();
        self.selected_transcript_segments.clear();
        self.active_playhead_segment = None;
        self.transcript_scroll_offset = egui::Vec2::ZERO;
        self.last_action_error_nl = None;
        self.selected_redaction_row.clear();
        self.is_inspecting_media = false;
        self.media_rx = None;
        self.waveform_samples = crate::ui::theme::generate_sample_sermon_waveform();
        self.playhead_texture = None;
        self.playhead_frame_rgba = None;
        self.playhead_frame_path = None;
        if Path::new(&self.video_path).exists() {
            self.spawn_media_inspection();
        } else {
            self.media_status_nl =
                format!("Geen lokaal videobestand gevonden op '{}'", self.video_path);
        }
    }
}
