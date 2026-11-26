//! COTS Integration & Combinatorial State Tests for Mijlpaal 2 (`WP-2.2 / TC-KRX-042`):
//! Crash-Safe Workspace Checkpointing, Atomic File Writes & Subprocess Cancel/Watchdog.
//!
//! Normative References:
//! - SPEC-001 §11 (`REQ-KRX-042-01`..`05`, `SC-042-01`..`05`)

use egui_macview::{theme::MacAppearance, MacDate, MacTheme};
use keryx::domain::RedactionMode;
use keryx::services::{
    SubprocessCancelToken, WorkspaceCheckpoint, WorkspaceCheckpointService,
};
use keryx::ui::{StudioShell, StudioTab, StudioThemeTokens};
use std::fs;
use std::process::Command;
use std::thread;
use std::time::Duration;
use tempfile::tempdir;

#[test]
fn test_tc_krx_042_atomic_workspace_checkpoint_roundtrip_and_corruption_guard() {
    // SC-042-01 & SC-042-02: Atomic `.tmp` -> `keryx_workspace_state.json` roundtrip across all 4 steps
    // and rejection of corrupt/invalid checkpoints without altering active shell state.
    let dir = tempdir().expect("create temp dir");
    let cp_path = dir.path().join("keryx_workspace_state.json");

    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens.clone());

    shell.set_active_tab(StudioTab::TextMetadata);
    shell.step_ingest.set_in_point(42.0);
    shell.step_ingest.set_out_point(2150.0);
    shell.step_ingest.playhead_sec = 512.0;
    shell
        .step_ingest
        .add_redaction(120.0, 145.0, RedactionMode::MuteAudio, "Privacy naam")
        .expect("valid redaction");

    shell.step_audio.set_zone_split_sec(640.0);
    shell.step_audio.closed_mic_lufs = -36.5;
    shell.step_audio.open_mic_lufs = -19.2;
    shell.step_audio.approve_gate1();

    shell.step_text.markdown_text = "# Herstelde Preektekst\n\nVolledige inhoud.".to_string();
    shell.step_text.youtube_title = "Jozua 6 | De Muren van Jericho".to_string();
    shell.step_text.approve_gate2();

    let target_date = MacDate {
        year: 2026,
        month: 11,
        day: 22,
        hour: 18,
        minute: 45,
        second: 0,
    };
    shell.step_shorts.set_short_range(200.0, 260.0);
    shell.step_shorts.set_camera_crop_x_pct(72.0);
    shell.step_shorts.set_schedule_mode(1);
    shell.step_shorts.set_scheduled_mac_date(target_date);
    shell.step_shorts.caption = "Korte overdenking uit Jozua 6.".to_string();

    shell
        .save_checkpoint_to_path(&cp_path)
        .expect("save atomic workspace checkpoint");

    assert!(cp_path.is_file(), "final checkpoint file must exist");
    assert!(
        !dir.path().join("keryx_workspace_state.json.tmp").exists(),
        ".tmp staging file must have been atomically renamed"
    );

    let mut restored = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens);
    restored
        .load_checkpoint_from_path(&cp_path)
        .expect("load workspace checkpoint");

    assert_eq!(restored.active_tab, StudioTab::TextMetadata);
    assert!((restored.step_ingest.in_point_sec - 42.0).abs() < 0.01);
    assert!((restored.step_ingest.out_point_sec - 2150.0).abs() < 0.01);
    assert!((restored.step_ingest.playhead_sec - 512.0).abs() < 0.01);
    assert!((restored.step_audio.zone_split_sec - 640.0).abs() < 0.01);
    assert!(restored.step_audio.gate1_approved);
    assert_eq!(
        restored.step_text.markdown_text,
        "# Herstelde Preektekst\n\nVolledige inhoud."
    );
    assert_eq!(
        restored.step_text.youtube_title,
        "Jozua 6 | De Muren van Jericho"
    );
    assert!(restored.step_text.gate2_approved);
    assert!((restored.step_shorts.camera_crop_x_pct - 72.0).abs() < 0.01);
    assert_eq!(restored.step_shorts.schedule_mode_idx, 1);
    assert_eq!(restored.step_shorts.scheduled_date, target_date);
    assert_eq!(
        restored.step_shorts.scheduled_iso8601,
        "2026-11-22T18:45:00Z"
    );
    restored
        .validate_invariants()
        .expect("restored shell satisfies all invariants");

    // SC-042-02: Corrupt checkpoint (in_point >= out_point or invalid schema_version or bad date) must be rejected
    let mut bad_cp: WorkspaceCheckpoint =
        WorkspaceCheckpointService::load_checked(&cp_path).expect("load valid checkpoint");
    bad_cp.in_point_sec = 2000.0;
    bad_cp.out_point_sec = 500.0;
    let bad_path = dir.path().join("corrupt_bounds.json");
    fs::write(
        &bad_path,
        serde_json::to_string_pretty(&bad_cp).expect("serialize bad cp"),
    )
    .expect("write bad cp");
    assert!(WorkspaceCheckpointService::load_checked(&bad_path).is_err());
    assert!(restored.load_checkpoint_from_path(&bad_path).is_err());
    assert!((restored.step_ingest.in_point_sec - 42.0).abs() < 0.01);
}

#[test]
fn test_tc_krx_042_subprocess_cancel_token_and_watchdog_timeout() {
    // SC-042-03: Subprocess cancellation via SubprocessCancelToken
    let token = SubprocessCancelToken::new();
    let token_clone = token.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(80));
        token_clone.cancel();
    });

    let mut cmd_cancel = Command::new("ping");
    cmd_cancel.args(["-n", "6", "127.0.0.1"]);
    let res_cancel = WorkspaceCheckpointService::run_command_with_watchdog(
        &mut cmd_cancel,
        Duration::from_secs(10),
        &token,
        "test-proces annulering",
    );
    let err_msg = res_cancel
        .expect_err("cancelled process must return Err")
        .to_string();
    assert!(
        err_msg.contains("geannuleerd"),
        "expected cancellation message, got: {err_msg}"
    );

    // SC-042-04: Subprocess watchdog timeout termination
    let fresh_token = SubprocessCancelToken::new();
    let mut cmd_timeout = Command::new("ping");
    cmd_timeout.args(["-n", "6", "127.0.0.1"]);
    let res_timeout = WorkspaceCheckpointService::run_command_with_watchdog(
        &mut cmd_timeout,
        Duration::from_millis(120),
        &fresh_token,
        "test-proces watchdog",
    );
    let timeout_msg = res_timeout
        .expect_err("timed-out process must return Err")
        .to_string();
    assert!(
        timeout_msg.contains("time-out") || timeout_msg.contains("Watchdog"),
        "expected watchdog timeout message, got: {timeout_msg}"
    );
}

#[test]
fn test_tc_krx_042_temp_artifact_cleanup_preserves_final_outputs() {
    // SC-042-05: cleanup_temp_artifacts removes .tmp, .tmp.mp4, .tmp.mp3, .tmp.wav while keeping finished outputs
    let dir = tempdir().expect("create temp dir");
    let f_tmp1 = dir.path().join("YTXGTFGjgu0_sermon.tmp.mp4");
    let f_tmp2 = dir.path().join("YTXGTFGjgu0_podcast.tmp.mp3");
    let f_tmp3 = dir.path().join("keryx_workspace_state.json.tmp");
    let f_final1 = dir.path().join("YTXGTFGjgu0_sermon.mp4");
    let f_final2 = dir.path().join("YTXGTFGjgu0_podcast.mp3");

    for p in [&f_tmp1, &f_tmp2, &f_tmp3, &f_final1, &f_final2] {
        fs::write(p, b"artifact").expect("write test file");
    }

    let removed = WorkspaceCheckpointService::cleanup_temp_artifacts(dir.path())
        .expect("cleanup temp artifacts");
    assert_eq!(removed, 3);
    assert!(!f_tmp1.exists());
    assert!(!f_tmp2.exists());
    assert!(!f_tmp3.exists());
    assert!(f_final1.is_file(), "finished sermon mp4 must be preserved");
    assert!(f_final2.is_file(), "finished podcast mp3 must be preserved");
}
