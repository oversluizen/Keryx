//! Top-level eframe application wrapper (`StudioApp`) and `StudioShell` constructors/validators.

use crate::config::{I18nCatalog, KeryxConfig, PathsConfig, StudioLocale};
use crate::services::{LaptopBridgeDaemon, ServiceStatusReport, UreqTransport};
use crate::ui::{
    StepAudioZones, StepIngestCut, StepShortsStudio, StepTextMetadata, StudioShell, StudioTab,
    StudioThemeTokens, YouTubeHub,
};
use egui_macview::{
    theme::{MacAppearance, WindowControlsStyle},
    MacCommandPalette, MacTheme, MacToastManager, NSMenu, NSUndoManager,
};
use std::path::Path;
use std::time::Duration;

/// Top-level eframe application wrapper running the Keryx Studio desktop and WebAssembly experience.
pub struct StudioApp {
    /// Inner studio shell containing all tabs, components and layout states.
    pub shell: StudioShell,
    /// Embedded HTTP/CORS Bridge Daemon when running as `keryx.exe` on the pastor's laptop (`REQ-KRX-053`).
    pub bridge_daemon: Option<LaptopBridgeDaemon>,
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
        Self {
            shell,
            bridge_daemon: None,
        }
    }

    /// Starts the live service probes, the silent YouTube connect from Windows Credential Manager,
    /// and the local HTTP/CORS Bridge Daemon on `127.0.0.1:8090` (desktop entrypoint).
    pub fn start_background_services(&mut self) {
        match KeryxConfig::load_from_path(Path::new("config/keryx_config.json")) {
            Ok(config) => self.shell.youtube.start(config),
            Err(e) => {
                self.shell.youtube.status_nl = format!("Configuratie niet geladen: {e}");
            }
        }
        let initial_bundle = self.shell.export_bridge_session_bundle("Jaco-Laptop-Studio");
        if let Ok(daemon) = LaptopBridgeDaemon::start_on("127.0.0.1:8090", initial_bundle) {
            self.shell.bridge_url = daemon.base_url();
            self.shell.attach_bridge_daemon(daemon.shared_state());
            self.bridge_daemon = Some(daemon);
        }
    }

    /// Attempts an automatic silent synchronization with the Laptop Bridge (`http://127.0.0.1:8090`) when launched in the browser (`wasm32`).
    pub fn try_connect_to_laptop_bridge(&mut self) {
        let transport = UreqTransport::new(Duration::from_secs(3));
        let _ = self.shell.sync_from_laptop_bridge(&transport);
    }
}

impl eframe::App for StudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.show(ui);
    }
}

impl StudioShell {
    fn from_steps(
        theme: MacTheme,
        tokens: StudioThemeTokens,
        steps: (
            StepIngestCut,
            StepAudioZones,
            StepTextMetadata,
            StepShortsStudio,
        ),
    ) -> Self {
        let theme = theme.with_window_controls_style(WindowControlsStyle::NativeHost);
        let appearance_idx = match theme.appearance {
            MacAppearance::Aqua => 0,
            MacAppearance::Anthracite => 1,
            MacAppearance::DarkAqua => 2,
        };
        Self {
            sidebar_width: tokens.sidebar_initial_width,
            inspector_width: tokens.inspector_initial_width,
            theme,
            tokens,
            appearance_idx,
            window_controls_style: WindowControlsStyle::NativeHost,
            is_maximized: false,
            undo_manager: NSUndoManager::new(),
            toast_manager: MacToastManager::new(),
            palette: MacCommandPalette::new(crate::ui::studio_seeder::seed_command_palette_items()),
            active_tab: StudioTab::IngestCut,
            step_ingest: steps.0,
            step_audio: steps.1,
            step_text: steps.2,
            step_shorts: steps.3,
            open_menu_idx: None,
            highlighted_item_idx: None,
            menus: NSMenu::default_menu_bar(),
            service_status: ServiceStatusReport::checking().status_line(),
            youtube: YouTubeHub::new(),
            zoom_factor: 1.0,
            locale: StudioLocale::Nl,
            i18n: I18nCatalog::for_locale(StudioLocale::Nl),
            bridge_url: crate::services::DEFAULT_LAPTOP_BRIDGE_URL.to_string(),
            bridge_connected: false,
            bridge_status_nl: "Laptop-Bridge gereed (lokale modus / zondag-demo)".to_string(),
            show_connection_drawer: false,
            bridge_daemon_state: None,
        }
    }

    /// Constructs a new `StudioShell` with specified theme and design tokens, seeded with realistic sermon data.
    pub fn new(theme: MacTheme, tokens: StudioThemeTokens) -> Self {
        let steps = crate::ui::studio_seeder::seed_workflow_steps(&tokens);
        Self::from_steps(theme, tokens, steps)
    }

    /// Constructs a new `StudioShell` backed by the live production `sermons.db` catalog and configured media directories.
    pub fn new_with_paths(theme: MacTheme, tokens: StudioThemeTokens, paths: &PathsConfig) -> Self {
        let steps = crate::ui::studio_seeder::load_or_seed_workflow_steps(&tokens, paths);
        Self::from_steps(theme, tokens, steps)
    }

    /// Validates all internal state invariants of the StudioShell and its 4 workflow steps (`GL-1015 Regel 12`, `REQ-KRX-GRD-03`).
    pub fn validate_invariants(&self) -> Result<(), String> {
        if self.appearance_idx >= 3 {
            return Err(format!(
                "StudioShell invalid appearance_idx: {}",
                self.appearance_idx
            ));
        }
        if !self.sidebar_width.is_finite() || !self.inspector_width.is_finite() {
            return Err("StudioShell non-finite sidebar or inspector width".to_string());
        }
        self.i18n.validate().map_err(|e| e.to_string())?;
        self.step_ingest.validate_invariants()?;
        self.step_audio.validate_invariants()?;
        self.step_text.validate_invariants()?;
        self.step_shorts.validate_invariants()?;
        Ok(())
    }

    /// Returns localized human-readable label for the specified studio tab (`REQ-KRX-044-03`).
    pub fn tab_name(&self, tab: StudioTab) -> &str {
        match tab {
            StudioTab::IngestCut => &self.i18n.step1_title,
            StudioTab::AudioZones => &self.i18n.step2_title,
            StudioTab::TextMetadata => &self.i18n.step3_title,
            StudioTab::ShortsStudio => &self.i18n.step4_title,
        }
    }

    /// Handles actions triggered from the command palette or menu bar.
    pub(crate) fn handle_action(&mut self, action: &str) {
        match action {
            "tab.1" => self.set_active_tab(StudioTab::IngestCut),
            "tab.2" => self.set_active_tab(StudioTab::AudioZones),
            "tab.3" => self.set_active_tab(StudioTab::TextMetadata),
            "tab.4" => self.set_active_tab(StudioTab::ShortsStudio),
            "theme.aqua" => self.set_appearance(MacAppearance::Aqua, None),
            "theme.anthracite" => self.set_appearance(MacAppearance::Anthracite, None),
            "theme.dark" => self.set_appearance(MacAppearance::DarkAqua, None),
            "edit.undo" => self.undo(),
            "edit.redo" => self.redo(),
            _ => {}
        }
    }
}
