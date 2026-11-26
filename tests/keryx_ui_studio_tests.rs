//! ISO/IEC/IEEE 29119-3:2021 Integration & COTS Test Suite for Keryx Studio UI
//! (`TC-KRX-018` .. `TC-KRX-022`, `TC-KRX-027`).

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

#[test]
fn test_tc_krx_018_studio_shell_navigation_and_decorations() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::DarkAqua);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);

    assert_eq!(shell.window_controls_style, WindowControlsStyle::NativeHost);
    assert_eq!(shell.theme.window_controls_style(), WindowControlsStyle::NativeHost);

    let app = StudioApp::new(MacAppearance::Anthracite);
    assert_eq!(app.shell.window_controls_style, WindowControlsStyle::NativeHost);
    assert_eq!(app.shell.theme.window_controls_style(), WindowControlsStyle::NativeHost);

    assert_eq!(shell.active_tab, StudioTab::IngestCut);
    assert!(!shell.undo_manager.can_undo());
    assert!(!shell.service_status.is_empty());

    shell.set_active_tab(StudioTab::AudioZones);
    assert_eq!(shell.active_tab, StudioTab::AudioZones);
    assert!(shell.undo_manager.can_undo());

    shell.undo();
    assert_eq!(shell.active_tab, StudioTab::IngestCut);
    assert!(shell.undo_manager.can_redo());

    shell.redo();
    assert_eq!(shell.active_tab, StudioTab::AudioZones);

    shell.toast_manager.info("Audio analyse gestart...");
    assert!(shell.toast_manager.active_count() >= 1);

    let mut full_out = ctx.run_ui(RawInput::default(), |ui| {
        shell.show(ui);
    });
    full_out.textures_delta.clear();

    let toolbar_h = shell.theme.toolbar_metrics().height_compact.points();
    let (tl_close_fill, _) = shell.theme.traffic_light_close();
    for clipped in &full_out.shapes {
        match &clipped.shape {
            egui::epaint::Shape::Text(text_shape) if text_shape.pos.y <= toolbar_h => {
                let rendered_text = text_shape.galley.text();
                assert!(!rendered_text.contains("Keryx Studio"));
            }
            egui::epaint::Shape::Circle(circle_shape) if circle_shape.center.y <= toolbar_h => {
                assert_ne!(circle_shape.fill, tl_close_fill);
            }
            _ => {}
        }
    }

    assert_eq!(shell.canvas_footer_height(), 24.0);

    shell.window_controls_style = WindowControlsStyle::WindowsCaptionButtons;
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });
    assert_eq!(shell.theme.window_controls_style(), WindowControlsStyle::WindowsCaptionButtons);
    assert_eq!(MacTheme::from_ctx(&ctx).window_controls_style(), WindowControlsStyle::WindowsCaptionButtons);

    shell.window_controls_style = WindowControlsStyle::NativeHost;
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });
    assert_eq!(shell.theme.window_controls_style(), WindowControlsStyle::NativeHost);
    assert_eq!(MacTheme::from_ctx(&ctx).window_controls_style(), WindowControlsStyle::NativeHost);
}

#[test]
fn test_tc_krx_019_ingest_cut_and_audio_zones() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Aqua);
    let tokens = StudioThemeTokens::default();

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

    step1.set_in_point(12.5);
    step1.set_out_point(3800.0);
    assert_eq!(step1.in_point_sec, 12.5);
    assert_eq!(step1.out_point_sec, 3800.0);

    let mut step2 = StepAudioZones::new(351.0, -44.0, -22.0, -13.0, -1.0);
    assert_eq!(step2.zone_split_sec, 351.0);
    assert_eq!(step2.closed_mic_lufs, -44.0);
    assert_eq!(step2.open_mic_lufs, -22.0);
    assert!(!step2.gate1_approved);

    run_ui_pass(&ctx, |ui| {
        step2.show(ui, &theme, &tokens);
    });

    step2.approve_gate1();
    assert!(step2.gate1_approved);

    step2.set_progress(0.75, true);
    assert_eq!(step2.progress, 0.75);
    assert!(step2.is_processing);

    run_ui_pass(&ctx, |ui| {
        step2.show(ui, &theme, &tokens);
    });
}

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

    step3.add_chapter("00:00:00", "Inleiding en Schriftlezing Jozua 6");
    step3.add_chapter("00:05:51", "De betekenis van Cherem (de ban)");
    assert_eq!(step3.chapters.len(), 2);

    step3.add_qa(
        "Is de banvloek in het OT moreel te verantwoorden?",
        "Het vraagt een diepgaand verstaan van Gods heiligheid en het verbondskader.",
    );
    assert_eq!(step3.qa_pairs.len(), 1);
    assert!(step3.tags_char_count() <= 500);
    assert!(!step3.is_over_tag_budget());

    assert_eq!(step3.selected_tab, 0);
    step3.set_selected_tab(1);
    assert_eq!(step3.selected_tab, 1);

    assert!(step3.locked_church_footer.contains("www.ebghetbaken.nl"));
    assert!(step3.locked_church_footer.to_lowercase().contains("evangelische baptistengemeente"));

    run_ui_pass(&ctx, |ui| {
        step3.show(ui, &theme, &tokens);
    });

    assert!(!step3.gate2_approved);
    step3.approve_gate2();
    assert!(step3.gate2_approved);

    assert!(!step3.youtube_updated);
    step3.mark_youtube_updated();
    assert!(step3.youtube_updated);
}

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

    step4.add_srt_line("00:00:00,500", "00:00:02,100", "Bij geen van beide!");
    step4.add_srt_line("00:00:02,150", "00:00:04,300", "Dat is het antwoord");
    assert_eq!(step4.srt_lines.len(), 2);

    step4.add_yt_tag("Shorts");
    step4.add_yt_tag("Jozua");
    step4.add_ig_hashtag("#geloof");
    step4.add_ig_hashtag("#preek");

    assert!(!step4.can_approve_gate3());
    run_ui_pass(&ctx, |ui| {
        step4.show(ui, &theme, &tokens);
    });

    step4.set_preview_frame_path(Some("D:\\Video\\shorts_preview_frame_01.png".to_string()));
    assert!(!step4.can_approve_gate3());

    let tmp_dir = tempfile::tempdir().expect("tempdir must succeed");
    let real_preview_file = tmp_dir.path().join("shorts_preview_frame_01.png");
    std::fs::write(&real_preview_file, b"PNG_PREVIEW_STUB").expect("write preview stub");
    step4.set_preview_frame_path(Some(real_preview_file.to_string_lossy().into_owned()));
    assert!(step4.can_approve_gate3());

    assert!(step4.approve_gate3());
    assert!(step4.gate3_approved);

    assert_eq!(step4.selected_platform, 0);
    step4.set_platform(1);
    assert_eq!(step4.selected_platform, 1);

    run_ui_pass(&ctx, |ui| {
        step4.show(ui, &theme, &tokens);
    });
}

#[test]
fn test_tc_krx_022_three_way_appearance_modes() {
    let ctx = Context::default();
    let config_path = std::path::Path::new("config/keryx_config.json");
    let config = keryx::config::KeryxConfig::load_from_path(config_path).unwrap();
    assert_eq!(config.ui.default_appearance, "anthracite");

    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);

    assert_eq!(shell.appearance_idx, 1);
    assert_eq!(shell.theme.appearance, MacAppearance::Anthracite);

    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });

    shell.set_appearance(MacAppearance::Aqua, Some(&ctx));
    assert_eq!(shell.appearance_idx, 0);
    assert_eq!(shell.theme.appearance, MacAppearance::Aqua);
    assert_eq!(shell.theme.window_controls_style(), WindowControlsStyle::NativeHost);
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });

    shell.set_appearance(MacAppearance::Anthracite, Some(&ctx));
    assert_eq!(shell.appearance_idx, 1);
    assert_eq!(shell.theme.appearance, MacAppearance::Anthracite);
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });

    shell.set_appearance(MacAppearance::DarkAqua, Some(&ctx));
    assert_eq!(shell.appearance_idx, 2);
    assert_eq!(shell.theme.appearance, MacAppearance::DarkAqua);
    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });

    let aqua_bg = MacTheme::new(MacAppearance::Aqua).window_background();
    let anthracite_bg = MacTheme::new(MacAppearance::Anthracite).window_background();
    let dark_bg = MacTheme::new(MacAppearance::DarkAqua).window_background();

    assert!(anthracite_bg.r() < aqua_bg.r());
    assert!(anthracite_bg.g() < aqua_bg.g());
    assert!(anthracite_bg.b() < aqua_bg.b());
    assert!(anthracite_bg.b() > dark_bg.b());
}

#[test]
fn test_tc_krx_027_studio_ui_redaction_podcast_socials_and_dutch_controles() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme.clone(), tokens.clone());

    assert_eq!(shell.step_ingest.redactions.len(), 1);
    shell
        .step_ingest
        .add_redaction(
            2100.0,
            2115.0,
            keryx::domain::RedactionMode::MuteAudio,
            "Persoonlijke naam tijdens zaalvraag",
        )
        .unwrap();
    assert_eq!(shell.step_ingest.redactions.len(), 2);
    assert_eq!(shell.step_ingest.build_redaction_plan().unwrap().segments.len(), 2);

    run_ui_pass(&ctx, |ui| {
        shell.step_ingest.show(ui, &theme, &tokens);
    });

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

    assert!(shell.step_shorts.publish_yt_shorts);
    assert!(shell.step_shorts.publish_ig_reels);
    assert!(shell.step_shorts.publish_fb_reels);
    assert!(shell.step_shorts.publish_tiktok);

    shell.step_shorts.set_schedule_mode(1);
    assert_eq!(shell.step_shorts.schedule_mode_idx, 1);

    shell.step_shorts.publish_tiktok = false;
    let social_post = shell.step_shorts.build_social_post();
    assert_eq!(social_post.platforms.len(), 3);
    assert!(!social_post.platforms.contains(&keryx::services::SocialPlatform::TikTok));
    assert!(matches!(social_post.schedule, keryx::services::PublishSchedule::Scheduled { .. }));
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
            assert!(!txt.contains("Gate 1") && !txt.contains("Gate 2") && !txt.contains("Gate 3"));
        }
    }
    assert!(found_controle_label);
}
