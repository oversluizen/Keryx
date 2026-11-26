//! In-app 10s A/B audio preview player (`rodio`) and WAV PCM RMS inspector (`hound`) (`TC-KRX-038`).
//!
//! Grounded in `SPEC-001` §3.1 & §6 (`REQ-KRX-038-02`, `REQ-KRX-038-03`) and `GL-1015`.

use crate::config::{AudioRestorationConfig, TimeScales};
use crate::domain::{AudioZone, AudioZoneDetector, AudioZoneKind};
use crate::error::KeryxError;
use crate::services::audio_restoration_worker::AudioRestorationWorker;
use crate::services::ProcessFfmpegRunner;
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
#[cfg(not(target_arch = "wasm32"))]
use std::io::BufReader;
use std::path::{Path, PathBuf};

/// Output of the 10-second A/B audio preview generator around `zone_split_sec`.
#[derive(Debug, Clone, PartialEq)]
pub struct AbPreviewReport {
    /// Path to Preview A (`_preview_a_raw.wav` — unprocessed audio around the zone transition).
    pub preview_a_raw_wav: PathBuf,
    /// Path to Preview B (`_preview_b_restored.wav` — two-zone fixed-gain + cosine-crossfade restored audio).
    pub preview_b_restored_wav: PathBuf,
    /// Generated FFmpeg complex audio filter string (`0% dynaudnorm`).
    pub filter_complex: String,
}

/// Headless-safe `rodio` in-app audio preview player for 10s A/B comparison (`REQ-KRX-038-03`).
#[cfg(not(target_arch = "wasm32"))]
pub struct AudioPreviewPlayer {
    stream: Option<(rodio::OutputStream, rodio::OutputStreamHandle)>,
    sink: Option<rodio::Sink>,
}

/// WebAssembly-compatible in-app audio preview player handle (`REQ-KRX-047-04`).
#[cfg(target_arch = "wasm32")]
pub struct AudioPreviewPlayer;

impl Default for AudioPreviewPlayer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl AudioPreviewPlayer {
    /// Creates an idle `AudioPreviewPlayer` without opening an audio device until requested.
    pub fn new() -> Self {
        Self {
            stream: None,
            sink: None,
        }
    }

    /// Plays the `.wav` file at `wav_path`, stopping any currently active preview playback.
    /// Returns a Dutch status string (and degrades gracefully on headless CI machines without an audio device).
    pub fn play_wav(&mut self, wav_path: &Path, label: &str) -> String {
        self.stop();
        if !wav_path.is_file() {
            return format!(
                "Fout: Audio-previewbestand niet gevonden ({})",
                wav_path.display()
            );
        }
        if self.stream.is_none() {
            self.stream = rodio::OutputStream::try_default().ok();
        }
        let Some((_, ref handle)) = self.stream else {
            return format!(
                "{label} gereed op schijf ({}) — geen fysiek audio-uitvoerapparaat gedetecteerd",
                wav_path.display()
            );
        };
        let Ok(file) = File::open(wav_path) else {
            return format!(
                "Fout: Kan audio-preview niet openen ({})",
                wav_path.display()
            );
        };
        let Ok(decoder) = rodio::Decoder::new(BufReader::new(file)) else {
            return format!(
                "Fout: Kan WAV-stream niet decoderen ({})",
                wav_path.display()
            );
        };
        let Ok(sink) = rodio::Sink::try_new(handle) else {
            return format!("{label} gereed ({})", wav_path.display());
        };
        sink.append(decoder);
        sink.play();
        self.sink = Some(sink);
        format!("Speelt nu af: {label}")
    }

    /// Stops any active in-app audio preview playback.
    pub fn stop(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.stop();
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl AudioPreviewPlayer {
    /// Creates an idle `AudioPreviewPlayer` on `wasm32`.
    pub fn new() -> Self {
        Self
    }

    /// Returns a status message on `wasm32`.
    pub fn play_wav(&mut self, wav_path: &Path, label: &str) -> String {
        format!("{label} gereed ({})", wav_path.display())
    }

    /// Stops audio preview playback on `wasm32`.
    pub fn stop(&mut self) {}
}

impl AudioRestorationWorker {
    pub(crate) fn build_two_zones_for_window(
        win_start: f64,
        win_end: f64,
        split_sec: f64,
        closed_lufs: f64,
        open_lufs: f64,
        target_lufs: f64,
    ) -> Vec<AudioZone> {
        let local_dur = (win_end - win_start).max(0.5);
        let local_split = (split_sec - win_start).clamp(0.0, local_dur);
        if local_split <= 0.5 || (local_dur - local_split) <= 0.5 {
            vec![AudioZone {
                kind: AudioZoneKind::OpenMic,
                start_seconds: 0.0,
                end_seconds: local_dur,
                average_lufs: open_lufs,
                target_gain_db: target_lufs - open_lufs,
            }]
        } else {
            vec![
                AudioZone {
                    kind: AudioZoneKind::ClosedMic,
                    start_seconds: 0.0,
                    end_seconds: local_split,
                    average_lufs: closed_lufs,
                    target_gain_db: target_lufs - closed_lufs,
                },
                AudioZone {
                    kind: AudioZoneKind::OpenMic,
                    start_seconds: local_split,
                    end_seconds: local_dur,
                    average_lufs: open_lufs,
                    target_gain_db: target_lufs - open_lufs,
                },
            ]
        }
    }

    /// Generates 10s A/B preview `.wav` files (`_preview_a_raw.wav` and `_preview_b_restored.wav`) around `zone_split_sec`.
    pub fn generate_ab_preview_wavs(
        ffmpeg_bin: &Path,
        input_video: &Path,
        video_id: &str,
        in_point_sec: f64,
        out_point_sec: f64,
        zone_split_sec: f64,
        closed_mic_lufs: f64,
        open_mic_lufs: f64,
        config: &AudioRestorationConfig,
        out_dir: &Path,
    ) -> Result<AbPreviewReport, KeryxError> {
        Self::validate_bounds(in_point_sec, out_point_sec)?;
        fs::create_dir_all(out_dir)?;
        let half = TimeScales::ab_preview_half_window_sec();
        let center = zone_split_sec.clamp(in_point_sec, out_point_sec);
        let win_start = (center - half).max(in_point_sec);
        let win_end = (center + half).min(out_point_sec).max(win_start + 1.0);
        let win_dur = win_end - win_start;

        let raw_wav = out_dir.join(format!("{video_id}_preview_a_raw.wav"));
        let rest_wav = out_dir.join(format!("{video_id}_preview_b_restored.wav"));

        let raw_args = vec![
            "-y".into(),
            "-ss".into(),
            format!("{win_start:.2}"),
            "-t".into(),
            format!("{win_dur:.2}"),
            "-i".into(),
            input_video.to_string_lossy().into_owned(),
            "-vn".into(),
            "-c:a".into(),
            "pcm_s16le".into(),
            raw_wav.to_string_lossy().into_owned(),
        ];
        ProcessFfmpegRunner::run_checked_media_command(
            ffmpeg_bin,
            input_video,
            &raw_args,
            "ffmpeg 10s preview A (origineel)",
        )?;

        let local_zones = Self::build_two_zones_for_window(
            win_start,
            win_end,
            center,
            closed_mic_lufs,
            open_mic_lufs,
            config.target_lufs,
        );
        let filter_complex = AudioZoneDetector::build_ffmpeg_audio_filter(&local_zones, config);
        let rest_args = vec![
            "-y".into(),
            "-ss".into(),
            format!("{win_start:.2}"),
            "-t".into(),
            format!("{win_dur:.2}"),
            "-i".into(),
            input_video.to_string_lossy().into_owned(),
            "-filter_complex".into(),
            filter_complex.clone(),
            "-map".into(),
            "[out]".into(),
            "-c:a".into(),
            "pcm_s16le".into(),
            rest_wav.to_string_lossy().into_owned(),
        ];
        ProcessFfmpegRunner::run_checked_media_command(
            ffmpeg_bin,
            input_video,
            &rest_args,
            "ffmpeg 10s preview B (twee-zone hersteld)",
        )?;

        Ok(AbPreviewReport {
            preview_a_raw_wav: raw_wav,
            preview_b_restored_wav: rest_wav,
            filter_complex,
        })
    }

    /// Computes the RMS amplitude of either the first half (`first_half == true`) or second half of a 16-bit PCM `.wav` file via `hound`.
    pub fn compute_wav_half_rms(wav_path: &Path, first_half: bool) -> Result<f64, KeryxError> {
        let mut reader = hound::WavReader::open(wav_path).map_err(|e| {
            KeryxError::AudioProcessing(format!("Hound WAV-leesfout ({}): {e}", wav_path.display()))
        })?;
        let samples: Vec<i16> = reader
            .samples::<i16>()
            .collect::<Result<Vec<i16>, _>>()
            .map_err(|e| KeryxError::AudioProcessing(format!("Hound PCM-samplefout: {e}")))?;
        if samples.is_empty() {
            return Err(KeryxError::AudioProcessing(
                "WAV-bestand bevat 0 PCM-samples".to_string(),
            ));
        }
        let mid = (samples.len() / 2).max(1);
        let slice = if first_half {
            &samples[..mid]
        } else {
            &samples[mid..]
        };
        let sum_sq: f64 = slice.iter().map(|&s| (s as f64) * (s as f64)).sum();
        Ok((sum_sq / (slice.len() as f64)).sqrt())
    }
}
