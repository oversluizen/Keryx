//! Step 1: Ingest & Cut view for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-019`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors)

use crate::ui::theme::StudioThemeTokens;
use egui::Ui;
use egui_macview::{
    MacCard, MacPathComponent, MacPathControl, MacTheme, MacTimelineZone, MacTrimScrubber,
};

/// Step 1 State and Controller: Source media ingest and temporal trim boundaries.
#[derive(Debug, Clone)]
pub struct StepIngestCut {
    /// Relative or absolute path to the sermon transcript markdown file.
    pub script_path: String,
    /// Path to the raw full-length video file.
    pub video_path: String,
    /// Start boundary in seconds for the trimmed sermon segment.
    pub in_point_sec: f32,
    /// End boundary in seconds for the trimmed sermon segment.
    pub out_point_sec: f32,
    /// Current temporal playhead cursor position in seconds.
    pub playhead_sec: f32,
    /// Total duration of the raw ingested media in seconds.
    pub duration_sec: f32,
    /// Temporal boundary where audio shifts from ClosedMic to OpenMic.
    pub zone_split_sec: f32,
}

impl StepIngestCut {
    /// Constructs a new `StepIngestCut` state with specified paths and time boundaries.
    pub fn new(
        script_path: impl Into<String>,
        video_path: impl Into<String>,
        in_point_sec: f32,
        out_point_sec: f32,
        duration_sec: f32,
    ) -> Self {
        Self {
            script_path: script_path.into(),
            video_path: video_path.into(),
            in_point_sec,
            out_point_sec,
            playhead_sec: in_point_sec,
            duration_sec,
            zone_split_sec: 0.0,
        }
    }

    /// Updates the in-point boundary in seconds.
    pub fn set_in_point(&mut self, val: f32) {
        self.in_point_sec = val;
    }

    /// Updates the out-point boundary in seconds.
    pub fn set_out_point(&mut self, val: f32) {
        self.out_point_sec = val;
    }

    /// Renders the Ingest and Cut control interface.
    pub fn show(&mut self, ui: &mut Ui, theme: &MacTheme, tokens: &StudioThemeTokens) {
        ui.label(
            egui::RichText::new("Stap 1: Bronbestanden & Tijdsgrenzen")
                .strong()
                .color(theme.label()),
        );

        ui.add_space(tokens.row_spacing);

        // Path Control for Sermon Script Markdown
        ui.label(
            egui::RichText::new("Gekoppeld Preekscript (.md):").color(theme.secondary_label()),
        );
        let script_comp = [MacPathComponent::file(&self.script_path)];
        MacPathControl::new("script_path_ctrl", &script_comp)
            .theme(theme)
            .show(ui);

        ui.add_space(tokens.row_spacing);

        // Path Control for Raw Video File
        ui.label(egui::RichText::new("Bronvideo Bestand (.mp4):").color(theme.secondary_label()));
        let video_comp = [MacPathComponent::file(&self.video_path)];
        MacPathControl::new("video_path_ctrl", &video_comp)
            .theme(theme)
            .show(ui);

        ui.add_space(tokens.panel_padding);

        // Trim Scrubber with Timeline Zones and Audio Waveform
        ui.label(
            egui::RichText::new("Tijdlijn & Trim-grenzen (In / Out):")
                .strong()
                .color(theme.label()),
        );

        let mut in_sec = self.in_point_sec as f64;
        let mut out_sec = self.out_point_sec as f64;
        let mut playhead_sec = self.playhead_sec as f64;
        let total_dur = self.duration_sec as f64;

        let split_sec = if self.zone_split_sec > 0.0 {
            self.zone_split_sec as f64
        } else {
            total_dur * 0.5
        };

        let zones = [
            MacTimelineZone::new(0.0, split_sec, "Zone A: ClosedMic"),
            MacTimelineZone::new(split_sec, total_dur, "Zone B: OpenMic"),
        ];

        let scrubber = MacTrimScrubber::new(
            "ingest_trim_scrubber",
            total_dur,
            &mut in_sec,
            &mut out_sec,
            &mut playhead_sec,
        )
        .waveform(&tokens.sample_waveform)
        .zones(&zones)
        .height(tokens.scrubber_height)
        .theme(theme);

        scrubber.show(ui);

        self.in_point_sec = in_sec as f32;
        self.out_point_sec = out_sec as f32;
        self.playhead_sec = playhead_sec as f32;

        ui.add_space(tokens.row_spacing);

        // Summary row inside MacCard
        let summary_text = format!(
            "In: {:.1}s  |  Uit: {:.1}s  |  Geknipte Duur: {:.1}s  |  Totaal: {:.1}s",
            self.in_point_sec,
            self.out_point_sec,
            self.out_point_sec - self.in_point_sec,
            self.duration_sec
        );
        MacCard::new()
            .theme(theme)
            .show_content(ui, |card_ui, _style| {
                card_ui.label(egui::RichText::new(summary_text).color(theme.label()));
            });
    }
}
