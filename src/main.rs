#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Keryx Desktop Studio binary entrypoint.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018` .. `TC-KRX-022`
//! - GL-1015 (Windows GUI Subsystem Invariant, Zero Magic Numbers)

use egui_macview::setup_symbols_font;
use egui_macview::theme::MacAppearance;
use keryx::ui::{StudioApp, StudioThemeTokens};

fn setup_system_or_custom_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let font_dir = std::path::Path::new(&local_app_data).join("Microsoft\\Windows\\Fonts");
    for (name, path, family) in [
        (
            "sf_pro",
            font_dir.join("SF-Pro-Text-Regular.otf"),
            egui::FontFamily::Proportional,
        ),
        (
            "inter",
            font_dir.join("Inter-Variable.ttf"),
            egui::FontFamily::Proportional,
        ),
        (
            "sf_mono",
            font_dir.join("SF-Mono-Regular.otf"),
            egui::FontFamily::Monospace,
        ),
        (
            "cascadia_mono",
            std::path::Path::new("C:\\Windows\\Fonts\\CascadiaMono.ttf").to_path_buf(),
            egui::FontFamily::Monospace,
        ),
    ] {
        if let Ok(bytes) = std::fs::read(&path) {
            fonts.font_data.insert(
                name.to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, name.to_owned());
        }
    }
    setup_symbols_font(&mut fonts);
    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result<()> {
    let tokens = StudioThemeTokens::default();

    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([tokens.window_initial_width, tokens.window_initial_height])
        .with_min_inner_size([tokens.window_min_width, tokens.window_min_height])
        .with_title("Keryx Studio — Transcript-First Sermon Restoration & Shorts");

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Keryx Studio",
        options,
        Box::new(|cc| {
            setup_system_or_custom_fonts(&cc.egui_ctx);
            let mut app = StudioApp::new(MacAppearance::Anthracite);
            app.start_background_services();
            Ok(Box::new(app))
        }),
    )
}
