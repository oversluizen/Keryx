//! Milestone 1 (`WP-1.1 / TC-KRX-038`): Live Step 2 `ffmpeg astats` Audio-Zone Scan
//! and Controle 1 Gated Atomic Two-Zone DSP Restoration Worker (`_sermon.mp4` + `_podcast.mp3`).
//!
//! Grounded in `SPEC-001` §6 (`REQ-KRX-038-01`..`06`) and `GL-1015`.

use crate::config::{AudioRestorationConfig, TimeScales};
use crate::domain::{
    AudioZone, AudioZoneDetector, AudioZoneKind, RedactionPlan, RedactionSegment,
};
use crate::error::KeryxError;
use crate::services::audio_preview_player::AbPreviewReport;
use crate::services::ProcessFfmpegRunner;
use std::fs;
use std::path::{Path, PathBuf};

/// Output of a live Step 2 `ffmpeg astats` loudness scan over `[in_point_sec, out_point_sec]`.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioZoneScanReport {
    /// Detected acoustic zones (`ClosedMic` / `OpenMic`).
    pub zones: Vec<AudioZone>,
    /// Detected transition timestamp in seconds within the source media.
    pub zone_split_sec: f64,
    /// Measured average loudness of the `ClosedMic` zone in LUFS / dBFS.
    pub closed_mic_lufs: f64,
    /// Measured average loudness of the `OpenMic` zone in LUFS / dBFS.
    pub open_mic_lufs: f64,
}

/// Output of the Controle 1 gated atomic full sermon + podcast restoration render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoredRenderReport {
    /// Finalized path of `<temp_clips_dir>/<video_id>_sermon.mp4`.
    pub sermon_mp4_path: PathBuf,
    /// Finalized path of `<output_podcast_dir>/<video_id>_podcast.mp3`.
    pub podcast_mp3_path: PathBuf,
}

/// Asynchronous messages emitted by background Step 2 audio jobs.
#[derive(Debug, Clone)]
pub enum Step2AudioWorkerUpdate {
    /// Live `ffmpeg astats` zone scan completed.
    ZoneScanDone(AudioZoneScanReport),
    /// 10-second A/B preview `.wav` files generated.
    AbPreviewReady(AbPreviewReport),
    /// Full Controle 1 gated sermon MP4 and podcast MP3 restoration completed.
    FullRenderDone(RestoredRenderReport),
    /// Human-readable Dutch error description.
    Error(String),
}

/// Deterministic two-zone audio scanner, 10s A/B preview builder, and Controle 1 gated restoration worker.
pub struct AudioRestorationWorker;

impl AudioRestorationWorker {
    pub(crate) fn validate_bounds(in_point_sec: f64, out_point_sec: f64) -> Result<(), KeryxError> {
        if !in_point_sec.is_finite()
            || !out_point_sec.is_finite()
            || in_point_sec < 0.0
            || out_point_sec <= in_point_sec
        {
            return Err(KeryxError::Validation(format!(
                "Ongeldige audio-grenzen [{in_point_sec:.2}..{out_point_sec:.2}]"
            )));
        }
        Ok(())
    }

    /// Builds FFmpeg CLI arguments for a live `astats` RMS scan over `[in_point_sec, out_point_sec]`.
    pub fn build_astats_scan_args(
        input_video: &Path,
        in_point_sec: f64,
        out_point_sec: f64,
    ) -> Result<Vec<String>, KeryxError> {
        Self::validate_bounds(in_point_sec, out_point_sec)?;
        let dur = out_point_sec - in_point_sec;
        Ok(vec![
            "-v".into(),
            "info".into(),
            "-ss".into(),
            format!("{in_point_sec:.2}"),
            "-t".into(),
            format!("{dur:.2}"),
            "-i".into(),
            input_video.to_string_lossy().into_owned(),
            "-vn".into(),
            "-af".into(),
            "astats=metadata=1:reset=1:length=1.0,ametadata=print:key=lavfi.astats.Overall.RMS_level"
                .into(),
            "-f".into(),
            "null".into(),
            "-".into(),
        ])
    }

    fn parse_astats_or_ametadata_log(log: &str, offset_sec: f64) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        let mut cur_pts: Option<f64> = None;
        for line in log.lines() {
            let trimmed = line.trim();
            if let Some(pos) = trimmed.find("pts_time:") {
                let token = trimmed[pos + "pts_time:".len()..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                if let Ok(pts) = token.parse::<f64>() {
                    if pts.is_finite() {
                        cur_pts = Some(offset_sec + pts.max(0.0));
                    }
                }
            } else if let Some(pos) = trimmed.find("lavfi.astats.Overall.RMS_level=") {
                let val_str = trimmed[pos + "lavfi.astats.Overall.RMS_level=".len()..].trim();
                if let Ok(db) = val_str.parse::<f64>() {
                    if db.is_finite() {
                        out.push((cur_pts.unwrap_or(offset_sec), db));
                    }
                }
            } else if let Some(pos) = trimmed.find("RMS level dB:") {
                let val_str = trimmed[pos + "RMS level dB:".len()..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                if let Ok(db) = val_str.parse::<f64>() {
                    if db.is_finite() {
                        out.push((cur_pts.unwrap_or(offset_sec), db));
                    }
                }
            }
        }
        out
    }

    /// Runs `ffmpeg astats` on `input_video` within `[in_point_sec, out_point_sec]` and detects `ClosedMic` / `OpenMic` zones.
    pub fn scan_and_detect_zones(
        ffmpeg_bin: &Path,
        input_video: &Path,
        in_point_sec: f64,
        out_point_sec: f64,
        config: &AudioRestorationConfig,
    ) -> Result<AudioZoneScanReport, KeryxError> {
        let args = Self::build_astats_scan_args(input_video, in_point_sec, out_point_sec)?;
        let out = ProcessFfmpegRunner::run_checked_media_command(
            ffmpeg_bin,
            input_video,
            &args,
            "ffmpeg astats audio-zonescan",
        )?;
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let series = Self::parse_astats_or_ametadata_log(&combined, in_point_sec);
        let zones = AudioZoneDetector::detect_zones(
            &series,
            config.zone_jump_threshold_db,
            config.min_zone_duration_seconds,
            config.target_lufs,
        );
        let mut split_sec = in_point_sec + (out_point_sec - in_point_sec) * 0.5;
        let mut closed_lufs = TimeScales::default_closed_mic_lufs();
        let mut open_lufs = TimeScales::default_open_mic_lufs();
        for z in &zones {
            match z.kind {
                AudioZoneKind::ClosedMic => {
                    closed_lufs = z.average_lufs;
                    split_sec = z.end_seconds;
                }
                AudioZoneKind::OpenMic => {
                    open_lufs = z.average_lufs;
                }
            }
        }
        if zones.len() == 1 {
            closed_lufs = open_lufs;
            split_sec = in_point_sec;
        }
        Ok(AudioZoneScanReport {
            zones,
            zone_split_sec: split_sec,
            closed_mic_lufs: closed_lufs,
            open_mic_lufs: open_lufs,
        })
    }

    /// Atomically renders `<temp_clips_dir>/<video_id>_sermon.mp4` and `<output_podcast_dir>/<video_id>_podcast.mp3` after Controle 1 approval.
    pub fn render_restored_sermon_and_podcast(
        ffmpeg_bin: &Path,
        input_video: &Path,
        video_id: &str,
        in_point_sec: f64,
        out_point_sec: f64,
        zone_split_sec: f64,
        closed_mic_lufs: f64,
        open_mic_lufs: f64,
        redactions: &[RedactionSegment],
        gate1_approved: bool,
        config: &AudioRestorationConfig,
        clips_dir: &Path,
        podcast_dir: &Path,
    ) -> Result<RestoredRenderReport, KeryxError> {
        if !gate1_approved {
            return Err(KeryxError::GateNotApproved {
                gate: "Controle 1 (Audio & Redactie)".to_string(),
                details: "Keur eerst Controle 1 goed voordat de volledige preek- en podcast-restauratie start".to_string(),
            });
        }
        Self::validate_bounds(in_point_sec, out_point_sec)?;
        let _validated_plan = RedactionPlan::new(in_point_sec, out_point_sec, redactions.to_vec())?;
        fs::create_dir_all(clips_dir)?;
        fs::create_dir_all(podcast_dir)?;

        let zones = Self::build_two_zones_for_window(
            in_point_sec,
            out_point_sec,
            zone_split_sec,
            closed_mic_lufs,
            open_mic_lufs,
            config.target_lufs,
        );
        let dsp_filter = AudioZoneDetector::build_ffmpeg_audio_filter(&zones, config);
        let dur = out_point_sec - in_point_sec;
        let tmp_restored_mp4 = clips_dir.join(format!("{video_id}_zone_stage.tmp.mp4"));

        let stage1_args = vec![
            "-y".into(),
            "-ss".into(),
            format!("{in_point_sec:.2}"),
            "-t".into(),
            format!("{dur:.2}"),
            "-i".into(),
            input_video.to_string_lossy().into_owned(),
            "-filter_complex".into(),
            dsp_filter,
            "-map".into(),
            "0:v".into(),
            "-map".into(),
            "[out]".into(),
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "ultrafast".into(),
            "-c:a".into(),
            "aac".into(),
            tmp_restored_mp4.to_string_lossy().into_owned(),
        ];
        ProcessFfmpegRunner::run_checked_media_command(
            ffmpeg_bin,
            input_video,
            &stage1_args,
            "ffmpeg twee-zone audio-restauratie",
        )?;

        let final_mp4 = clips_dir.join(format!("{video_id}_sermon.mp4"));
        let tmp_final_mp4 = clips_dir.join(format!("{video_id}_sermon.tmp.mp4"));
        if redactions.is_empty() {
            fs::rename(&tmp_restored_mp4, &final_mp4)?;
        } else {
            let shifted_redactions: Vec<RedactionSegment> = redactions
                .iter()
                .map(|r| {
                    RedactionSegment::new(
                        (r.start_sec - in_point_sec).max(0.0),
                        (r.end_sec - in_point_sec).max(0.0),
                        r.mode,
                        r.reason.clone(),
                    )
                })
                .collect();
            let shifted_plan = RedactionPlan::new(0.0, dur, shifted_redactions)?;
            let redact_fc = shifted_plan.build_ffmpeg_redaction_filter();
            let redact_args = vec![
                "-y".into(),
                "-i".into(),
                tmp_restored_mp4.to_string_lossy().into_owned(),
                "-filter_complex".into(),
                redact_fc,
                "-map".into(),
                "[outv]".into(),
                "-map".into(),
                "[outa]".into(),
                "-c:v".into(),
                "libx264".into(),
                "-preset".into(),
                "ultrafast".into(),
                "-c:a".into(),
                "aac".into(),
                tmp_final_mp4.to_string_lossy().into_owned(),
            ];
            ProcessFfmpegRunner::run_checked_media_command(
                ffmpeg_bin,
                &tmp_restored_mp4,
                &redact_args,
                "ffmpeg pastorale redactie & splice",
            )?;
            let _ = fs::remove_file(&tmp_restored_mp4);
            fs::rename(&tmp_final_mp4, &final_mp4)?;
        }

        let tmp_mp3 = podcast_dir.join(format!("{video_id}_podcast.tmp.mp3"));
        let final_mp3 = podcast_dir.join(format!("{video_id}_podcast.mp3"));
        let mp3_args = vec![
            "-y".into(),
            "-i".into(),
            final_mp4.to_string_lossy().into_owned(),
            "-vn".into(),
            "-c:a".into(),
            "libmp3lame".into(),
            "-q:a".into(),
            "2".into(),
            tmp_mp3.to_string_lossy().into_owned(),
        ];
        ProcessFfmpegRunner::run_checked_media_command(
            ffmpeg_bin,
            &final_mp4,
            &mp3_args,
            "ffmpeg podcast MP3 export",
        )?;
        fs::rename(&tmp_mp3, &final_mp3)?;

        Ok(RestoredRenderReport {
            sermon_mp4_path: final_mp4,
            podcast_mp3_path: final_mp3,
        })
    }
}
