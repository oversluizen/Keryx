//! User Interface layer for Keryx Studio.
//!
//! Grounded in AppKit design language via `egui-macview` v0.5.0,
//! adhering to GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300).

pub mod inspector_panel;
pub mod sidebar_panel;
pub mod step_audio_zones;
pub mod step_ingest_cut;
pub mod step_shorts_studio;
pub mod step_text_metadata;
pub mod studio_seeder;
pub mod studio_shell;
pub mod theme;
pub mod transcript_selector_panel;
pub mod video_library_panel;

pub use inspector_panel::{render_inspector_panel, InspectorParams};
pub use sidebar_panel::render_sidebar_panel;
pub use step_audio_zones::StepAudioZones;
pub use step_ingest_cut::StepIngestCut;
pub use step_shorts_studio::StepShortsStudio;
pub use step_text_metadata::StepTextMetadata;
pub use studio_seeder::{seed_default_transcript, seed_video_catalog, seed_workflow_steps};
pub use studio_shell::{format_tracked_small_caps, StudioShell, StudioTab};
pub use theme::StudioThemeTokens;
pub use transcript_selector_panel::render_transcript_selector_section;
pub use video_library_panel::render_video_library_section;

use egui_macview::{
    theme::{MacAppearance, WindowControlsStyle},
    MacTheme,
};

/// Top-level eframe application wrapper running the Keryx Studio desktop experience.
pub struct StudioApp {
    /// Inner studio shell containing all tabs, components and layout states.
    pub shell: StudioShell,
}

impl StudioApp {
    /// Constructs a new `StudioApp` during eframe window initialization.
    pub fn new(appearance: MacAppearance) -> Self {
        let theme =
            MacTheme::new(appearance).with_window_controls_style(WindowControlsStyle::NativeHost);
        let tokens = StudioThemeTokens::default();
        let shell = StudioShell::new(theme, tokens);
        Self { shell }
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.show(ui);
    }
}
