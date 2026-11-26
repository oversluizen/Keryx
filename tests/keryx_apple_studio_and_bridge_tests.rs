//! COTS Integration & Combinatorial State Tests for `SPEC-003` (`TC-KRX-048` .. `TC-KRX-051`):
//! Apple Pro Studio Typographic Hierarchy, Cell Elision, 3-Sub-Tab Step 1 Workspace,
//! 100% Audio-Synced Two-Zone/Redaction Waveform & Output Meter,
//! Beamerteam 16:9 -> 9:16 Realtime Splitscreen Monitor, and Live Home-Laptop Bridge.

use egui_macview::{theme::MacAppearance, MacTheme};
use keryx::config::ChurchProfile;
use keryx::domain::{RedactionMode, ShortsCompositor};
use keryx::error::KeryxError;
use keryx::services::{
    BridgeSessionBundle, HttpRequest, HttpResponse, HttpTransport, LiveBridgeService,
};
use keryx::ui::{truncate_cell_text, StudioShell, StudioThemeTokens};
use std::path::Path;
use std::sync::Mutex;

struct FakeBridgeTransport {
    response_body: String,
    seen_urls: Mutex<Vec<String>>,
}

impl HttpTransport for FakeBridgeTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, KeryxError> {
        self.seen_urls
            .lock()
            .expect("lock urls")
            .push(request.url.clone());
        Ok(HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: self.response_body.clone(),
        })
    }
}

#[test]
fn test_tc_krx_048_apple_typography_hierarchy_cell_elision_and_step1_subtabs() {
    // SC-048-01: 4-tier Apple typographic scale (20pt > 15pt > 13pt > 11pt) and deterministic cell truncation
    let tokens = StudioThemeTokens::default();
    assert!(tokens.font_size_large_title_pt > tokens.font_size_section_header_pt);
    assert!(tokens.font_size_section_header_pt > tokens.font_size_body_pt);
    assert!(tokens.font_size_body_pt > tokens.font_size_caption_pt);
    assert!((tokens.font_size_large_title_pt - 20.0).abs() < 0.01);
    assert!((tokens.font_size_section_header_pt - 15.0).abs() < 0.01);
    assert!((tokens.font_size_body_pt - 13.0).abs() < 0.01);
    assert!((tokens.font_size_caption_pt - 11.0).abs() < 0.01);

    let short_str = truncate_cell_text("Jozua 6", 20);
    assert_eq!(short_str, "Jozua 6");

    let long_str =
        truncate_cell_text("Cherem en de Ban in het Oude Testament — Ds. Jaco Oversluizen", 24);
    assert!(
        long_str.chars().count() <= 24,
        "truncated text must never exceed max_chars"
    );
    assert!(long_str.ends_with('…'));

    // SC-048-02: Step 1 3-sub-tab workspace (0 = Knip & Transcript, 1 = Bibliotheek, 2 = Pastorale Censuur)
    let mut shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens);
    assert_eq!(shell.step_ingest.workspace_mode_idx, 0);

    let ctx = egui::Context::default();
    for subtab in [0usize, 1, 2, 0] {
        shell.step_ingest.workspace_mode_idx = subtab;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            shell.show(ui);
        });
        out.textures_delta.clear();
        shell
            .validate_invariants()
            .expect("valid invariants across Step 1 sub-tabs");
    }
}

#[test]
fn test_tc_krx_049_authentic_two_zone_redaction_synced_waveform_and_output_meter() {
    // SC-049-01: Audio-synced waveform reflects ClosedMic (-40 LUFS) vs OpenMic (-18 LUFS)
    // and zeroes out MuteAudio/SpliceCut intervals, while current_playhead_audio_levels stays 100% synced.
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens);

    shell.step_ingest.duration_sec = 2400.0;
    shell.step_ingest.in_point_sec = 60.0;
    shell.step_ingest.out_point_sec = 2200.0;
    shell.step_ingest.zone_split_sec = 900.0;
    shell.step_audio.zone_split_sec = 900.0;
    shell.step_audio.closed_mic_lufs = -40.0;
    shell.step_audio.open_mic_lufs = -18.0;
    shell.step_audio.restored_lufs = -16.0;
    shell.step_ingest.redactions.clear();
    shell
        .step_ingest
        .add_redaction(
            300.0,
            400.0,
            RedactionMode::MuteAudio,
            "Persoonlijk gebedspunt",
        )
        .expect("add mute redaction");

    shell
        .step_ingest
        .rebuild_synced_waveform_from_audio_state(-40.0, -18.0);
    assert_eq!(shell.step_ingest.waveform_samples.len(), 64);

    // Bars inside [300..400s] (bar index ~9 on 2400s timeline) must be at the floor (<= 0.06)
    let redacted_bar_idx = ((350.0 / 2400.0) * 64.0) as usize;
    assert!(
        shell.step_ingest.waveform_samples[redacted_bar_idx] <= 0.06,
        "redacted waveform bar must drop to silence floor, got {}",
        shell.step_ingest.waveform_samples[redacted_bar_idx]
    );

    // Average bar height in OpenMic Zone B (1000..1800s) must be > 2.2x higher than unredacted ClosedMic Zone A (500..800s)
    let zone_a_bars = &shell.step_ingest.waveform_samples[14..22];
    let zone_b_bars = &shell.step_ingest.waveform_samples[28..48];
    let avg_a: f32 = zone_a_bars.iter().sum::<f32>() / (zone_a_bars.len() as f32);
    let avg_b: f32 = zone_b_bars.iter().sum::<f32>() / (zone_b_bars.len() as f32);
    assert!(
        avg_b > avg_a * 2.2,
        "Zone B OpenMic waveform ({avg_b:.3}) must be > 2.2x louder than Zone A ClosedMic ({avg_a:.3})"
    );

    // Verify live playhead output meter levels (bar_amp, raw_dbfs, restored_dbfs)
    shell.step_ingest.playhead_sec = 350.0; // Inside MuteAudio redaction
    let (amp_mute, raw_mute, rest_mute) =
        shell.step_ingest.current_playhead_audio_levels(-40.0, -18.0, -16.0);
    assert!(amp_mute <= 0.06);
    assert!(raw_mute <= -80.0);
    assert!(rest_mute <= -80.0);

    shell.step_ingest.playhead_sec = 600.0; // Inside Zone A ClosedMic
    let (_amp_a, raw_a, rest_a) =
        shell.step_ingest.current_playhead_audio_levels(-40.0, -18.0, -16.0);
    assert!(raw_a < -30.0, "raw Zone A level must reflect quiet mic ({raw_a})");
    assert!(
        (rest_a - (-16.0)).abs() < 4.0,
        "restored Zone A level must be boosted near -16 LUFS ({rest_a})"
    );

    shell.step_ingest.playhead_sec = 1400.0; // Inside Zone B OpenMic
    let (_amp_b, raw_b, rest_b) =
        shell.step_ingest.current_playhead_audio_levels(-40.0, -18.0, -16.0);
    assert!(raw_b > raw_a + 12.0, "raw Zone B ({raw_b}) must be louder than raw Zone A ({raw_a})");
    assert!((rest_b - (-16.0)).abs() < 4.0);
}

#[test]
fn test_tc_krx_050_beamer_16x9_overlay_and_realtime_9x16_short_preview() {
    // SC-050-01: Beamerteam 16:9 source monitor with crop overlays + instant pure-Rust 9:16 Short preview
    let profile =
        ChurchProfile::load_from_path(Path::new("config/church_profile.json")).expect("profile");
    let ((src_w, src_h, src_rgba_25), (out_w, out_h, out_rgba_25)) =
        ShortsCompositor::render_beamer_demo_pair_rgba(
            &profile,
            25.0,
            "Jozua 6:1-21 — De Muren van Jericho",
            "Bij geen van beide! Ik ben de bevelhebber van het leger van de HEER.",
        )
        .expect("render beamer demo pair at 25%");
    assert_eq!((src_w, src_h), (640, 360));
    assert_eq!(src_rgba_25.len(), (640 * 360 * 4) as usize);
    assert_eq!((out_w, out_h), (1080, 1920));
    assert_eq!(out_rgba_25.len(), (1080 * 1920 * 4) as usize);

    let (_, (_, _, out_rgba_84)) = ShortsCompositor::render_beamer_demo_pair_rgba(
        &profile,
        84.0,
        "Jozua 6:1-21 — De Muren van Jericho",
        "Bij geen van beide! Ik ben de bevelhebber van het leger van de HEER.",
    )
    .expect("render beamer demo pair at 84%");

    // Moving camera_crop_x_pct from 25% to 84% must visibly change the speaker camera zone in the 9:16 frame
    assert_ne!(
        out_rgba_25, out_rgba_84,
        "9:16 preview must update dynamically when camera_crop_x_pct moves"
    );

    // StepShortsStudio populates both 16:9 source overlay and 9:16 preview immediately without external FFmpeg
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens);
    shell.step_shorts.refresh_instant_9x16_preview();
    assert!(shell.step_shorts.preview_frame_rgba.is_some());
    assert!(shell.step_shorts.source_overlay_rgba.is_some());
    assert!(
        shell.step_shorts.can_approve_gate3(),
        "Controle 3 must be directly approvable in WASM/Studio with instant 9:16 preview"
    );
}

#[test]
fn test_tc_krx_051_live_home_laptop_bridge_session_sync() {
    // SC-051-01: LiveBridgeService & BridgeSessionBundle roundtrip between home laptop and webapp
    let tokens = StudioThemeTokens::default();
    let mut laptop_shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens.clone());
    laptop_shell.step_ingest.set_in_point(88.0);
    laptop_shell.step_ingest.set_out_point(2120.0);
    laptop_shell.step_audio.set_zone_split_sec(740.0);
    laptop_shell.step_audio.closed_mic_lufs = -38.4;
    laptop_shell.step_audio.open_mic_lufs = -17.9;
    laptop_shell.step_shorts.set_camera_crop_x_pct(68.0);

    let bundle: BridgeSessionBundle = laptop_shell.export_bridge_session_bundle("Jaco-Laptop-Thuis");
    let json_payload = serde_json::to_string(&bundle).expect("serialize bundle");

    let transport = FakeBridgeTransport {
        response_body: json_payload,
        seen_urls: Mutex::new(Vec::new()),
    };

    let mut web_shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens);
    web_shell.bridge_url = "https://keryx-baken.trycloudflare.com".to_string();
    let fetched = LiveBridgeService::fetch_session_bundle(&transport, &web_shell.bridge_url)
        .expect("fetch bridge bundle");
    web_shell
        .apply_bridge_session_bundle(&fetched)
        .expect("apply bridge bundle to web shell");

    assert!(web_shell.bridge_connected);
    assert!((web_shell.step_ingest.in_point_sec - 88.0).abs() < 0.01);
    assert!((web_shell.step_ingest.out_point_sec - 2120.0).abs() < 0.01);
    assert!((web_shell.step_audio.zone_split_sec - 740.0).abs() < 0.01);
    assert!((web_shell.step_shorts.camera_crop_x_pct - 68.0).abs() < 0.01);
    assert!(web_shell.step_shorts.preview_frame_rgba.is_some());
    web_shell
        .validate_invariants()
        .expect("web shell invariants hold after bridge sync");
}
