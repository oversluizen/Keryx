//! Normative COTS Testsuite for Keryx Studio Video Library UI, Interactive Text-Video Selector,
//! Multi-Highlight Slots & Live Async Media Worker (`TC-KRX-031`..`033`).

use egui::{Context, RawInput};
use egui_macview::{theme::MacAppearance, MacTheme};
use keryx::domain::RedactionMode;
use keryx::ui::{MediaPreviewWorker, StepIngestCut, StudioShell, StudioTab, StudioThemeTokens};

fn run_ui_pass(ctx: &Context, mut f: impl FnMut(&mut egui::Ui)) {
    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        f(ui);
    });
    out.textures_delta.clear();
}

#[test]
fn test_tc_krx_031_studio_ui_video_library_filters_and_interactive_text_video_selector() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);
    shell.validate_invariants().unwrap();

    assert!(shell.step_ingest.catalog.len() >= 3);
    assert_eq!(shell.step_ingest.filtered_catalog().len(), 3);

    shell
        .step_ingest
        .set_status_filter(keryx::domain::VideoFilterStatus::NewRaw);
    let new_videos = shell.step_ingest.filtered_catalog();
    assert_eq!(new_videos.len(), 1);
    assert_eq!(new_videos[0].video_id, "kL9xP2mQvR4");

    shell.select_video_by_id("kL9xP2mQvR4");
    assert_eq!(shell.step_ingest.active_video_id, "kL9xP2mQvR4");
    assert!(shell.step_ingest.video_path.contains("kL9xP2mQvR4"));
    assert!(shell.step_text.youtube_title.contains("Jozua 7"));
    assert!(shell.active_sermon_details().contains("Jozua 7:1-26"));
    assert!(shell.step_shorts.shorts_titles[0].contains("Achan"));

    shell
        .step_ingest
        .set_status_filter(keryx::domain::VideoFilterStatus::All);
    shell.step_ingest.set_library_search_query("Jozua 6");
    assert_eq!(shell.step_ingest.filtered_catalog().len(), 1);
    shell.select_video_by_id("YTXGTFGjgu0");
    assert_eq!(shell.step_ingest.active_video_id, "YTXGTFGjgu0");
    assert!(shell.active_sermon_details().contains("Jozua 6:1-21"));
    shell.step_ingest.set_library_search_query("");

    assert!(shell.step_ingest.transcript.segments.len() >= 4);

    shell.step_ingest.set_transcript_search_query("bevelhebber");
    let text_matches = shell.step_ingest.filtered_transcript_matches();
    assert_eq!(text_matches.len(), 1);
    let key_seg_idx = text_matches[0].segment_index;

    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(key_seg_idx).collect());
    assert_eq!(
        shell.step_ingest.playhead_sec,
        text_matches[0].start_sec as f32
    );

    shell.step_ingest.set_transcript_search_query("");
    let mut short_sel = std::collections::BTreeSet::new();
    short_sel.insert(1);
    short_sel.insert(2);
    shell.step_ingest.select_transcript_segments(short_sel);

    let candidate = shell.extract_short_from_selected_text().unwrap();
    assert!(candidate.title.contains("Bij geen van beide!"));
    assert_eq!(shell.active_tab, StudioTab::ShortsStudio);
    assert_eq!(shell.step_shorts.short_start_sec, candidate.start_sec as f32);
    assert_eq!(shell.step_shorts.short_end_sec, candidate.end_sec as f32);
    assert!(!shell.step_shorts.srt_lines.is_empty());

    // Multi-highlight slot management (`1..=3` Shorts per sermon) & per-video state persistence
    shell.set_active_tab(StudioTab::IngestCut);
    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(0).collect());
    let second_cand = shell.extract_short_from_selected_text().unwrap();
    assert_eq!(shell.step_shorts.highlights.len(), 2);
    assert_eq!(shell.step_shorts.selected_short_idx, 1);
    assert_eq!(shell.step_shorts.short_start_sec, second_cand.start_sec as f32);

    shell.step_shorts.select_short_highlight(0);
    assert_eq!(shell.step_shorts.selected_short_idx, 0);
    assert_eq!(shell.step_shorts.short_start_sec, candidate.start_sec as f32);

    shell.set_active_tab(StudioTab::IngestCut);
    let prev_redactions = shell.step_ingest.redactions.len();
    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(2).collect());
    shell
        .step_ingest
        .redact_selected_text(RedactionMode::MuteAudio, "Naam genoemd in preek")
        .unwrap();
    assert_eq!(shell.step_ingest.redactions.len(), prev_redactions + 1);

    shell
        .step_ingest
        .redact_selected_text(RedactionMode::SpliceCut, "Bijgewerkt naar knip")
        .unwrap();
    assert_eq!(shell.step_ingest.redactions.len(), prev_redactions + 1);

    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(0).collect());
    shell.step_ingest.snap_in_point_to_selected_text().unwrap();
    let expected_in = shell.step_ingest.transcript.segments[0].start as f32;
    assert_eq!(shell.step_ingest.in_point_sec, expected_in);

    shell
        .step_ingest
        .select_transcript_segments(std::iter::once(3).collect());
    shell.step_ingest.snap_out_point_to_selected_text().unwrap();
    let expected_out = shell.step_ingest.transcript.segments[3].end as f32;
    assert_eq!(shell.step_ingest.out_point_sec, expected_out);

    // Switching away and back preserves in/out & redaction edits for YTXGTFGjgu0 while resetting Step 4
    shell.select_video_by_id("kL9xP2mQvR4");
    assert!(shell.step_shorts.highlights.is_empty());
    shell.select_video_by_id("YTXGTFGjgu0");
    assert_eq!(shell.step_ingest.in_point_sec, expected_in);
    assert_eq!(shell.step_ingest.out_point_sec, expected_out);
    assert_eq!(shell.step_ingest.redactions.len(), prev_redactions + 1);

    shell.step_shorts.set_preview_frame_path(None);
    assert!(!shell.step_shorts.can_approve_gate3());
    shell.validate_invariants().unwrap();

    run_ui_pass(&ctx, |ui| {
        shell.show(ui);
    });
}

#[test]
fn test_tc_krx_032_live_studio_catalog_async_media_worker_and_texture_handles() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let config = keryx::config::KeryxConfig::load_from_path(std::path::Path::new(
        "config/keryx_config.json",
    ))
    .unwrap();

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
            || missing_step.media_status_nl.contains("Fout")
    );

    let fake_video_path =
        std::path::Path::new("E:\\SermonProcessor\\Temp\\Downloads\\9XqnGofhR_Y.mp4");
    assert_eq!(
        MediaPreviewWorker::resolve_fast_waveform_source_for_duration(
            "9XqnGofhR_Y",
            fake_video_path,
            6265.0
        ),
        fake_video_path
    );

    let prod_db = std::path::Path::new(&config.paths.database_path);
    let real_mp4 = std::path::Path::new("E:\\SermonProcessor\\Temp\\Clips\\YTXGTFGjgu0_sermon.mp4");
    if prod_db.exists() && real_mp4.exists() {
        let mut shell = StudioShell::new_with_paths(theme, tokens, &config.paths);
        assert!(shell.step_ingest.catalog.len() >= 200);
        assert_eq!(shell.step_ingest.in_point_sec, 0.0);
        assert_eq!(shell.step_ingest.out_point_sec, 3849.0);
        assert!(shell.step_ingest.redactions.is_empty());

        shell.select_video_by_id("wAg6W4pCWNk");
        assert!(!shell.step_ingest.is_inspecting_media);
        assert!(shell.step_ingest.transcript.segments.is_empty());
        shell.step_ingest.poll_media_updates(Some(&ctx));
        assert!(shell.step_ingest.playhead_texture.is_none());
        run_ui_pass(&ctx, |ui| {
            shell.show(ui);
        });

        shell.select_video_by_id("YTXGTFGjgu0");
        assert_eq!(shell.step_ingest.transcript.segments.len(), 447);

        shell.step_ingest.set_transcript_search_query("geen van beide");
        let real_matches = shell.step_ingest.filtered_transcript_matches();
        assert!(!real_matches.is_empty());
        let key_idx = real_matches[0].segment_index;
        let mut short_sel = std::collections::BTreeSet::new();
        short_sel.insert(key_idx);
        if key_idx + 1 < shell.step_ingest.transcript.segments.len() {
            short_sel.insert(key_idx + 1);
        }
        shell.step_ingest.select_transcript_segments(short_sel);
        assert!(shell.step_ingest.playhead_sec > 2000.0);

        shell
            .step_ingest
            .wait_for_media_updates(std::time::Duration::from_secs(15), Some(&ctx));
        assert_eq!(shell.step_ingest.duration_sec, 3849.0);
        assert_eq!(shell.step_ingest.waveform_samples.len(), 64);
        assert!(shell.step_ingest.playhead_texture.is_some());

        shell.extract_short_from_selected_text().unwrap();
        assert_eq!(shell.active_tab, StudioTab::ShortsStudio);

        shell
            .step_shorts
            .wait_for_preview_updates(std::time::Duration::from_secs(15), Some(&ctx));
        assert!(shell.step_shorts.preview_texture.is_some());
        shell.validate_invariants().unwrap();

        run_ui_pass(&ctx, |ui| {
            shell.show(ui);
        });
    }
}
