//! Multi-Church White-Label Visual Splitscreen & 1-Camera Calibration Wizard (`WP-3.1 / TC-KRX-043`).
//!
//! Normative References:
//! - SPEC-001 §12 (`REQ-KRX-043-01` .. `REQ-KRX-043-05`)
//! - GL-1015 (Zero Magic Numbers, Atomic Profile Save, eSLOC < 300)

use crate::config::{ChurchProfile, CropRect, ShortsCompositionMode};
use crate::domain::ShortsCompositor;
use crate::error::KeryxError;
use std::path::{Path, PathBuf};

/// Interactive state controller for calibrating church branding, composition mode, and 16:9 crop regions (`REQ-KRX-043-03`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalibrationWizardState {
    /// Base profile cloned at the start of calibration.
    pub base_profile: ChurchProfile,
    /// Editable full church name.
    pub church_name: String,
    /// Editable short display name.
    pub short_name: String,
    /// Editable municipality or city.
    pub city: String,
    /// Editable official HTTPS website URL.
    pub website_url: String,
    /// Selected 9:16 composition mode (`SplitscreenStack` or `SingleCameraCenterCrop`).
    pub composition_mode: ShortsCompositionMode,
    /// Editable 16:9 source video width in pixels.
    pub source_width: u32,
    /// Editable 16:9 source video height in pixels.
    pub source_height: u32,
    /// Editable Beamer slide presentation crop rectangle.
    pub slide_rect: CropRect,
    /// Editable speaker camera crop rectangle.
    pub camera_rect: CropRect,
    /// Editable burned-in logo crop rectangle.
    pub burned_logo_rect: CropRect,
    /// Editable 9:16 background hex color (e.g. `"#FFFFFF"`).
    pub background_hex: String,
}

impl CalibrationWizardState {
    /// Initializes the calibration wizard from an existing [`ChurchProfile`].
    pub fn from_profile(profile: &ChurchProfile) -> Self {
        let geo = &profile.source_video_geometry;
        Self {
            base_profile: profile.clone(),
            church_name: profile.church_name.clone(),
            short_name: profile.short_name.clone(),
            city: profile.city.clone(),
            website_url: profile.website_url.clone(),
            composition_mode: profile.shorts_stack_layout.composition_mode,
            source_width: geo.source_width,
            source_height: geo.source_height,
            slide_rect: geo.slide_rect.clone(),
            camera_rect: geo.camera_rect.clone(),
            burned_logo_rect: geo.burned_logo_rect.clone(),
            background_hex: profile.shorts_stack_layout.background_hex.clone(),
        }
    }

    /// Applies the wizard edits onto a cloned [`ChurchProfile`] and validates all geometry and HTTPS invariants (`REQ-KRX-043-02`).
    pub fn build_validated_profile(&self) -> Result<ChurchProfile, KeryxError> {
        let mut out = self.base_profile.clone();
        out.church_name = self.church_name.trim().to_string();
        out.short_name = self.short_name.trim().to_string();
        out.city = self.city.trim().to_string();
        out.website_url = self.website_url.trim().to_string();
        out.source_video_geometry.source_width = self.source_width;
        out.source_video_geometry.source_height = self.source_height;
        out.source_video_geometry.slide_rect = self.slide_rect.clone();
        out.source_video_geometry.camera_rect = self.camera_rect.clone();
        out.source_video_geometry.burned_logo_rect = self.burned_logo_rect.clone();
        out.shorts_stack_layout.composition_mode = self.composition_mode;
        out.shorts_stack_layout.background_hex = self.background_hex.trim().to_string();
        out.validate()?;
        Ok(out)
    }

    /// Validates and atomically saves the calibrated [`ChurchProfile`] to `target_path` (`REQ-KRX-043-02`).
    pub fn save_to_path(&self, target_path: &Path) -> Result<ChurchProfile, KeryxError> {
        let profile = self.build_validated_profile()?;
        profile.save_atomic(target_path)?;
        Ok(profile)
    }

    /// Generates an immediate `1080x1920` RGBA8 preview frame using the current wizard geometry (`REQ-KRX-043-03`).
    pub fn preview_9x16_rgba_frame(
        &self,
        source_rgba: &[u8],
        src_w: u32,
        src_h: u32,
        camera_crop_x_pct: Option<f32>,
    ) -> Result<(u32, u32, Vec<u8>), KeryxError> {
        let profile = self.build_validated_profile()?;
        ShortsCompositor::compose_9x16_stack_rgba_frame(
            source_rgba,
            src_w,
            src_h,
            &profile,
            camera_crop_x_pct,
        )
    }

    /// Opens a native OS file picker dialog via COTS `rfd` to select a `church_profile.json` file (`REQ-KRX-043-04`).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn pick_profile_path_native() -> Option<PathBuf> {
        rfd::FileDialog::new()
            .add_filter("Keryx Church Profile", &["json"])
            .pick_file()
    }

    /// WebAssembly fallback for profile path selection.
    #[cfg(target_arch = "wasm32")]
    pub fn pick_profile_path_native() -> Option<PathBuf> {
        None
    }
}
