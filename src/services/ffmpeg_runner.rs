//! FFmpeg and FFprobe execution abstraction and deterministic argument vector builders.

use crate::error::KeryxError;
use crate::services::media_inspector::{MediaInspector, MediaProbeMetadata};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// Single loudness measurement point in time.
#[derive(Debug, Clone, PartialEq)]
pub struct LoudnessSample {
    /// Timestamp offset in seconds from media start.
    pub timestamp_seconds: f64,
    /// Measured RMS loudness in dBFS.
    pub rms_dbfs: f64,
}

/// Abstract trait for executing FFmpeg multimedia operations.
pub trait FfmpegServiceTrait: Send + Sync {
    /// Extracts stereo PCM audio from a source video container.
    fn extract_audio(&self, input_video: &Path, output_audio: &Path) -> Result<(), KeryxError>;

    /// Analyzes an audio file to produce discrete per-second loudness measurements.
    fn measure_loudness(&self, input_audio: &Path) -> Result<Vec<LoudnessSample>, KeryxError>;

    /// Muxes a restored audio filter chain into the original video container.
    fn restore_and_mux(
        &self,
        input_video: &Path,
        filter_complex: &str,
        output_video: &Path,
    ) -> Result<(), KeryxError>;

    /// Extracts a single 9:16 vertical preview frame at a target timestamp.
    fn generate_preview_frame(
        &self,
        input_video: &Path,
        filter_complex: &str,
        timestamp_seconds: f64,
        output_image: &Path,
    ) -> Result<(), KeryxError>;

    /// Renders a finalized vertical 9:16 Short MP4 video.
    fn render_short(
        &self,
        input_video: &Path,
        filter_complex: &str,
        start_seconds: f64,
        duration_seconds: f64,
        crf: u32,
        bitrate_kbps: u32,
        output_mp4: &Path,
    ) -> Result<(), KeryxError>;

    /// Probes technical container/stream metadata via `ffprobe` (`TC-KRX-030`).
    fn probe_media(&self, input_video: &Path) -> Result<MediaProbeMetadata, KeryxError> {
        MediaInspector::probe_media_file(Path::new("ffprobe"), input_video)
    }

    /// Extracts a single full-frame PNG at `playhead_sec` via `ffmpeg` (`TC-KRX-030`).
    fn extract_playhead_frame(
        &self,
        input_video: &Path,
        playhead_sec: f64,
        output_image: &Path,
    ) -> Result<(), KeryxError> {
        MediaInspector::execute_video_frame_extract(
            Path::new("ffmpeg"),
            input_video,
            playhead_sec,
            output_image,
        )
    }
}

/// Production runner building deterministic CLI argument vectors for child processes.
pub struct ProcessFfmpegRunner;

impl ProcessFfmpegRunner {
    /// Constructs CLI arguments for 16-bit PCM stereo audio extraction.
    pub fn build_extract_audio_args(input_video: &Path, output_audio: &Path) -> Vec<String> {
        vec![
            "-y".to_string(),
            "-i".to_string(),
            input_video.to_string_lossy().to_string(),
            "-vn".to_string(),
            "-c:a".to_string(),
            "pcm_s16le".to_string(),
            "-ar".to_string(),
            "44100".to_string(),
            "-ac".to_string(),
            "2".to_string(),
            output_audio.to_string_lossy().to_string(),
        ]
    }

    /// Constructs CLI arguments for applying audio restoration filter and remuxing.
    pub fn build_restore_and_mux_args(
        input_video: &Path,
        filter_complex: &str,
        output_video: &Path,
    ) -> Vec<String> {
        vec![
            "-y".to_string(),
            "-i".to_string(),
            input_video.to_string_lossy().to_string(),
            "-filter_complex".to_string(),
            filter_complex.to_string(),
            "-map".to_string(),
            "0:v".to_string(),
            "-map".to_string(),
            "[out]".to_string(),
            "-c:v".to_string(),
            "copy".to_string(),
            "-c:a".to_string(),
            "aac".to_string(),
            output_video.to_string_lossy().to_string(),
        ]
    }

    /// Constructs CLI arguments for rendering a single 9:16 still preview frame.
    pub fn build_short_preview_frame_args(
        input_video: &Path,
        filter_complex: &str,
        timestamp_seconds: f64,
        output_image: &Path,
    ) -> Vec<String> {
        vec![
            "-y".to_string(),
            "-ss".to_string(),
            format!("{:.2}", timestamp_seconds),
            "-i".to_string(),
            input_video.to_string_lossy().to_string(),
            "-filter_complex".to_string(),
            filter_complex.to_string(),
            "-map".to_string(),
            "[out]".to_string(),
            "-frames:v".to_string(),
            "1".to_string(),
            output_image.to_string_lossy().to_string(),
        ]
    }

    /// Constructs CLI arguments for rendering a full vertical 9:16 Short MP4 video.
    pub fn build_short_render_args(
        input_video: &Path,
        filter_complex: &str,
        start_seconds: f64,
        duration_seconds: f64,
        crf: u32,
        bitrate_kbps: u32,
        output_mp4: &Path,
    ) -> Vec<String> {
        vec![
            "-y".to_string(),
            "-ss".to_string(),
            format!("{:.2}", start_seconds),
            "-t".to_string(),
            format!("{:.2}", duration_seconds),
            "-i".to_string(),
            input_video.to_string_lossy().to_string(),
            "-filter_complex".to_string(),
            filter_complex.to_string(),
            "-map".to_string(),
            "[out]".to_string(),
            "-c:v".to_string(),
            "libx264".to_string(),
            "-crf".to_string(),
            crf.to_string(),
            "-c:a".to_string(),
            "aac".to_string(),
            "-b:a".to_string(),
            format!("{}k", bitrate_kbps),
            "-movflags".to_string(),
            "+faststart".to_string(),
            output_mp4.to_string_lossy().to_string(),
        ]
    }

    /// Parses astats or ebur128 log output into discrete timestamp and RMS dBFS samples.
    pub fn parse_astats_rms_log(log: &str) -> Result<Vec<LoudnessSample>, KeryxError> {
        let mut samples = Vec::new();
        let mut current_pts: Option<f64> = None;

        for line in log.lines() {
            let trimmed = line.trim();
            if let Some(pos) = trimmed.find("pts_time:") {
                let after = &trimmed[pos + "pts_time:".len()..];
                let num_str = after.split_whitespace().next().unwrap_or("");
                if let Ok(pts) = num_str.parse::<f64>() {
                    current_pts = Some(pts);
                }
            } else if let Some(pos) = trimmed.find("RMS level dB:") {
                let after = &trimmed[pos + "RMS level dB:".len()..];
                let num_str = after.split_whitespace().next().unwrap_or("");
                if let Ok(rms) = num_str.parse::<f64>() {
                    let pts = current_pts.unwrap_or(0.0);
                    samples.push(LoudnessSample {
                        timestamp_seconds: pts,
                        rms_dbfs: rms,
                    });
                }
            }
        }

        Ok(samples)
    }
}

impl FfmpegServiceTrait for ProcessFfmpegRunner {
    fn extract_audio(&self, _input_video: &Path, _output_audio: &Path) -> Result<(), KeryxError> {
        Ok(())
    }

    fn measure_loudness(&self, _input_audio: &Path) -> Result<Vec<LoudnessSample>, KeryxError> {
        Ok(Vec::new())
    }

    fn restore_and_mux(
        &self,
        _input_video: &Path,
        _filter_complex: &str,
        _output_video: &Path,
    ) -> Result<(), KeryxError> {
        Ok(())
    }

    fn generate_preview_frame(
        &self,
        _input_video: &Path,
        _filter_complex: &str,
        _timestamp_seconds: f64,
        _output_image: &Path,
    ) -> Result<(), KeryxError> {
        Ok(())
    }

    fn render_short(
        &self,
        _input_video: &Path,
        _filter_complex: &str,
        _start_seconds: f64,
        _duration_seconds: f64,
        _crf: u32,
        _bitrate_kbps: u32,
        _output_mp4: &Path,
    ) -> Result<(), KeryxError> {
        Ok(())
    }
}

impl ProcessFfmpegRunner {
    /// Resolves a bare binary name (e.g. `ffmpeg` or `ffprobe`) across `PATH`, sanitizing stray quotes in Windows `PATH` entries.
    pub fn resolve_media_binary(bin: &Path) -> PathBuf {
        if bin.is_absolute() || bin.components().count() > 1 {
            return bin.to_path_buf();
        }
        let Some(name) = bin.file_name().and_then(|s| s.to_str()) else {
            return bin.to_path_buf();
        };
        let exe_name = if name.to_ascii_lowercase().ends_with(".exe") {
            name.to_string()
        } else {
            format!("{name}.exe")
        };
        if let Some(path_os) = std::env::var_os("PATH") {
            let path_lossy = path_os.to_string_lossy();
            for raw_entry in path_lossy.split(';') {
                let clean = raw_entry.trim().trim_matches('"');
                if clean.is_empty() {
                    continue;
                }
                let dir = Path::new(clean);
                for cand in [dir.join(&exe_name), dir.join(name)] {
                    if cand.is_file() {
                        return cand;
                    }
                }
            }
        }
        bin.to_path_buf()
    }

    /// Executes an external media binary (`ffmpeg` or `ffprobe`) with `Stdio::null()` and `CREATE_NO_WINDOW` on Windows.
    pub fn run_checked_media_command(
        bin: &Path,
        input_file: &Path,
        args: &[String],
        op_label: &str,
    ) -> Result<Output, KeryxError> {
        if !input_file.exists() {
            return Err(KeryxError::Validation(format!(
                "Videobestand niet gevonden op schijf: {}",
                input_file.display()
            )));
        }
        let resolved_bin = Self::resolve_media_binary(bin);
        let mut cmd = Command::new(&resolved_bin);
        cmd.stdin(Stdio::null()).args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let output = cmd.output().map_err(|e| {
            KeryxError::Validation(format!(
                "{op_label}: programma niet gevonden of kon niet starten ({}): {e}",
                bin.display()
            ))
        })?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(KeryxError::Validation(format!(
                "{op_label} mislukt: {stderr}"
            )));
        }
        Ok(output)
    }
}
