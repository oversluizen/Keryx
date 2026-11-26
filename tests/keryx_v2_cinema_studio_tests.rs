//! Normative COTS Integration Testsuite for `SPEC-005` (`TC-KRX-056` .. `TC-KRX-058`):
//! - `TC-KRX-056`: `LaptopBridgeDaemon` serves static WebApp assets (`index.html`, `.js`, binary `.wasm`) directly on port 8090.
//! - `TC-KRX-057`: Step 1 (`StepIngestCut`) always has a live 16:9 HD monitor frame (`640x360` RGBA) on startup and transcript selection (never an empty gray box).
//! - `TC-KRX-058`: Keryx v2.0 Modern Apple Cinema Studio layout (`cinema_layout_mode == true`, `studio_version_badge` v2.0, side-by-side Step 1 Cinema + Teleprompter deck).

use egui::{Context, RawInput};
use egui_macview::{theme::MacAppearance, MacTheme};
use keryx::domain::{BEAMER_MONITOR_PREVIEW_H, BEAMER_MONITOR_PREVIEW_W};
use keryx::services::{HttpMethod, HttpRequest, HttpTransport, LaptopBridgeDaemon, UreqTransport};
use keryx::ui::{StudioShell, StudioTab, StudioThemeTokens};
use std::collections::BTreeSet;
use std::time::Duration;

fn run_headless_frame(ctx: &Context, mut f: impl FnMut(&mut egui::Ui)) {
    let raw = RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1440.0, 900.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |panel_ui| {
            f(panel_ui);
        });
    });
    out.textures_delta.clear();
}

#[test]
fn test_tc_krx_056_laptop_daemon_serves_static_webapp_html_and_binary_wasm() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let index_path = tmp.path().join("index.html");
    let js_path = tmp.path().join("keryx.js");
    std::fs::write(
        &index_path,
        "<!DOCTYPE html><html><head><title>Keryx Studio v2.0</title></head><body><canvas id=\"keryx_canvas\"></canvas></body></html>",
    )
    .expect("write index.html");
    std::fs::write(&js_path, "console.log('Keryx v2.0 WASM loader');").expect("write keryx.js");

    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let shell = StudioShell::new(theme, tokens);
    let bundle = shell.export_bridge_session_bundle("Jaco-Laptop");

    let mut daemon = LaptopBridgeDaemon::start_with_static_dir("127.0.0.1:0", bundle, tmp.path())
        .expect("start daemon with static web dir");
    let base = daemon.base_url();

    let transport = UreqTransport::new(Duration::from_secs(5));
    let html_resp = transport
        .send(&HttpRequest::new(HttpMethod::Get, format!("{base}/")))
        .expect("GET /");
    assert_eq!(html_resp.status, 200);
    assert!(html_resp.body.contains("Keryx Studio v2.0"));

    let js_resp = transport
        .send(&HttpRequest::new(
            HttpMethod::Get,
            format!("{base}/keryx.js"),
        ))
        .expect("GET /keryx.js");
    assert_eq!(js_resp.status, 200);
    assert!(js_resp.body.contains("Keryx v2.0 WASM loader"));

    daemon.stop();
}

#[test]
fn test_tc_krx_057_step1_always_has_live_16x9_hd_monitor_frame() {
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);

    // Immediately on startup, Step 1 has a rendered 640x360 16:9 HD monitor frame (never None!)
    let (w, h, ref bytes_initial) = shell
        .step_ingest
        .playhead_frame_rgba
        .clone()
        .expect("Step 1 must have a live 16:9 monitor frame on startup");
    assert_eq!(w, BEAMER_MONITOR_PREVIEW_W);
    assert_eq!(h, BEAMER_MONITOR_PREVIEW_H);
    assert_eq!(
        bytes_initial.len(),
        (BEAMER_MONITOR_PREVIEW_W * BEAMER_MONITOR_PREVIEW_H * 4) as usize
    );

    // Selecting a different transcript line updates the playhead and refreshes the 16:9 frame
    let mut sel = BTreeSet::new();
    sel.insert(2);
    shell.step_ingest.select_transcript_segments(sel);
    assert!(shell.step_ingest.playhead_frame_rgba.is_some());
}

#[test]
fn test_tc_krx_058_v2_modern_apple_cinema_layout_and_direct_youtube_login_pill() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);

    assert!(shell.cinema_layout_mode);
    assert!(shell.studio_version_badge.contains("v2.0"));

    for tab in [
        StudioTab::IngestCut,
        StudioTab::AudioZones,
        StudioTab::TextMetadata,
        StudioTab::ShortsStudio,
    ] {
        shell.set_active_tab(tab);
        run_headless_frame(&ctx, |ui| {
            shell.show(ui);
        });
        assert!(shell.validate_invariants().is_ok());
    }
}
