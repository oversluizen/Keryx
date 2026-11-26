//! COTS Integration & Combinatorial State Tests for Mijlpaal 3 (`v0.9.0`):
//! - `WP-3.1 / TC-KRX-043`: Multi-Church White-Label, Splitscreen Calibration Wizard & 1-Camera Mode (`rfd`)
//! - `WP-3.2 / TC-KRX-044`: Data-Driven `i18n` (`NL / EN / DE / ES`) & First-Run Tool Preflight Wizard
//!
//! Normative References:
//! - SPEC-001 §12 (`REQ-KRX-043-01`..`05`, `SC-043-01`..`04`)
//! - SPEC-001 §13 (`REQ-KRX-044-01`..`04`, `SC-044-01`..`03`)

use egui_macview::{theme::MacAppearance, MacTheme};
use keryx::config::{
    ChurchProfile, CropRect, I18nCatalog, ShortsCompositionMode, StudioLocale,
};
use keryx::domain::{CalibrationWizardState, ShortsCompositor};
use keryx::services::{ExternalToolKind, PreflightVerifier};
use keryx::ui::{StudioShell, StudioTab, StudioThemeTokens};
use std::path::Path;
use tempfile::tempdir;

#[test]
fn test_tc_krx_043_single_camera_center_crop_and_splitscreen_stack_modes() {
    // SC-043-01: Default config/church_profile.json deserializes to SplitscreenStack
    let mut profile =
        ChurchProfile::load_from_path(Path::new("config/church_profile.json")).expect("load profile");
    assert_eq!(
        profile.shorts_stack_layout.composition_mode,
        ShortsCompositionMode::SplitscreenStack
    );

    let stack_filter = ShortsCompositor::build_single_input_video_filter_complex(
        &profile,
        "outv",
        Some(84.0),
        60.0,
    );
    assert!(stack_filter.contains("[logo]"));
    assert!(stack_filter.contains("[slide]"));
    assert!(stack_filter.contains("[cam]"));

    // SC-043-02: SingleCameraCenterCrop mode crops a 9:16 vertical strip centered around camera_crop_x_pct
    // and scales to 1080x1920 in both FFmpeg filtergraph and pure-Rust RGBA compositor
    profile.shorts_stack_layout.composition_mode = ShortsCompositionMode::SingleCameraCenterCrop;
    let single_cam_filter = ShortsCompositor::build_single_input_video_filter_complex(
        &profile,
        "outv",
        Some(50.0),
        60.0,
    );
    assert!(
        single_cam_filter.contains("crop=606:1080:657:0"),
        "expected centered 9:16 crop on 1920x1080, got: {single_cam_filter}"
    );
    assert!(single_cam_filter.contains("scale=1080:1920"));
    assert!(single_cam_filter.contains("setsar=1:1,setdar=9/16[outv]"));

    // Pure-Rust RGBA compositor in SingleCameraCenterCrop mode
    let src_w = 1920u32;
    let src_h = 1080u32;
    let mut src_rgba = vec![0u8; (src_w * src_h * 4) as usize];
    for y in 0..src_h {
        for x in 0..src_w {
            let idx = ((y * src_w + x) * 4) as usize;
            if (600..1300).contains(&x) {
                // Center region painted distinct emerald green
                src_rgba[idx] = 20;
                src_rgba[idx + 1] = 210;
                src_rgba[idx + 2] = 90;
                src_rgba[idx + 3] = 255;
            } else {
                src_rgba[idx] = 10;
                src_rgba[idx + 1] = 10;
                src_rgba[idx + 2] = 40;
                src_rgba[idx + 3] = 255;
            }
        }
    }

    let (out_w, out_h, out_rgba) = ShortsCompositor::compose_9x16_stack_rgba_frame(
        &src_rgba,
        src_w,
        src_h,
        &profile,
        Some(50.0),
    )
    .expect("compose 9x16 single camera frame");
    assert_eq!((out_w, out_h), (1080, 1920));
    let mid_idx = ((960 * out_w + 540) * 4) as usize;
    assert_eq!(out_rgba[mid_idx + 1], 210, "center pixel must come from center crop");
}

#[test]
fn test_tc_krx_043_calibration_wizard_bounds_validation_and_atomic_profile_save() {
    // SC-043-03 & SC-043-04: CalibrationWizardState bounding-box checks and multi-church white-label atomic save
    let base_profile =
        ChurchProfile::load_from_path(Path::new("config/church_profile.json")).expect("load profile");
    let mut wizard = CalibrationWizardState::from_profile(&base_profile);

    // Out-of-bounds camera rectangle (1600 + 500 > 1920) must be rejected
    wizard.camera_rect = CropRect {
        x: 1600,
        y: 540,
        width: 500,
        height: 540,
    };
    assert!(
        wizard.build_validated_profile().is_err(),
        "out-of-bounds camera_rect must be rejected"
    );

    // Fix rectangle and configure a white-label partner church
    wizard.camera_rect = CropRect {
        x: 1280,
        y: 540,
        width: 640,
        height: 540,
    };
    wizard.church_name = "Gereformeerde Kerk Voorbeeld".to_string();
    wizard.short_name = "GK Voorbeeld".to_string();
    wizard.website_url = "https://www.gkvoorbeeld.nl".to_string();
    wizard.composition_mode = ShortsCompositionMode::SingleCameraCenterCrop;

    let dir = tempdir().expect("tempdir");
    let target_path = dir.path().join("gk_voorbeeld_profile.json");
    let saved_profile = wizard
        .save_to_path(&target_path)
        .expect("save calibrated white-label church profile");

    assert!(target_path.is_file());
    assert!(!dir.path().join("gk_voorbeeld_profile.json.tmp").exists());

    let reloaded = ChurchProfile::load_from_path(&target_path).expect("reload saved profile");
    assert_eq!(reloaded, saved_profile);
    assert_eq!(reloaded.church_name, "Gereformeerde Kerk Voorbeeld");
    assert_eq!(
        reloaded.shorts_stack_layout.composition_mode,
        ShortsCompositionMode::SingleCameraCenterCrop
    );

    // Non-HTTPS website_url must be rejected
    wizard.website_url = "http://onveilig.nl".to_string();
    assert!(wizard.build_validated_profile().is_err());
}

#[test]
fn test_tc_krx_044_i18n_four_locales_and_studio_shell_language_switch() {
    // SC-044-01 & SC-044-02: Verify all 4 locales (NL, EN, DE, ES) and StudioShell::set_locale
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(MacTheme::new(MacAppearance::Anthracite), tokens);
    assert_eq!(shell.locale, StudioLocale::Nl);

    for locale in [
        StudioLocale::Nl,
        StudioLocale::En,
        StudioLocale::De,
        StudioLocale::Es,
    ] {
        let cat = I18nCatalog::for_locale(locale);
        cat.validate().expect("catalog must be valid");
        assert!(!cat.ollama_language_directive().trim().is_empty());

        shell.set_locale(locale);
        assert_eq!(shell.locale, locale);
        assert_eq!(shell.tab_name(StudioTab::IngestCut), cat.step1_title);
        assert_eq!(shell.tab_name(StudioTab::AudioZones), cat.step2_title);
        assert_eq!(shell.tab_name(StudioTab::TextMetadata), cat.step3_title);
        assert_eq!(shell.tab_name(StudioTab::ShortsStudio), cat.step4_title);
        shell
            .validate_invariants()
            .expect("shell invariants valid in all 4 locales");
    }
}

#[test]
fn test_tc_krx_044_first_run_preflight_wizard_probe_and_remediation_hints() {
    // SC-044-03: PreflightVerifier::probe_environment with live tool and missing tool override
    let overrides = vec![
        (
            ExternalToolKind::DeepFilter,
            "nonexistent_keryx_deepfilter_bin_xyz".to_string(),
        ),
        (
            ExternalToolKind::WhisperCli,
            "python3_forbidden_wrapper".to_string(),
        ),
    ];

    for locale in [
        StudioLocale::Nl,
        StudioLocale::En,
        StudioLocale::De,
        StudioLocale::Es,
    ] {
        let report = PreflightVerifier::probe_environment(Some(&overrides), locale);
        assert_eq!(report.tools.len(), 6);
        assert!(!report.all_required_ready);
        assert!(!report.summary_line.trim().is_empty());

        // FFmpeg is installed on this workstation and must probe as available
        let ffmpeg_probe = report
            .tools
            .iter()
            .find(|t| t.kind == ExternalToolKind::Ffmpeg)
            .expect("ffmpeg entry");
        assert!(ffmpeg_probe.available, "ffmpeg should be available");
        assert!(!ffmpeg_probe.version_line.trim().is_empty());

        // Missing DeepFilter binary must be marked unavailable with a non-empty localized remediation hint
        let df_probe = report
            .tools
            .iter()
            .find(|t| t.kind == ExternalToolKind::DeepFilter)
            .expect("deep-filter entry");
        assert!(!df_probe.available);
        assert!(!df_probe.remediation_hint.trim().is_empty());

        // Zero-Python violation on WhisperCli override must be caught and marked unavailable
        let whisper_probe = report
            .tools
            .iter()
            .find(|t| t.kind == ExternalToolKind::WhisperCli)
            .expect("whisper-cli entry");
        assert!(!whisper_probe.available);
        assert!(whisper_probe.remediation_hint.contains("Zero-Python"));
    }
}
