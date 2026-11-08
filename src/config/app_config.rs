//! Application configuration models and validation logic.

use crate::error::KeryxError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Root configuration container for Keryx.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeryxConfig {
    /// Application display name.
    pub app_name: String,
    /// Semantic version string.
    pub version: String,
    /// Storage and directory paths.
    pub paths: PathsConfig,
    /// Whisper transcription model parameters.
    pub whisper: WhisperConfig,
    /// Ollama local LLM parameters.
    pub llm_ollama: LlmOllamaConfig,
    /// Dual-zone audio restoration parameters.
    pub audio_restoration: AudioRestorationConfig,
    /// Target constraints for Shorts and Reels generation.
    pub shorts_constraints: ShortsConstraintsConfig,
    /// YouTube OAuth 2.0 credentials and scope settings.
    pub youtube_oauth: YouTubeOAuthConfig,
    /// User interface appearance and surface tokens.
    pub ui: UiConfig,
}

/// Directory and file storage configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathsConfig {
    /// Absolute or relative path to SQLite database.
    pub database_path: String,
    /// Temporary directory for raw livestream downloads.
    pub temp_downloads_dir: String,
    /// Temporary directory for extracted and restored audio.
    pub temp_audio_dir: String,
    /// Temporary directory for intermediate video clips.
    pub temp_clips_dir: String,
    /// Output directory for finalized podcast MP3 files.
    pub output_podcast_dir: String,
    /// Output directory for rendered Shorts MP4 files.
    pub output_shorts_dir: String,
    /// Archive directory for formatted markdown transcripts.
    pub archive_transcripts_dir: String,
    /// Path to church metadata profile JSON file.
    pub church_profile_path: String,
}

/// Whisper transcription engine configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WhisperConfig {
    /// Model name identifier (e.g. `large-v3-turbo`).
    pub model_name: String,
    /// Spoken language code (e.g. `nl`).
    pub language: String,
    /// Whether word-level timestamps are extracted.
    pub word_timestamps: bool,
    /// Beam search size for decoding.
    pub beam_size: u32,
}

/// Local Ollama LLM integration settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmOllamaConfig {
    /// HTTP endpoint URL of the Ollama server.
    pub endpoint_url: String,
    /// Primary reasoning and alignment model.
    pub primary_model: String,
    /// Fallback model in case of resource constraints.
    pub fallback_model: String,
    /// Sampling temperature for formatting.
    pub temperature: f64,
    /// Context window limit in tokens.
    pub context_window_tokens: u32,
}

/// Dual-zone audio restoration DSP settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioRestorationConfig {
    /// Measurement integration window in seconds.
    pub window_seconds: f64,
    /// Loudness jump threshold in decibels triggering zone division.
    pub zone_jump_threshold_db: f64,
    /// Minimum contiguous duration required for an audio zone.
    pub min_zone_duration_seconds: f64,
    /// Integrated target loudness according to EBU R128 (LUFS).
    pub target_lufs: f64,
    /// Maximum allowable true peak ceiling in dBFS.
    pub true_peak_ceiling_dbfs: f64,
    /// Equal-power crossfade duration between zones in seconds.
    pub crossfade_duration_seconds: f64,
    /// Processing preset for closed microphone (Zone A).
    pub closed_mic_zone_preset: ClosedMicPresetConfig,
    /// Processing preset for open hall microphone (Zone B).
    pub open_mic_zone_preset: OpenMicPresetConfig,
}

/// DSP chain parameters for closed pulpit microphone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClosedMicPresetConfig {
    /// High-pass filter cut-off frequency in Hertz.
    pub highpass_hz: f64,
    /// Low-pass filter cut-off frequency in Hertz.
    pub lowpass_hz: f64,
    /// Low-mid mud frequency to attenuate in Hertz.
    pub eq_mud_cut_hz: f64,
    /// Attenuation gain in decibels for mud reduction.
    pub eq_mud_cut_db: f64,
    /// Vocal presence frequency to boost in Hertz.
    pub eq_presence_hz: f64,
    /// Boost gain in decibels for vocal presence.
    pub eq_presence_db: f64,
    /// FFT denoiser attenuation reduction in decibels.
    pub afftdn_nr_db: f64,
    /// DeepFilterNet attenuation limit in decibels.
    pub dfn_atten_limit_db: f64,
    /// Wet to dry ratio for neural de-reverberation.
    pub wet_dry_mix_ratio: f64,
}

/// DSP chain parameters for open room microphone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenMicPresetConfig {
    /// High-pass filter cut-off frequency in Hertz.
    pub highpass_hz: f64,
    /// FFT denoiser attenuation reduction in decibels.
    pub afftdn_nr_db: f64,
    /// DeepFilterNet attenuation limit in decibels.
    pub dfn_atten_limit_db: f64,
    /// Wet to dry ratio for neural de-reverberation.
    pub wet_dry_mix_ratio: f64,
}

/// Video and audio encoding constraints for Shorts generation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShortsConstraintsConfig {
    /// Minimum allowed duration in seconds.
    pub target_min_seconds: f64,
    /// Optimal upper target duration in seconds.
    pub target_optimal_max_seconds: f64,
    /// Instagram Reel maximum duration recommendation.
    pub instagram_reel_recommended_max_seconds: f64,
    /// Hard YouTube Shorts duration limit in seconds.
    pub youtube_short_hard_max_seconds: f64,
    /// Constant Rate Factor for x264 video encoding.
    pub video_crf: u32,
    /// AAC audio bitrate in kilobits per second.
    pub audio_bitrate_kbps: u32,
}

/// YouTube OAuth 2.0 configuration and upload limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeOAuthConfig {
    /// Keyring service identifier for credential storage.
    pub keyring_service: String,
    /// Keyring secret account key name.
    pub keyring_token_key: String,
    /// List of mandatory OAuth scopes.
    pub required_scopes: Vec<String>,
    /// Maximum character budget for joined tags.
    pub max_tags_total_chars: usize,
}

/// Configuration for Studio UI appearance and surface design tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiConfig {
    /// Default appearance mode ("aqua", "anthracite", or "dark_aqua").
    pub default_appearance: String,
    /// Surface color tokens for each appearance mode.
    pub surface_tokens: SurfaceTokensConfig,
}

impl UiConfig {
    /// Validates that the default appearance is supported.
    pub fn validate(&self) -> Result<(), KeryxError> {
        let valid_modes = ["aqua", "anthracite", "dark_aqua"];
        if !valid_modes
            .iter()
            .any(|&m| m == self.default_appearance.trim().to_lowercase())
        {
            return Err(KeryxError::Validation(format!(
                "ui.default_appearance must be one of {valid_modes:?}, got `{}`",
                self.default_appearance
            )));
        }
        Ok(())
    }
}

/// Surface tokens mapped by appearance mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceTokensConfig {
    /// Light mode palette tokens.
    pub aqua: SurfacePaletteConfig,
    /// Anthracite intermediate mode palette tokens.
    pub anthracite: SurfacePaletteConfig,
    /// Dark mode palette tokens.
    pub dark_aqua: SurfacePaletteConfig,
}

impl SurfaceTokensConfig {
    /// Returns the palette config for a given mode string ("aqua", "anthracite", "dark_aqua").
    pub fn palette_for_mode(&self, mode: &str) -> &SurfacePaletteConfig {
        match mode.to_ascii_lowercase().as_str() {
            "aqua" => &self.aqua,
            "dark_aqua" => &self.dark_aqua,
            _ => &self.anthracite,
        }
    }
}

impl Default for SurfaceTokensConfig {
    fn default() -> Self {
        Self {
            aqua: SurfacePaletteConfig {
                panel_fill: [236, 236, 236, 255],
                window_fill: [236, 236, 236, 255],
                faint_bg_color: [244, 245, 245, 255],
                extreme_bg_color: [255, 255, 255, 255],
                control_bg: [255, 255, 255, 255],
                separator: [213, 213, 213, 255],
                text_primary: [38, 38, 38, 255],
            },
            anthracite: SurfacePaletteConfig {
                panel_fill: [50, 54, 62, 255],
                window_fill: [50, 54, 62, 255],
                faint_bg_color: [43, 46, 53, 255],
                extreme_bg_color: [34, 37, 43, 255],
                control_bg: [60, 64, 73, 255],
                separator: [72, 77, 87, 255],
                text_primary: [236, 238, 242, 255],
            },
            dark_aqua: SurfacePaletteConfig {
                panel_fill: [50, 50, 50, 255],
                window_fill: [50, 50, 50, 255],
                faint_bg_color: [30, 30, 30, 255],
                extreme_bg_color: [20, 20, 20, 255],
                control_bg: [30, 30, 30, 255],
                separator: [71, 71, 71, 255],
                text_primary: [220, 220, 220, 255],
            },
        }
    }
}

/// Color tokens for surface elements in an appearance mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfacePaletteConfig {
    /// Panel fill background RGBA.
    pub panel_fill: [u8; 4],
    /// Window fill background RGBA.
    pub window_fill: [u8; 4],
    /// Faint background RGBA.
    pub faint_bg_color: [u8; 4],
    /// Extreme background RGBA.
    pub extreme_bg_color: [u8; 4],
    /// Elevated control background RGBA.
    pub control_bg: [u8; 4],
    /// Border and separator RGBA.
    pub separator: [u8; 4],
    /// Primary text label RGBA.
    pub text_primary: [u8; 4],
}

impl KeryxConfig {
    /// Loads and validates configuration from a JSON file.
    pub fn load_from_path(path: &Path) -> Result<Self, KeryxError> {
        let content = fs::read_to_string(path)?;
        let config: Self = serde_json::from_str(&content)?;
        config.validate()?;
        Ok(config)
    }

    /// Validates integrity and non-emptiness of configuration invariants.
    pub fn validate(&self) -> Result<(), KeryxError> {
        if self.app_name.trim().is_empty() {
            return Err(KeryxError::Validation(
                "app_name must not be empty".to_string(),
            ));
        }
        if self.whisper.beam_size == 0 {
            return Err(KeryxError::Validation(
                "whisper beam_size must be greater than 0".to_string(),
            ));
        }
        if self.llm_ollama.endpoint_url.trim().is_empty() {
            return Err(KeryxError::Validation(
                "ollama endpoint_url must not be empty".to_string(),
            ));
        }
        if self.audio_restoration.window_seconds <= 0.0 {
            return Err(KeryxError::Validation(
                "window_seconds must be positive".to_string(),
            ));
        }
        if self.audio_restoration.min_zone_duration_seconds <= 0.0 {
            return Err(KeryxError::Validation(
                "min_zone_duration_seconds must be positive".to_string(),
            ));
        }
        self.youtube_oauth.validate_scopes()?;
        if self.youtube_oauth.max_tags_total_chars == 0 {
            return Err(KeryxError::Validation(
                "max_tags_total_chars must be greater than 0".to_string(),
            ));
        }
        self.ui.validate()?;
        Ok(())
    }
}

/// Time unit conversions provider eliminating magic numbers in pipeline services.
pub struct TimeScales;

impl TimeScales {
    /// Number of seconds in a minute.
    pub fn seconds_per_minute() -> u64 {
        60
    }

    /// Number of minutes in an hour.
    pub fn minutes_per_hour() -> u64 {
        60
    }

    /// Number of milliseconds in a second.
    pub fn millis_per_second() -> u64 {
        1000
    }
}

impl YouTubeOAuthConfig {
    /// Verifies that all three required YouTube scopes are configured.
    pub fn validate_scopes(&self) -> Result<(), KeryxError> {
        let req_readonly = "https://www.googleapis.com/auth/youtube.readonly";
        let req_upload = "https://www.googleapis.com/auth/youtube.upload";
        let req_force_ssl = "https://www.googleapis.com/auth/youtube.force-ssl";

        let has_readonly = self.required_scopes.iter().any(|s| s == req_readonly);
        let has_upload = self.required_scopes.iter().any(|s| s == req_upload);
        let has_force_ssl = self.required_scopes.iter().any(|s| s == req_force_ssl);

        if !has_readonly || !has_upload || !has_force_ssl {
            return Err(KeryxError::Validation(
                "YouTube OAuth scopes must contain readonly, upload, and force-ssl".to_string(),
            ));
        }
        Ok(())
    }
}
