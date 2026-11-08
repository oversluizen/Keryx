//! Audio zone detection, gain calculation, and FFmpeg filtergraph generation.

use crate::config::AudioRestorationConfig;

/// Classification of acoustic capture conditions in church recordings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioZoneKind {
    /// Closed pulpit microphone with low level hall bleed.
    ClosedMic,
    /// Open active microphone in normal speaking operation.
    OpenMic,
}

/// Bounded time interval with homogenous acoustic properties and restoration plan.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioZone {
    /// Acoustic zone classification.
    pub kind: AudioZoneKind,
    /// Start offset in seconds.
    pub start_seconds: f64,
    /// End offset in seconds.
    pub end_seconds: f64,
    /// Integrated measured loudness in LUFS.
    pub average_lufs: f64,
    /// Linear compensation gain in decibels.
    pub target_gain_db: f64,
}

/// Detector for audio zone step discontinuities and filter pipeline generation.
pub struct AudioZoneDetector;

impl AudioZoneDetector {
    /// Analyzes a timeseries of (timestamp_seconds, lufs) samples to detect zone transitions.
    pub fn detect_zones(
        timeseries: &[(f64, f64)],
        jump_threshold_db: f64,
        min_zone_duration_seconds: f64,
        target_lufs: f64,
    ) -> Vec<AudioZone> {
        if timeseries.is_empty() {
            return Vec::new();
        }

        let first_t = timeseries[0].0;
        let last_t = timeseries[timeseries.len() - 1].0;

        // Search for a step jump >= jump_threshold_db that satisfies min duration
        let mut split_index = None;
        let mut prev_lufs = timeseries[0].1;

        for (idx, &(t, lufs)) in timeseries.iter().enumerate() {
            let jump = (lufs - prev_lufs).abs();
            let duration_before = t - first_t;
            let duration_after = last_t - t;

            if jump >= jump_threshold_db
                && duration_before >= min_zone_duration_seconds
                && duration_after >= min_zone_duration_seconds
            {
                split_index = Some(idx);
                break;
            }
            prev_lufs = lufs;
        }

        if let Some(idx) = split_index {
            let split_t = timeseries[idx].0;

            // Zone 1
            let z1_samples = &timeseries[..idx];
            let z1_sum: f64 = z1_samples.iter().map(|s| s.1).sum();
            let z1_lufs = z1_sum / (z1_samples.len() as f64);
            let z1_gain = target_lufs - z1_lufs;

            // Zone 2
            let z2_samples = &timeseries[idx..];
            let z2_sum: f64 = z2_samples.iter().map(|s| s.1).sum();
            let z2_lufs = z2_sum / (z2_samples.len() as f64);
            let z2_gain = target_lufs - z2_lufs;

            // The quieter zone is ClosedMic, the louder is OpenMic
            let (z1_kind, z2_kind) = if z1_lufs < z2_lufs {
                (AudioZoneKind::ClosedMic, AudioZoneKind::OpenMic)
            } else {
                (AudioZoneKind::OpenMic, AudioZoneKind::ClosedMic)
            };

            vec![
                AudioZone {
                    kind: z1_kind,
                    start_seconds: first_t,
                    end_seconds: split_t,
                    average_lufs: z1_lufs,
                    target_gain_db: z1_gain,
                },
                AudioZone {
                    kind: z2_kind,
                    start_seconds: split_t,
                    end_seconds: last_t,
                    average_lufs: z2_lufs,
                    target_gain_db: z2_gain,
                },
            ]
        } else {
            let sum: f64 = timeseries.iter().map(|s| s.1).sum();
            let avg_lufs = sum / (timeseries.len() as f64);
            let gain = target_lufs - avg_lufs;

            vec![AudioZone {
                kind: AudioZoneKind::OpenMic,
                start_seconds: first_t,
                end_seconds: last_t,
                average_lufs: avg_lufs,
                target_gain_db: gain,
            }]
        }
    }

    /// Generates FFmpeg complex audio filter graph enforcing fixed-gain-first and cosine crossfades.
    ///
    /// Never includes the distortive `dynaudnorm` filter.
    pub fn build_ffmpeg_audio_filter(
        zones: &[AudioZone],
        config: &AudioRestorationConfig,
    ) -> String {
        if zones.is_empty() {
            return String::new();
        }

        let mut filter_parts = Vec::new();
        let mut zone_labels = Vec::new();

        for (i, zone) in zones.iter().enumerate() {
            let label = format!("z{}", i);
            let dsp = match zone.kind {
                AudioZoneKind::ClosedMic => {
                    let preset = &config.closed_mic_zone_preset;
                    // Fixed gain FIRST before bandpass / EQ / denoise
                    format!(
                        "atrim=start={:.2}:end={:.2},asetpts=PTS-STARTPTS,\
                         volume={:.1}dB,\
                         highpass=f={:.1},lowpass=f={:.1},\
                         equalizer=f={:.1}:t=q:w=1:g={:.1},\
                         equalizer=f={:.1}:t=q:w=1:g={:.1},\
                         afftdn=nr={:.1}",
                        zone.start_seconds,
                        zone.end_seconds,
                        zone.target_gain_db,
                        preset.highpass_hz,
                        preset.lowpass_hz,
                        preset.eq_mud_cut_hz,
                        preset.eq_mud_cut_db,
                        preset.eq_presence_hz,
                        preset.eq_presence_db,
                        preset.afftdn_nr_db,
                    )
                }
                AudioZoneKind::OpenMic => {
                    let preset = &config.open_mic_zone_preset;
                    format!(
                        "atrim=start={:.2}:end={:.2},asetpts=PTS-STARTPTS,\
                         volume={:.1}dB,\
                         highpass=f={:.1},\
                         afftdn=nr={:.1}",
                        zone.start_seconds,
                        zone.end_seconds,
                        zone.target_gain_db,
                        preset.highpass_hz,
                        preset.afftdn_nr_db,
                    )
                }
            };

            filter_parts.push(format!("[0:a]{}[{}]", dsp, label));
            zone_labels.push(label);
        }

        if zone_labels.len() == 1 {
            format!("{}[out]", filter_parts[0])
        } else if zone_labels.len() == 2 {
            let crossfade_duration = config.crossfade_duration_seconds;
            format!(
                "{};[{}][{}]acrossfade=d={:.2}:c1=tri:c2=tri[out]",
                filter_parts.join(";"),
                zone_labels[0],
                zone_labels[1],
                crossfade_duration,
            )
        } else {
            filter_parts.join(";")
        }
    }
}
