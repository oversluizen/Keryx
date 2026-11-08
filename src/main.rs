#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Keryx Desktop Studio binary entrypoint.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018` .. `TC-KRX-022`
//! - GL-1015 (Windows GUI Subsystem Invariant, Zero Magic Numbers)

use egui_macview::setup_symbols_font;
use egui_macview::theme::MacAppearance;
use keryx::ui::{StudioApp, StudioThemeTokens};

fn main() -> eframe::Result<()> {
    let tokens = StudioThemeTokens::default();
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([tokens.window_initial_width, tokens.window_initial_height])
        .with_title("Keryx Studio — Transcript-First Sermon Restoration & Shorts");

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Keryx Studio",
        options,
        Box::new(|cc| {
            let mut fonts = egui::FontDefinitions::default();
            setup_symbols_font(&mut fonts);
            cc.egui_ctx.set_fonts(fonts);
            Ok(Box::new(StudioApp::new(MacAppearance::Anthracite)))
        }),
    )
}
