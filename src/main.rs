#![cfg_attr(not(test), windows_subsystem = "windows")]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::dbg_macro,
    clippy::iter_over_hash_type
)]
//! Keryx Desktop Studio binary entrypoint.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018` .. `TC-KRX-022`
//! - GL-1015 (Windows GUI Subsystem Invariant, Zero Magic Numbers)

#[cfg(not(target_arch = "wasm32"))]
use egui_macview::setup_symbols_font;
use egui_macview::theme::MacAppearance;
use keryx::ui::StudioApp;
#[cfg(not(target_arch = "wasm32"))]
use keryx::ui::StudioThemeTokens;

#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;

    let web_options = eframe::WebOptions::default();
    wasm_bindgen_futures::spawn_local(async {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let Some(element) = document.get_element_by_id("keryx_canvas") else {
            return;
        };
        let Ok(canvas) = element.dyn_into::<web_sys::HtmlCanvasElement>() else {
            return;
        };
        let _ = eframe::WebRunner::new()
            .start(
                canvas,
                web_options,
                Box::new(|cc| {
                    let mut fonts = egui::FontDefinitions::default();
                    egui_macview::setup_macview_fonts(&mut fonts);
                    cc.egui_ctx.set_fonts(fonts);
                    let mut app = StudioApp::new(MacAppearance::Anthracite);
                    app.try_connect_to_laptop_bridge();
                    Ok(Box::new(app))
                }),
            )
            .await;
    });
}
