//! Configuration loader and validation modules.

pub mod app_config;
pub mod church_profile;
pub mod youtube_api_config;

pub use app_config::{
    AudioRestorationConfig, ClosedMicPresetConfig, KeryxConfig, LlmOllamaConfig,
    OpenMicPresetConfig, PathsConfig, ShortsConstraintsConfig, TimeScales, UiConfig, WhisperConfig,
    YouTubeOAuthConfig,
};
pub use church_profile::{
    ChurchProfile, CropRect, LogoZone, ShortsStackLayout, SourceVideoGeometry, SubtitleZone,
    ZoneRect,
};
pub use youtube_api_config::{
    ProductionDbConfig, YouTubeApiConfig, YOUTUBE_PRIVACY_VALUES, YOUTUBE_SAFE_PRIVACY,
};
