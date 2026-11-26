//! Normative COTS Testsuite for Pastoral Redaction, Video Library Filters, Text-Video Linker
//! & Read-Only Production DB Catalog (`TC-KRX-023`, `028`, `029`, `032`, `033`).

use approx::assert_relative_eq;
use keryx::config::{KeryxConfig, PathsConfig, ShortsConstraintsConfig};
use keryx::domain::{
    RedactionMode, RedactionPlan, RedactionSegment, ShortDurationFitness, TextVideoLinker,
    VideoCatalogEntry, VideoFilterStatus, VideoLibraryFilter, VideoWorkflowStatus,
};
use keryx::services::{WhisperSegment, WhisperTranscript, WhisperTranscriptService, WhisperWord};
use keryx::storage::{CatalogLoader, KeryxRepository};
use std::collections::BTreeSet;
use std::path::Path;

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
    let kept = plan.kept_intervals();
    assert_eq!(kept.len(), 2);
    assert_relative_eq!(kept[0].0, 120.0);
    assert_relative_eq!(kept[0].1, 1920.0);
    assert_relative_eq!(kept[1].0, 1965.0);
    assert_relative_eq!(kept[1].1, 2480.0);
    assert_eq!(plan.muted_intervals(), vec![(2100.0, 2115.0)]);
    assert_relative_eq!(plan.effective_duration_sec(), 2315.0);

    let filter = plan.build_ffmpeg_redaction_filter();
    assert!(filter.contains("between(t,2100.00,2115.00)"));
    assert!(filter.contains("volume=0"));
    assert!(filter.contains("trim=start=120.00:end=1920.00"));
    assert!(filter.contains("trim=start=1965.00:end=2480.00"));
    assert!(filter.contains("concat=n=2:v=1:a=1"));
}

#[test]
fn test_tc_krx_023_redaction_plan_rejects_overlap_and_out_of_bounds() {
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

    let out_of_bounds = vec![RedactionSegment {
        start_sec: 50.0,
        end_sec: 120.0,
        mode: RedactionMode::SpliceCut,
        reason: "Voor in-point".to_string(),
    }];
    assert!(RedactionPlan::new(100.0, 1000.0, out_of_bounds).is_err());
}

#[test]
fn test_tc_krx_023_redact_whisper_transcript_and_timestamp_rebasing() {
    assert!(RedactionPlan::new(f64::NAN, 100.0, vec![]).is_err());
    let full_cut = vec![RedactionSegment {
        start_sec: 10.0,
        end_sec: 100.0,
        mode: RedactionMode::SpliceCut,
        reason: "Volledig geknipt".to_string(),
    }];
    assert!(RedactionPlan::new(10.0, 100.0, full_cut).is_err());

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

    assert_eq!(plan.kept_intervals(), vec![(20.0, 40.0), (50.0, 100.0)]);
    assert_relative_eq!(plan.effective_duration_sec(), 70.0);
    assert_eq!(plan.rebase_timestamp(15.0), None);
    assert_relative_eq!(plan.rebase_timestamp(25.0).unwrap(), 5.0);
    assert_eq!(plan.rebase_timestamp(45.0), None);
    assert_relative_eq!(plan.rebase_timestamp(60.0).unwrap(), 30.0);

    let transcript = WhisperTranscript {
        language: "nl".to_string(),
        segments: vec![WhisperSegment {
            id: 1,
            start: 35.0,
            end: 55.0,
            text: "voor de knip geheim deel na de knip".to_string(),
            words: vec![
                WhisperWord { word: "voor".to_string(), start: 35.0, end: 36.5 },
                WhisperWord { word: "de".to_string(), start: 36.6, end: 37.5 },
                WhisperWord { word: "knip".to_string(), start: 37.6, end: 39.0 },
                WhisperWord { word: "geheim".to_string(), start: 41.0, end: 44.0 },
                WhisperWord { word: "deel".to_string(), start: 44.5, end: 48.0 },
                WhisperWord { word: "na".to_string(), start: 51.0, end: 52.0 },
                WhisperWord { word: "de".to_string(), start: 52.1, end: 53.0 },
                WhisperWord { word: "knip".to_string(), start: 53.1, end: 55.0 },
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

    let rebased = plan.redact_and_rebase_transcript(&transcript);
    assert_eq!(rebased.segments.len(), 2);
    assert_relative_eq!(rebased.segments[0].start, 15.0);
    assert_relative_eq!(rebased.segments[0].end, 19.0);
    assert_relative_eq!(rebased.segments[1].start, 21.0);
    assert_relative_eq!(rebased.segments[1].end, 25.0);
}

#[test]
fn test_tc_krx_028_video_library_filtering_sorting_and_repository_sync() {
    let entries = vec![
        VideoCatalogEntry::new(
            "YTXGTFGjgu0",
            "2026-11-01",
            "Cherem en de Ban in het Oude Testament",
            "Jozua 6:1-21",
            "Ds. Jaco Oversluizen",
            "Jozua",
            2595.0,
            120.0,
            2480.0,
            1890.0,
            VideoWorkflowStatus::InReview,
            "D:\\Video\\YTXGTFGjgu0_raw.mp4",
            "04 Inner World/My Life/Topics/Homiletiek/Preken/2026-11-01-jozua-6.md",
        ),
        VideoCatalogEntry::new(
            "kL9xP2mQvR4",
            "2026-11-08",
            "Achan en het Verborgen Zondeblok",
            "Jozua 7:1-26",
            "Ds. Jaco Oversluizen",
            "Jozua",
            2740.0,
            95.0,
            2620.0,
            310.0,
            VideoWorkflowStatus::NewRaw,
            "D:\\Video\\kL9xP2mQvR4_raw.mp4",
            "04 Inner World/My Life/Topics/Homiletiek/Preken/2026-11-08-jozua-7.md",
        ),
        VideoCatalogEntry::new(
            "mB3zW8nTxQ1",
            "2026-10-25",
            "De Bevelhebber van het Leger van de HEER",
            "Jozua 5:13-15",
            "Gastspreker Ds. P. de Vries",
            "Jozua",
            2410.0,
            60.0,
            2340.0,
            240.0,
            VideoWorkflowStatus::Published,
            "D:\\Video\\mB3zW8nTxQ1_raw.mp4",
            "04 Inner World/My Life/Topics/Homiletiek/Preken/2026-10-25-jozua-5.md",
        ),
    ];

    let mut filter = VideoLibraryFilter::new();
    let all_sorted = filter.apply(&entries);
    assert_eq!(all_sorted.len(), 3);
    assert_eq!(all_sorted[0].video_id, "kL9xP2mQvR4");
    assert_eq!(all_sorted[1].video_id, "YTXGTFGjgu0");
    assert_eq!(all_sorted[2].video_id, "mB3zW8nTxQ1");
    assert_eq!(all_sorted[1].formatted_duration(), "43:15");

    filter.status_filter = VideoFilterStatus::NewRaw;
    let new_only = filter.apply(&entries);
    assert_eq!(new_only.len(), 1);
    assert_eq!(new_only[0].video_id, "kL9xP2mQvR4");

    filter.status_filter = VideoFilterStatus::All;
    filter.search_query = "jozua 6".to_string();
    assert_eq!(filter.apply(&entries)[0].video_id, "YTXGTFGjgu0");

    filter.search_query = "vries".to_string();
    assert_eq!(filter.apply(&entries)[0].video_id, "mB3zW8nTxQ1");

    filter.search_query = "kl9xp2mqvr4".to_string();
    assert_eq!(filter.apply(&entries)[0].video_id, "kL9xP2mQvR4");

    filter.search_query.clear();
    filter.speaker_filter = Some("Jaco Oversluizen".to_string());
    assert_eq!(filter.apply(&entries).len(), 2);

    filter.status_filter = VideoFilterStatus::InReview;
    let jaco_in_review = filter.apply(&entries);
    assert_eq!(jaco_in_review.len(), 1);
    assert_eq!(jaco_in_review[0].video_id, "YTXGTFGjgu0");

    let repo = KeryxRepository::open_in_memory().unwrap();
    repo.migrate().unwrap();
    for entry in &entries {
        repo.upsert_video_catalog_entry(entry).unwrap();
    }
    let loaded = repo.list_video_catalog_entries().unwrap();
    assert_eq!(loaded.len(), 3);
    assert!(loaded.iter().any(|e| e.video_id == "YTXGTFGjgu0"
        && e.bible_reference == "Jozua 6:1-21"
        && e.status == VideoWorkflowStatus::InReview));
}

#[test]
fn test_tc_krx_029_bidirectional_text_video_linker_redacted_shorts_and_30_45_90_thresholds() {
    let config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json")).unwrap();
    let constraints = &config.shorts_constraints;
    assert_relative_eq!(constraints.hard_min_seconds, 30.0);
    assert_relative_eq!(constraints.target_min_seconds, 45.0);
    assert_relative_eq!(constraints.target_optimal_max_seconds, 90.0);
    assert_eq!(&ShortsConstraintsConfig::load_or_default(), constraints);

    assert_eq!(ShortDurationFitness::evaluate(29.9, constraints), ShortDurationFitness::TooShort);
    assert!(!ShortDurationFitness::evaluate(29.9, constraints).is_publishable());
    assert_eq!(ShortDurationFitness::evaluate(30.0, constraints), ShortDurationFitness::ShortWarning);
    assert!(ShortDurationFitness::evaluate(30.0, constraints).is_publishable());
    assert_eq!(ShortDurationFitness::evaluate(45.0, constraints), ShortDurationFitness::Optimal);
    assert_eq!(ShortDurationFitness::evaluate(90.1, constraints), ShortDurationFitness::TooLong);

    let transcript = WhisperTranscript {
        language: "nl".to_string(),
        segments: vec![
            WhisperSegment {
                id: 1,
                start: 120.0,
                end: 145.0,
                text: "Gemeente, vandaag openen wij het boek Jozua bij hoofdstuk zes.".to_string(),
                words: vec![
                    WhisperWord { word: "Gemeente,".to_string(), start: 120.0, end: 121.2 },
                    WhisperWord { word: "vandaag".to_string(), start: 121.3, end: 122.0 },
                ],
            },
            WhisperSegment {
                id: 2,
                start: 840.0,
                end: 875.0,
                text: "Bij geen van beide! Ik ben de bevelhebber van het leger van de HEER."
                    .to_string(),
                words: vec![
                    WhisperWord { word: "Bij".to_string(), start: 840.0, end: 840.5 },
                    WhisperWord { word: "geen".to_string(), start: 840.6, end: 841.1 },
                    WhisperWord { word: "van".to_string(), start: 841.2, end: 841.6 },
                    WhisperWord { word: "beide!".to_string(), start: 841.7, end: 842.8 },
                ],
            },
            WhisperSegment {
                id: 3,
                start: 875.5,
                end: 912.0,
                text: "God kiest geen partij in onze menselijke conflicten, Hij vraagt onze overgave."
                    .to_string(),
                words: Vec::new(),
            },
            WhisperSegment {
                id: 4,
                start: 912.0,
                end: 930.0,
                text: "Persoonlijke vraag van broeder Jan Jansen over het ziekenhuis.".to_string(),
                words: vec![
                    WhisperWord { word: "Persoonlijke".to_string(), start: 912.0, end: 916.0 },
                    WhisperWord { word: "Jan".to_string(), start: 916.0, end: 920.0 },
                    WhisperWord { word: "Jansen".to_string(), start: 920.0, end: 930.0 },
                ],
            },
        ],
    };

    assert_eq!(TextVideoLinker::segment_index_at_time(&transcript, 850.0), Some(1));
    assert_eq!(TextVideoLinker::active_word_at_time(&transcript, 841.9).unwrap().word, "beide!");
    assert_eq!(TextVideoLinker::active_word_at_time(&transcript, 841.15).unwrap().word, "geen");
    assert!(TextVideoLinker::active_word_at_time(&transcript, f64::NAN).is_none());

    let matches = TextVideoLinker::search_text(&transcript, "bevelhebber");
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].segment_index, 1);

    let mut non_contiguous = BTreeSet::new();
    non_contiguous.insert(0);
    non_contiguous.insert(2);
    assert!(TextVideoLinker::resolve_selection(&transcript, &non_contiguous, 28).is_err());

    let mut selected = BTreeSet::new();
    selected.insert(1);
    selected.insert(2);
    let selection = TextVideoLinker::resolve_selection(&transcript, &selected, 32).unwrap();
    assert_relative_eq!(selection.start_sec, 840.0);
    assert_relative_eq!(selection.end_sec, 912.0);
    assert_relative_eq!(selection.duration_sec, 72.0);
    assert_eq!(selection.srt_rows[0].0, "00:00:00,000");
    assert_eq!(selection.srt_rows[0].1, selection.srt_rows[1].0);

    let short_candidate = TextVideoLinker::extract_short_from_text_selection(
        &transcript,
        &selected,
        None,
        constraints,
        32,
    )
    .unwrap();
    assert_relative_eq!(short_candidate.midpoint_sec, 876.0);
    assert_eq!(short_candidate.fitness, ShortDurationFitness::Optimal);

    let mut full_sel = BTreeSet::from([1usize, 2, 3]);
    let splice_redactions = vec![RedactionSegment::new(
        912.0,
        930.0,
        RedactionMode::SpliceCut,
        "Pastorale censuur",
    )];
    let redacted_short = TextVideoLinker::extract_short_from_text_selection_with_redactions(
        &transcript,
        &full_sel,
        &splice_redactions,
        None,
        constraints,
        28,
    )
    .unwrap();
    assert!(!redacted_short.spoken_text.contains("Jan Jansen"));
    assert_relative_eq!(redacted_short.duration_sec, 72.0);

    let mute_redactions = vec![RedactionSegment::new(
        916.0,
        930.0,
        RedactionMode::MuteAudio,
        "Naam gedempt",
    )];
    let muted_short = TextVideoLinker::extract_short_from_text_selection_with_redactions(
        &transcript,
        &full_sel,
        &mute_redactions,
        None,
        constraints,
        28,
    )
    .unwrap();
    assert!(!muted_short.spoken_text.contains("Jan"));

    full_sel.remove(&3);
    let (snap_in, snap_out) = TextVideoLinker::snap_in_out_to_selection(&transcript, &full_sel).unwrap();
    assert_relative_eq!(snap_in, 840.0);
    assert_relative_eq!(snap_out, 912.0);
}

#[test]
fn test_tc_krx_032_read_only_production_db_catalog_and_whisperx_transcript_loader() {
    let whisperx_json = r#"{
        "video_id": "YTXGTFGjgu0",
        "segment_count": 2,
        "segments": [
            {
                "start": 10.5,
                "end": 18.0,
                "text": "Eerste gesproken zin uit de preek.",
                "words": [
                    {"word": "Eerste", "start": 10.5, "end": 11.2, "score": 0.91},
                    {"word": "123"}
                ]
            },
            {
                "start": 2140.0,
                "end": 2152.5,
                "text": "Bij geen van beide! Ik ben de aanvoerder van het leger van de HEER."
            }
        ]
    }"#;
    let parsed = WhisperTranscriptService::parse_transcript_json(whisperx_json)
        .expect("WhisperX JSON without language/id/word-ts must parse cleanly");
    assert_eq!(parsed.language, "nl");
    assert_eq!(parsed.segments.len(), 2);
    assert_relative_eq!(parsed.segments[0].words[1].start, 10.5);
    assert_relative_eq!(parsed.segments[0].words[1].end, 18.0);
    let sel_wx = TextVideoLinker::resolve_selection(&parsed, &BTreeSet::from([0usize]), 18).unwrap();
    assert!(sel_wx.srt_rows.len() >= 2);

    let tmp = tempfile::tempdir().unwrap();
    let db_path = tmp.path().join("sermons_prod_v2.db");
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE videos (
                video_id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                published_at TEXT,
                status TEXT,
                local_raw_path TEXT
            );
            CREATE TABLE sermons (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                video_id TEXT NOT NULL,
                speaker_name TEXT,
                theme TEXT,
                start_seconds INTEGER,
                end_seconds INTEGER,
                clipped_video_path TEXT
            );
            CREATE TABLE bible_books (
                id INTEGER PRIMARY KEY,
                canonical TEXT NOT NULL
            );
            CREATE TABLE bible_passages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sermon_id INTEGER NOT NULL,
                book_id INTEGER NOT NULL,
                chapter INTEGER NOT NULL,
                verse_start INTEGER,
                verse_end INTEGER
            );
            INSERT INTO videos VALUES ('YTXGTFGjgu0', 'Livestream 1 Nov 2026', '2026-11-01T11:30:47Z', 'uploaded', 'E:\\Temp\\YTXGTFGjgu0.mp4');
            INSERT INTO videos VALUES ('wAg6W4pCWNk', 'Livestream 25 Okt 2026', '2026-10-25T11:16:29Z', 'pending', NULL);
            INSERT INTO sermons VALUES (1, 'YTXGTFGjgu0', 'Jaco Oversluizen', 'Het eerlijke verhaal over Jozua 6', 1607, 5456, 'E:\\Temp\\YTXGTFGjgu0_sermon.mp4');
            INSERT INTO bible_books VALUES (6, 'Jozua');
            INSERT INTO bible_passages VALUES (1, 1, 6, 6, 17, 21);",
        )
        .unwrap();
    }

    let ro_repo = KeryxRepository::open_read_only(&db_path).unwrap();
    assert!(ro_repo
        .insert_video("write_attempt", "Should Fail", "2026-11-09", 100.0, "new")
        .is_err());
    assert!(ro_repo.migrate().is_err());

    let entries = ro_repo.list_video_catalog_entries().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].video_id, "YTXGTFGjgu0");
    assert_eq!(entries[0].bible_reference, "Jozua 6:17-21");
    assert_relative_eq!(entries[0].duration_sec, 3849.0);
    assert_eq!(entries[0].status, VideoWorkflowStatus::Published);
    assert_eq!(entries[1].status, VideoWorkflowStatus::NewRaw);

    let prod_db = Path::new("D:/SermonProcessor/db/sermons.db");
    if prod_db.exists() {
        let paths = PathsConfig::default();
        let live_catalog = CatalogLoader::discover_live_catalog(&paths).unwrap();
        assert!(live_catalog.len() >= 200);
        let jozua = live_catalog.iter().find(|e| e.video_id == "YTXGTFGjgu0").unwrap();
        let loaded_tx = CatalogLoader::load_transcript_for_entry(jozua, Some(&paths)).unwrap();
        assert_eq!(loaded_tx.segments.len(), 447);
    }
}
