//! Normative COTS Testsuite for Milestone 1 (`WP-1.1 / TC-KRX-038`):
//! Live Step 2 `ffmpeg astats` Audio-Zone Scan, 10s A/B Audio-Preview (`hound` + `rodio`),
//! and Controle 1 Gated Atomic Two-Zone DSP Restoration Worker (`_sermon.mp4` + `_podcast.mp3`).

use approx::assert_relative_eq;
use egui::{Context, RawInput};
use egui_macview::{theme::MacAppearance, MacTheme};
use keryx::config::KeryxConfig;
use keryx::domain::{AudioZoneKind, RedactionMode, RedactionSegment};
use keryx::error::KeryxError;
use keryx::services::{AudioRestorationWorker, MediaInspector, ProcessFfmpegRunner};
use keryx::ui::{StudioShell, StudioTab, StudioThemeTokens};
use std::path::Path;

/// Synthesizes a 20-second two-zone MP4 test video via `ffmpeg`:
/// - `0..10s`: quiet 440 Hz tone at `-44 dBFS` (`ClosedMic`)
/// - `10..20s`: normal 440 Hz tone at `-22 dBFS` (`OpenMic`)
fn create_synthetic_two_zone_mp4(out_mp4: &Path) {
    let ffmpeg_bin = ProcessFfmpegRunner::resolve_media_binary(Path::new("ffmpeg"));
    let args: Vec<String> = [
        "-y",
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=320x180:r=10:d=20",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=44100:duration=10",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=44100:duration=10",
        "-filter_complex",
        "[1:a]volume=-40dB[a0];[2:a]volume=-18dB[a1];[a0][a1]concat=n=2:v=0:a=1[aout]",
        "-map",
        "0:v",
        "-map",
        "[aout]",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-c:a",
        "aac",
        "-b:a",
        "128k",
        &out_mp4.to_string_lossy(),
    ]
    .into_iter()
    .map(String::from)
    .collect();

    let status = std::process::Command::new(ffmpeg_bin)
        .args(&args)
        .status()
        .expect("spawn synthetic two-zone ffmpeg");
    assert!(status.success(), "synthetic two-zone MP4 generation must succeed");
}

#[test]
fn test_tc_krx_038_live_astats_zone_scan_and_ab_preview_hound_verification() {
    let mut config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
        .expect("load keryx_config.json");
    config.audio_restoration.min_zone_duration_seconds = 3.0;

    let tmp = tempfile::tempdir().expect("tempdir");
    let synth_mp4 = tmp.path().join("SYNTH038_raw.mp4");
    create_synthetic_two_zone_mp4(&synth_mp4);

    // SC-038-01: Invalid bounds must fail with KeryxError::Validation
    assert!(AudioRestorationWorker::build_astats_scan_args(&synth_mp4, 15.0, 10.0).is_err());
    assert!(AudioRestorationWorker::build_astats_scan_args(&synth_mp4, -1.0, 10.0).is_err());
    assert!(AudioRestorationWorker::build_astats_scan_args(&synth_mp4, f64::NAN, 10.0).is_err());

    // SC-038-02: Live ffmpeg astats scan over [0.0, 20.0] detects ClosedMic (0..10s) and OpenMic (10..20s)
    let scan = AudioRestorationWorker::scan_and_detect_zones(
        Path::new("ffmpeg"),
        &synth_mp4,
        0.0,
        20.0,
        &config.audio_restoration,
    )
    .expect("live astats scan on synthetic two-zone MP4 must succeed");

    assert_eq!(scan.zones.len(), 2);
    assert_eq!(scan.zones[0].kind, AudioZoneKind::ClosedMic);
    assert_eq!(scan.zones[1].kind, AudioZoneKind::OpenMic);
    assert!((scan.zone_split_sec - 10.0).abs() <= 1.5, "split={} expected ~10.0", scan.zone_split_sec);
    assert!(scan.closed_mic_lufs < scan.open_mic_lufs - 15.0);

    // SC-038-03: Generate 10s A/B preview WAVs around zone_split_sec and inspect samples via hound
    let preview = AudioRestorationWorker::generate_ab_preview_wavs(
        Path::new("ffmpeg"),
        &synth_mp4,
        "SYNTH038",
        0.0,
        20.0,
        scan.zone_split_sec,
        scan.closed_mic_lufs,
        scan.open_mic_lufs,
        &config.audio_restoration,
        tmp.path(),
    )
    .expect("10s A/B preview WAV extraction must succeed");

    assert!(!preview.filter_complex.contains("dynaudnorm"));
    assert!(preview.preview_a_raw_wav.is_file());
    assert!(preview.preview_b_restored_wav.is_file());

    let rms_a_first_half = AudioRestorationWorker::compute_wav_half_rms(&preview.preview_a_raw_wav, true)
        .expect("hound inspect raw first half");
    let rms_b_first_half = AudioRestorationWorker::compute_wav_half_rms(&preview.preview_b_restored_wav, true)
        .expect("hound inspect restored first half");

    assert!(
        rms_b_first_half > rms_a_first_half * 3.0,
        "Restored ClosedMic half RMS ({rms_b_first_half:.1}) must be significantly boosted over raw ({rms_a_first_half:.1})"
    );
}

#[test]
fn test_tc_krx_038_gate1_enforced_atomic_sermon_mp4_and_podcast_mp3_render() {
    let mut config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
        .expect("load keryx_config.json");
    config.audio_restoration.min_zone_duration_seconds = 3.0;

    let tmp = tempfile::tempdir().expect("tempdir");
    let synth_mp4 = tmp.path().join("SYNTH038_raw.mp4");
    create_synthetic_two_zone_mp4(&synth_mp4);

    let clips_dir = tmp.path().join("Clips");
    let podcast_dir = tmp.path().join("Podcast");
    std::fs::create_dir_all(&clips_dir).expect("clips dir");
    std::fs::create_dir_all(&podcast_dir).expect("podcast dir");

    let redactions = vec![
        RedactionSegment::new(2.0, 4.0, RedactionMode::MuteAudio, "Gedempte naam"),
        RedactionSegment::new(14.0, 16.0, RedactionMode::SpliceCut, "Geknipt intermezzo"),
    ];

    // SC-038-04: gate1_approved == false MUST block rendering with KeryxError::GateNotApproved
    let blocked = AudioRestorationWorker::render_restored_sermon_and_podcast(
        Path::new("ffmpeg"),
        &synth_mp4,
        "SYNTH038",
        0.0,
        20.0,
        10.0,
        -43.0,
        -21.0,
        &redactions,
        false,
        &config.audio_restoration,
        &clips_dir,
        &podcast_dir,
    );
    assert!(matches!(
        blocked,
        Err(KeryxError::GateNotApproved { ref gate, .. }) if gate.contains('1')
    ));
    assert!(!clips_dir.join("SYNTH038_sermon.mp4").exists());
    assert!(!podcast_dir.join("SYNTH038_podcast.mp3").exists());

    // SC-038-05: gate1_approved == true renders both _sermon.mp4 and _podcast.mp3 atomically (net duration ~18s due to 2s SpliceCut)
    let rendered = AudioRestorationWorker::render_restored_sermon_and_podcast(
        Path::new("ffmpeg"),
        &synth_mp4,
        "SYNTH038",
        0.0,
        20.0,
        10.0,
        -43.0,
        -21.0,
        &redactions,
        true,
        &config.audio_restoration,
        &clips_dir,
        &podcast_dir,
    )
    .expect("approved Gate 1 render must succeed");

    assert!(rendered.sermon_mp4_path.is_file());
    assert!(rendered.podcast_mp3_path.is_file());
    assert!(!clips_dir.join("SYNTH038_sermon.tmp.mp4").exists());
    assert!(!podcast_dir.join("SYNTH038_podcast.tmp.mp3").exists());

    let mp4_dur = MediaInspector::probe_duration_seconds(Path::new("ffprobe"), &rendered.sermon_mp4_path)
        .expect("probe rendered sermon mp4");
    assert_relative_eq!(mp4_dur, 18.0, epsilon = 1.0);
}

#[test]
fn test_tc_krx_038_ui_step2_worker_gate1_invalidation_and_playback() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);

    let tmp = tempfile::tempdir().expect("tempdir");
    let synth_mp4 = tmp.path().join("SYNTH038_raw.mp4");
    create_synthetic_two_zone_mp4(&synth_mp4);

    shell.step_ingest.active_video_id = "SYNTH038".to_string();
    shell.step_ingest.video_path = synth_mp4.to_string_lossy().to_string();
    shell.step_ingest.duration_sec = 20.0;
    shell.step_ingest.in_point_sec = 0.0;
    shell.step_ingest.out_point_sec = 20.0;
    shell.step_ingest.redactions.clear();

    shell.set_active_tab(StudioTab::AudioZones);
    shell.spawn_step2_zone_scan();
    shell.wait_for_step2_audio_worker(std::time::Duration::from_secs(15));
    assert!(!shell.step_audio.is_processing);
    assert!((shell.step_audio.zone_split_sec - 10.0).abs() <= 1.5);
    assert!(!shell.step_audio.gate1_approved);

    shell.spawn_step2_ab_preview();
    shell.wait_for_step2_audio_worker(std::time::Duration::from_secs(15));
    assert!(shell.step_audio.preview_a_wav_path.is_some());
    assert!(shell.step_audio.preview_b_wav_path.is_some());

    // Headless-safe rodio playback toggle and stop
    shell.step_audio.play_preview_a();
    shell.step_audio.play_preview_b();
    shell.step_audio.stop_preview_playback();

    shell.step_audio.approve_gate1();
    assert!(shell.step_audio.gate1_approved);

    shell.spawn_step2_full_restoration_in_dirs(tmp.path(), tmp.path());
    shell.wait_for_step2_audio_worker(std::time::Duration::from_secs(20));
    assert!(shell.step_audio.restored_sermon_mp4_path.is_some());
    assert!(shell.step_audio.restored_podcast_mp3_path.is_some());
    shell.validate_invariants().expect("invariants valid after render");

    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        shell.show(ui);
    });
    out.textures_delta.clear();

    // SC-038-06: Mutating zone_split_sec or Step 1 trim/redactions invalidates Gate 1 and clears rendered paths
    shell.step_audio.set_zone_split_sec(11.0);
    assert!(!shell.step_audio.gate1_approved);
    assert!(shell.step_audio.restored_sermon_mp4_path.is_none());
    assert!(shell.step_audio.restored_podcast_mp3_path.is_none());
    shell.validate_invariants().expect("invariants valid after invalidation");
}
