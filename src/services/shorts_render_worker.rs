//! Milestone 1 (`WP-1.3 / TC-KRX-040`): Controle 3 Gated Atomic 9:16 Short `.mp4` + `.srt` Render Worker
//! and Resumable YouTube Short Uploader (Default `private` + `#Shorts`).
//!
//! Grounded in `SPEC-001` §8 (`REQ-KRX-040-01`..`06`) and `GL-1015`.

use crate::config::{ChurchProfile, ShortsConstraintsConfig, YouTubeApiConfig};
use crate::domain::{ShortDurationFitness, ShortsCompositor};
use crate::error::KeryxError;
use crate::services::{ProcessFfmpegRunner, UploadMetadata, YouTubeSession};
use std::fs;
use std::path::{Path, PathBuf};

/// Typed input request for rendering a Controle 3 approved 9:16 Short highlight (`REQ-KRX-040-01`).
#[derive(Debug, Clone, PartialEq)]
pub struct ShortsRenderRequest {
    /// Active sermon video identifier (e.g. `YTXGTFGjgu0`).
    pub video_id: String,
    /// Highlight slot index (`0..3`, rendered as `1..=3` in filenames).
    pub slot_index: usize,
    /// Source sermon `.mp4` path.
    pub source_video_path: PathBuf,
    /// Start timestamp in seconds within the source video.
    pub start_sec: f64,
    /// End timestamp in seconds within the source video.
    pub end_sec: f64,
    /// Horizontal camera crop focus percentage (`0.0..=100.0`).
    pub camera_crop_x_pct: f32,
    /// Path to the verified 9:16 preview PNG frame on disk.
    pub preview_frame_path: Option<PathBuf>,
    /// Human Controle 3 approval state.
    pub gate3_approved: bool,
    /// Word-timed `(start_tc, end_tc, text)` SubRip rows.
    pub srt_lines: Vec<(String, String, String)>,
}

/// Output report of an atomic 9:16 Short `.mp4` + `.srt` render (`REQ-KRX-040-03`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortsRenderReport {
    /// Finalized path `<output_shorts_dir>/<video_id>_short_<slot_num>.mp4`.
    pub short_mp4_path: PathBuf,
    /// Finalized path `<output_shorts_dir>/<video_id>_short_<slot_num>.srt`.
    pub short_srt_path: PathBuf,
}

/// Asynchronous messages emitted by background Step 4 Short render/upload jobs.
#[derive(Debug, Clone)]
pub enum Step4RenderWorkerUpdate {
    /// Atomic 9:16 `.mp4` and `.srt` export completed.
    RenderDone(ShortsRenderReport),
    /// Resumable YouTube Short upload completed (`video_id`).
    UploadDone(String),
    /// Human-readable Dutch error description.
    Error(String),
}

/// Stateless worker enforcing Controle 3 before rendering 9:16 Short `.mp4` + `.srt` files and uploading to YouTube.
pub struct ShortsRenderWorker;

impl ShortsRenderWorker {
    /// Formats `(start_tc, end_tc, text)` tuples into a standard SubRip `.srt` document.
    pub fn format_srt_document(srt_lines: &[(String, String, String)]) -> String {
        if srt_lines.is_empty() {
            return "1\n00:00:00,000 --> 00:00:02,000\nKeryx Short\n".to_string();
        }
        srt_lines
            .iter()
            .enumerate()
            .map(|(idx, (start, end, text))| format!("{}\n{} --> {}\n{}", idx + 1, start, end, text))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// Validates Controle 3 approval, preview file existence, and `30..=90s` duration fitness (`REQ-KRX-040-01`).
    pub fn validate_gate3_preconditions(
        req: &ShortsRenderRequest,
        constraints: &ShortsConstraintsConfig,
    ) -> Result<f64, KeryxError> {
        if !req.gate3_approved {
            return Err(KeryxError::GateNotApproved {
                gate: "Controle 3 (Shorts & Socials)".to_string(),
                details: "Keur eerst Controle 3 goed voordat de volledige 9:16 Short MP4 wordt gerenderd".to_string(),
            });
        }
        let has_preview = req
            .preview_frame_path
            .as_ref()
            .is_some_and(|p| p.is_file());
        if !has_preview {
            return Err(KeryxError::GateNotApproved {
                gate: "Controle 3 (Shorts & Socials)".to_string(),
                details: "9:16 preview-frame ontbreekt op schijf; genereer en controleer eerst een preview-frame".to_string(),
            });
        }
        if !req.start_sec.is_finite()
            || !req.end_sec.is_finite()
            || req.start_sec < 0.0
            || req.end_sec <= req.start_sec
        {
            return Err(KeryxError::GateNotApproved {
                gate: "Controle 3 (Shorts & Socials)".to_string(),
                details: format!("Ongeldig Short-bereik [{:.1}..{:.1}]", req.start_sec, req.end_sec),
            });
        }
        let duration_sec = req.end_sec - req.start_sec;
        let fitness = ShortDurationFitness::evaluate(duration_sec, constraints);
        if !fitness.is_publishable() {
            return Err(KeryxError::GateNotApproved {
                gate: "Controle 3 (Shorts & Socials)".to_string(),
                details: format!(
                    "Short-duur ({duration_sec:.1}s) valt buiten de 30-90s publicatiestandaard ({})",
                    fitness.label_nl()
                ),
            });
        }
        Ok(duration_sec)
    }

    /// Atomically renders `<output_shorts_dir>/<video_id>_short_<slot_num>.mp4` (`1080x1920`, `SAR 1:1`, `DAR 9:16`) and `.srt` after Controle 3 approval.
    pub fn render_approved_short_mp4(
        ffmpeg_bin: &Path,
        req: &ShortsRenderRequest,
        profile: &ChurchProfile,
        constraints: &ShortsConstraintsConfig,
        output_shorts_dir: &Path,
    ) -> Result<ShortsRenderReport, KeryxError> {
        let duration_sec = Self::validate_gate3_preconditions(req, constraints)?;
        fs::create_dir_all(output_shorts_dir)?;

        let slot_num = req.slot_index + 1;
        let tmp_srt = output_shorts_dir.join(format!("{}_short_{slot_num}.tmp.srt", req.video_id));
        let final_srt = output_shorts_dir.join(format!("{}_short_{slot_num}.srt", req.video_id));
        let srt_doc = Self::format_srt_document(&req.srt_lines);
        fs::write(&tmp_srt, srt_doc)?;
        fs::rename(&tmp_srt, &final_srt)?;

        let filter_complex = ShortsCompositor::build_single_input_video_filter_complex(
            profile,
            "out",
            Some(req.camera_crop_x_pct),
            duration_sec,
        );
        let tmp_mp4 = output_shorts_dir.join(format!("{}_short_{slot_num}.tmp.mp4", req.video_id));
        let final_mp4 = output_shorts_dir.join(format!("{}_short_{slot_num}.mp4", req.video_id));

        let args = vec![
            "-y".to_string(),
            "-ss".to_string(),
            format!("{:.2}", req.start_sec),
            "-t".to_string(),
            format!("{duration_sec:.2}"),
            "-i".to_string(),
            req.source_video_path.to_string_lossy().into_owned(),
            "-filter_complex".to_string(),
            filter_complex,
            "-map".to_string(),
            "[out]".to_string(),
            "-map".to_string(),
            "0:a?".to_string(),
            "-c:v".to_string(),
            "libx264".to_string(),
            "-preset".to_string(),
            "ultrafast".to_string(),
            "-crf".to_string(),
            constraints.video_crf.to_string(),
            "-c:a".to_string(),
            "aac".to_string(),
            "-b:a".to_string(),
            format!("{}k", constraints.audio_bitrate_kbps),
            "-movflags".to_string(),
            "+faststart".to_string(),
            tmp_mp4.to_string_lossy().into_owned(),
        ];

        ProcessFfmpegRunner::run_checked_media_command(
            ffmpeg_bin,
            &req.source_video_path,
            &args,
            "ffmpeg 9:16 Short MP4 render",
        )?;
        fs::rename(&tmp_mp4, &final_mp4)?;

        Ok(ShortsRenderReport {
            short_mp4_path: final_mp4,
            short_srt_path: final_srt,
        })
    }

    /// Uploads a rendered 9:16 Short `.mp4` via resumable `videos.insert` (default `private`, `#Shorts` title suffix) after Controle 3 approval (`REQ-KRX-040-04`).
    pub fn upload_rendered_short_to_youtube(
        session: &YouTubeSession,
        rendered_short_mp4: &Path,
        title: &str,
        description: &str,
        tags: &[String],
        gate3_approved: bool,
        api_config: &YouTubeApiConfig,
    ) -> Result<String, KeryxError> {
        if !gate3_approved {
            return Err(KeryxError::GateNotApproved {
                gate: "Controle 3 (Shorts & Socials)".to_string(),
                details: "Controle 3 moet goedgekeurd zijn vóór YouTube Short upload".to_string(),
            });
        }
        if !rendered_short_mp4.is_file() {
            return Err(KeryxError::Validation(format!(
                "Gerenderd Short MP4-bestand niet gevonden: {}",
                rendered_short_mp4.display()
            )));
        }
        let privacy_status = api_config.resolve_upload_privacy(&api_config.upload_privacy_status)?;
        let short_title = if title.contains("#Shorts") {
            title.trim().to_string()
        } else {
            format!("{} #Shorts", title.trim())
        };
        let meta = UploadMetadata {
            title: short_title,
            description: description.to_string(),
            tags: tags.to_vec(),
            category_id: "29".to_string(),
            privacy_status,
        };
        session.api.upload_video_resumable(rendered_short_mp4, &meta)
    }
}
