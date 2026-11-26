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
    /// YouTube Data API endpoints, OAuth login, quota costs and upload privacy policy.
    #[serde(default)]
    pub youtube_api: crate::config::YouTubeApiConfig,
    /// Write policy (backups, busy timeout) for the shared production `sermons.db`.
    #[serde(default)]
    pub production_db: crate::config::ProductionDbConfig,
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

impl Default for PathsConfig {
    fn default() -> Self {
        Self {
            database_path: "D:/SermonProcessor/db/sermons.db".to_string(),
            temp_downloads_dir: "E:/SermonProcessor/Temp/Downloads".to_string(),
            temp_audio_dir: "E:/SermonProcessor/Temp/Audio".to_string(),
            temp_clips_dir: "E:/SermonProcessor/Temp/Clips".to_string(),
            output_podcast_dir: "E:/SermonProcessor/Output/Podcast".to_string(),
            output_shorts_dir: "E:/SermonProcessor/Output/Shorts".to_string(),
            archive_transcripts_dir: "D:/SermonProcessor/Archive/Transcripts".to_string(),
            church_profile_path: "config/church_profile.json".to_string(),
        }
    }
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
    /// Local `whisper-server` HTTP endpoint URL for Optie A browser/desktop inference (`http://127.0.0.1:8080`).
    #[serde(default = "WhisperConfig::default_server_endpoint_url")]
    pub server_endpoint_url: String,
}

impl WhisperConfig {
    /// Default local `whisper-server` endpoint (`http://127.0.0.1:8080`).
    pub fn default_server_endpoint_url() -> String {
        "http://127.0.0.1:8080".to_string()
    }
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

impl Default for AudioRestorationConfig {
    fn default() -> Self {
        Self {
            window_seconds: 1.0,
            zone_jump_threshold_db: 10.0,
            min_zone_duration_seconds: 3.0,
            target_lufs: -13.0,
            true_peak_ceiling_dbfs: -1.0,
            crossfade_duration_seconds: 0.4,
            closed_mic_zone_preset: ClosedMicPresetConfig {
                highpass_hz: 100.0,
                lowpass_hz: 8000.0,
                eq_mud_cut_hz: 280.0,
                eq_mud_cut_db: -4.0,
                eq_presence_hz: 3200.0,
                eq_presence_db: 3.0,
                afftdn_nr_db: 12.0,
                dfn_atten_limit_db: 12.0,
                wet_dry_mix_ratio: 0.65,
            },
            open_mic_zone_preset: OpenMicPresetConfig {
                highpass_hz: 80.0,
                afftdn_nr_db: 8.0,
                dfn_atten_limit_db: 18.0,
                wet_dry_mix_ratio: 0.85,
            },
        }
    }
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
    /// Hard minimum duration in seconds for 4-platform socials publishing (`30.0`).
    #[serde(default = "ShortsConstraintsConfig::default_hard_min_seconds")]
    pub hard_min_seconds: f64,
    /// Optimal minimum target duration in seconds (`45.0`).
    pub target_min_seconds: f64,
    /// Optimal upper target duration in seconds (`90.0`).
    pub target_optimal_max_seconds: f64,
    /// Instagram Reel maximum duration recommendation (`90.0`).
    pub instagram_reel_recommended_max_seconds: f64,
    /// Hard 4-platform Shorts duration limit in seconds (`90.0`, bounded by Facebook Reels API).
    pub youtube_short_hard_max_seconds: f64,
    /// Constant Rate Factor for x264 video encoding.
    pub video_crf: u32,
    /// AAC audio bitrate in kilobits per second.
    pub audio_bitrate_kbps: u32,
}

impl ShortsConstraintsConfig {
    /// Default hard minimum duration (`30.0` seconds).
    pub fn default_hard_min_seconds() -> f64 {
        30.0
    }

    /// Loads `shorts_constraints` from `config/keryx_config.json` as the single source of truth.
    pub fn load_or_default() -> Self {
        KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
            .map(|c| c.shorts_constraints)
            .unwrap_or_default()
    }
}

impl Default for ShortsConstraintsConfig {
    fn default() -> Self {
        Self {
            hard_min_seconds: 30.0,
            target_min_seconds: 45.0,
            target_optimal_max_seconds: 90.0,
            instagram_reel_recommended_max_seconds: 90.0,
            youtube_short_hard_max_seconds: 90.0,
            video_crf: 21,
            audio_bitrate_kbps: 192,
        }
    }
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

/// Configuration for Studio UI appearance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiConfig {
    /// Default appearance mode ("aqua", "anthracite", or "dark_aqua").
    pub default_appearance: String,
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
        self.youtube_api.validate()?;
        Ok(())
    }
}

/// Time unit conversions provider eliminating magic numbers in pipeline services.
pub struct TimeScales;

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
