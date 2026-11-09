//! Normative COTS Testsuite for Keryx Core Invariants (TC-KRX-001 .. TC-KRX-011).
//!
//! Grounded in `SPEC-001-KERYX-ARCHITECTURE-AND-WORKFLOW.md` and `GL-1015`.

use approx::assert_relative_eq;
use keryx::config::{ChurchProfile, KeryxConfig, YouTubeOAuthConfig};
use keryx::domain::{
    AudioZoneDetector, AudioZoneKind, ChapterItem, KeryxWorkflow, KeryxWorkflowState,
    MetadataBuilder, QaExchange, RedactionMode, RedactionPlan, RedactionSegment, ShortsCompositor,
    SpokenSermonFormatter, TranscriptSection,
};
use keryx::error::KeryxError;
use keryx::services::{WhisperSegment, WhisperTranscript, WhisperWord, YouTubeServiceTrait};
use keryx::storage::KeryxRepository;
use proptest::prelude::*;
use rstest::rstest;
use std::collections::HashMap;
use std::path::Path;

mockall::mock! {
    pub YouTubeService {}
    impl YouTubeServiceTrait for YouTubeService {
        fn insert_video(
            &self,
            video_path: &Path,
            title: &str,
            description: &str,
            tags: &[String],
            privacy: &str,
        ) -> Result<String, KeryxError>;

        fn update_video_description(
            &self,
            video_id: &str,
            description: &str,
        ) -> Result<(), KeryxError>;
    }
}

// ============================================================================
// TC-KRX-001: Config & Profile Deserialization and Validation Invariants
// ============================================================================

#[test]
fn test_tc_krx_001_config_and_profile_loader_success() {
    let config_path = Path::new("config/keryx_config.json");
    let profile_path = Path::new("config/church_profile.json");

    let config = KeryxConfig::load_from_path(config_path)
        .expect("keryx_config.json must deserialize and validate without error");
    assert_eq!(config.app_name, "Keryx");
    assert_eq!(config.whisper.beam_size, 5);
    assert_eq!(config.youtube_oauth.max_tags_total_chars, 500);
    assert_eq!(config.ui.default_appearance, "anthracite");

    let profile = ChurchProfile::load_from_path(profile_path)
        .expect("church_profile.json must deserialize and validate without error");
    assert_eq!(profile.profile_id, "ebg-het-baken-eindhoven");
    assert!(profile.website_url.contains("ebghetbaken.nl"));
    assert_eq!(profile.source_video_geometry.source_width, 1920);
    assert_eq!(profile.shorts_stack_layout.canvas_width, 1080);
}

#[rstest]
#[case("", "app_name must not be empty")]
fn test_tc_krx_001_config_validation_failure(
    #[case] invalid_name: &str,
    #[case] expected_msg: &str,
) {
    let mut config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json")).unwrap();
    config.app_name = invalid_name.to_string();

    match config.validate() {
        Err(KeryxError::Validation(msg)) => assert!(msg.contains(expected_msg)),
        other => panic!("Expected Validation error, got: {:?}", other),
    }
}

// ============================================================================
// TC-KRX-002: Locked Church Footer Invariant & Hallucination Stripping
// ============================================================================

#[test]
fn test_tc_krx_002_locked_church_footer_invariant() {
    let profile = ChurchProfile::load_from_path(Path::new("config/church_profile.json")).unwrap();
    let chapters = vec![
        ChapterItem::new("00:00", "Inleiding"),
        ChapterItem::new("05:51", "Preek"),
    ];

    let dirty_summary = "\
In deze preek spreekt gastspreker over Jozua 1.
Over Evangelische Broedergemeente Eindhoven:
Bezoek ebg-hetbaken.nl voor meer info.
Tot ziens in de kerk!";

    let desc = MetadataBuilder::build_youtube_description(
        dirty_summary,
        &chapters,
        &profile,
        "Jaco Oversluizen",
        "01-11-2026",
    );

    // Guaranteed locked footer elements
    assert!(desc.contains("https://www.ebghetbaken.nl"));
    assert!(desc.contains("evangelische baptistengemeente"));
    assert!(desc.contains("Spreker: Jaco Oversluizen"));
    assert!(desc.contains("Opnamedatum: 01-11-2026"));
    assert!(desc.contains("00:00 Inleiding"));
    assert!(desc.contains("05:51 Preek"));

    // Hallucinated or erroneous elements MUST be stripped
    assert!(!desc.contains("ebg-hetbaken.nl\n"));
    assert!(!desc.contains("Evangelische Broedergemeente"));
    assert!(!desc.contains("Broedergemeente"));
}

// ============================================================================
// TC-KRX-003: YouTube Tag Budget and Case-Insensitive Deduplication (proptest)
// ============================================================================

proptest! {
    #[test]
    fn test_tc_krx_003_fit_tags_to_budget_proptest(
        tags in prop::collection::vec("[a-zA-Z0-9 _-]{1,25}", 0..40),
        budget in 0usize..600,
    ) {
        let result = MetadataBuilder::fit_tags_to_budget(&tags, budget);

        // 1. Total comma-joined length must not exceed budget
        if !result.is_empty() {
            let joined = result.join(",");
            prop_assert!(joined.len() <= budget, "Joined tags length {} exceeded budget {}", joined.len(), budget);
        }

        // 2. Case-insensitive uniqueness
        let mut seen = std::collections::HashSet::new();
        for tag in &result {
            let lower = tag.to_lowercase();
            prop_assert!(seen.insert(lower), "Duplicate tag found: {}", tag);
        }
    }
}

// ============================================================================
// TC-KRX-004: Audio Zone Jump Detection Invariant
// ============================================================================

#[test]
fn test_tc_krx_004_audio_zone_jump_detection() {
    let config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json")).unwrap();
    let rest = &config.audio_restoration;

    // Simulate 1800s stream: -44.0 LUFS until 351.0s, then -22.0 LUFS
    let mut timeseries = Vec::new();
    let mut t = 0.0;
    while t < 351.0 {
        timeseries.push((t, -44.0));
        t += 1.0;
    }
    while t <= 1800.0 {
        timeseries.push((t, -22.0));
        t += 1.0;
    }

    let zones = AudioZoneDetector::detect_zones(
        &timeseries,
        rest.zone_jump_threshold_db,
        rest.min_zone_duration_seconds,
        rest.target_lufs,
    );

    assert_eq!(zones.len(), 2);
    // Zone 1: ClosedMic (quiet hall bleed before pulpit mic unmuted)
    assert_eq!(zones[0].kind, AudioZoneKind::ClosedMic);
    assert_relative_eq!(zones[0].start_seconds, 0.0);
    assert_relative_eq!(zones[0].end_seconds, 351.0);
    assert_relative_eq!(zones[0].average_lufs, -44.0);
    assert_relative_eq!(zones[0].target_gain_db, 31.0); // -13.0 - (-44.0) = +31.0 dB

    // Zone 2: OpenMic (normal speaking loudness)
    assert_eq!(zones[1].kind, AudioZoneKind::OpenMic);
    assert_relative_eq!(zones[1].start_seconds, 351.0);
    assert_relative_eq!(zones[1].end_seconds, 1800.0);
    assert_relative_eq!(zones[1].average_lufs, -22.0);
    assert_relative_eq!(zones[1].target_gain_db, 9.0); // -13.0 - (-22.0) = +9.0 dB
}

// ============================================================================
// TC-KRX-005: Fixed-Gain-First & No-Dynaudnorm Filter Invariant
// ============================================================================

#[test]
fn test_tc_krx_005_fixed_gain_first_and_no_dynaudnorm() {
    let config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json")).unwrap();
    let zones = vec![
        keryx::domain::AudioZone {
            kind: AudioZoneKind::ClosedMic,
            start_seconds: 0.0,
            end_seconds: 351.0,
            average_lufs: -44.0,
            target_gain_db: 31.0,
        },
        keryx::domain::AudioZone {
            kind: AudioZoneKind::OpenMic,
            start_seconds: 351.0,
            end_seconds: 1800.0,
            average_lufs: -22.0,
            target_gain_db: 9.0,
        },
    ];

    let filter = AudioZoneDetector::build_ffmpeg_audio_filter(&zones, &config.audio_restoration);

    // Dynaudnorm is strictly forbidden due to destructive pumping of noise floor
    assert!(
        !filter.contains("dynaudnorm"),
        "Filter complex must NEVER contain dynaudnorm!"
    );

    // Fixed gain must be applied FIRST before bandpass / EQ / afftdn
    let vol_pos = filter
        .find("volume=31.0dB")
        .expect("Fixed gain volume must be present");
    let highpass_pos = filter
        .find("highpass=f=")
        .expect("Highpass must be present");
    assert!(
        vol_pos < highpass_pos,
        "Fixed volume gain must precede highpass/EQ filters"
    );

    // Cosine crossfade must be present at transition
    assert!(filter.contains("acrossfade=d=0.40:c1=tri:c2=tri"));
}

// ============================================================================
// TC-KRX-006: Splitscreen 9:16 Stack & SAR 1:1 Invariant
// ============================================================================

#[test]
fn test_tc_krx_006_splitscreen_shorts_stack_and_sar_invariant() {
    let profile = ChurchProfile::load_from_path(Path::new("config/church_profile.json")).unwrap();
    let filter =
        ShortsCompositor::build_stack_filter_complex(&profile, "input.mp4", "logo.png", "out");

    // 1. Stack canvas background
    assert!(filter.contains("color=c=#FFFFFF:s=1080x1920[bg]"));

    // 2. Slide window positioning (y=250)
    assert!(filter.contains("overlay=0:250[bg_slide]"));

    // 3. Camera box positioning (y=867)
    assert!(filter.contains("overlay=0:867[comp]"));

    // 4. VLC aspect ratio invariant: SAR 1:1 and DAR 9/16
    assert!(
        filter.ends_with("setsar=1:1,setdar=9/16[out]"),
        "Must terminate with setsar=1:1,setdar=9/16[out]"
    );
}

// ============================================================================
// TC-KRX-007: Human-in-the-Loop Gates Invariant
// ============================================================================

#[test]
fn test_tc_krx_007_workflow_human_gates() {
    let mut workflow = KeryxWorkflow::new();

    // Gate 1 enforcement
    assert_eq!(
        workflow.current_state,
        KeryxWorkflowState::IngestingAndCutting
    );
    let err1 = workflow.transition_to(KeryxWorkflowState::RestoringAudio);
    assert!(matches!(err1, Err(KeryxError::GateNotApproved { .. })));

    workflow.approve_gate1();
    assert!(workflow
        .transition_to(KeryxWorkflowState::RestoringAudio)
        .is_ok());

    // Gate 2 enforcement
    let err2 = workflow.transition_to(KeryxWorkflowState::GeneratingShortsPreviews);
    assert!(matches!(err2, Err(KeryxError::GateNotApproved { .. })));

    workflow.approve_gate2();
    assert!(workflow
        .transition_to(KeryxWorkflowState::GeneratingShortsPreviews)
        .is_ok());

    // Gate 3 enforcement: requires preview approval AND existing preview paths for all shorts
    workflow.register_short("short-1", "Jozua Kracht");
    let err3 = workflow.transition_to(KeryxWorkflowState::RenderingFullShorts);
    assert!(matches!(err3, Err(KeryxError::GateNotApproved { .. })));

    workflow.approve_gate3();
    let err3_missing_path = workflow.transition_to(KeryxWorkflowState::RenderingFullShorts);
    assert!(matches!(
        err3_missing_path,
        Err(KeryxError::GateNotApproved { .. })
    ));

    workflow.set_short_preview_path("short-1", Path::new("temp/preview_short_1.png"));
    assert!(workflow
        .transition_to(KeryxWorkflowState::RenderingFullShorts)
        .is_ok());
}

// ============================================================================
// TC-KRX-008: Spoken Sermon Markdown Cleanliness & Phonetic Corrections
// ============================================================================

#[test]
fn test_tc_krx_008_spoken_sermon_markdown_cleanliness() {
    let sections = vec![
        TranscriptSection {
            title: "DEEL 1: Inleiding en Schriftlezing".to_string(),
            timestamp_str: "00:00".to_string(),
            body: "> Let op: Deze sectie is gegenereerd door AI.\nIn de buik lezen we over Jozef."
                .to_string(),
        },
        TranscriptSection {
            title: "DEEL 2: Historische context".to_string(),
            timestamp_str: "05:51".to_string(),
            body: "We vinden dit ook terug in de mannenbrieven voor wie thuis mij luistert."
                .to_string(),
        },
    ];

    let mut corrections = HashMap::new();
    corrections.insert("de buik".to_string(), "de Bijbel".to_string());
    corrections.insert("Jozef".to_string(), "Jozua".to_string());
    corrections.insert("mannenbrieven".to_string(), "Amarnabrieven".to_string());
    corrections.insert(
        "thuis mij luistert".to_string(),
        "thuis meeluistert".to_string(),
    );

    let md = SpokenSermonFormatter::format_markdown(
        "Moed in Onzekere Tijden",
        "Jaco Oversluizen",
        "EBG Het Baken",
        "01-11-2026",
        "https://youtu.be/YTXGTFGjgu0",
        &sections,
        &corrections,
    );

    // Invariant headers
    assert!(md.contains("# Moed in Onzekere Tijden"));
    assert!(md.contains("*Preek Jaco Oversluizen · EBG Het Baken · 01-11-2026*"));
    assert!(md.contains("*Video: https://youtu.be/YTXGTFGjgu0*"));

    // AI noise stripped
    assert!(!md.contains("DEEL 1:"));
    assert!(!md.contains("DEEL 2:"));
    assert!(!md.contains("> Let op:"));
    assert!(md.contains("## Inleiding en Schriftlezing [00:00]"));
    assert!(md.contains("## Historische context [05:51]"));

    // Phonetic corrections applied
    assert!(md.contains("In de Bijbel lezen we over Jozua."));
    assert!(md.contains("in de Amarnabrieven voor wie thuis meeluistert."));
}

// ============================================================================
// TC-KRX-009: Q&A Question/Answer Separation Invariant
// ============================================================================

#[test]
fn test_tc_krx_009_qa_exchanges_formatting() {
    let items = vec![
        QaExchange {
            questioner: "Kees".to_string(),
            question: "Geldt deze belofte ook voor onze kinderen vandaag?".to_string(),
            speaker: "Jaco".to_string(),
            answer: "Zeker, Gods trouw reikt van geslacht op geslacht.".to_string(),
        },
        QaExchange {
            questioner: "Mirjam".to_string(),
            question: "Hoe ga je om met twijfel in die overgangsfase?".to_string(),
            speaker: "Jaco".to_string(),
            answer:
                "Twijfel is niet het tegenovergestelde van geloof, maar een uitnodiging tot gebed."
                    .to_string(),
        },
    ];

    let formatted = SpokenSermonFormatter::format_qa_exchanges(&items);

    assert!(formatted.contains(
        "**Vraag (Kees uit de zaal):**\n*Geldt deze belofte ook voor onze kinderen vandaag?*"
    ));
    assert!(formatted
        .contains("**Antwoord (Jaco):**\nZeker, Gods trouw reikt van geslacht op geslacht."));
    assert!(formatted.contains("\n\n---\n\n"));
    assert!(formatted.contains(
        "**Vraag (Mirjam uit de zaal):**\n*Hoe ga je om met twijfel in die overgangsfase?*"
    ));
}

// ============================================================================
// TC-KRX-010: YouTube OAuth Scope Completeness and Trait Mockability
// ============================================================================

#[test]
fn test_tc_krx_010_youtube_oauth_scopes_and_mock_trait() {
    // 1. Scope validation
    let valid_oauth = YouTubeOAuthConfig {
        keyring_service: "SermonProcessor".to_string(),
        keyring_token_key: "youtube_oauth_token".to_string(),
        required_scopes: vec![
            "https://www.googleapis.com/auth/youtube.readonly".to_string(),
            "https://www.googleapis.com/auth/youtube.upload".to_string(),
            "https://www.googleapis.com/auth/youtube.force-ssl".to_string(),
        ],
        max_tags_total_chars: 500,
    };
    assert!(valid_oauth.validate_scopes().is_ok());

    let missing_force_ssl = YouTubeOAuthConfig {
        keyring_service: "SermonProcessor".to_string(),
        keyring_token_key: "youtube_oauth_token".to_string(),
        required_scopes: vec![
            "https://www.googleapis.com/auth/youtube.readonly".to_string(),
            "https://www.googleapis.com/auth/youtube.upload".to_string(),
        ],
        max_tags_total_chars: 500,
    };
    assert!(missing_force_ssl.validate_scopes().is_err());

    // 2. Mockall verification of YouTubeServiceTrait
    let mut mock = MockYouTubeService::new();
    mock.expect_insert_video()
        .times(1)
        .returning(|_, title, _, _, _| Ok(format!("yt_id_for_{}", title)));

    mock.expect_update_video_description()
        .times(1)
        .returning(|_, _| Ok(()));

    let video_id = mock
        .insert_video(Path::new("video.mp4"), "Preek Jozua", "Desc", &[], "public")
        .unwrap();
    assert_eq!(video_id, "yt_id_for_Preek Jozua");

    assert!(mock
        .update_video_description(&video_id, "New description")
        .is_ok());
}

// ============================================================================
// TC-KRX-011: SQLite Schema v2 -> v3 Non-Destructive Migration
// ============================================================================

#[test]
fn test_tc_krx_011_sqlite_schema_v2_to_v3_migration() {
    let repo = KeryxRepository::open_in_memory().unwrap();

    // 1. Manually set up legacy v2 database with pre-existing data
    {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute(
            "CREATE TABLE videos (
                video_id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                upload_date TEXT,
                duration_seconds REAL,
                description TEXT
            );",
            [],
        )
        .unwrap();
        conn.execute(
            "CREATE TABLE sermons (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                video_id TEXT NOT NULL,
                speaker TEXT NOT NULL,
                service_date TEXT NOT NULL,
                bible_reference TEXT,
                FOREIGN KEY(video_id) REFERENCES videos(video_id)
            );",
            [],
        )
        .unwrap();
        conn.execute("PRAGMA user_version = 2;", []).unwrap();

        // Insert legacy row
        conn.execute(
            "INSERT INTO videos (video_id, title, upload_date, duration_seconds, description)
             VALUES ('YTXGTFGjgu0', 'Dienst 1 Nov 2026', '2026-11-01', 5400.0, 'Legacy desc')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sermons (video_id, speaker, service_date, bible_reference)
             VALUES ('YTXGTFGjgu0', 'Jaco Oversluizen', '2026-11-01', 'Jozua 1:1-9')",
            [],
        )
        .unwrap();

        // 2. Perform v3 migration
        keryx::storage::migrate_to_v3(&conn).unwrap();

        let v3_version: u32 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v3_version, 3);

        // 3. Invariant: 0% data loss of existing rows
        let legacy_title: String = conn
            .query_row(
                "SELECT title FROM videos WHERE video_id = 'YTXGTFGjgu0'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(legacy_title, "Dienst 1 Nov 2026");

        // 4. Invariant: new v3 tables are writable and queryable
        conn.execute(
            "INSERT INTO audio_zones (sermon_id, zone_kind, start_seconds, end_seconds, average_lufs, gain_db)
             VALUES (1, 'ClosedMic', 0.0, 351.0, -44.0, 31.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sermon_chapters (sermon_id, title, start_seconds, timestamp_str)
             VALUES (1, 'Inleiding', 0.0, '00:00')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sermon_shorts (sermon_id, title, start_seconds, end_seconds, preview_path, output_path, status)
             VALUES (1, 'Short 1', 60.0, 120.0, 'preview.png', 'out.mp4', 'approved')",
            [],
        )
        .unwrap();

        let zone_count: i64 = conn
            .query_row("SELECT count(*) FROM audio_zones", [], |r| r.get(0))
            .unwrap();
        assert_eq!(zone_count, 1);
    }

    // Also verify KeryxRepository wrapper
    repo.migrate().unwrap();
    assert_eq!(repo.user_version().unwrap(), 3);
    repo.insert_video("test_vid", "Test Video", "2026-11-01", 100.0, "Test")
        .unwrap();
    let sermon_id = repo
        .insert_sermon("test_vid", "Speaker", "2026-11-01", "Genesis 1")
        .unwrap();
    repo.insert_audio_zone(sermon_id, "OpenMic", 0.0, 100.0, -22.0, 9.0)
        .unwrap();
    repo.insert_chapter(sermon_id, "Start", 0.0, "00:00")
        .unwrap();
    repo.insert_short(
        sermon_id,
        "Highlight",
        10.0,
        70.0,
        Some("p.png"),
        Some("o.mp4"),
        "draft",
    )
    .unwrap();

    let zones = repo.get_audio_zones(sermon_id).unwrap();
    assert_eq!(zones.len(), 1);
    let chapters = repo.get_chapters(sermon_id).unwrap();
    assert_eq!(chapters.len(), 1);
    let shorts = repo.get_shorts(sermon_id).unwrap();
    assert_eq!(shorts.len(), 1);
    assert_eq!(repo.count_videos().unwrap(), 1);
}

// ============================================================================
// TC-KRX-023: Privacy & Pastoral Redaction Engine (SpliceCut, MuteAudio, Transcript)
// ============================================================================

#[test]
fn test_tc_krx_023_redaction_plan_validation_and_intervals() {
    let segments = vec![
        RedactionSegment {
            start_sec: 1920.0,
            end_sec: 1965.0,
            mode: RedactionMode::SpliceCut,
            reason: "Persoonlijke voorbede uit de zaal".to_string(),
        },
        RedactionSegment {
            start_sec: 2100.0,
            end_sec: 2115.0,
            mode: RedactionMode::MuteAudio,
            reason: "Naam gemeentelid tijdens Q&A".to_string(),
        },
    ];

    let plan = RedactionPlan::new(120.0, 2480.0, segments).expect("Valid redaction plan");

    // Kept intervals after removing SpliceCut [1920..1965]:
    // [120..1920] and [1965..2480] (MuteAudio stays in timeline, only muted)
    let kept = plan.kept_intervals();
    assert_eq!(kept.len(), 2);
    assert_relative_eq!(kept[0].0, 120.0);
    assert_relative_eq!(kept[0].1, 1920.0);
    assert_relative_eq!(kept[1].0, 1965.0);
    assert_relative_eq!(kept[1].1, 2480.0);

    // Muted intervals
    let muted = plan.muted_intervals();
    assert_eq!(muted, vec![(2100.0, 2115.0)]);

    // Effective duration: (2480 - 120) - (1965 - 1920) = 2360 - 45 = 2315s
    assert_relative_eq!(plan.effective_duration_sec(), 2315.0);

    // Deterministic FFmpeg filter expression must include mute volume=0 and concat=n=2
    let filter = plan.build_ffmpeg_redaction_filter();
    assert!(filter.contains("between(t,2100.00,2115.00)"));
    assert!(filter.contains("volume=0"));
    assert!(filter.contains("trim=start=120.00:end=1920.00"));
    assert!(filter.contains("trim=start=1965.00:end=2480.00"));
    assert!(filter.contains("concat=n=2:v=1:a=1"));
}

#[test]
fn test_tc_krx_023_redaction_plan_rejects_overlap_and_out_of_bounds() {
    // Overlapping segments must fail validation
    let overlapping = vec![
        RedactionSegment {
            start_sec: 500.0,
            end_sec: 550.0,
            mode: RedactionMode::SpliceCut,
            reason: "Deel 1".to_string(),
        },
        RedactionSegment {
            start_sec: 540.0,
            end_sec: 580.0,
            mode: RedactionMode::MuteAudio,
            reason: "Overlap".to_string(),
        },
    ];
    assert!(RedactionPlan::new(100.0, 1000.0, overlapping).is_err());

    // Segment outside [in_point_sec, out_point_sec] must fail validation
    let out_of_bounds = vec![RedactionSegment {
        start_sec: 50.0,
        end_sec: 120.0,
        mode: RedactionMode::SpliceCut,
        reason: "Voor in-point".to_string(),
    }];
    assert!(RedactionPlan::new(100.0, 1000.0, out_of_bounds).is_err());
}

#[test]
fn test_tc_krx_023_redact_whisper_transcript_strips_censored_words_and_segments() {
    let plan = RedactionPlan::new(
        0.0,
        100.0,
        vec![RedactionSegment {
            start_sec: 20.0,
            end_sec: 30.0,
            mode: RedactionMode::SpliceCut,
            reason: "Pastoraal vertrouwelijk".to_string(),
        }],
    )
    .unwrap();

    let transcript = WhisperTranscript {
        language: "nl".to_string(),
        segments: vec![
            WhisperSegment {
                id: 1,
                start: 5.0,
                end: 15.0,
                text: "Welkom in de dienst".to_string(),
                words: Vec::new(),
            },
            WhisperSegment {
                id: 2,
                start: 21.0,
                end: 28.0,
                text: "Dit persoonlijke verhaal moet gecensureerd worden".to_string(),
                words: Vec::new(),
            },
            WhisperSegment {
                id: 3,
                start: 28.0,
                end: 35.0,
                text: "geheim woord maar dit blijft behouden".to_string(),
                words: vec![
                    WhisperWord {
                        word: "geheim".to_string(),
                        start: 28.2,
                        end: 29.0,
                    },
                    WhisperWord {
                        word: "woord".to_string(),
                        start: 29.1,
                        end: 29.8,
                    },
                    WhisperWord {
                        word: "maar".to_string(),
                        start: 30.2,
                        end: 31.0,
                    },
                    WhisperWord {
                        word: "dit".to_string(),
                        start: 31.1,
                        end: 32.0,
                    },
                    WhisperWord {
                        word: "blijft".to_string(),
                        start: 32.1,
                        end: 33.5,
                    },
                    WhisperWord {
                        word: "behouden".to_string(),
                        start: 33.6,
                        end: 35.0,
                    },
                ],
            },
        ],
    };

    let redacted = plan.redact_transcript(&transcript);
    assert_eq!(redacted.segments.len(), 2);
    assert_eq!(redacted.segments[0].text, "Welkom in de dienst");
    assert!(!redacted.segments[1].text.contains("geheim"));
    assert_eq!(redacted.segments[1].text, "maar dit blijft behouden");
}

#[test]
fn test_tc_krx_023_redaction_mid_segment_split_and_timestamp_rebasing() {
    // 1. Reject NaN/infinite bounds and full-duration SpliceCut
    assert!(RedactionPlan::new(f64::NAN, 100.0, vec![]).is_err());
    let full_cut = vec![RedactionSegment {
        start_sec: 10.0,
        end_sec: 100.0,
        mode: RedactionMode::SpliceCut,
        reason: "Volledig geknipt".to_string(),
    }];
    assert!(
        RedactionPlan::new(10.0, 100.0, full_cut).is_err(),
        "Full-duration SpliceCut leaving 0 kept intervals must be rejected"
    );

    // 2. Boundary SpliceCut at exact in_point_sec and intermediate SpliceCut
    let plan = RedactionPlan::new(
        10.0,
        100.0,
        vec![
            RedactionSegment {
                start_sec: 10.0,
                end_sec: 20.0,
                mode: RedactionMode::SpliceCut,
                reason: "Start cut op in_point".to_string(),
            },
            RedactionSegment {
                start_sec: 40.0,
                end_sec: 50.0,
                mode: RedactionMode::SpliceCut,
                reason: "Mid-segment pastoraal moment".to_string(),
            },
        ],
    )
    .expect("Valid boundary and mid redaction plan");

    // Kept intervals: [20..40] (20s) and [50..100] (50s) -> effective 70s
    assert_eq!(plan.kept_intervals(), vec![(20.0, 40.0), (50.0, 100.0)]);
    assert_relative_eq!(plan.effective_duration_sec(), 70.0);

    // Timestamp rebasing:
    // - 15.0s is inside SpliceCut [10..20] -> None
    // - 25.0s is 5s into first kept interval [20..40] -> Some(5.0)
    // - 45.0s is inside SpliceCut [40..50] -> None
    // - 60.0s is 10s into second kept interval [50..100] after 20s first interval -> Some(30.0)
    assert_eq!(plan.rebase_timestamp(15.0), None);
    assert_relative_eq!(plan.rebase_timestamp(25.0).unwrap(), 5.0);
    assert_eq!(plan.rebase_timestamp(45.0), None);
    assert_relative_eq!(plan.rebase_timestamp(60.0).unwrap(), 30.0);

    // 3. Mid-segment redaction splits a single WhisperSegment into two non-overlapping segments
    let transcript = WhisperTranscript {
        language: "nl".to_string(),
        segments: vec![WhisperSegment {
            id: 1,
            start: 35.0,
            end: 55.0,
            text: "voor de knip geheim deel na de knip".to_string(),
            words: vec![
                WhisperWord {
                    word: "voor".to_string(),
                    start: 35.0,
                    end: 36.5,
                },
                WhisperWord {
                    word: "de".to_string(),
                    start: 36.6,
                    end: 37.5,
                },
                WhisperWord {
                    word: "knip".to_string(),
                    start: 37.6,
                    end: 39.0,
                },
                WhisperWord {
                    word: "geheim".to_string(),
                    start: 41.0,
                    end: 44.0,
                },
                WhisperWord {
                    word: "deel".to_string(),
                    start: 44.5,
                    end: 48.0,
                },
                WhisperWord {
                    word: "na".to_string(),
                    start: 51.0,
                    end: 52.0,
                },
                WhisperWord {
                    word: "de".to_string(),
                    start: 52.1,
                    end: 53.0,
                },
                WhisperWord {
                    word: "knip".to_string(),
                    start: 53.1,
                    end: 55.0,
                },
            ],
        }],
    };

    let redacted = plan.redact_transcript(&transcript);
    assert_eq!(redacted.segments.len(), 2);
    assert_eq!(redacted.segments[0].text, "voor de knip");
    assert_relative_eq!(redacted.segments[0].start, 35.0);
    assert_relative_eq!(redacted.segments[0].end, 39.0);
    assert_eq!(redacted.segments[1].text, "na de knip");
    assert_relative_eq!(redacted.segments[1].start, 51.0);
    assert_relative_eq!(redacted.segments[1].end, 55.0);

    // Rebased transcript shifts [35..39] -> [15..19] and [51..55] -> [21..25]
    let rebased = plan.redact_and_rebase_transcript(&transcript);
    assert_eq!(rebased.segments.len(), 2);
    assert_relative_eq!(rebased.segments[0].start, 15.0);
    assert_relative_eq!(rebased.segments[0].end, 19.0);
    assert_relative_eq!(rebased.segments[1].start, 21.0);
    assert_relative_eq!(rebased.segments[1].end, 25.0);
}
