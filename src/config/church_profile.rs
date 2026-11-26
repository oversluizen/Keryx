//! Church metadata profile and splitscreen geometry models.

use crate::error::KeryxError;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Composition mode for 9:16 vertical Shorts (`REQ-KRX-043-01`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShortsCompositionMode {
    /// 4-layer Splitscreen Stack (Logo + Beamer Slide + 2x Speaker Camera + Subtitles).
    #[default]
    SplitscreenStack,
    /// Single 16:9 camera center/focus crop directly to vertical 9:16 (`1080x1920`).
    SingleCameraCenterCrop,
}

/// Specification of church profile metadata, branding, and video layouts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChurchProfile {
    /// Unique profile identifier.
    pub profile_id: String,
    /// Canonical full church name.
    pub church_name: String,
    /// Short display name.
    pub short_name: String,
    /// Municipality or city.
    pub city: String,
    /// Official verified website URL.
    pub website_url: String,
    /// YouTube channel identifier.
    pub youtube_channel_id: String,
    /// YouTube category numeric code (e.g. "29" for Nonprofits & Activism).
    pub youtube_category_id: String,
    /// Default upload privacy status (`public`, `unlisted`, `private`).
    pub default_privacy_status: String,
    /// Invariant YouTube description footer template.
    pub locked_footer_template: String,
    /// Raw livestream splitscreen coordinate boundaries.
    pub source_video_geometry: SourceVideoGeometry,
    /// Composition target geometry for 9:16 Shorts stack.
    pub shorts_stack_layout: ShortsStackLayout,
}

/// 16:9 source livestream bounding boxes for dia, speaker, and logo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceVideoGeometry {
    /// Native source video width in pixels (e.g. 1920).
    pub source_width: u32,
    /// Native source video height in pixels (e.g. 1080).
    pub source_height: u32,
    /// Slide presentation window crop rectangle.
    pub slide_rect: CropRect,
    /// Pulpit camera box crop rectangle.
    pub camera_rect: CropRect,
    /// Live stream burned logo crop rectangle.
    pub burned_logo_rect: CropRect,
}

/// Generic pixel-aligned crop rectangle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CropRect {
    /// Horizontal offset from origin.
    pub x: u32,
    /// Vertical offset from origin.
    pub y: u32,
    /// Width dimension.
    pub width: u32,
    /// Height dimension.
    pub height: u32,
}

/// Stack layout parameters for vertical 9:16 short video compositions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortsStackLayout {
    /// Target canvas width in pixels (e.g. 1080).
    pub canvas_width: u32,
    /// Target canvas height in pixels (e.g. 1920).
    pub canvas_height: u32,
    /// Solid background hex code string (e.g. "#FFFFFF").
    pub background_hex: String,
    /// Header logo positioning zone.
    pub logo_zone: LogoZone,
    /// Upper middle slide window placement zone.
    pub slide_zone: ZoneRect,
    /// Lower middle camera video placement zone.
    pub camera_zone: ZoneRect,
    /// Bottom subtitle caption placement zone.
    pub subtitle_zone: SubtitleZone,
    /// Composition mode (`SplitscreenStack` by default or `SingleCameraCenterCrop`) (`REQ-KRX-043-01`).
    #[serde(default)]
    pub composition_mode: ShortsCompositionMode,
}

/// Vertical positioning for church logo banner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogoZone {
    /// Top vertical offset in pixels.
    pub y: u32,
    /// Bounding height in pixels.
    pub height: u32,
}

/// Target placement bounds in vertical stack composition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneRect {
    /// Horizontal coordinate.
    pub x: u32,
    /// Vertical coordinate.
    pub y: u32,
    /// Bounding width.
    pub width: u32,
    /// Bounding height.
    pub height: u32,
}

/// Subtitle rendering style and bounding constraints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleZone {
    /// Vertical baseline offset.
    pub y: u32,
    /// Height allocation.
    pub height: u32,
    /// Font size in typography points.
    pub font_size_pt: u32,
    /// Max line length before word wrap.
    pub max_chars_per_line: u32,
    /// Advanced SubStation Alpha format color code.
    pub text_color_ass: String,
    /// Whether bold font weight is enforced.
    pub bold: bool,
}

impl ChurchProfile {
    /// Deserializes a church profile from a JSON file path.
    pub fn load_from_path(path: &Path) -> Result<Self, KeryxError> {
        let content = fs::read_to_string(path)?;
        let profile: Self = serde_json::from_str(&content)?;
        profile.validate()?;
        Ok(profile)
    }

    /// Loads `config/church_profile.json` from disk or falls back to the compile-time embedded profile (`REQ-KRX-050`, WASM-safe).
    pub fn load_or_embedded() -> Option<Self> {
        Self::load_from_path(Path::new("config/church_profile.json"))
            .ok()
            .or_else(|| {
                serde_json::from_str::<Self>(include_str!("../../config/church_profile.json")).ok()
            })
    }

    /// Validates required fields and normative church profile invariants.
    pub fn validate(&self) -> Result<(), KeryxError> {
        if self.profile_id.trim().is_empty() {
            return Err(KeryxError::Validation(
                "profile_id must not be empty".to_string(),
            ));
        }
        if self.church_name.trim().is_empty() {
            return Err(KeryxError::Validation(
                "church_name must not be empty".to_string(),
            ));
        }
        if self.website_url.trim().is_empty() {
            return Err(KeryxError::Validation(
                "website_url must not be empty".to_string(),
            ));
        }
        if !self.website_url.starts_with("https://") || !self.website_url.contains('.') {
            return Err(KeryxError::Validation(
                "website_url must be a valid https:// domain".to_string(),
            ));
        }
        if !self.locked_footer_template.contains("{speaker_name}")
            || !self.locked_footer_template.contains("{service_date}")
        {
            return Err(KeryxError::Validation(
                "locked_footer_template must contain {speaker_name} and {service_date}".to_string(),
            ));
        }
        let geo = &self.source_video_geometry;
        if geo.source_width == 0 || geo.source_height == 0 {
            return Err(KeryxError::Validation(
                "source_video_geometry dimensions must be positive".to_string(),
            ));
        }
        for (name, r) in [
            ("slide_rect", &geo.slide_rect),
            ("camera_rect", &geo.camera_rect),
            ("burned_logo_rect", &geo.burned_logo_rect),
        ] {
            if r.width == 0
                || r.height == 0
                || r.x.saturating_add(r.width) > geo.source_width
                || r.y.saturating_add(r.height) > geo.source_height
            {
                return Err(KeryxError::Validation(format!(
                    "{name} ({}x{} at {},{}) exceeds source_video_geometry ({}x{})",
                    r.width, r.height, r.x, r.y, geo.source_width, geo.source_height
                )));
            }
        }
        if self.shorts_stack_layout.canvas_width == 0 || self.shorts_stack_layout.canvas_height == 0
        {
            return Err(KeryxError::Validation(
                "shorts_stack_layout dimensions must be positive".to_string(),
            ));
        }
        Ok(())
    }

    /// Atomically saves a validated [`ChurchProfile`] via `<path>.tmp` rename (`REQ-KRX-043-02`).
    pub fn save_atomic(&self, path: &Path) -> Result<(), KeryxError> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let tmp_path = PathBuf::from(format!("{}.tmp", path.display()));
        let bytes = serde_json::to_vec_pretty(self)?;
        {
            let mut file = File::create(&tmp_path)?;
            file.write_all(&bytes)?;
            file.flush()?;
        }
        fs::rename(&tmp_path, path)?;
        Ok(())
    }

    /// Renders the locked church footer with guaranteed invariant metadata.
    pub fn render_locked_footer(&self, speaker_name: &str, service_date: &str) -> String {
        self.locked_footer_template
            .replace("{speaker_name}", speaker_name)
            .replace("{service_date}", service_date)
    }
}

impl crate::config::TimeScales {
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

    /// Percentage divisor (`100.0`).
    pub fn percent_divisor() -> f32 {
        100.0
    }

    /// Minimum normalized waveform bar height (`0.05`).
    pub fn waveform_min_bar() -> f32 {
        0.05
    }

    /// Maximum normalized waveform bar height (`0.95`).
    pub fn waveform_max_bar() -> f32 {
        0.95
    }

    /// Default number of bars in the timeline scrubber waveform (`64`).
    pub fn waveform_default_bars() -> usize {
        64
    }

    /// Low-rate mono PCM sample rate in Hz for fast audio waveform extraction (`100`).
    pub fn waveform_sample_rate_hz() -> u32 {
        100
    }

    /// Maximum allowed duration difference in seconds between a fast sermon WAV and a video (`2.0`).
    pub fn waveform_duration_tolerance_sec() -> f64 {
        2.0
    }

    /// Maximum number of Short highlights per sermon in Step 4 (`3`).
    pub fn max_short_highlights() -> usize {
        3
    }

    /// Half-window duration in seconds around `zone_split_sec` for the 10s A/B audio preview (`5.0`).
    pub fn ab_preview_half_window_sec() -> f64 {
        5.0
    }

    /// Default fallback LUFS for a closed microphone zone (`-44.0`).
    pub fn default_closed_mic_lufs() -> f64 {
        -44.0
    }

    /// Default fallback LUFS for an open microphone zone (`-22.0`).
    pub fn default_open_mic_lufs() -> f64 {
        -22.0
    }

    /// Logarithmic amplitude-to-dBFS factor (`20.0`).
    pub fn dbfs_reference_scale() -> f64 {
        20.0
    }

    /// Silence floor in dBFS (`-90.0`).
    pub fn dbfs_floor() -> f64 {
        -90.0
    }

    /// Decibel power base (`10.0`).
    pub fn decibel_base() -> f64 {
        10.0
    }

    /// Full-scale 16-bit signed PCM amplitude (`32768.0`).
    pub fn pcm_i16_max_amplitude() -> f64 {
        32768.0
    }
}
