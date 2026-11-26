//! Normative COTS Integration Testsuite for `SPEC-004` (`TC-KRX-052` .. `TC-KRX-055`):
//! - `TC-KRX-052`: `BridgeSessionBundle` carries live YouTube OAuth upload connection & channel status from the laptop to the WebApp frontend.
//! - `TC-KRX-053`: Embedded non-blocking HTTP/CORS `LaptopBridgeDaemon` serves `GET /api/bridge/session` and `OPTIONS` preflight over real TCP (`127.0.0.1`).
//! - `TC-KRX-054`: Bidirectional `BridgeRemoteCommand` forwarding (`SyncCheckpoint`, `TriggerYouTubeLogin`, `RefreshCatalogFromYouTube`) from WebApp to Laptop.
//! - `TC-KRX-055`: Modern Apple Studio Unified Topbar (no stacked 2005 `File/Edit/View` menu bar, collapsible connection drawer, zero raw path clutter).

use egui::{Context, RawInput};
use egui_macview::{theme::MacAppearance, MacTheme};
use keryx::services::{
    BridgeRemoteCommand, LaptopBridgeDaemon, LiveBridgeService, ServiceState, UreqTransport,
};
use keryx::ui::{StudioShell, StudioTab, StudioThemeTokens};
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
fn test_tc_krx_052_bridge_bundle_carries_live_youtube_upload_status() {
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut laptop_shell = StudioShell::new(theme.clone(), tokens.clone());

    // Simulate the laptop having connected to EBG Het Baken via Windows Credential Manager
    laptop_shell.youtube.report.youtube = ServiceState::Ok("EBG Het Baken".to_string());
    laptop_shell.youtube.report.ffmpeg = ServiceState::Ok("OK".to_string());
    laptop_shell.youtube.status_nl =
        "Verbonden met YouTube-kanaal \"EBG Het Baken\" (Upload & Unlisted Livestreams Actief)"
            .to_string();

    assert!(laptop_shell.youtube_is_connected());

    let bundle = laptop_shell.export_bridge_session_bundle("Jaco-Laptop-Thuis");
    assert!(bundle.youtube_connected);
    assert_eq!(bundle.youtube_channel_title, "EBG Het Baken");
    assert!(bundle.ffmpeg_available);

    // Apply bundle on a fresh WebApp shell that starts disconnected
    let mut webapp_shell = StudioShell::new(theme, tokens);
    assert!(!webapp_shell.youtube_is_connected());

    webapp_shell
        .apply_bridge_session_bundle(&bundle)
        .expect("apply_bridge_session_bundle must succeed");

    assert!(webapp_shell.bridge_connected);
    assert!(webapp_shell.youtube_is_connected());
    assert_eq!(
        webapp_shell.youtube.report.youtube,
        ServiceState::Ok("EBG Het Baken".to_string())
    );
    assert!(webapp_shell.youtube.status_nl.contains("EBG Het Baken"));
}

#[test]
fn test_tc_krx_053_laptop_http_cors_bridge_daemon_live_tcp_roundtrip() {
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut laptop_shell = StudioShell::new(theme.clone(), tokens.clone());
    laptop_shell.youtube.report.youtube = ServiceState::Ok("EBG Het Baken".to_string());
    laptop_shell.youtube.report.ffmpeg = ServiceState::Ok("OK".to_string());
    laptop_shell.step_ingest.in_point_sec = 142.5;

    let initial_bundle = laptop_shell.export_bridge_session_bundle("Jaco-Laptop-Studio");
    let mut daemon = LaptopBridgeDaemon::start_on("127.0.0.1:0", initial_bundle)
        .expect("LaptopBridgeDaemon must bind on ephemeral localhost port");
    let base_url = daemon.base_url();

    let transport = UreqTransport::new(Duration::from_secs(5));
    let fetched = LiveBridgeService::fetch_session_bundle(&transport, &base_url)
        .expect("WebApp must fetch BridgeSessionBundle from live LaptopBridgeDaemon over TCP");

    assert_eq!(fetched.laptop_hostname, "Jaco-Laptop-Studio");
    assert!(fetched.youtube_connected);
    assert_eq!(fetched.youtube_channel_title, "EBG Het Baken");
    assert!((fetched.active_checkpoint.in_point_sec - 142.5).abs() < 0.01);

    daemon.stop();
}

#[test]
fn test_tc_krx_054_remote_command_forwarding_webapp_to_laptop() {
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut laptop_shell = StudioShell::new(theme.clone(), tokens.clone());
    let initial_bundle = laptop_shell.export_bridge_session_bundle("Jaco-Laptop-Studio");

    let mut daemon = LaptopBridgeDaemon::start_on("127.0.0.1:0", initial_bundle)
        .expect("LaptopBridgeDaemon must bind");
    let base_url = daemon.base_url();
    laptop_shell.attach_bridge_daemon(daemon.shared_state());

    // WebApp modifies cut in-point and sends SyncCheckpoint command to laptop
    let mut webapp_shell = StudioShell::new(theme, tokens);
    webapp_shell.step_ingest.in_point_sec = 210.0;
    webapp_shell.step_shorts.set_camera_crop_x_pct(74.0);
    let cp = webapp_shell.export_workspace_checkpoint();

    let transport = UreqTransport::new(Duration::from_secs(5));
    let ack = LiveBridgeService::send_remote_command(
        &transport,
        &base_url,
        &BridgeRemoteCommand::SyncCheckpoint(Box::new(cp)),
    )
    .expect("send_remote_command must succeed over TCP");
    assert!(ack.accepted);

    // Laptop polls daemon and applies the WebApp's edit
    let processed = laptop_shell.poll_bridge_daemon();
    assert_eq!(processed, 1);
    assert!((laptop_shell.step_ingest.in_point_sec - 210.0).abs() < 0.01);
    assert!((laptop_shell.step_shorts.camera_crop_x_pct - 74.0).abs() < 0.01);

    daemon.stop();
}

#[test]
fn test_tc_krx_055_modern_apple_unified_topbar_and_collapsible_connection_drawer() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);

    // By default, the connection diagnostic drawer is collapsed so the workspace is calm and clean
    assert!(!shell.show_connection_drawer);

    run_headless_frame(&ctx, |ui| {
        shell.show(ui);
    });
    assert!(shell.validate_invariants().is_ok());

    // Toggling the connection drawer and switching tabs renders cleanly
    shell.show_connection_drawer = true;
    shell.set_active_tab(StudioTab::IngestCut);
    run_headless_frame(&ctx, |ui| {
        shell.show(ui);
    });
    assert!(shell.validate_invariants().is_ok());
}
