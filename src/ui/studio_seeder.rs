//! Default sermon data seeder for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018`, `TC-KRX-028`, `TC-KRX-029` & `TC-KRX-031`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::config::PathsConfig;
use crate::domain::{RedactionMode, RedactionSegment, VideoCatalogEntry, VideoWorkflowStatus};
use crate::services::{WhisperSegment, WhisperTranscript};
use crate::storage::CatalogLoader;
use crate::ui::step_audio_zones::StepAudioZones;
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::step_text_metadata::StepTextMetadata;
use crate::ui::theme::StudioThemeTokens;

/// Builds a realistic timestamped Whisper transcript for the seeded sermon using token bounds.
pub fn seed_default_transcript(tokens: &StudioThemeTokens) -> WhisperTranscript {
    let s0 = tokens.default_sermon_in_sec as f64;
    let s1 = tokens.default_short_start_sec as f64;
    let s2 = (tokens.default_short_start_sec + tokens.scrubber_height) as f64;
    let s3 = tokens.default_short_end_sec as f64;
    let s4 = tokens.default_redact_start_sec as f64;
    let s5 = tokens.default_redact_end_sec as f64;

    WhisperTranscript {
        language: "nl".to_string(),
        segments: vec![
            WhisperSegment {
                id: 1,
                start: s0,
                end: s0 + (tokens.table_header_height as f64),
                text: "Gemeente, vandaag openen wij het boek Jozua bij hoofdstuk zes over Jericho."
                    .to_string(),
                words: Vec::new(),
            },
            WhisperSegment {
                id: 2,
                start: s1,
                end: s2,
                text: "Bij geen van beide! Ik ben de bevelhebber van het leger van de HEER."
                    .to_string(),
                words: Vec::new(),
            },
            WhisperSegment {
                id: 3,
                start: s2,
                end: s3,
                text: "God kiest geen partij in onze menselijke kampen, Hij vraagt onze overgave."
                    .to_string(),
                words: Vec::new(),
            },
            WhisperSegment {
                id: 4,
                start: s4,
                end: s5,
                text: "Persoonlijk pastoraal voorbedepunt tijdens de zaalvragen.".to_string(),
                words: Vec::new(),
            },
        ],
    }
}

/// Builds the default multi-video sermon catalog for Step 1.
pub fn seed_video_catalog(tokens: &StudioThemeTokens) -> Vec<VideoCatalogEntry> {
    let transcript_jozua6 = seed_default_transcript(tokens);

    let mut v1 = VideoCatalogEntry::new(
        "YTXGTFGjgu0",
        "2026-11-01",
        "Cherem en de Ban in het Oude Testament",
        "Jozua 6:1-21",
        "Ds. Jaco Oversluizen",
        "Jozua",
        tokens.default_sermon_duration_sec as f64,
        tokens.default_sermon_in_sec as f64,
        tokens.default_sermon_out_sec as f64,
        tokens.default_sermon_zone_split_sec as f64,
        VideoWorkflowStatus::InReview,
        "D:\\Video\\YTXGTFGjgu0_raw.mp4",
        "04 Inner World/My Life/Topics/Homiletiek/Preken/2026-11-01-preek-genocide-ot-cherem-gesproken-tekst.md",
    );
    v1.transcript = transcript_jozua6.clone();
    v1.redactions = vec![RedactionSegment {
        start_sec: tokens.default_redact_start_sec as f64,
        end_sec: tokens.default_redact_end_sec as f64,
        mode: RedactionMode::SpliceCut,
        reason: "Persoonlijk pastoraal deel tijdens zaalvragen".to_string(),
    }];
    v1.short_titles = vec![
        "Bij geen van beide! — Wie staat er aan jouw kant?".to_string(),
        "Aan de andere kant van het graf".to_string(),
    ];

    let mut v2 = VideoCatalogEntry::new(
        "kL9xP2mQvR4",
        "2026-11-08",
        "Achan en het Verborgen Zondeblok",
        "Jozua 7:1-26",
        "Ds. Jaco Oversluizen",
        "Jozua",
        tokens.second_sermon_duration_sec as f64,
        tokens.second_sermon_in_sec as f64,
        tokens.second_sermon_out_sec as f64,
        tokens.second_sermon_zone_split_sec as f64,
        VideoWorkflowStatus::NewRaw,
        "D:\\Video\\kL9xP2mQvR4_raw.mp4",
        "04 Inner World/My Life/Topics/Homiletiek/Preken/2026-11-08-jozua-7-achan.md",
    );
    v2.transcript = transcript_jozua6.clone();
    v2.short_titles = vec![
        "Achan en de heiligheid van de gemeente".to_string(),
        "Waarom verborgen schuld de vooruitgang stopt".to_string(),
    ];

    let mut v3 = VideoCatalogEntry::new(
        "mB3zW8nTxQ1",
        "2026-10-25",
        "De Bevelhebber van het Leger van de HEER",
        "Jozua 5:13-15",
        "Gastspreker Ds. P. de Vries",
        "Jozua",
        tokens.third_sermon_duration_sec as f64,
        tokens.third_sermon_in_sec as f64,
        tokens.third_sermon_out_sec as f64,
        tokens.third_sermon_zone_split_sec as f64,
        VideoWorkflowStatus::Published,
        "D:\\Video\\mB3zW8nTxQ1_raw.mp4",
        "04 Inner World/My Life/Topics/Homiletiek/Preken/2026-10-25-jozua-5.md",
    );
    v3.transcript = transcript_jozua6;
    v3.short_titles = vec![
        "Doe je schoenen van je voeten — Heilige grond".to_string(),
        "De ontmoeting bij Jericho".to_string(),
    ];

    vec![v1, v2, v3]
}

/// Builds initial workflow steps seeded with realistic sermon data (1 Nov 2026, YTXGTFGjgu0).
pub fn seed_workflow_steps(
    tokens: &StudioThemeTokens,
) -> (
    StepIngestCut,
    StepAudioZones,
    StepTextMetadata,
    StepShortsStudio,
) {
    let mut step1 = StepIngestCut::new(
        "04 Inner World/My Life/Topics/Homiletiek/Preken/2026-11-01-preek-genocide-ot-cherem-gesproken-tekst.md",
        "D:\\Video\\YTXGTFGjgu0_raw.mp4",
        tokens.default_sermon_in_sec,
        tokens.default_sermon_out_sec,
        tokens.default_sermon_duration_sec,
    );
    step1.zone_split_sec = tokens.default_sermon_zone_split_sec;
    step1.catalog = seed_video_catalog(tokens);
    step1.transcript = seed_default_transcript(tokens);
    let _ = step1.add_redaction(
        tokens.default_redact_start_sec,
        tokens.default_redact_end_sec,
        RedactionMode::SpliceCut,
        "Persoonlijk pastoraal deel tijdens zaalvragen",
    );
    step1.rebuild_synced_waveform_from_audio_state(
        tokens.default_closed_mic_lufs,
        tokens.default_open_mic_lufs,
    );

    let step2 = StepAudioZones::new(
        tokens.default_sermon_zone_split_sec,
        tokens.default_closed_mic_lufs,
        tokens.default_open_mic_lufs,
        tokens.default_restored_lufs,
        tokens.default_true_peak_db,
    );

    let locked_footer = "Over Evangelische Baptistengemeente Het Baken:\n\
                         Wij zijn een open en gastvrije geloofsgemeenschap.\n\
                         Website: https://www.ebghetbaken.nl";

    let mut step3 = StepTextMetadata::new(
        "# Jozua 6 — Cherem en de Ban in het Oude Testament\n\n\
         **Spreker:** Ds. Jaco Oversluizen | **Datum:** 1 november 2026\n\n\
         ## 1. De Toewijding van Jericho\n\n\
         Als Jozua en het volk voor Jericho staan, horen zij het bevel van de HEER...",
        "Jozua 6 | Cherem en de Ban in het Oude Testament — Ds. Jaco Oversluizen",
        "Volledige preek over Jozua 6 gehouden op 1 november 2026 in Evangelische Baptistengemeente Het Baken.\n\n\
         Wat betekent 'cherem' (de ban) in de Schrift, en hoe openbaart God Zijn heiligheid?",
        locked_footer,
        vec![
            "Jozua 6".to_string(),
            "Cherem".to_string(),
            "Preek".to_string(),
            "EBG Het Baken".to_string(),
            "Homiletiek".to_string(),
        ],
        tokens.default_max_tags_budget,
    );
    step3.add_chapter("00:00:00", "Schriftlezing Jozua 6:1-21");
    step3.add_chapter("00:02:00", "Inleiding: De Ban en Gods Heiligheid");
    step3.add_chapter("00:15:30", "Cherem in het Oude Testament");
    step3.add_chapter("00:31:30", "Zaalvragen & Verdieping");
    step3.add_qa(
        "Hoe verhoudt de ban zich tot het Nieuwe Testament?",
        "Christus heeft aan het kruis de vloek en de ban voor ons gedragen...",
    );
    step3.add_qa(
        "Waarom mocht niemand have of goed van Jericho buitmaken?",
        "Omdat cherem betekent: totale toewijding aan God, niet menselijke verrijking.",
    );

    let mut step4 = StepShortsStudio::new(vec![
        "Bij geen van beide! — Wie staat er aan jouw kant?".to_string(),
        "Aan de andere kant van het graf".to_string(),
    ]);
    step4.add_srt_line("00:00:00,500", "00:00:02,100", "Bij geen van beide!");
    step4.add_srt_line("00:00:02,150", "00:00:04,300", "Dat is het antwoord");
    step4.add_srt_line(
        "00:00:04,350",
        "00:00:06,800",
        "van de bevelhebber van de HEER.",
    );
    step4.add_yt_tag("Shorts");
    step4.add_yt_tag("Jozua");
    step4.add_yt_tag("Geloof");
    step4.add_ig_hashtag("#preek");
    step4.add_ig_hashtag("#bijbel");

    step1.refresh_live_16x9_monitor_frame();
    step4.refresh_instant_9x16_preview();
    (step1, step2, step3, step4)
}

/// Loads the live sermon/video catalog from `PathsConfig` (`sermons.db` read-only + media/transcript dirs),
/// falling back to [`seed_video_catalog`] only if the database is unavailable or empty.
pub fn load_or_seed_workflow_steps(
    tokens: &StudioThemeTokens,
    paths: &PathsConfig,
) -> (
    StepIngestCut,
    StepAudioZones,
    StepTextMetadata,
    StepShortsStudio,
) {
    let (mut step1, mut step2, mut step3, mut step4) = seed_workflow_steps(tokens);
    if let Ok(live_catalog) = CatalogLoader::discover_live_catalog(paths) {
        if !live_catalog.is_empty() {
            step1.catalog = live_catalog;
            step1.active_video_id.clear();
            let initial_id = step1
                .catalog
                .iter()
                .find(|e| e.video_id == "YTXGTFGjgu0")
                .or_else(|| step1.catalog.first())
                .map(|e| e.video_id.clone());
            if let Some(vid) = initial_id {
                if let Some(entry) = step1.load_video_by_id(&vid) {
                    step2.zone_split_sec = entry.zone_split_sec as f32;
                    step3.youtube_title =
                        format!("{} — {}", entry.title_and_scripture(), entry.speaker);
                    step4.reset_for_video(step1.video_path.clone(), entry.short_titles);
                }
            }
        }
    }
    step1.refresh_live_16x9_monitor_frame();
    step4.refresh_instant_9x16_preview();
    (step1, step2, step3, step4)
}

/// Generates default command palette items for quick keyboard actions.
pub fn seed_command_palette_items() -> Vec<egui_macview::CommandPaletteItem> {
    vec![
        egui_macview::CommandPaletteItem::new("tab.1", "Navigatie: 1. Ingest & Knip")
            .category("Navigatie")
            .shortcut("⌘1"),
        egui_macview::CommandPaletteItem::new("tab.2", "Navigatie: 2. Audio-Zones & Herstel")
            .category("Navigatie")
            .shortcut("⌘2"),
        egui_macview::CommandPaletteItem::new("tab.3", "Navigatie: 3. Tekst & YouTube Metadata")
            .category("Navigatie")
            .shortcut("⌘3"),
        egui_macview::CommandPaletteItem::new("tab.4", "Navigatie: 4. Shorts Studio & Reels")
            .category("Navigatie")
            .shortcut("⌘4"),
        egui_macview::CommandPaletteItem::new("theme.aqua", "Thema: Licht (Aqua)")
            .category("Weergave"),
        egui_macview::CommandPaletteItem::new("theme.anthracite", "Thema: Antraciet (Studio)")
            .category("Weergave"),
        egui_macview::CommandPaletteItem::new("theme.dark", "Thema: Donker (DarkAqua)")
            .category("Weergave"),
    ]
}
