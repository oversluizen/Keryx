//! Configuration loader and validation modules.

pub mod app_config;
pub mod church_profile;

pub use app_config::{
    AudioRestorationConfig, ClosedMicPresetConfig, KeryxConfig, LlmOllamaConfig,
    OpenMicPresetConfig, PathsConfig, ShortsConstraintsConfig, SurfacePaletteConfig,
    SurfaceTokensConfig, TimeScales, UiConfig, WhisperConfig, YouTubeOAuthConfig,
};
pub use church_profile::{
    ChurchProfile, CropRect, LogoZone, ShortsStackLayout, SourceVideoGeometry, SubtitleZone,
    ZoneRect,
};
