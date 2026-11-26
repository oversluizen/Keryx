//! Pure-Rust 16-bit PCM Two-Zone Audio Scanner & DSP Restoration Engine (`WP-WASM / TC-KRX-047`).
//!
//! Executes two-zone loudness step detection (`ClosedMic` vs `OpenMic`), fixed linear gain,
//! 0.4s cosine crossfades, and pastoral redaction (`SpliceCut` & `MuteAudio`) directly on
//! in-memory `.wav` buffers via `hound`, working identically on native Windows and `wasm32`.
//!
//! Grounded in `SPEC-001` §9 (`REQ-KRX-047-02`) and `GL-1015`.

use crate::config::{AudioRestorationConfig, TimeScales, WhisperConfig};
use crate::domain::{AudioZoneDetector, AudioZoneKind, RedactionPlan, RedactionSegment};
use crate::error::KeryxError;
use crate::services::http_transport::{HttpBody, HttpMethod, HttpRequest, HttpTransport};
use crate::services::{AudioZoneScanReport, WhisperTranscript, WhisperTranscriptService};
use std::io::Cursor;

impl WhisperTranscriptService {
    /// Transcribes 16-bit PCM `.wav` bytes via Optie A local `whisper-server` (`POST <server_url>/inference`, `multipart/form-data`) (`REQ-KRX-047-01`).
    pub fn transcribe_via_server(
        transport: &dyn HttpTransport,
        server_url: &str,
        wav_bytes: &[u8],
        config: &WhisperConfig,
    ) -> Result<WhisperTranscript, KeryxError> {
        if wav_bytes.is_empty() {
            return Err(KeryxError::Validation(
                "WAV-audiobuffer voor whisper-server is leeg".to_string(),
            ));
        }
        let boundary = "----KeryxWhisperBoundary987654321";
        let mut body = Vec::with_capacity(wav_bytes.len() + 512);
        for (name, val) in [
            ("response_format", "verbose_json"),
            ("temperature", "0.0"),
            ("language", config.language.as_str()),
        ] {
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{val}\r\n"
                )
                .as_bytes(),
            );
        }
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"sermon_16k.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(wav_bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let url = format!("{}/inference", server_url.trim_end_matches('/'));
        let req = HttpRequest {
            method: HttpMethod::Post,
            url,
            headers: vec![(
                "Content-Type".to_string(),
                format!("multipart/form-data; boundary={boundary}"),
            )],
            body: HttpBody::Bytes(body),
        };
        let resp = transport.send(&req).map_err(|e| {
            KeryxError::Validation(format!(
                "Lokale whisper-server ({server_url}) niet bereikbaar: {e}"
            ))
        })?;
        if !resp.is_success() {
            return Err(KeryxError::Validation(format!(
                "whisper-server HTTP {}: {}",
                resp.status, resp.body
            )));
        }
        Self::parse_transcript_json(&resp.body)
    }
}

/// Result of pure-Rust in-memory PCM two-zone scanning, restoration, and pastoral redaction (`REQ-KRX-047-02`).
#[derive(Debug, Clone, PartialEq)]
pub struct PcmDspReport {
    /// Detected two-zone loudness scan report (`ClosedMic`, `OpenMic`, `zone_split_sec`).
    pub scan: AudioZoneScanReport,
    /// Net duration in seconds of the restored audio after splicing out `SpliceCut` intervals.
    pub net_duration_sec: f64,
    /// Restored 16-bit PCM `.wav` bytes ready for in-app playback or download.
    pub restored_wav_bytes: Vec<u8>,
}

/// Stateless pure-Rust PCM audio zone scanner and two-zone DSP restoration processor.
pub struct PcmDspEngine;

impl PcmDspEngine {
    /// Scans an in-memory 16-bit PCM `.wav` buffer over `[in_point_sec, out_point_sec]`, detects
    /// `ClosedMic` / `OpenMic` zones, applies fixed linear gain + cosine crossfade + `MuteAudio` / `SpliceCut`
    /// redactions, and encodes the restored `.wav` buffer via `hound` (`0% dynaudnorm`).
    pub fn scan_and_restore_pcm_wav_bytes(
        wav_bytes: &[u8],
        in_point_sec: f64,
        out_point_sec: f64,
        redactions: &[RedactionSegment],
        config: &AudioRestorationConfig,
    ) -> Result<PcmDspReport, KeryxError> {
        if !in_point_sec.is_finite()
            || !out_point_sec.is_finite()
            || in_point_sec < 0.0
            || out_point_sec <= in_point_sec
        {
            return Err(KeryxError::Validation(format!(
                "Ongeldige PCM-audiogrenzen [{in_point_sec:.2}..{out_point_sec:.2}]"
            )));
        }
        let plan = RedactionPlan::new(in_point_sec, out_point_sec, redactions.to_vec())?;

        let mut reader = hound::WavReader::new(Cursor::new(wav_bytes)).map_err(|e| {
            KeryxError::AudioProcessing(format!("Hound PCM WAV-headerfout: {e}"))
        })?;
        let spec = reader.spec();
        let channels = (spec.channels.max(1)) as usize;
        let sr = (spec.sample_rate.max(1)) as usize;
        let raw_samples: Vec<i16> = reader
            .samples::<i16>()
            .collect::<Result<Vec<i16>, _>>()
            .map_err(|e| KeryxError::AudioProcessing(format!("Hound PCM-samplefout: {e}")))?;

        let total_frames = raw_samples.len() / channels;
        if total_frames == 0 {
            return Err(KeryxError::AudioProcessing(
                "WAV-buffer bevat 0 audioframes".to_string(),
            ));
        }

        let start_frame = ((in_point_sec * (sr as f64)).round() as usize).min(total_frames);
        let end_frame = ((out_point_sec * (sr as f64)).round() as usize)
            .min(total_frames)
            .max(start_frame + 1);

        let dbfs_scale = TimeScales::dbfs_reference_scale();
        let dbfs_floor = TimeScales::dbfs_floor();
        let max_amp = TimeScales::pcm_i16_max_amplitude();

        let mut series = Vec::new();
        let mut frame_cursor = start_frame;
        while frame_cursor < end_frame {
            let win_end = (frame_cursor + sr).min(end_frame);
            let count = (win_end - frame_cursor) * channels;
            let sum_sq: f64 = raw_samples[frame_cursor * channels..win_end * channels]
                .iter()
                .map(|&s| {
                    let norm = (s as f64) / max_amp;
                    norm * norm
                })
                .sum();
            let rms = (sum_sq / (count.max(1) as f64)).sqrt();
            let db = if rms > 0.0 {
                (dbfs_scale * rms.log10()).max(dbfs_floor)
            } else {
                dbfs_floor
            };
            let t_sec = (frame_cursor as f64) / (sr as f64);
            series.push((t_sec, db));
            frame_cursor = win_end;
        }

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

        let db_base = TimeScales::decibel_base();
        let gain_closed = db_base.powf((config.target_lufs - closed_lufs) / dbfs_scale);
        let gain_open = db_base.powf((config.target_lufs - open_lufs) / dbfs_scale);
        let half_xfade = config.crossfade_duration_seconds.max(0.0) * 0.5;
        let muted = plan.muted_intervals();
        let kept = plan.kept_intervals();

        let mut out_cursor = Cursor::new(Vec::with_capacity(wav_bytes.len()));
        let mut out_frames: usize = 0;
        {
            let mut writer = hound::WavWriter::new(&mut out_cursor, spec).map_err(|e| {
                KeryxError::AudioProcessing(format!("Hound WAV-writerfout: {e}"))
            })?;

            for (k_start, k_end) in kept {
                let f_start = ((k_start * (sr as f64)).round() as usize).min(total_frames);
                let f_end = ((k_end * (sr as f64)).round() as usize).min(total_frames);
                for f_idx in f_start..f_end {
                    let t = (f_idx as f64) / (sr as f64);
                    let is_muted = muted.iter().any(|&(ms, me)| t >= ms && t <= me);
                    let gain = if is_muted {
                        0.0
                    } else if zones.len() <= 1 || t >= split_sec + half_xfade {
                        gain_open
                    } else if t <= split_sec - half_xfade || half_xfade <= 0.0 {
                        gain_closed
                    } else {
                        let phase = (t - (split_sec - half_xfade)) / (2.0 * half_xfade);
                        let w_open = 0.5 * (1.0 - (std::f64::consts::PI * phase).cos());
                        gain_closed * (1.0 - w_open) + gain_open * w_open
                    };

                    for ch in 0..channels {
                        let raw_s = raw_samples[f_idx * channels + ch] as f64;
                        let out_s = (raw_s * gain)
                            .round()
                            .clamp(i16::MIN as f64, i16::MAX as f64)
                            as i16;
                        writer.write_sample(out_s).map_err(|e| {
                            KeryxError::AudioProcessing(format!("Hound sample-write fout: {e}"))
                        })?;
                    }
                    out_frames += 1;
                }
            }
            writer.finalize().map_err(|e| {
                KeryxError::AudioProcessing(format!("Hound WAV-finalize fout: {e}"))
            })?;
        }

        let net_duration_sec = (out_frames as f64) / (sr as f64);
        Ok(PcmDspReport {
            scan: AudioZoneScanReport {
                zones,
                zone_split_sec: split_sec,
                closed_mic_lufs: closed_lufs,
                open_mic_lufs: open_lufs,
            },
            net_duration_sec,
            restored_wav_bytes: out_cursor.into_inner(),
        })
    }
}
