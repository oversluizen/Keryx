//! COTS Integration & Combinatorial State Tests for Mijlpaal 2 (`WP-2.1 / TC-KRX-041`)
//! and Cross-Target WebAssembly Verification (`REQ-KRX-047-04`).
//!
//! Normative References:
//! - SPEC-001 §9 (`REQ-KRX-047-04`, `SC-047-05`)
//! - SPEC-001 §10 (`REQ-KRX-041-01`..`06`, `SC-041-01`..`06`)

use egui_macview::{
    theme::MacAppearance, MacDate, MacDatePickerElementFlags, MacTheme,
};
use keryx::domain::{RedactionMode, ShortDurationFitness, ShortHighlightCandidate};
use keryx::ui::{
    format_mac_date_iso8601, parse_iso8601_to_mac_date, StudioShell, StudioTab, StudioThemeTokens,
};
use std::collections::BTreeSet;
use std::process::Command;

#[test]
fn test_tc_krx_041_mac_date_picker_per_slot_iso8601_sync_and_invalid_date_rejection() {
    // SC-041-01 & SC-041-02: Bidirectional MacDate <-> ISO-8601, leap-year/month-boundary stepping,
    // per-slot (1..=3) schedule persistence, and invalid date rejection (e.g., 2026-02-30).
    let d1 = MacDate {
        year: 2026,
        month: 11,
        day: 15,
        hour: 18,
        minute: 30,
        second: 0,
    };
    let iso1 = format_mac_date_iso8601(d1);
    assert_eq!(iso1, "2026-11-15T18:30:00Z");
    let parsed1 = parse_iso8601_to_mac_date(&iso1).expect("valid ISO-8601 date");
    assert_eq!(parsed1, d1);

    // Reject impossible calendar dates like February 30th or month 13
    assert!(
        parse_iso8601_to_mac_date("2026-02-30T19:00:00Z").is_err(),
        "2026-02-30 must be rejected"
    );
    assert!(
        parse_iso8601_to_mac_date("2026-13-01T19:00:00Z").is_err(),
        "month 13 must be rejected"
    );

    // Month boundary stepping (Jan 31 -> Feb in non-leap year 2026 clamps day to 28)
    let mut step_date = MacDate {
        year: 2026,
        month: 1,
        day: 31,
        hour: 19,
        minute: 0,
        second: 0,
    };
    step_date.step_segment(
        1,
        MacDatePickerElementFlags::DateAndTime,
        1,
    );
    assert_eq!(step_date.month, 2);
    assert_eq!(step_date.day, 28);

    // Per-slot MacDate & schedule_mode_idx persistence across Short 1 and Short 2
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens);

    let cand1 = ShortHighlightCandidate {
        title: "Short 1: Genade".to_string(),
        start_sec: 100.0,
        end_sec: 160.0,
        duration_sec: 60.0,
        midpoint_sec: 130.0,
        fitness: ShortDurationFitness::Optimal,
        spoken_text: "Genade is vrij.".to_string(),
        srt_rows: vec![(
            "00:00:00,000".to_string(),
            "00:00:05,000".to_string(),
            "Genade is vrij.".to_string(),
        )],
    };
    let cand2 = ShortHighlightCandidate {
        title: "Short 2: Vrede".to_string(),
        start_sec: 300.0,
        end_sec: 355.0,
        duration_sec: 55.0,
        midpoint_sec: 327.5,
        fitness: ShortDurationFitness::Optimal,
        spoken_text: "Vrede zij u.".to_string(),
        srt_rows: vec![(
            "00:00:00,000".to_string(),
            "00:00:05,000".to_string(),
            "Vrede zij u.".to_string(),
        )],
    };

    shell.step_shorts.apply_short_candidate(&cand1);
    shell.step_shorts.set_schedule_mode(1);
    shell.step_shorts.set_scheduled_mac_date(d1);
    assert_eq!(shell.step_shorts.scheduled_iso8601, "2026-11-15T18:30:00Z");

    let d2 = MacDate {
        year: 2026,
        month: 11,
        day: 18,
        hour: 9,
        minute: 15,
        second: 0,
    };
    shell.step_shorts.apply_short_candidate(&cand2);
    shell.step_shorts.set_schedule_mode(1);
    shell.step_shorts.set_scheduled_mac_date(d2);
    assert_eq!(shell.step_shorts.scheduled_iso8601, "2026-11-18T09:15:00Z");

    // Switch back to Slot 0 (Short 1) and verify its MacDate and ISO-8601 were preserved
    shell.step_shorts.select_short_highlight(0);
    assert_eq!(shell.step_shorts.scheduled_date, d1);
    assert_eq!(shell.step_shorts.scheduled_iso8601, "2026-11-15T18:30:00Z");
    assert_eq!(shell.step_shorts.schedule_mode_idx, 1);

    // Switch to Slot 1 (Short 2) and verify its MacDate and ISO-8601 were preserved
    shell.step_shorts.select_short_highlight(1);
    assert_eq!(shell.step_shorts.scheduled_date, d2);
    assert_eq!(shell.step_shorts.scheduled_iso8601, "2026-11-18T09:15:00Z");
    shell
        .validate_invariants()
        .expect("valid shell invariants");

    // SC-041-05: Corrupt MacDate must fail validate_invariants()
    shell.step_shorts.scheduled_date.month = 13;
    assert!(shell.validate_invariants().is_err());
}

#[test]
fn test_tc_krx_041_mac_player_view_transport_live_play_loop_and_teleprompter_sync() {
    // SC-041-03: MacPlayerView scrubbing, live advance_playback(dt) play-loop with playback_rate,
    // teleprompter sync (active_playhead_segment), and automatic pause at out_point_sec / short_end_sec.
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens);

    let first_start = shell.step_ingest.transcript.segments[0].start as f32;
    let second_start = shell.step_ingest.transcript.segments[1].start as f32;
    shell.step_ingest.playhead_sec = first_start;
    shell.step_ingest.player_rate = 1.5;
    shell.step_ingest.is_playing_preview = true;

    let dt = ((second_start - first_start) / 1.5) + 0.2;
    shell.step_ingest.advance_playback(dt as f64);
    assert!(shell.step_ingest.playhead_sec >= second_start);
    assert_eq!(shell.step_ingest.active_playhead_segment, Some(1));
    assert!(shell.step_ingest.is_playing_preview);

    // Advancing past out_point_sec clamps to out_point_sec and pauses playback automatically
    let out_pt = shell.step_ingest.out_point_sec;
    shell.step_ingest.advance_playback(10_000.0);
    assert!((shell.step_ingest.playhead_sec - out_pt).abs() < 0.01);
    assert!(!shell.step_ingest.is_playing_preview);

    // Step 4 Short player transport loop
    shell.step_shorts.set_short_range(100.0, 160.0);
    shell.step_shorts.short_is_playing = true;
    shell.step_shorts.short_player_progress = 0.0;
    shell.step_shorts.advance_short_playback(30.0);
    assert!((shell.step_shorts.short_player_progress - 0.5).abs() < 0.01);
    assert!(shell.step_shorts.short_is_playing);

    shell.step_shorts.advance_short_playback(40.0);
    assert!((shell.step_shorts.short_player_progress - 1.0).abs() < 0.01);
    assert!(!shell.step_shorts.short_is_playing);

    // SC-041-05: Corrupt player_volume must fail validate_invariants()
    shell.step_ingest.player_volume = 1.5;
    assert!(shell.validate_invariants().is_err());
}

#[test]
fn test_tc_krx_041_mac_disclosure_group_trailing_add_and_headless_render() {
    // SC-041-04: Headless rendering of Step 1 and Step 4 with MacDisclosureGroup, MacPlayerView,
    // and MacDatePicker in both collapsed and expanded states.
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens);
    shell.step_shorts.set_schedule_mode(1);
    shell.step_shorts.calendar_disclosure_open = true;
    shell.step_ingest.redaction_disclosure_open = true;

    let ctx = egui::Context::default();
    for tab in [StudioTab::IngestCut, StudioTab::ShortsStudio] {
        shell.set_active_tab(tab);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            shell.show(ui);
        });
        out.textures_delta.clear();
    }

    // Collapse both disclosure groups and verify headless render + state preservation
    shell.step_ingest.redaction_disclosure_open = false;
    shell.step_shorts.calendar_disclosure_open = false;
    for tab in [StudioTab::IngestCut, StudioTab::ShortsStudio] {
        shell.set_active_tab(tab);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            shell.show(ui);
        });
        out.textures_delta.clear();
    }
    shell
        .validate_invariants()
        .expect("invariants hold after headless render");
}

#[test]
fn test_tc_krx_041_wasm32_target_cross_compile_and_studio_snapshot_undo_redo() {
    // SC-041-06: Content-aware StudioSnapshot Undo/Redo across domain edits
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens);

    let orig_in = shell.step_ingest.in_point_sec;
    let orig_redact_len = shell.step_ingest.redactions.len();
    let orig_split = shell.step_audio.zone_split_sec;
    let orig_crop = shell.step_shorts.camera_crop_x_pct;
    let orig_date = shell.step_shorts.scheduled_date;
    let christmas_date = MacDate {
        year: 2026,
        month: 12,
        day: 25,
        hour: 10,
        minute: 0,
        second: 0,
    };

    shell.record_studio_snapshot();
    shell.step_ingest.set_in_point(orig_in + 25.0);
    shell
        .step_ingest
        .add_redaction(
            orig_in + 30.0,
            orig_in + 40.0,
            RedactionMode::MuteAudio,
            "Test",
        )
        .expect("valid redaction");
    shell.step_audio.set_zone_split_sec(orig_split + 45.0);
    shell.step_shorts.set_camera_crop_x_pct(55.0);
    shell.step_shorts.set_scheduled_mac_date(christmas_date);

    let mut sel = BTreeSet::new();
    sel.insert(0);
    assert_eq!(shell.step_ingest.redactions.len(), orig_redact_len + 1);

    // Undo restores all edited studio state atomically
    shell.undo();
    assert!((shell.step_ingest.in_point_sec - orig_in).abs() < 0.01);
    assert_eq!(shell.step_ingest.redactions.len(), orig_redact_len);
    assert!((shell.step_audio.zone_split_sec - orig_split).abs() < 0.01);
    assert!((shell.step_shorts.camera_crop_x_pct - orig_crop).abs() < 0.01);
    assert_eq!(shell.step_shorts.scheduled_date, orig_date);
    shell
        .validate_invariants()
        .expect("invariants valid after undo");

    // Redo re-applies the edited studio state
    shell.redo();
    assert!((shell.step_ingest.in_point_sec - (orig_in + 25.0)).abs() < 0.01);
    assert_eq!(shell.step_ingest.redactions.len(), orig_redact_len + 1);
    assert!((shell.step_audio.zone_split_sec - (orig_split + 45.0)).abs() < 0.01);
    assert!((shell.step_shorts.camera_crop_x_pct - 55.0).abs() < 0.01);
    assert_eq!(shell.step_shorts.scheduled_date, christmas_date);
    shell
        .validate_invariants()
        .expect("invariants valid after redo");

    // SC-047-05 / REQ-KRX-047-04: Real `cargo check --target wasm32-unknown-unknown` verification
    let status = Command::new("cargo")
        .args(["check", "--target", "wasm32-unknown-unknown", "-q"])
        .status()
        .expect("spawn cargo check --target wasm32-unknown-unknown");
    assert!(
        status.success(),
        "cargo check --target wasm32-unknown-unknown must succeed with exit code 0"
    );
}
