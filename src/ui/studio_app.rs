//! Top-level eframe application wrapper (`StudioApp`).

use crate::config::{KeryxConfig, PathsConfig};
use crate::ui::{StudioShell, StudioThemeTokens};
use egui_macview::{
    theme::{MacAppearance, WindowControlsStyle},
    MacTheme,
};
use std::path::Path;

/// Top-level eframe application wrapper running the Keryx Studio desktop experience.
pub struct StudioApp {
    /// Inner studio shell containing all tabs, components and layout states.
    pub shell: StudioShell,
}

impl StudioApp {
    /// Constructs a new `StudioApp` during eframe window initialization, loading real catalog & media paths.
    pub fn new(appearance: MacAppearance) -> Self {
        let theme =
            MacTheme::new(appearance).with_window_controls_style(WindowControlsStyle::NativeHost);
        let tokens = StudioThemeTokens::default();
        let paths = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
            .map(|c| c.paths)
            .unwrap_or_else(|_| PathsConfig::default());
        let shell = StudioShell::new_with_paths(theme, tokens, &paths);
        Self { shell }
    }

    /// Starts the live service probes and the silent YouTube connect (desktop entrypoint only).
    ///
    /// Never called from tests: it reads the real keyring and contacts Google.
    pub fn start_background_services(&mut self) {
        match KeryxConfig::load_from_path(Path::new("config/keryx_config.json")) {
            Ok(config) => self.shell.youtube.start(config),
            Err(e) => {
                self.shell.youtube.status_nl = format!("Configuratie niet geladen: {e}");
            }
        }
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.show(ui);
    }
}
