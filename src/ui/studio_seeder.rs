//! Default sermon data seeder for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::domain::RedactionMode;
use crate::ui::step_audio_zones::StepAudioZones;
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::step_text_metadata::StepTextMetadata;
use crate::ui::theme::StudioThemeTokens;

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
    let _ = step1.add_redaction(
        tokens.default_redact_start_sec,
        tokens.default_redact_end_sec,
        RedactionMode::SpliceCut,
        "Persoonlijk pastoraal deel tijdens zaalvragen",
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
    step4.set_preview_frame_path(Some(
        "D:\\Video\\shorts_preview_YTXGTFGjgu0_01.png".to_string(),
    ));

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
