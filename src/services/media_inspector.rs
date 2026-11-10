//! Live Media Inspector (`ffprobe` JSON parser), Waveform & Frame Preview Extractor (`ffmpeg`).
//!
//! Grounded in `SPEC-001` (`TC-KRX-030`, `TC-KRX-032`) and `GL-1015`.

use crate::config::TimeScales;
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

/// Deterministic media inspector, waveform analyzer, and frame preview CLI builder.
pub struct MediaInspector;

impl MediaInspector {
    /// Builds CLI arguments for `ffprobe -v quiet -print_format json -show_format -show_streams <input>`.
    pub fn build_ffprobe_json_args(input_video: &Path) -> Vec<String> {
        let p = input_video.to_string_lossy().into_owned();
        vec![
            "-v".into(),
            "quiet".into(),
            "-print_format".into(),
            "json".into(),
            "-show_format".into(),
            "-show_streams".into(),
            p,
        ]
    }

    fn extract_duration(raw: &RawFfprobeOutput) -> f64 {
        raw.format
            .as_ref()
            .and_then(|f| f.duration.as_deref())
            .and_then(|d| d.trim().parse::<f64>().ok())
            .filter(|&d| d.is_finite() && d > 0.0)
            .or_else(|| {
                raw.streams.iter().find_map(|s| {
                    s.duration
                        .as_deref()
                        .and_then(|d| d.trim().parse::<f64>().ok())
                        .filter(|&d| d.is_finite() && d > 0.0)
                })
            })
            .unwrap_or(0.0)
    }

    /// Parses `ffprobe` JSON stdout into a validated [`MediaProbeMetadata`].
    pub fn parse_ffprobe_json(json_str: &str) -> Result<MediaProbeMetadata, KeryxError> {
        let raw: RawFfprobeOutput = serde_json::from_str(json_str)?;
        let duration_seconds = Self::extract_duration(&raw);
        let (mut width, mut height, mut sample_rate_hz) = (0, 0, 0);
        let (mut video_codec, mut audio_codec) = (String::new(), String::new());

        for stream in raw.streams {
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
        if duration_seconds <= 0.0 {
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
        let out = ProcessFfmpegRunner::run_checked_media_command(
            ffprobe_bin,
            input_video,
            &args,
            "ffprobe",
        )?;
        Self::parse_ffprobe_json(&String::from_utf8_lossy(&out.stdout))
    }

    /// Probes the duration in seconds of an audio or video file via `ffprobe`.
    pub fn probe_duration_seconds(
        ffprobe_bin: &Path,
        input_media: &Path,
    ) -> Result<f64, KeryxError> {
        let args = Self::build_ffprobe_json_args(input_media);
        let out = ProcessFfmpegRunner::run_checked_media_command(
            ffprobe_bin,
            input_media,
            &args,
            "ffprobe",
        )?;
        let raw: RawFfprobeOutput = serde_json::from_slice(&out.stdout)?;
        let d = Self::extract_duration(&raw);
        (d > 0.0)
            .then_some(d)
            .ok_or_else(|| KeryxError::Validation("Geen geldige mediaduur".to_string()))
    }

    /// Builds FFmpeg CLI arguments to extract a single full-frame PNG at `playhead_sec`.
    pub fn build_video_frame_extract_args(
        input_video: &Path,
        playhead_sec: f64,
        output_png: &Path,
    ) -> Vec<String> {
        let ts = format!(
            "{:.2}",
            if playhead_sec.is_finite() {
                playhead_sec.max(0.0)
            } else {
                0.0
            }
        );
        vec![
            "-y".into(),
            "-ss".into(),
            ts,
            "-i".into(),
            input_video.to_string_lossy().into_owned(),
            "-frames:v".into(),
            "1".into(),
            output_png.to_string_lossy().into_owned(),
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
        ProcessFfmpegRunner::run_checked_media_command(
            ffmpeg_bin,
            input_video,
            &args,
            "ffmpeg frame-extractie",
        )?;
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
        ProcessFfmpegRunner::run_checked_media_command(
            ffmpeg_bin,
            input_video,
            &args,
            "ffmpeg Short preview",
        )?;
        Ok(())
    }

    /// Computes a normalized waveform bar profile (`[0.05..=0.95]`) from raw 16-bit little-endian PCM bytes.
    pub fn compute_waveform_from_pcm_s16le(pcm_bytes: &[u8], num_bars: usize) -> Vec<f32> {
        let bars_count = num_bars.max(1);
        let (min_bar, max_bar) = (
            TimeScales::waveform_min_bar(),
            TimeScales::waveform_max_bar(),
        );
        let sample_count = pcm_bytes.len() / 2;
        if sample_count == 0 {
            return vec![min_bar; bars_count];
        }
        let chunk_samples = (sample_count / bars_count).max(1);
        let rms_buckets: Vec<f32> = (0..bars_count)
            .map(|bar_idx| {
                let start_s = (bar_idx * chunk_samples).min(sample_count.saturating_sub(1));
                let end_s = ((bar_idx + 1) * chunk_samples)
                    .min(sample_count)
                    .max(start_s + 1);
                let sum_sq: f64 = (start_s..end_s)
                    .map(|s| {
                        let v = i16::from_le_bytes([pcm_bytes[s * 2], pcm_bytes[s * 2 + 1]]) as f64;
                        v * v
                    })
                    .sum();
                (sum_sq / ((end_s - start_s) as f64)).sqrt() as f32
            })
            .collect();
        let peak = rms_buckets.iter().copied().fold(1.0_f32, f32::max);
        let span = max_bar - min_bar;
        rms_buckets
            .into_iter()
            .map(|r| (min_bar + (r / peak) * span).clamp(min_bar, max_bar))
            .collect()
    }

    /// Extracts a normalized audio waveform profile from `input_media` via low-rate mono PCM `ffmpeg` pipe.
    pub fn extract_audio_waveform(
        ffmpeg_bin: &Path,
        input_media: &Path,
        num_bars: usize,
    ) -> Result<Vec<f32>, KeryxError> {
        let sr = TimeScales::waveform_sample_rate_hz().to_string();
        let p = input_media.to_string_lossy();
        let args: Vec<String> = [
            "-v", "error", "-i", &p, "-vn", "-ac", "1", "-ar", &sr, "-f", "s16le", "-",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let out = ProcessFfmpegRunner::run_checked_media_command(
            ffmpeg_bin,
            input_media,
            &args,
            "ffmpeg golfvorm",
        )?;
        Ok(Self::compute_waveform_from_pcm_s16le(&out.stdout, num_bars))
    }

    /// Decodes an extracted PNG/JPEG frame from disk into `(width, height, rgba8_bytes)` for `egui::TextureHandle`.
    pub fn decode_image_rgba(image_path: &Path) -> Result<(u32, u32, Vec<u8>), KeryxError> {
        let dyn_img = image::open(image_path).map_err(|e| {
            KeryxError::Validation(format!(
                "Kan videoframe-afbeelding niet decoderen ({}): {e}",
                image_path.display()
            ))
        })?;
        let rgba = dyn_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        Ok((w, h, rgba.into_raw()))
    }
}
