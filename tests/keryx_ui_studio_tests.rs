//! ISO/IEC/IEEE 29119-3:2021 Integration & COTS Test Suite for Keryx Studio UI.
//!
//! Normative References:
//! - SPEC-001 (Keryx Architecture & Workflow):
//!   - `TC-KRX-018`: macOS Studio Shell & Navigation (3-column SplitView, OutlineView, MenuBar, CanvasFooter, Undo, Toast)
//!   - `TC-KRX-019`: Step 1 & 2 Ingest, Cut & Audio-Zones (PathControl, TrimScrubber with TimelineZones, LevelIndicator, Progress, Gate 1)
//!   - `TC-KRX-020`: Step 3 Text & YouTube Metadata (SegmentedControl, TableView for Chapters/Q&A, TokenField, Locked Footer, Gate 2)
//!   - `TC-KRX-021`: Step 4 Shorts Studio (9:16 Preview Frame, TableView for SRT, YT/IG switch, Gate 3 enabled on preview)
//! - GL-1015: De Verankeringswet & Software Engineering Standards.

use egui::{Context, RawInput};
use egui_macview::{theme::MacAppearance, MacTheme};
use keryx::ui::{
    StepAudioZones, StepIngestCut, StepShortsStudio, StepTextMetadata, StudioShell, StudioTab,
    StudioThemeTokens,
};

fn run_ui_pass(ctx: &Context, mut f: impl FnMut(&mut egui::Ui)) {
    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        f(ui);
    });
    out.textures_delta.clear();
}

/// TC-KRX-018: 3-column macOS Studio Shell layout, OutlineView navigation,
/// MenuBar, CanvasFooter (24pt budget), UndoManager and Toast notifications.
#[test]
fn test_tc_krx_018_studio_shell_navigation_and_decorations() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::DarkAqua);
    let tokens = StudioThemeTokens::default();

    let mut shell = StudioShell::new(theme, tokens);

    // Initial state: active tab is IngestCut
    assert_eq!(shell.active_tab, StudioTab::IngestCut);
    assert_eq!(shell.undo_manager.can_undo(), false);

    // Verify initial service status
    assert!(!shell.service_status.is_empty());

    // Trigger tab switch to AudioZones and push undo snapshot
    shell.set_active_tab(StudioTab::AudioZones);
    assert_eq!(shell.active_tab, StudioTab::AudioZones);
    assert_eq!(shell.undo_manager.can_undo(), true);

    // Undo should restore IngestCut tab
    shell.undo();
    assert_eq!(shell.active_tab, StudioTab::IngestCut);
    assert_eq!(shell.undo_manager.can_redo(), true);

    shell.redo();
    assert_eq!(shell.active_tab, StudioTab::AudioZones);

    // Test Toast Manager notification
    shell.toast_manager.info("Audio analyse gestart...");
    assert!(shell.toast_manager.active_count() >= 1);

    // Headless UI render verification
    let mut rendered_shapes = 0;
    let mut out = ctx.run(RawInput::default(), |ctx| {
        shell.show(ctx);
    });
    rendered_shapes += out.shapes.len();
    out.textures_delta.clear();

    assert!(
        rendered_shapes > 0,
        "StudioShell must render shapes into the egui context"
    );
    assert_eq!(
        shell.canvas_footer_height(),
        24.0,
        "Canvas footer must adhere strictly to 24pt AppKit budget"
    );
}

/// TC-KRX-019: Step 1 & 2 Ingest, Cut & Audio-Zones:
/// `MacPathControl` for script & raw video;
/// `MacTrimScrubber` with `MacTimelineZone`s (`ClosedMic` 0..351s, `OpenMic` 351..3849s);
/// `MacLevelIndicator` for LUFS (-44.0 vs -13.0) and True Peak (-1.0 dB);
/// `MacProgressIndicator` and Gate 1 Approval.
#[test]
fn test_tc_krx_019_ingest_cut_and_audio_zones() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Aqua);
    let tokens = StudioThemeTokens::default();

    // 1. Ingest & Cut Step
    let mut step1 = StepIngestCut::new(
        "04 Inner World/My Life/Topics/Homiletiek/Preken/2026-11-01-preek-genocide-ot-cherem-gesproken-tekst.md",
        "D:\\Video\\YTXGTFGjgu0_raw.mp4",
        0.0,
        3849.0,
        3849.0,
    );

    assert_eq!(step1.in_point_sec, 0.0);
    assert_eq!(step1.out_point_sec, 3849.0);
    assert_eq!(step1.duration_sec, 3849.0);

    run_ui_pass(&ctx, |ui| {
        step1.show(ui, &theme, &tokens);
    });

    // Adjust trim points
    step1.set_in_point(12.5);
    step1.set_out_point(3800.0);
    assert_eq!(step1.in_point_sec, 12.5);
    assert_eq!(step1.out_point_sec, 3800.0);

    // 2. Audio Zones Step
    let mut step2 = StepAudioZones::new(
        351.0,  // zone jump at 351s
        -44.0,  // ClosedMic raw LUFS
        -22.0,  // OpenMic raw LUFS
        -13.0,  // Restored target LUFS
        -1.0,   // True peak dB
    );

    assert_eq!(step2.zone_split_sec, 351.0);
    assert_eq!(step2.closed_mic_lufs, -44.0);
    assert_eq!(step2.open_mic_lufs, -22.0);
    assert_eq!(step2.gate1_approved, false);

    run_ui_pass(&ctx, |ui| {
        step2.show(ui, &theme, &tokens);
    });

    // Approve Gate 1
    step2.approve_gate1();
    assert_eq!(step2.gate1_approved, true);

    // Set progress
    step2.set_progress(0.75, true);
    assert_eq!(step2.progress, 0.75);
    assert_eq!(step2.is_processing, true);

    run_ui_pass(&ctx, |ui| {
        step2.show(ui, &theme, &tokens);
    });
}

/// TC-KRX-020: Step 3 Text & YouTube Metadata:
/// `MacSegmentedControl` switching between Markdown text and YouTube metadata;
/// `MacTableView` for Chapters and Q&A pairs;
/// `MacTokenField` for tags with character budget counter (<= 500 chars);
/// Locked church footer from `ChurchProfile` (`www.ebghetbaken.nl`, `evangelische baptistengemeente`);
/// Gate 2 Approval and YouTube Update button.
#[test]
fn test_tc_krx_020_text_and_youtube_metadata() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::DarkAqua);
    let tokens = StudioThemeTokens::default();

    let locked_footer = "Over Evangelische Baptistengemeente Het Baken:\n\
                         Wij zijn een open en gastvrije geloofsgemeenschap.\n\
                         Website: https://www.ebghetbaken.nl";

    let mut step3 = StepTextMetadata::new(
        "# Jozua 6: Jericho en de Ban\n\nPreektekst...",
        "Jozua 6 | Preek Ds. J. Oversluizen",
        "Samenvatting van de preek over Jozua 6.",
        locked_footer,
        vec![
            "Jozua 6".to_string(),
            "Preek".to_string(),
            "EBG Het Baken".to_string(),
        ],
        500,
    );

    // Add chapters
    step3.add_chapter("00:00:00", "Inleiding en Schriftlezing Jozua 6");
    step3.add_chapter("00:05:51", "De betekenis van Cherem (de ban)");
    assert_eq!(step3.chapters.len(), 2);

    // Add Q&A
    step3.add_qa(
        "Is de banvloek in het OT moreel te verantwoorden?",
        "Het vraagt een diepgaand verstaan van Gods heiligheid en het verbondskader.",
    );
    assert_eq!(step3.qa_pairs.len(), 1);

    // Verify tag budget
    assert!(step3.tags_char_count() <= 500);
    assert!(!step3.is_over_tag_budget());

    // Switch between segmented tabs
    assert_eq!(step3.selected_tab, 0);
    step3.set_selected_tab(1);
    assert_eq!(step3.selected_tab, 1);

    // Locked church footer invariant
    assert!(step3.locked_church_footer.contains("www.ebghetbaken.nl"));
    assert!(step3
        .locked_church_footer
        .to_lowercase()
        .contains("evangelische baptistengemeente"));

    // Render pass
    run_ui_pass(&ctx, |ui| {
        step3.show(ui, &theme, &tokens);
    });

    // Gate 2 approval
    assert_eq!(step3.gate2_approved, false);
    step3.approve_gate2();
    assert_eq!(step3.gate2_approved, true);

    // YouTube update
    assert_eq!(step3.youtube_updated, false);
    step3.mark_youtube_updated();
    assert_eq!(step3.youtube_updated, true);
}

/// TC-KRX-021: Step 4 Shorts Studio & Headless UI Render:
/// 9:16 Preview display (`MacThumbnailCell` / `MacCard`) for selected shorts;
/// `MacTableView` for word-timed `.srt` lines;
/// `MacSegmentedControl` + `MacTokenField` for YouTube Shorts vs Instagram Reels;
/// Gate 3 Approval button is disabled when `preview_frame_path` is `None`
/// and enabled when a valid preview frame path is present.
#[test]
fn test_tc_krx_021_shorts_studio_and_preview_gate() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Aqua);
    let tokens = StudioThemeTokens::default();

    let titles = vec![
        "Bij geen van beide! — Wie staat er aan jouw kant?".to_string(),
        "Aan de andere kant van het graf".to_string(),
    ];

    let mut step4 = StepShortsStudio::new(titles);

    assert_eq!(step4.shorts_titles.len(), 2);
    assert_eq!(step4.selected_short_idx, 0);
    assert_eq!(step4.gate3_approved, false);
    assert_eq!(step4.can_approve_gate3(), false);

    // Add SRT subtitle rows
    step4.add_srt_line("00:00:00,500", "00:00:02,100", "Bij geen van beide!");
    step4.add_srt_line("00:00:02,150", "00:00:04,300", "Dat is het antwoord");
    assert_eq!(step4.srt_lines.len(), 2);

    // Add hashtags
    step4.add_yt_tag("Shorts");
    step4.add_yt_tag("Jozua");
    step4.add_ig_hashtag("#geloof");
    step4.add_ig_hashtag("#preek");

    // Without preview frame, Gate 3 CANNOT be approved
    assert_eq!(step4.can_approve_gate3(), false);

    // Headless UI render pass without preview
    run_ui_pass(&ctx, |ui| {
        step4.show(ui, &theme, &tokens);
    });

    // Provide preview frame path
    step4.set_preview_frame_path(Some("D:\\Video\\shorts_preview_frame_01.png".to_string()));
    assert_eq!(step4.can_approve_gate3(), true);

    // Approve Gate 3
    let approved = step4.approve_gate3();
    assert_eq!(approved, true);
    assert_eq!(step4.gate3_approved, true);

    // Switch platform tab
    assert_eq!(step4.selected_platform, 0);
    step4.set_platform(1);
    assert_eq!(step4.selected_platform, 1);

    // Headless UI render pass with preview
    run_ui_pass(&ctx, |ui| {
        step4.show(ui, &theme, &tokens);
    });
}
