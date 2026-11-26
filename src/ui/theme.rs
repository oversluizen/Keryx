//! Design tokens and layout metrics for the Keryx Studio UI.
//!
//! Normative Reference: GL-1015 Regel 3 (Zero Magic Numbers).
//! All layout dimensions, meter ranges, paddings and bounds resolve
//! through this token structure. All theming and colors are 100%
//! delegated to `egui_macview::MacTheme`.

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
    /// Minimum window width constraint.
    pub window_min_width: f32,
    /// Minimum window height constraint.
    pub window_min_height: f32,
    /// Fixed height of the top menu bar.
    pub menu_bar_height: f32,
    /// Horizontal leading spacing for menu bar items.
    pub menu_bar_spacing: f32,
    /// Fixed height of toolbar segmented control switches.
    pub toolbar_control_height: f32,
    /// Minimum width of the center workspace canvas.
    pub min_center_width: f32,
    /// Radius of the service health indicator circle.
    pub status_indicator_radius: f32,
    /// Inset padding for sidebar outline thumbnails.
    pub thumbnail_icon_shrink: f32,
    /// Default ingested sermon trim in-point in seconds.
    pub default_sermon_in_sec: f32,
    /// Default ingested sermon trim out-point in seconds.
    pub default_sermon_out_sec: f32,
    /// Default ingested sermon duration in seconds.
    pub default_sermon_duration_sec: f32,
    /// Default temporal boundary between closed and open mic zones.
    pub default_sermon_zone_split_sec: f32,
    /// Default measured ClosedMic LUFS.
    pub default_closed_mic_lufs: f32,
    /// Default measured OpenMic LUFS.
    pub default_open_mic_lufs: f32,
    /// Default target restored LUFS.
    pub default_restored_lufs: f32,
    /// Default true peak decibels.
    pub default_true_peak_db: f32,
    /// Default pastoral redaction start timestamp in seconds.
    pub default_redact_start_sec: f32,
    /// Default pastoral redaction end timestamp in seconds.
    pub default_redact_end_sec: f32,
    /// Default camera crop horizontal focus percentage (e.g. 84.0%).
    pub default_camera_crop_x_pct: f32,
    /// Minimum camera crop horizontal focus percentage (0.0%).
    pub camera_crop_min_pct: f32,
    /// Maximum camera crop horizontal focus percentage (100.0%).
    pub camera_crop_max_pct: f32,
    /// Maximum YouTube tag budget in characters.
    pub default_max_tags_budget: usize,
    /// Default maximum characters per SRT subtitle line.
    pub default_srt_max_chars: usize,
    /// Default width of search fields in video library and transcript selector.
    pub search_field_width: f32,
    /// Default key fragment start timestamp in seconds (840.0s).
    pub default_short_start_sec: f32,
    /// Default key fragment end timestamp in seconds (912.0s).
    pub default_short_end_sec: f32,
    /// Second catalog video duration in seconds (2740.0s).
    pub second_sermon_duration_sec: f32,
    /// Second catalog video in-point in seconds (95.0s).
    pub second_sermon_in_sec: f32,
    /// Second catalog video out-point in seconds (2620.0s).
    pub second_sermon_out_sec: f32,
    /// Second catalog video zone split in seconds (310.0s).
    pub second_sermon_zone_split_sec: f32,
    /// Third catalog video duration in seconds (2410.0s).
    pub third_sermon_duration_sec: f32,
    /// Third catalog video in-point in seconds (60.0s).
    pub third_sermon_in_sec: f32,
    /// Third catalog video out-point in seconds (2340.0s).
    pub third_sermon_out_sec: f32,
    /// Third catalog video zone split in seconds (240.0s).
    pub third_sermon_zone_split_sec: f32,
    /// Maximum viewport height of the Step 1 video library scroll area (180.0pt).
    pub library_scroll_max_height: f32,
    /// Maximum viewport height of the Step 1 transcript selector scroll area (260.0pt).
    pub transcript_scroll_max_height: f32,
    /// Apple AppKit Large Title font size (`20.0pt` SemiBold) (`REQ-KRX-048`).
    pub font_size_large_title_pt: f32,
    /// Apple AppKit Section Header / Title 3 font size (`15.0pt` SemiBold) (`REQ-KRX-048`).
    pub font_size_section_header_pt: f32,
    /// Apple AppKit Body / Table Cell font size (`13.0pt` Regular) (`REQ-KRX-048`).
    pub font_size_body_pt: f32,
    /// Apple AppKit Caption / Timecode / Metadata Badge font size (`11.0pt` Monospace) (`REQ-KRX-048`).
    pub font_size_caption_pt: f32,
    /// 64-sample normalized audio waveform profile for sermons.
    pub sample_waveform: Vec<f32>,
}

/// Generates a realistic 64-bar sample audio waveform profile for sermons.
pub fn generate_sample_sermon_waveform() -> Vec<f32> {
    let mut bars = Vec::with_capacity(64);
    for i in 0..64 {
        let phase = (i as f32) / 64.0;
        let amp = 0.2
            + 0.6 * (phase * std::f32::consts::PI * 4.0).sin().abs()
            + 0.15 * (phase * std::f32::consts::PI * 9.0).cos().abs();
        bars.push(amp.clamp(0.05, 0.95));
    }
    bars
}

impl StudioThemeTokens {
    /// Applies standard vertical row spacing (`row_spacing`) to `ui`.
    pub fn row_gap(&self, ui: &mut egui::Ui) {
        ui.add_space(self.row_spacing);
    }

    /// Applies standard outer panel spacing (`panel_padding`) to `ui`.
    pub fn panel_gap(&self, ui: &mut egui::Ui) {
        ui.add_space(self.panel_padding);
    }

    /// Applies leading menu bar spacing (`menu_bar_spacing`) to `ui`.
    pub fn menu_bar_leading_gap(&self, ui: &mut egui::Ui) {
        ui.add_space(self.menu_bar_spacing);
    }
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
            window_min_width: 900.0,
            window_min_height: 540.0,
            menu_bar_height: 24.0,
            menu_bar_spacing: 8.0,
            toolbar_control_height: 24.0,
            min_center_width: 340.0,
            status_indicator_radius: 3.5,
            thumbnail_icon_shrink: 3.0,
            default_sermon_in_sec: 120.0,
            default_sermon_out_sec: 2480.0,
            default_sermon_duration_sec: 2595.0,
            default_sermon_zone_split_sec: 1890.0,
            default_closed_mic_lufs: -44.0,
            default_open_mic_lufs: -22.0,
            default_restored_lufs: -14.0,
            default_true_peak_db: -1.0,
            default_redact_start_sec: 1920.0,
            default_redact_end_sec: 1965.0,
            default_camera_crop_x_pct: 84.0,
            camera_crop_min_pct: 0.0,
            camera_crop_max_pct: 100.0,
            default_max_tags_budget: 500,
            default_srt_max_chars: 32,
            search_field_width: 320.0,
            default_short_start_sec: 840.0,
            default_short_end_sec: 912.0,
            second_sermon_duration_sec: 2740.0,
            second_sermon_in_sec: 95.0,
            second_sermon_out_sec: 2620.0,
            second_sermon_zone_split_sec: 310.0,
            third_sermon_duration_sec: 2410.0,
            third_sermon_in_sec: 60.0,
            third_sermon_out_sec: 2340.0,
            third_sermon_zone_split_sec: 240.0,
            library_scroll_max_height: 220.0,
            transcript_scroll_max_height: 250.0,
            font_size_large_title_pt: 20.0,
            font_size_section_header_pt: 15.0,
            font_size_body_pt: 13.0,
            font_size_caption_pt: 11.0,
            sample_waveform: generate_sample_sermon_waveform(),
        }
    }
}
