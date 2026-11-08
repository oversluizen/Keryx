//! Design tokens and layout metrics for the Keryx Studio UI.
//!
//! Normative Reference: GL-1015 Regel 3 (Zero Magic Numbers).
//! All layout dimensions, meter ranges, paddings and bounds resolve
//! through this token structure.

use crate::config::SurfacePaletteConfig;
use egui::{Color32, Context, Visuals};
use egui_macview::theme::MacAppearance;

/// Geometric layout metrics, dimensions and meter thresholds for Keryx Studio.
#[derive(Debug, Clone)]
pub struct StudioThemeTokens {
    /// Initial width of the left navigation sidebar in points.
    pub sidebar_initial_width: f32,
    /// Minimum allowed width of the sidebar before collapse or constraint.
    pub sidebar_min_width: f32,
    /// Maximum allowed width of the sidebar.
    pub sidebar_max_width: f32,
    /// Initial width of the right inspector pane in points.
    pub inspector_initial_width: f32,
    /// Minimum allowed width of the inspector pane.
    pub inspector_min_width: f32,
    /// Maximum allowed width of the inspector pane.
    pub inspector_max_width: f32,
    /// Standard outer container padding in points.
    pub panel_padding: f32,
    /// Vertical spacing between form and section rows.
    pub row_spacing: f32,
    /// Fixed vertical height of the timeline trim scrubber widget.
    pub scrubber_height: f32,
    /// Width of audio level indicator bars.
    pub level_meter_width: f32,
    /// Height of audio level indicator bars.
    pub level_meter_height: f32,
    /// Width of the 9:16 Shorts preview card/thumbnail.
    pub short_preview_width: f32,
    /// Height of the 9:16 Shorts preview card/thumbnail.
    pub short_preview_height: f32,
    /// Height of table header rows.
    pub table_header_height: f32,
    /// Height of table data rows.
    pub table_row_height: f32,
    /// Minimum decibel level displayed on LUFS indicators.
    pub lufs_meter_min: f32,
    /// Maximum decibel level displayed on LUFS indicators.
    pub lufs_meter_max: f32,
    /// Warning threshold for loudness in LUFS.
    pub lufs_warning_thresh: f32,
    /// Critical threshold for loudness in LUFS.
    pub lufs_critical_thresh: f32,
    /// AppKit 24pt canvas footer layout height budget.
    pub canvas_footer_height: f32,
    /// Zoom step increment or decrement ratio.
    pub zoom_step: f32,
    /// Default window initial width.
    pub window_initial_width: f32,
    /// Default window initial height.
    pub window_initial_height: f32,
}

impl Default for StudioThemeTokens {
    fn default() -> Self {
        Self {
            sidebar_initial_width: 220.0,
            sidebar_min_width: 180.0,
            sidebar_max_width: 320.0,
            inspector_initial_width: 280.0,
            inspector_min_width: 200.0,
            inspector_max_width: 400.0,
            panel_padding: 16.0,
            row_spacing: 8.0,
            scrubber_height: 52.0,
            level_meter_width: 220.0,
            level_meter_height: 14.0,
            short_preview_width: 180.0,
            short_preview_height: 320.0,
            table_header_height: 24.0,
            table_row_height: 22.0,
            lufs_meter_min: -60.0,
            lufs_meter_max: 0.0,
            lufs_warning_thresh: -14.0,
            lufs_critical_thresh: -10.0,
            canvas_footer_height: 24.0,
            zoom_step: 0.1,
            window_initial_width: 1280.0,
            window_initial_height: 840.0,
        }
    }
}

/// Synchronizes `egui::Context` visuals with the configured surface palette for the given appearance mode.
pub fn apply_appearance_to_ctx(
    appearance: MacAppearance,
    ctx: &Context,
    palette: &SurfacePaletteConfig,
) {
    let mut visuals = match appearance {
        MacAppearance::Aqua => Visuals::light(),
        MacAppearance::Anthracite | MacAppearance::DarkAqua => Visuals::dark(),
    };

    visuals.panel_fill = Color32::from_rgba_premultiplied(
        palette.panel_fill[0],
        palette.panel_fill[1],
        palette.panel_fill[2],
        palette.panel_fill[3],
    );
    visuals.window_fill = Color32::from_rgba_premultiplied(
        palette.window_fill[0],
        palette.window_fill[1],
        palette.window_fill[2],
        palette.window_fill[3],
    );
    visuals.faint_bg_color = Color32::from_rgba_premultiplied(
        palette.faint_bg_color[0],
        palette.faint_bg_color[1],
        palette.faint_bg_color[2],
        palette.faint_bg_color[3],
    );
    visuals.extreme_bg_color = Color32::from_rgba_premultiplied(
        palette.extreme_bg_color[0],
        palette.extreme_bg_color[1],
        palette.extreme_bg_color[2],
        palette.extreme_bg_color[3],
    );
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgba_premultiplied(
        palette.control_bg[0],
        palette.control_bg[1],
        palette.control_bg[2],
        palette.control_bg[3],
    );
    visuals.widgets.noninteractive.bg_stroke.color = Color32::from_rgba_premultiplied(
        palette.separator[0],
        palette.separator[1],
        palette.separator[2],
        palette.separator[3],
    );
    visuals.override_text_color = Some(Color32::from_rgba_premultiplied(
        palette.text_primary[0],
        palette.text_primary[1],
        palette.text_primary[2],
        palette.text_primary[3],
    ));

    ctx.set_visuals(visuals);
}
