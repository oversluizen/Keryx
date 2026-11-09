//! Live Media Inspector (`ffprobe` JSON parser) and Frame Preview Extractor (`ffmpeg`).
//!
//! Grounded in `SPEC-001` (`TC-KRX-030`) and `GL-1015`.

use crate::error::KeryxError;
use crate::services::ProcessFfmpegRunner;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Extracted technical metadata from an inspected media file via `ffprobe`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaProbeMetadata {
    /// Total container duration in seconds.
    pub duration_seconds: f64,
    /// Video stream width in pixels.
    pub width: u32,
    /// Video stream height in pixels.
    pub height: u32,
    /// Detected video codec name (e.g. `h264`).
    pub video_codec: String,
    /// Detected audio codec name (e.g. `aac`).
    pub audio_codec: String,
    /// Detected audio sample rate in Hertz (e.g. `48000`).
    pub sample_rate_hz: u32,
}

#[derive(Debug, Deserialize)]
struct RawFfprobeStream {
    #[serde(default)]
    codec_type: String,
    #[serde(default)]
    codec_name: String,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    sample_rate: Option<String>,
    #[serde(default)]
    duration: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawFfprobeFormat {
    #[serde(default)]
    duration: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawFfprobeOutput {
    #[serde(default)]
    streams: Vec<RawFfprobeStream>,
    #[serde(default)]
    format: Option<RawFfprobeFormat>,
}

/// Deterministic media inspector and frame preview CLI builder.
pub struct MediaInspector;

impl MediaInspector {
    /// Builds CLI arguments for `ffprobe -v quiet -print_format json -show_format -show_streams <input>`.
    pub fn build_ffprobe_json_args(input_video: &Path) -> Vec<String> {
        vec![
            "-v".to_string(),
            "quiet".to_string(),
            "-print_format".to_string(),
            "json".to_string(),
            "-show_format".to_string(),
            "-show_streams".to_string(),
            input_video.to_string_lossy().to_string(),
        ]
    }

    /// Parses `ffprobe` JSON stdout into a validated [`MediaProbeMetadata`].
    pub fn parse_ffprobe_json(json_str: &str) -> Result<MediaProbeMetadata, KeryxError> {
        let raw: RawFfprobeOutput = serde_json::from_str(json_str)?;

        let mut duration_seconds = raw
            .format
            .and_then(|f| f.duration)
            .and_then(|d| d.trim().parse::<f64>().ok())
            .unwrap_or(0.0);

        let mut width = 0;
        let mut height = 0;
        let mut video_codec = String::new();
        let mut audio_codec = String::new();
        let mut sample_rate_hz = 0;

        for stream in raw.streams {
            if duration_seconds <= 0.0 {
                if let Some(d) = stream
                    .duration
                    .as_deref()
                    .and_then(|s| s.trim().parse::<f64>().ok())
                {
                    if d.is_finite() && d > 0.0 {
                        duration_seconds = d;
                    }
                }
            }
            match stream.codec_type.as_str() {
                "video" if video_codec.is_empty() => {
                    video_codec = stream.codec_name;
                    width = stream.width.unwrap_or(0);
                    height = stream.height.unwrap_or(0);
                }
                "audio" if audio_codec.is_empty() => {
                    audio_codec = stream.codec_name;
                    sample_rate_hz = stream
                        .sample_rate
                        .and_then(|s| s.trim().parse::<u32>().ok())
                        .unwrap_or(0);
                }
                _ => {}
            }
        }

        if !duration_seconds.is_finite() || duration_seconds <= 0.0 {
            return Err(KeryxError::Validation(
                "ffprobe JSON bevat geen geldige positieve mediaduur".to_string(),
            ));
        }

        if width == 0 || height == 0 {
            return Err(KeryxError::Validation(
                "ffprobe JSON bevat geen geldige videostream-afmetingen".to_string(),
            ));
        }

        Ok(MediaProbeMetadata {
            duration_seconds,
            width,
            height,
            video_codec,
            audio_codec,
            sample_rate_hz,
        })
    }

    /// Executes `ffprobe` on `input_video` and parses its JSON stream/format output.
    pub fn probe_media_file(
        ffprobe_bin: &Path,
        input_video: &Path,
    ) -> Result<MediaProbeMetadata, KeryxError> {
        let args = Self::build_ffprobe_json_args(input_video);
        let output = std::process::Command::new(ffprobe_bin)
            .args(&args)
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(KeryxError::Validation(format!(
                "ffprobe uitvoering mislukt: {stderr}"
            )));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        Self::parse_ffprobe_json(&stdout)
    }

    /// Builds FFmpeg CLI arguments to extract a single full-frame PNG at `playhead_sec`.
    pub fn build_video_frame_extract_args(
        input_video: &Path,
        playhead_sec: f64,
        output_png: &Path,
    ) -> Vec<String> {
        let clamped_sec = if playhead_sec.is_finite() {
            playhead_sec.max(0.0)
        } else {
            0.0
        };
        vec![
            "-y".to_string(),
            "-ss".to_string(),
            format!("{clamped_sec:.2}"),
            "-i".to_string(),
            input_video.to_string_lossy().to_string(),
            "-frames:v".to_string(),
            "1".to_string(),
            output_png.to_string_lossy().to_string(),
        ]
    }

    /// Executes single-frame PNG extraction at `playhead_sec` via `ffmpeg`.
    pub fn execute_video_frame_extract(
        ffmpeg_bin: &Path,
        input_video: &Path,
        playhead_sec: f64,
        output_png: &Path,
    ) -> Result<(), KeryxError> {
        if !playhead_sec.is_finite() || playhead_sec < 0.0 {
            return Err(KeryxError::Validation(format!(
                "Ongeldige playhead-positie ({playhead_sec}) voor frame-extractie"
            )));
        }
        let args = Self::build_video_frame_extract_args(input_video, playhead_sec, output_png);
        let output = std::process::Command::new(ffmpeg_bin)
            .args(&args)
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(KeryxError::Validation(format!(
                "ffmpeg frame-extractie mislukt: {stderr}"
            )));
        }
        Ok(())
    }

    /// Builds FFmpeg CLI arguments for extracting a 9:16 composite Short preview frame at the midpoint of `[start_sec, end_sec]`.
    pub fn build_short_midpoint_preview_args(
        input_video: &Path,
        filter_complex: &str,
        start_sec: f64,
        end_sec: f64,
        output_png: &Path,
    ) -> Result<Vec<String>, KeryxError> {
        if !start_sec.is_finite() || !end_sec.is_finite() || start_sec < 0.0 || end_sec <= start_sec
        {
            return Err(KeryxError::Validation(format!(
                "Ongeldig Short-tijdsbereik [{start_sec:.2}..{end_sec:.2}] voor preview-frame"
            )));
        }

        let midpoint_sec = start_sec + (end_sec - start_sec) * 0.5;
        Ok(ProcessFfmpegRunner::build_short_preview_frame_args(
            input_video,
            filter_complex,
            midpoint_sec,
            output_png,
        ))
    }

    /// Executes 9:16 composite Short preview frame extraction at the midpoint of `[start_sec, end_sec]`.
    pub fn execute_short_midpoint_preview(
        ffmpeg_bin: &Path,
        input_video: &Path,
        filter_complex: &str,
        start_sec: f64,
        end_sec: f64,
        output_png: &Path,
    ) -> Result<(), KeryxError> {
        let args = Self::build_short_midpoint_preview_args(
            input_video,
            filter_complex,
            start_sec,
            end_sec,
            output_png,
        )?;
        let output = std::process::Command::new(ffmpeg_bin)
            .args(&args)
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(KeryxError::Validation(format!(
                "ffmpeg Short preview-extractie mislukt: {stderr}"
            )));
        }
        Ok(())
    }
}
