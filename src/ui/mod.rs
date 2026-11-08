//! User Interface layer for Keryx Studio.
//!
//! Grounded in AppKit design language via `egui-macview` v0.5.0,
//! adhering to GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300).

pub mod step_audio_zones;
pub mod step_ingest_cut;
pub mod step_shorts_studio;
pub mod step_text_metadata;
pub mod studio_shell;
pub mod theme;

pub use step_audio_zones::StepAudioZones;
pub use step_ingest_cut::StepIngestCut;
pub use step_shorts_studio::StepShortsStudio;
pub use step_text_metadata::StepTextMetadata;
pub use studio_shell::{StudioShell, StudioTab};
pub use theme::StudioThemeTokens;

use egui_macview::{theme::MacAppearance, MacTheme};

/// Top-level eframe application wrapper running the Keryx Studio desktop experience.
pub struct StudioApp {
    /// Inner studio shell containing all tabs, components and layout states.
    pub shell: StudioShell,
}

impl StudioApp {
    /// Constructs a new `StudioApp` during eframe window initialization.
    pub fn new(appearance: MacAppearance) -> Self {
        let theme = MacTheme::new(appearance);
        let tokens = StudioThemeTokens::default();
        let mut shell = StudioShell::new(theme, tokens);
        let config_path = std::path::Path::new("config/keryx_config.json");
        if let Ok(config) = crate::config::KeryxConfig::load_from_path(config_path) {
            shell = shell.with_surface_tokens(config.ui.surface_tokens);
        }
        Self { shell }
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.show(ui);
    }
}
