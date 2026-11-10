//! ISO/IEC/IEEE 29119-3:2021 Integration & COTS Test Suite for Keryx Studio UI.
//!
//! Normative References:
//! - SPEC-001 (Keryx Architecture & Workflow):
//!   - `TC-KRX-018`: macOS Studio Shell & Navigation (3-column SplitView, OutlineView, MenuBar, CanvasFooter, Undo, Toast)
//!   - `TC-KRX-019`: Step 1 & 2 Ingest, Cut & Audio-Zones (PathControl, TrimScrubber with TimelineZones, LevelIndicator, Progress, Gate 1)
//!   - `TC-KRX-020`: Step 3 Text & YouTube Metadata (SegmentedControl, TableView for Chapters/Q&A, TokenField, Locked Footer, Gate 2)
//!   - `TC-KRX-021`: Step 4 Shorts Studio (9:16 Preview Frame, TableView for SRT, YT/IG switch, Gate 3 enabled on preview)
//!   - `TC-KRX-022`: Three-Way Studio Appearance Mode (Aqua, Anthracite default, DarkAqua & Visuals Sync)
//! - GL-1015: De Verankeringswet & Software Engineering Standards.

use egui::{Context, RawInput};
use egui_macview::{
    theme::{MacAppearance, WindowControlsStyle},
    MacTheme,
};
use keryx::ui::{
    StepAudioZones, StepIngestCut, StepShortsStudio, StepTextMetadata, StudioApp, StudioShell,
    StudioTab, StudioThemeTokens,
};

fn run_ui_pass(ctx: &Context, mut f: impl FnMut(&mut egui::Ui)) {
    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        f(ui);
    });
    out.textures_delta.clear();
}

/// TC-KRX-018: 3-column macOS Studio Shell layout, OutlineView navigation,
/// NativeHost window controls style (no duplicate title bar or traffic lights),
/// MenuBar, CanvasFooter (24pt budget), UndoManager and Toast notifications.
#[test]
fn test_tc_krx_018_studio_shell_navigation_and_decorations() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::DarkAqua);
    let tokens = StudioThemeTokens::default();

    let mut shell = StudioShell::new(theme, tokens);

    // NativeHost window controls style invariant: outer OS frame owns titlebar and window controls
    assert_eq!(
        shell.window_controls_style,
        WindowControlsStyle::NativeHost,
        "StudioShell must default to WindowControlsStyle::NativeHost on Windows"
    );
    assert_eq!(
        shell.theme.window_controls_style(),
        WindowControlsStyle::NativeHost,
        "StudioShell theme must synchronize WindowControlsStyle::NativeHost"
    );

    let app = StudioApp::new(MacAppearance::Anthracite);
    assert_eq!(
        app.shell.window_controls_style,
        WindowControlsStyle::NativeHost
    );
    assert_eq!(
        app.shell.theme.window_controls_style(),
        WindowControlsStyle::NativeHost
    );

    // Initial state: active tab is IngestCut
    assert_eq!(shell.active_tab, StudioTab::IngestCut);
    assert!(!shell.undo_manager.can_undo());

    // Verify initial service status
    assert!(!shell.service_status.is_empty());

    // Trigger tab switch to AudioZones and push undo snapshot
    shell.set_active_tab(StudioTab::AudioZones);
    assert_eq!(shell.active_tab, StudioTab::AudioZones);
    assert!(shell.undo_manager.can_undo());

    // Undo should restore IngestCut tab
    shell.undo();
    assert_eq!(shell.active_tab, StudioTab::IngestCut);
    assert!(shell.undo_manager.can_redo());

    shell.redo();
    assert_eq!(shell.active_tab, StudioTab::AudioZones);

    // Test Toast Manager notification
    shell.toast_manager.info("Audio analyse gestart...");
    assert!(shell.toast_manager.active_count() >= 1);

    // Headless UI render verification
    let mut full_out = ctx.run_ui(RawInput::default(), |ui| {
        shell.show(ui);
    });
    full_out.textures_delta.clear();

    // Verify no duplicate window title or traffic lights are painted in the toolbar region
    let toolbar_h = shell.theme.toolbar_metrics().height_compact.points();
    let (tl_close_fill, _) = shell.theme.traffic_light_close();
    for clipped in &full_out.shapes {
        match &clipped.shape {
            egui::epaint::Shape::Text(text_shape) if text_shape.pos.y <= toolbar_h => {
                let rendered_text = text_shape.galley.text();
                assert!(
                    !rendered_text.contains("Keryx Studio"),
                    "Toolbar must not render a duplicate window title (`{rendered_text}`)"
                );
            }
            egui::epaint::Shape::Circle(circle_shape) if circle_shape.center.y <= toolbar_h => {
                assert_ne!(
                    circle_shape.fill, tl_close_fill,
                    "Toolbar must not render duplicate traffic light close button under NativeHost"
                );
            }
            _ => {}
        }
    }

    assert_eq!(
        shell.canvas_footer_height(),
        24.0,
        "Canvas footer must adhere strictly to 24pt AppKit budget"
    );

    // Verify direct mutation of `window_controls_style` synchronizes into `shell.theme` and `egui::Context` on `show()`
    shell.window_controls_style = WindowControlsStyle::WindowsCaptionButtons;
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });
    assert_eq!(
        shell.theme.window_controls_style(),
        WindowControlsStyle::WindowsCaptionButtons
    );
    assert_eq!(
        MacTheme::from_ctx(&ctx).window_controls_style(),
        WindowControlsStyle::WindowsCaptionButtons
    );
    shell.window_controls_style = WindowControlsStyle::NativeHost;
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });
    assert_eq!(
        shell.theme.window_controls_style(),
        WindowControlsStyle::NativeHost
    );
    assert_eq!(
        MacTheme::from_ctx(&ctx).window_controls_style(),
        WindowControlsStyle::NativeHost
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
        351.0, // zone jump at 351s
        -44.0, // ClosedMic raw LUFS
        -22.0, // OpenMic raw LUFS
        -13.0, // Restored target LUFS
        -1.0,  // True peak dB
    );

    assert_eq!(step2.zone_split_sec, 351.0);
    assert_eq!(step2.closed_mic_lufs, -44.0);
    assert_eq!(step2.open_mic_lufs, -22.0);
    assert!(!step2.gate1_approved);

    run_ui_pass(&ctx, |ui| {
        step2.show(ui, &theme, &tokens);
    });

    // Approve Gate 1
    step2.approve_gate1();
    assert!(step2.gate1_approved);

    // Set progress
    step2.set_progress(0.75, true);
    assert_eq!(step2.progress, 0.75);
    assert!(step2.is_processing);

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
    assert!(!step3.gate2_approved);
    step3.approve_gate2();
    assert!(step3.gate2_approved);

    // YouTube update
    assert!(!step3.youtube_updated);
    step3.mark_youtube_updated();
    assert!(step3.youtube_updated);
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
    assert!(!step4.gate3_approved);
    assert!(!step4.can_approve_gate3());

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
    assert!(!step4.can_approve_gate3());

    // Headless UI render pass without preview
    run_ui_pass(&ctx, |ui| {
        step4.show(ui, &theme, &tokens);
    });

    // Provide a fake nonexistent preview frame path -> Gate 3 MUST REMAIN BLOCKED (HIGH-2)
    step4.set_preview_frame_path(Some("D:\\Video\\shorts_preview_frame_01.png".to_string()));
    assert!(
        !step4.can_approve_gate3(),
        "HIGH-2: Fake nonexistent preview path on disk must never allow Gate 3 approval"
    );

    // Provide a real existing preview file on disk -> Gate 3 becomes approvable
    let tmp_dir = tempfile::tempdir().expect("tempdir must succeed");
    let real_preview_file = tmp_dir.path().join("shorts_preview_frame_01.png");
    std::fs::write(&real_preview_file, b"PNG_PREVIEW_STUB").expect("write preview stub");
    step4.set_preview_frame_path(Some(real_preview_file.to_string_lossy().into_owned()));
    assert!(step4.can_approve_gate3());

    // Approve Gate 3
    let approved = step4.approve_gate3();
    assert!(approved);
    assert!(step4.gate3_approved);

    // Switch platform tab
    assert_eq!(step4.selected_platform, 0);
    step4.set_platform(1);
    assert_eq!(step4.selected_platform, 1);

    // Headless UI render pass with preview
    run_ui_pass(&ctx, |ui| {
        step4.show(ui, &theme, &tokens);
    });
}

/// TC-KRX-022: Three-Way Studio Appearance Mode (Aqua, Anthracite, DarkAqua):
/// - Initial appearance defaults to `MacAppearance::Anthracite`;
/// - Dynamic switching between `Aqua`, `Anthracite`, and `DarkAqua` via segmented control;
/// - Visuals and surface colors 100% delegated to `egui_macview::MacTheme`;
/// - Invariant: Anthracite `window_background` is strictly darker than Aqua and slate-blue distinct from DarkAqua.
#[test]
fn test_tc_krx_022_three_way_appearance_modes() {
    let ctx = Context::default();
    let config_path = std::path::Path::new("config/keryx_config.json");
    let config = keryx::config::KeryxConfig::load_from_path(config_path)
        .expect("keryx_config.json must load successfully");

    assert_eq!(config.ui.default_appearance, "anthracite");

    // Initialize with default Anthracite appearance
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);

    assert_eq!(shell.appearance_idx, 1);
    assert_eq!(shell.theme.appearance, MacAppearance::Anthracite);

    // Initial headless UI render pass in Anthracite
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });

    // 1. Switch to Aqua (Light)
    shell.set_appearance(MacAppearance::Aqua, Some(&ctx));
    assert_eq!(shell.appearance_idx, 0);
    assert_eq!(shell.theme.appearance, MacAppearance::Aqua);
    assert_eq!(
        shell.theme.window_controls_style(),
        WindowControlsStyle::NativeHost
    );
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });

    // 2. Switch to Anthracite (Studio Intermediate)
    shell.set_appearance(MacAppearance::Anthracite, Some(&ctx));
    assert_eq!(shell.appearance_idx, 1);
    assert_eq!(shell.theme.appearance, MacAppearance::Anthracite);
    assert_eq!(
        shell.theme.window_controls_style(),
        WindowControlsStyle::NativeHost
    );
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });

    // 3. Switch to DarkAqua (Dark)
    shell.set_appearance(MacAppearance::DarkAqua, Some(&ctx));
    assert_eq!(shell.appearance_idx, 2);
    assert_eq!(shell.theme.appearance, MacAppearance::DarkAqua);
    assert_eq!(
        shell.theme.window_controls_style(),
        WindowControlsStyle::NativeHost
    );
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });

    // Invariant: Verify Anthracite surface colors via MacTheme
    let aqua_theme = MacTheme::new(MacAppearance::Aqua);
    let anthracite_theme = MacTheme::new(MacAppearance::Anthracite);
    let dark_theme = MacTheme::new(MacAppearance::DarkAqua);

    let aqua_bg = aqua_theme.window_background();
    let anthracite_bg = anthracite_theme.window_background();
    let dark_bg = dark_theme.window_background();

    assert!(
        anthracite_bg.r() < aqua_bg.r(),
        "Anthracite must be darker than Aqua"
    );
    assert!(
        anthracite_bg.g() < aqua_bg.g(),
        "Anthracite must be darker than Aqua"
    );
    assert!(
        anthracite_bg.b() < aqua_bg.b(),
        "Anthracite must be darker than Aqua"
    );

    // Anthracite blue channel (62) gives it the cool studio slate hue, strictly distinct from dark aqua (50)
    assert!(
        anthracite_bg.b() > dark_bg.b(),
        "Anthracite slate blue must exceed DarkAqua neutral gray"
    );
}

/// TC-KRX-027: Studio UI Integration for Pastoral Redaction/Censorship,
/// Podcast RSS & Channels (Spotify, Apple Podcasts, YouTube Music),
/// 4 Socials Toggles (YT, IG, FB, TikTok), Schedule Selector, Camera X-Focus Slider,
/// WhatsApp Share Copy, and Dutch "Controle 1/2/3" labels.
#[test]
fn test_tc_krx_027_studio_ui_redaction_podcast_socials_and_dutch_controles() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();

    let mut shell = StudioShell::new(theme.clone(), tokens.clone());

    // 1. Step 1: Add Pastoral Redaction / Censorship intervals and verify RedactionPlan
    assert_eq!(shell.step_ingest.redactions.len(), 1); // Seeded with 1 default Q&A pastoral redaction
    shell
        .step_ingest
        .add_redaction(
            2100.0,
            2115.0,
            keryx::domain::RedactionMode::MuteAudio,
            "Persoonlijke naam tijdens zaalvraag",
        )
        .expect("Valid redaction interval must be added");
    assert_eq!(shell.step_ingest.redactions.len(), 2);

    let plan = shell
        .step_ingest
        .build_redaction_plan()
        .expect("RedactionPlan must validate");
    assert_eq!(plan.segments.len(), 2);

    run_ui_pass(&ctx, |ui| {
        shell.step_ingest.show(ui, &theme, &tokens);
    });

    // 2. Step 3: Switch to Tab 2 (Podcast RSS & Kanalen) and verify Spotify/Apple/YT Music toggles
    assert!(shell.step_text.podcast_spotify_enabled);
    assert!(shell.step_text.podcast_apple_enabled);
    assert!(shell.step_text.podcast_youtube_music_enabled);
    shell.step_text.set_selected_tab(2);
    assert_eq!(shell.step_text.selected_tab, 2);

    run_ui_pass(&ctx, |ui| {
        shell.step_text.show(ui, &theme, &tokens);
    });

    shell.step_text.mark_podcast_published();
    assert!(shell.step_text.podcast_published);

    // 3. Step 4: Verify 4 Socials toggles, schedule mode, camera X-focus slider, and WhatsApp share
    assert!(shell.step_shorts.publish_yt_shorts);
    assert!(shell.step_shorts.publish_ig_reels);
    assert!(shell.step_shorts.publish_fb_reels);
    assert!(shell.step_shorts.publish_tiktok);

    shell.step_shorts.set_schedule_mode(1); // Inplannen
    assert_eq!(shell.step_shorts.schedule_mode_idx, 1);

    shell.step_shorts.publish_tiktok = false;
    let social_post = shell.step_shorts.build_social_post();
    assert_eq!(social_post.platforms.len(), 3);
    assert!(!social_post
        .platforms
        .contains(&keryx::services::SocialPlatform::TikTok));
    assert!(matches!(
        social_post.schedule,
        keryx::services::PublishSchedule::Scheduled { .. }
    ));
    shell.step_shorts.publish_tiktok = true;

    shell.step_shorts.set_camera_crop_x_pct(82.5);
    assert_eq!(shell.step_shorts.camera_crop_x_pct, 82.5);
    let profile = keryx::config::ChurchProfile::load_from_path(std::path::Path::new(
        "config/church_profile.json",
    ))
    .unwrap();
    let custom_filter = keryx::domain::ShortsCompositor::build_stack_filter_complex_with_focus(
        &profile,
        "in.mp4",
        "logo.png",
        "out",
        Some(shell.step_shorts.camera_crop_x_pct),
    );
    assert!(custom_filter.ends_with("setsar=1:1,setdar=9/16[out]"));

    let wa_text = shell.step_shorts.copy_whatsapp_share_text();
    assert!(shell.step_shorts.whatsapp_share_copied);
    assert!(wa_text.contains("ebghetbaken.nl"));

    run_ui_pass(&ctx, |ui| {
        shell.step_shorts.show(ui, &theme, &tokens);
    });

    // 4. Verify Dutch "Controle 1/2/3" labels in full StudioShell render (no raw English "Gate 1/2/3" in UI shapes)
    let mut full_out = ctx.run_ui(RawInput::default(), |ui| {
        shell.show(ui);
    });
    full_out.textures_delta.clear();

    let mut found_controle_label = false;
    for clipped in &full_out.shapes {
        if let egui::epaint::Shape::Text(text_shape) = &clipped.shape {
            let txt = text_shape.galley.text();
            if txt.contains("Controle 1") || txt.contains("PUBLICATIE CONTROLES") {
                found_controle_label = true;
            }
            assert!(
                !txt.contains("Gate 1") && !txt.contains("Gate 2") && !txt.contains("Gate 3"),
                "English jargon 'Gate 1/2/3' must be replaced by Dutch 'Controle 1/2/3' in UI, found: `{txt}`"
            );
        }
    }
    assert!(
        found_controle_label,
        "Inspector must render Dutch 'Controle 1' / 'PUBLICATIE CONTROLES' labels"
    );
}

/// TC-KRX-031: Studio UI Integration for Video Library Overview, Multi-Criteria Filter Bar,
/// and Bidirectional Interactive Text <-> Video Selector (jumping playhead, creating Key Sermon Short,
/// censoring selected sentence, and snapping In/Out points).
#[test]
fn test_tc_krx_031_studio_ui_video_library_filters_and_interactive_text_video_selector() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();

    let mut shell = StudioShell::new(theme.clone(), tokens.clone());

    // 1. Video Library & Filter Bar in Step 1
    assert!(
        shell.step_ingest.catalog.len() >= 3,
        "Step 1 must be seeded with a multi-video sermon catalog"
    );
    assert_eq!(shell.step_ingest.filtered_catalog().len(), 3);

    // Filter by status: Nieuw (NewRaw)
    shell
        .step_ingest
        .set_status_filter(keryx::domain::VideoFilterStatus::NewRaw);
    let new_videos = shell.step_ingest.filtered_catalog();
    assert_eq!(new_videos.len(), 1);
    assert_eq!(new_videos[0].video_id, "kL9xP2mQvR4");

    // Select that filtered video and verify workspace synchronization across all steps & Inspector
    shell.select_video_by_id("kL9xP2mQvR4");
    assert_eq!(shell.step_ingest.active_video_id, "kL9xP2mQvR4");
    assert!(shell.step_ingest.video_path.contains("kL9xP2mQvR4"));
    assert!(shell.step_text.youtube_title.contains("Jozua 7"));
    assert!(shell.active_sermon_details().contains("Jozua 7:1-26"));
    assert!(shell.step_shorts.shorts_titles[0].contains("Achan"));

    // Reset filter and select the 1 Nov 2026 Jozua 6 sermon (YTXGTFGjgu0)
    shell
        .step_ingest
        .set_status_filter(keryx::domain::VideoFilterStatus::All);
    shell.step_ingest.set_library_search_query("Jozua 6");
    assert_eq!(shell.step_ingest.filtered_catalog().len(), 1);
    shell.select_video_by_id("YTXGTFGjgu0");
    assert_eq!(shell.step_ingest.active_video_id, "YTXGTFGjgu0");
    assert!(shell.active_sermon_details().contains("Jozua 6:1-21"));
    shell.step_ingest.set_library_search_query("");

    // 2. Interactive Text <-> Video Selector in Step 1
    assert!(
        shell.step_ingest.transcript.segments.len() >= 4,
        "Active video must load timestamped Whisper transcript segments"
    );

    // Search inside spoken sermon text for the key fragment ("bevelhebber")
    shell.step_ingest.set_transcript_search_query("bevelhebber");
    let text_matches = shell.step_ingest.filtered_transcript_matches();
    assert_eq!(text_matches.len(), 1);
    let key_seg_idx = text_matches[0].segment_index;

    // Selecting the transcript segment jumps playhead_sec to the sentence start!
    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(key_seg_idx).collect());
    assert_eq!(
        shell.step_ingest.playhead_sec,
        text_matches[0].start_sec as f32
    );

    // Clear search and select a 2-sentence key fragment to extract as a Short
    shell.step_ingest.set_transcript_search_query("");
    let mut short_sel = std::collections::BTreeSet::new();
    short_sel.insert(1);
    short_sel.insert(2);
    shell.step_ingest.select_transcript_segments(short_sel);

    let candidate = shell
        .extract_short_from_selected_text()
        .expect("Extracting Short from selected sermon text must succeed");
    assert!(candidate.title.contains("Bij geen van beide!"));
    assert_eq!(shell.active_tab, StudioTab::ShortsStudio);
    assert_eq!(
        shell.step_shorts.short_start_sec,
        candidate.start_sec as f32
    );
    assert_eq!(shell.step_shorts.short_end_sec, candidate.end_sec as f32);
    assert!(!shell.step_shorts.srt_lines.is_empty());

    // Switch back to Step 1 and test 1-click pastoral redaction from text selection
    shell.set_active_tab(StudioTab::IngestCut);
    let prev_redactions = shell.step_ingest.redactions.len();
    let mut redact_sel = std::collections::BTreeSet::new();
    redact_sel.insert(0);
    shell.step_ingest.select_transcript_segments(redact_sel);
    shell
        .step_ingest
        .redact_selected_text(
            keryx::domain::RedactionMode::MuteAudio,
            "Naam genoemd in welkom",
        )
        .expect("Redacting selected sentence must succeed");
    assert_eq!(shell.step_ingest.redactions.len(), prev_redactions + 1);

    // Re-redacting the same sentence updates its mode in place without duplicate overlap failure
    shell
        .step_ingest
        .redact_selected_text(
            keryx::domain::RedactionMode::SpliceCut,
            "Bijgewerkt naar knip",
        )
        .expect("Re-redacting same sentence must update in place");
    assert_eq!(shell.step_ingest.redactions.len(), prev_redactions + 1);

    // Test snapping In-point and Out-point to selected sentence
    let mut snap_sel = std::collections::BTreeSet::new();
    snap_sel.insert(1);
    shell.step_ingest.select_transcript_segments(snap_sel);
    shell.step_ingest.snap_in_point_to_selected_text().unwrap();
    assert_eq!(
        shell.step_ingest.in_point_sec,
        shell.step_ingest.transcript.segments[1].start as f32
    );

    let mut out_sel = std::collections::BTreeSet::new();
    out_sel.insert(3);
    shell.step_ingest.select_transcript_segments(out_sel);
    shell.step_ingest.snap_out_point_to_selected_text().unwrap();
    assert_eq!(
        shell.step_ingest.out_point_sec,
        shell.step_ingest.transcript.segments[3].end as f32
    );

    // Verify Step 4 midpoint preview generation on a missing synthetic video path does NOT fake Gate 3 approval
    shell.step_shorts.set_preview_frame_path(None);
    assert!(!shell.step_shorts.can_approve_gate3());
    let generated_preview = shell.step_shorts.generate_midpoint_preview_frame();
    assert!(generated_preview.contains("876s.png"));
    assert!(
        !shell.step_shorts.can_approve_gate3(),
        "Missing source video must not allow Gate 3 approval with a fake path"
    );

    // 3. Headless UI render verification of both Step 1 and Step 4
    let mut full_out = ctx.run_ui(RawInput::default(), |ui| {
        shell.show(ui);
    });
    full_out.textures_delta.clear();
}

/// TC-KRX-032: End-to-End Live Catalog Discovery, Real Transcript Selection,
/// Asynchronous Background FFprobe/FFmpeg Inspection, Waveform & `egui::TextureHandle` Rendering.
#[test]
fn test_tc_krx_032_live_studio_catalog_async_media_worker_and_texture_handles() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let config = keryx::config::KeryxConfig::load_from_path(std::path::Path::new(
        "config/keryx_config.json",
    ))
    .expect("keryx_config.json must load");

    // 1. Missing video file produces a clear Dutch error message off-thread without blocking UI
    let mut missing_step = StepIngestCut::new(
        "nonexistent_script.md",
        "D:\\NonExistent\\missing_video.mp4",
        0.0,
        100.0,
        100.0,
    );
    missing_step.spawn_media_inspection();
    missing_step.wait_for_media_updates(std::time::Duration::from_secs(5), Some(&ctx));
    assert!(!missing_step.is_inspecting_media);
    assert!(
        missing_step.media_status_nl.contains("niet gevonden")
            || missing_step.media_status_nl.contains("Fout"),
        "Missing media file must report clear Dutch error status, got: {}",
        missing_step.media_status_nl
    );

    // 2. Live production DB + real transcript + real .mp4 video frame & waveform pipeline
    let prod_db = std::path::Path::new(&config.paths.database_path);
    let real_mp4 = std::path::Path::new("E:\\SermonProcessor\\Temp\\Clips\\YTXGTFGjgu0_sermon.mp4");
    if prod_db.exists() && real_mp4.exists() {
        let mut shell = StudioShell::new_with_paths(theme, tokens, &config.paths);
        assert!(
            shell.step_ingest.catalog.len() >= 200,
            "StudioShell::new_with_paths must load real sermons/videos from sermons.db"
        );
        // HIGH-3 regression: live catalog entry for YTXGTFGjgu0 must NOT be overwritten by synthetic seed values on startup!
        assert_eq!(
            shell.step_ingest.in_point_sec, 0.0,
            "HIGH-3: Live YTXGTFGjgu0 in_point_sec must start at 0.0 from DB, not synthetic seed 120.0"
        );
        assert_eq!(
            shell.step_ingest.out_point_sec, 3849.0,
            "HIGH-3: Live YTXGTFGjgu0 out_point_sec must start at 3849.0 from DB, not synthetic seed 2480.0"
        );
        assert!(
            shell.step_ingest.redactions.is_empty(),
            "HIGH-3: Live YTXGTFGjgu0 redactions must start empty on first load, not polluted by synthetic seed redaction"
        );

        // Rapidly switch from YTXGTFGjgu0 (while background inspection is in flight) to wAg6W4pCWNk (no local MP4)
        shell.select_video_by_id("wAg6W4pCWNk");
        assert!(
            !shell.step_ingest.is_inspecting_media,
            "Switching to a video without a local MP4 must cancel any in-flight inspection"
        );
        assert!(
            shell.step_ingest.transcript.segments.is_empty(),
            "Video without transcript file on disk must have empty transcript segments"
        );
        shell.step_ingest.poll_media_updates(Some(&ctx));
        assert!(
            shell.step_ingest.playhead_texture.is_none(),
            "Stale background job from previous video must never pollute the newly selected video"
        );
        run_ui_pass(&ctx, |ui| {
            shell.show(ui);
        });

        // Select Fbo_djI4Knk (DB duration 0.0, real WhisperX transcript on disk) -> fallback duration & out_point must allow immediate snap/redaction
        if shell
            .step_ingest
            .catalog
            .iter()
            .any(|e| e.video_id == "Fbo_djI4Knk")
        {
            shell.select_video_by_id("Fbo_djI4Knk");
            assert!(
                shell.step_ingest.duration_sec > 1000.0 && shell.step_ingest.out_point_sec > 1000.0,
                "Transcript segment bounds must initialize fallback duration/out_point when DB duration is 0"
            );
            shell
                .step_ingest
                .select_transcript_segments(std::iter::once(1).collect());
            shell
                .step_ingest
                .snap_in_point_to_selected_text()
                .expect("Snapping In-point on transcribed video must succeed immediately");
        }

        // Select YTXGTFGjgu0 -> loads real 447-segment transcript and spawns async media inspection at 0.0s
        shell.select_video_by_id("YTXGTFGjgu0");
        assert_eq!(shell.step_ingest.transcript.segments.len(), 447);

        // Immediately search & select "geen van beide" (Jozua 5 climax) while 0.0s inspection is still in flight
        shell
            .step_ingest
            .set_transcript_search_query("geen van beide");
        let real_matches = shell.step_ingest.filtered_transcript_matches();
        assert!(
            !real_matches.is_empty(),
            "Real transcript must contain 'geen van beide' climax segment"
        );
        let key_idx = real_matches[0].segment_index;
        let mut short_sel = std::collections::BTreeSet::new();
        short_sel.insert(key_idx);
        if key_idx + 1 < shell.step_ingest.transcript.segments.len() {
            short_sel.insert(key_idx + 1);
        }
        shell.step_ingest.select_transcript_segments(short_sel);
        assert!(shell.step_ingest.playhead_sec > 2000.0);

        // A single wait_for_media_updates must complete BOTH the initial probe/waveform AND the chained frame extract at 2473s!
        shell
            .step_ingest
            .wait_for_media_updates(std::time::Duration::from_secs(15), Some(&ctx));
        assert_eq!(shell.step_ingest.duration_sec, 3849.0);
        assert_eq!(shell.step_ingest.waveform_samples.len(), 64);
        assert!(
            shell.step_ingest.playhead_texture.is_some(),
            "Step 1 must upload a real egui::TextureHandle for the playhead video frame"
        );
        let expected_suffix = format!("{:.0}s.png", shell.step_ingest.playhead_sec);
        assert!(
            shell
                .step_ingest
                .playhead_frame_path
                .as_deref()
                .unwrap_or_default()
                .contains(&expected_suffix),
            "Selecting the key sermon sentence while inspection is in flight must automatically chain and extract the real video frame at {}, got {:?}",
            expected_suffix,
            shell.step_ingest.playhead_frame_path
        );
        shell
            .extract_short_from_selected_text()
            .expect("Extracting Short from real transcript selection must succeed");
        assert_eq!(shell.active_tab, StudioTab::ShortsStudio);

        shell
            .step_shorts
            .wait_for_preview_updates(std::time::Duration::from_secs(15), Some(&ctx));
        assert!(
            shell.step_shorts.preview_texture.is_some(),
            "Step 4 must upload a real 9:16 egui::TextureHandle for the Short preview frame"
        );

        let mut full_out = ctx.run_ui(RawInput::default(), |ui| {
            shell.show(ui);
        });
        full_out.textures_delta.clear();
    }
}

/// TC-KRX-033: Reviewer-Reproduced Workflow Invariants:
/// 1. Out-of-trim sentence selection survives `show()` frames without MacTrimScrubber clamping or replacing it (NEW-HIGH-A).
/// 2. Multi-sentence selection (`len > 1`) is never collapsed to `{idx}` by playhead movement or `show()` (NEW-HIGH-B).
/// 3. Extracting a Short applies `StepIngestCut::redactions` to caption, `.srt` and range (HIGH-5).
/// 4. Switching video resets Step 4 (`short_start_sec`, `short_end_sec`, `srt_lines`, `caption`, `duration_fitness_label`, `gate3_approved`, `highlights`) (HIGH-1).
/// 5. Controle 3 requires a valid preview & publishable duration, clears on error, and resets `gate3_approved` on fragment/preview/crop change (HIGH-2 + NEW-MEDIUM-E).
/// 6. Step 1 edits (`in_point_sec`, `out_point_sec`, `redactions`) persist per video in session memory across switches without writing to `sermons.db` (HIGH-3).
/// 7. Transcript table has its own scroll offset that auto-scrolls on selection while keeping scrubber visible (HIGH-4).
/// 8. Fast sermon `.wav` is only used when its duration matches the loaded video; raw `Downloads\` videos fall back to video decode (NEW-MEDIUM-C).
/// 9. Step 4 supports 1..3 distinct highlight slots, each bound to its own range, `.srt`, caption and preview (NEW-MEDIUM-D).
/// 10. Invalid redaction/snap actions record a Dutch error and toast instead of silent `let _ =` (MEDIUM-3).
/// 11. WhatsApp copy button emits `egui::OutputCommand::CopyText` (NEW-LOW-F), and Controle 3 label is honest (NEW-LOW-G).
#[test]
fn test_tc_krx_033_reviewer_regressions_playhead_sync_multi_select_redaction_gates_and_highlights()
{
    use keryx::domain::RedactionMode;
    use keryx::ui::MediaPreviewWorker;

    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);

    // --- 1 & 2. NEW-HIGH-A & NEW-HIGH-B: Out-of-trim selection & multi-sentence selection survive show() ---
    shell.select_video_by_id("YTXGTFGjgu0");
    // Snap In-point to seg 2 (892.0s)
    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(2).collect());
    shell.step_ingest.snap_in_point_to_selected_text().unwrap();
    assert_eq!(shell.step_ingest.in_point_sec, 892.0);

    // Now select seg 0 (120.0s..144.0s), which is BEFORE in_point_sec (892.0s)!
    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(0).collect());
    assert_eq!(shell.step_ingest.playhead_sec, 120.0);
    assert!(shell.step_ingest.is_selection_outside_trim());

    // Render multiple UI frames: MacTrimScrubber must NOT clamp playhead_sec to 892.0 or replace {0} with {2}!
    for _ in 0..3 {
        run_ui_pass(&ctx, |ui| {
            shell.show(ui);
        });
    }
    assert_eq!(
        shell.step_ingest.selected_transcript_segments,
        std::iter::once(0).collect(),
        "NEW-HIGH-A: Out-of-trim sentence selection must never be overwritten during show() frames"
    );
    assert_eq!(shell.step_ingest.playhead_sec, 120.0);

    // Multi-sentence selection {1, 2} must NOT collapse when playhead moves or sync_transcript_to_playhead runs!
    let mut multi_sel = std::collections::BTreeSet::new();
    multi_sel.insert(1);
    multi_sel.insert(2);
    shell
        .step_ingest
        .select_transcript_segments(multi_sel.clone());
    shell.step_ingest.playhead_sec = 850.0;
    shell.step_ingest.sync_transcript_to_playhead();
    for _ in 0..2 {
        run_ui_pass(&ctx, |ui| {
            shell.show(ui);
        });
    }
    assert_eq!(
        shell.step_ingest.selected_transcript_segments, multi_sel,
        "NEW-HIGH-B: Multi-sentence selection must never collapse to a single sentence on playhead scrub"
    );

    // --- 3 & 6. HIGH-5 & HIGH-3: Redactions applied to Short + Step 1 session state preserved across video switch ---
    shell.step_ingest.set_in_point(100.0);
    shell.step_ingest.set_out_point(2500.0);
    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(2).collect());
    shell
        .step_ingest
        .redact_selected_text(RedactionMode::MuteAudio, "Censuur op zin 2")
        .unwrap();
    let saved_redaction_count = shell.step_ingest.redactions.len();

    // Select {1, 2} and extract Short -> seg 2 ("God kiest geen partij") is muted so only seg 1 ("Bij geen van beide!") appears!
    shell
        .step_ingest
        .select_transcript_segments(multi_sel.clone());
    let redacted_cand = shell
        .extract_short_from_selected_text()
        .expect("Extracting Short when one of two selected segments is redacted must succeed");
    assert!(redacted_cand.spoken_text.contains("Bij geen van beide!"));
    assert!(
        !redacted_cand.spoken_text.contains("God kiest geen partij"),
        "HIGH-5: Redacted segment text must not leak into Short spoken_text"
    );
    assert!(
        !shell.step_shorts.caption.contains("God kiest geen partij"),
        "HIGH-5: Redacted segment text must not leak into Step 4 caption"
    );
    assert!(
        shell
            .step_shorts
            .srt_lines
            .iter()
            .all(|(_, _, txt)| !txt.contains("God kiest geen partij")),
        "HIGH-5: Redacted segment text must not leak into Step 4 .srt rows"
    );
    assert_eq!(
        redacted_cand.end_sec, 892.0,
        "HIGH-5: Trailing MuteAudio segment (892..912s) must tighten Short end_sec to 892.0s"
    );
    assert_eq!(shell.step_shorts.short_end_sec, 892.0);

    // --- 12. NEW-MEDIUM-D: 1..3 highlights in Step 4, each bound to its own range/.srt/caption ---
    // Extract a second distinct highlight from seg 0 (120..144s)
    shell.set_active_tab(StudioTab::IngestCut);
    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(0).collect());
    let second_cand = shell
        .extract_short_from_selected_text()
        .expect("Extracting 2nd Short highlight must succeed");
    assert_eq!(shell.step_shorts.highlights.len(), 2);
    assert_eq!(shell.step_shorts.selected_short_idx, 1);
    assert_eq!(
        shell.step_shorts.short_start_sec,
        second_cand.start_sec as f32
    );

    // Switch back to highlight 0 and verify its range/caption/srt are restored
    shell.step_shorts.select_short_highlight(0);
    assert_eq!(shell.step_shorts.selected_short_idx, 0);
    assert_eq!(
        shell.step_shorts.short_start_sec,
        redacted_cand.start_sec as f32
    );
    assert!(shell.step_shorts.caption.contains("Bij geen van beide!"));

    // --- 4 & 6. HIGH-1 & HIGH-3: Switch to another video -> Step 4 resets, Step 1 edits on YTXGTFGjgu0 persist on return ---
    shell.select_video_by_id("kL9xP2mQvR4");
    assert_eq!(shell.step_shorts.short_start_sec, 0.0);
    assert_eq!(shell.step_shorts.short_end_sec, 0.0);
    assert!(shell.step_shorts.srt_lines.is_empty());
    assert!(shell.step_shorts.caption.is_empty());
    assert!(!shell.step_shorts.gate3_approved);
    assert!(shell.step_shorts.highlights.is_empty());

    // Switch back to YTXGTFGjgu0 -> Step 1 in_point_sec (100.0), out_point_sec (2500.0) and redactions are restored!
    shell.select_video_by_id("YTXGTFGjgu0");
    assert_eq!(shell.step_ingest.in_point_sec, 100.0);
    assert_eq!(shell.step_ingest.out_point_sec, 2500.0);
    assert_eq!(shell.step_ingest.redactions.len(), saved_redaction_count);

    // --- 5. HIGH-2 + NEW-MEDIUM-E: Gate 3 requires valid preview & publishable duration, resets on crop/range/error ---
    let tmp_dir = tempfile::tempdir().expect("tempdir");
    let real_preview_path = tmp_dir
        .path()
        .join("valid_preview.png")
        .to_string_lossy()
        .into_owned();
    std::fs::write(&real_preview_path, b"PNG_DATA").expect("write preview stub");

    shell.step_shorts.set_short_range(100.0, 160.0); // 60s -> Optimal (45-90s)
                                                     // Fake nonexistent path must NOT be approvable
    shell
        .step_shorts
        .set_preview_frame_path(Some("nonexistent_fake_preview.png".to_string()));
    assert!(
        !shell.step_shorts.can_approve_gate3(),
        "HIGH-2: Nonexistent preview file must not be approvable"
    );
    shell
        .step_shorts
        .set_preview_frame_path(Some(real_preview_path.clone()));
    assert!(shell.step_shorts.can_approve_gate3());
    assert!(shell.step_shorts.approve_gate3());
    assert!(shell.step_shorts.gate3_approved);

    // Changing camera_crop_x_pct must reset gate3_approved AND invalidate stale preview!
    shell.step_shorts.set_camera_crop_x_pct(65.0);
    assert!(
        !shell.step_shorts.gate3_approved,
        "NEW-MEDIUM-E: Changing camera_crop_x_pct must reset gate3_approved"
    );
    assert!(
        !shell.step_shorts.can_approve_gate3(),
        "NEW-MEDIUM-E: Changing camera_crop_x_pct must clear the stale preview from the previous crop so Controle 3 cannot be re-approved without a fresh preview"
    );

    // Re-approve, then change short range -> must reset gate3_approved and invalidate stale preview!
    shell
        .step_shorts
        .set_preview_frame_path(Some(real_preview_path.clone()));
    assert!(shell.step_shorts.approve_gate3());
    shell.step_shorts.set_short_range(100.0, 120.0); // 20s -> TooShort (< 30s)
    assert!(!shell.step_shorts.gate3_approved);
    assert!(
        !shell.step_shorts.can_approve_gate3(),
        "TooShort (< 30s) fragment must not be approvable at Controle 3"
    );

    // --- 7. HIGH-4: Transcript scroll accounts for table_header_height and Step 1 fits in 1280x840 viewport ---
    let hdr_h = StudioThemeTokens::default().table_header_height;
    let row_h = StudioThemeTokens::default().table_row_height;
    shell.step_ingest.transcript_scroll_offset.y = hdr_h + 2.0 * row_h;
    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(2).collect());
    assert_eq!(
        shell.step_ingest.transcript_scroll_offset.y,
        hdr_h + 2.0 * row_h,
        "HIGH-4: Selecting the top visible row below table_header_height must not jump transcript_scroll_offset.y"
    );
    shell.set_active_tab(StudioTab::IngestCut);
    let mut step1_viewport_out = ctx.run_ui(
        RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 840.0),
            )),
            ..Default::default()
        },
        |ui| {
            shell.show(ui);
        },
    );
    step1_viewport_out.textures_delta.clear();
    let maak_short_y = step1_viewport_out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::epaint::Shape::Text(t)
                if t.galley.text().contains("Maak Short van Tekstselectie") =>
            {
                Some(t.pos.y)
            }
            _ => None,
        })
        .expect("Maak Short button must render in Step 1");
    assert!(
        maak_short_y < 820.0,
        "HIGH-4: Scrubber, frame preview, transcript table and Maak Short button must all fit inside the 840pt window without overflowing, got y={maak_short_y}"
    );

    // --- 9. NEW-MEDIUM-C: Fast sermon WAV only used when duration matches video duration ---
    let fake_video_path =
        std::path::Path::new("E:\\SermonProcessor\\Temp\\Downloads\\9XqnGofhR_Y.mp4");
    let chosen_source = MediaPreviewWorker::resolve_fast_waveform_source_for_duration(
        "9XqnGofhR_Y",
        fake_video_path,
        6265.0,
    );
    assert_eq!(
        chosen_source, fake_video_path,
        "NEW-MEDIUM-C: Raw livestream (6265s) must not use sermon-only WAV (~2450s) for waveform"
    );
    let expected_wav_path =
        std::path::Path::new("E:\\SermonProcessor\\Temp\\Audio\\YTXGTFGjgu0_enhanced_16k.wav");
    if expected_wav_path.is_file() {
        let clip_video_path =
            std::path::Path::new("E:\\SermonProcessor\\Temp\\Clips\\YTXGTFGjgu0_sermon.mp4");
        let chosen_fast = MediaPreviewWorker::resolve_fast_waveform_source_for_duration(
            "YTXGTFGjgu0",
            clip_video_path,
            3849.0,
        );
        assert_eq!(
            chosen_fast, expected_wav_path,
            "NEW-MEDIUM-C: Clipped sermon (3849s) matching enhanced_16k.wav (~3849s) must use the fast .wav file"
        );
    }

    // --- 13. MEDIUM-3: Unparsable or invalid redaction input surfaces Dutch error toast ---
    let bad_plan_err = keryx::domain::RedactionPlan::new(
        100.0,
        500.0,
        vec![keryx::domain::RedactionSegment::new(
            300.0,
            250.0,
            RedactionMode::SpliceCut,
            "Omgekeerd",
        )],
    )
    .expect_err("start >= end must fail");
    assert!(
        bad_plan_err.to_string().contains("groter")
            || bad_plan_err.to_string().contains("eindtijd"),
        "MEDIUM-3: RedactionPlan validation error must be in Dutch, got: {bad_plan_err}"
    );
    shell.step_ingest.draft_redact_start_sec = "ongeldig".to_string();
    shell.step_ingest.draft_redact_end_sec = "200".to_string();
    assert!(shell.step_ingest.add_redaction_from_inputs().is_err());
    assert!(
        shell
            .step_ingest
            .last_action_error_nl
            .as_deref()
            .unwrap_or_default()
            .contains("Ongeldige"),
        "MEDIUM-3: Invalid redaction input must record a clear Dutch error message"
    );
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });
    assert!(
        shell.toast_manager.active_count() >= 1,
        "MEDIUM-3: StudioShell::show must drain pending_toasts into toast_manager"
    );

    // --- 14 & 15. NEW-LOW-F & NEW-LOW-G: WhatsApp copy to clipboard + honest Controle 3 button label ---
    shell.set_active_tab(StudioTab::ShortsStudio);
    let spliced_cand = keryx::domain::ShortHighlightCandidate {
        title: "Gezuiverd kernfragment".to_string(),
        start_sec: 100.0,
        end_sec: 200.0,
        duration_sec: 80.0, // 100s span minus 20s interior SpliceCut = 80s (Optimal!)
        midpoint_sec: 150.0,
        fitness: keryx::domain::ShortDurationFitness::Optimal,
        spoken_text: "Bij geen van beide!".to_string(),
        srt_rows: vec![(
            "00:00:00,000".to_string(),
            "00:00:04,000".to_string(),
            "Bij geen van beide!".to_string(),
        )],
    };
    shell.step_shorts.apply_short_candidate(&spliced_cand);
    shell
        .step_shorts
        .set_preview_frame_path(Some(real_preview_path));
    assert!(
        shell.step_shorts.can_approve_gate3(),
        "HIGH-5: Short with 100s span (100..200s) and 20s interior SpliceCut (80s net duration) must be Optimal and approvable at Controle 3"
    );
    let mut step4_out = ctx.run_ui(RawInput::default(), |ui| {
        shell.show(ui);
        let _ = shell.step_shorts.copy_whatsapp_share_text_to_ctx(ui.ctx());
    });
    step4_out.textures_delta.clear();
    assert!(
        step4_out
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(_))),
        "NEW-LOW-F: Copying WhatsApp text must emit egui::OutputCommand::CopyText"
    );
    for clipped in &step4_out.shapes {
        if let egui::epaint::Shape::Text(t) = &clipped.shape {
            assert!(
                !t.galley.text().contains("Start Render & Publicatie"),
                "NEW-LOW-G: Controle 3 button must not claim unimplemented render/publish action"
            );
        }
    }
}
