//! Interactive Text <-> Video Selector panel for Step 1 (`StepIngestCut`).
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-029` & `TC-KRX-031`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::domain::{RedactionMode, ShortDurationFitness, TextVideoLinker};
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::theme::StudioThemeTokens;
use egui::Ui;
use egui_macview::{
    MacButtonCell, MacCard, MacScrollView, MacSearchField, MacSegmentedControl, MacTableColumn,
    MacTableView, MacTheme, MacTokenField,
};
use std::collections::BTreeSet;

/// Renders the bidirectional Text <-> Video selector, range indicator, and 1-click fragment action bar.
pub fn render_transcript_selector_section(
    step: &mut StepIngestCut,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    ui.label(
        egui::RichText::new(
            "Interactieve Tekst <-> Video Selector (Klik in Preektekst voor Kernfragment / Short of Censuur):",
        )
        .strong()
        .color(theme.label()),
    );
    ui.add_space(tokens.row_spacing);

    ui.horizontal(|bar_ui| {
        MacSearchField::new(&mut step.transcript_search_query)
            .id(egui::Id::unique("transcript_text_search_field"))
            .placeholder("Zoek woord of zin in de gesproken preektekst...")
            .width(tokens.search_field_width)
            .theme(theme)
            .show(bar_ui);

        bar_ui.add_space(tokens.row_spacing);

        let sync_btn = MacButtonCell::new("Spring naar Playhead-zin").theme(theme);
        if bar_ui.add(sync_btn).clicked() {
            step.sync_transcript_to_playhead();
        }
    });

    ui.add_space(tokens.row_spacing);

    if step.transcript.segments.is_empty() {
        let empty_msg = format!(
            "Geen transcript gevonden voor video '{}'. Kies een opname met transcript of start eerst Whisper-transcriptie.",
            step.active_video_id
        );
        MacCard::new()
            .theme(theme)
            .show_content(ui, |card_ui, _style| {
                card_ui.label(egui::RichText::new(empty_msg).color(theme.secondary_label()));
            });
        return;
    }

    let matches = step.filtered_transcript_matches();
    let mut table_selection: BTreeSet<usize> = matches
        .iter()
        .enumerate()
        .filter(|(_, m)| step.selected_transcript_segments.contains(&m.segment_index))
        .map(|(row_idx, _)| row_idx)
        .collect();
    let prev_table_sel = table_selection.clone();

    let cols = [
        MacTableColumn::new("Tijd", tokens.inspector_initial_width * 0.5),
        MacTableColumn::new("Gesproken Preektekst", tokens.inspector_initial_width * 2.0),
    ];

    let active_seg = step.active_playhead_segment;
    MacScrollView::new("transcript_table_scroll")
        .with_offset(&mut step.transcript_scroll_offset)
        .theme(theme)
        .vertical(true)
        .horizontal(false)
        .max_height(tokens.transcript_scroll_max_height)
        .show(ui, |scroll_ui| {
            MacTableView::new(
                "interactive_transcript_selector_table",
                &cols,
                matches.len(),
                &mut table_selection,
            )
            .row_height(tokens.table_row_height)
            .theme(theme)
            .show(scroll_ui, |cell_ui, row, col| {
                if let Some(m) = matches.get(row) {
                    let txt = match col {
                        0 => format!(
                            "{} - {}",
                            TextVideoLinker::format_mm_ss(m.start_sec),
                            TextVideoLinker::format_mm_ss(m.end_sec)
                        ),
                        _ => m.text.clone(),
                    };
                    let color = if active_seg == Some(m.segment_index) {
                        theme.control_accent()
                    } else {
                        theme.label()
                    };
                    cell_ui.label(egui::RichText::new(txt).color(color));
                }
            });
        });

    if table_selection != prev_table_sel {
        let seg_indices: BTreeSet<usize> = table_selection
            .iter()
            .filter_map(|&r| matches.get(r).map(|m| m.segment_index))
            .collect();
        step.select_transcript_segments(seg_indices);
    }

    ui.add_space(tokens.row_spacing);

    render_selection_summary_and_actions(step, ui, theme, tokens);
}

fn render_selection_summary_and_actions(
    step: &mut StepIngestCut,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    let resolved_res = TextVideoLinker::resolve_selection_with_redactions(
        &step.transcript,
        &step.selected_transcript_segments,
        &step.redactions,
        tokens.default_srt_max_chars,
    );
    let outside_trim = step.is_selection_outside_trim();

    MacCard::new()
        .theme(theme)
        .show_content(ui, |card_ui, _style| {
            match &resolved_res {
                Ok(sel) => {
                    let fitness =
                        ShortDurationFitness::evaluate(sel.duration_sec, &step.shorts_constraints);
                    let info = format!(
                        "Geselecteerd Videobereik: {:.1}s – {:.1}s  |  Netto Duur: {:.1}s  |  Short-geschiktheid: {}\n\
                         Tekst: \"{}\"",
                        sel.start_sec,
                        sel.end_sec,
                        sel.duration_sec,
                        fitness.label_nl(),
                        sel.combined_text
                    );
                    card_ui.label(egui::RichText::new(info).color(theme.label()));
                    if outside_trim {
                        card_ui.label(
                            egui::RichText::new(
                                "Let op: Geselecteerd fragment valt (deels) buiten de huidige In/Uit-knipgrenzen.",
                            )
                            .color(theme.system_orange()),
                        );
                    }
                }
                Err(err) if !step.selected_transcript_segments.is_empty() => {
                    card_ui.label(
                        egui::RichText::new(err.to_string()).color(theme.system_red()),
                    );
                }
                _ => {
                    card_ui.label(
                        egui::RichText::new(
                            "Selecteer één of meer zinnen hierboven om direct het bijbehorende videomateriaal te selecteren.",
                        )
                        .color(theme.secondary_label()),
                    );
                }
            }
            if let Some(ref action_err) = step.last_action_error_nl {
                card_ui.label(egui::RichText::new(action_err).color(theme.system_red()));
            }
        });

    ui.add_space(tokens.row_spacing);

    let has_sel = resolved_res.is_ok();
    ui.horizontal(|btn_ui| {
        let short_btn = MacButtonCell::new("Maak Short van Tekstselectie (Kernfragment)")
            .enabled(has_sel)
            .selected(step.pending_short_from_text.is_some())
            .theme(theme);
        if btn_ui.add(short_btn).clicked() {
            let _ = step.extract_short_from_selected_text();
        }

        let redact_btn = MacButtonCell::new("Censureer Tekstselectie")
            .enabled(has_sel)
            .theme(theme);
        if btn_ui.add(redact_btn).clicked() {
            let mode = if step.draft_redact_mode_idx == 0 {
                RedactionMode::SpliceCut
            } else {
                RedactionMode::MuteAudio
            };
            let _ = step.redact_selected_text(mode, "Geselecteerd in preektekst");
        }

        let in_btn = MacButtonCell::new("Zet In-punt op Zin")
            .enabled(has_sel)
            .theme(theme);
        if btn_ui.add(in_btn).clicked() {
            let _ = step.snap_in_point_to_selected_text();
        }

        let out_btn = MacButtonCell::new("Zet Uit-punt op Zin")
            .enabled(has_sel)
            .theme(theme);
        if btn_ui.add(out_btn).clicked() {
            let _ = step.snap_out_point_to_selected_text();
        }
    });
}

/// Renders the word-timed `.srt` table and platform hashtags section for [`StepShortsStudio`].
pub fn render_srt_and_tags_section(
    step: &mut StepShortsStudio,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    ui.label(
        egui::RichText::new("Woord-Getimede Ondertitels (.srt):")
            .strong()
            .color(theme.label()),
    );
    let srt_cols = [
        MacTableColumn::new("Start", tokens.inspector_initial_width * 0.5),
        MacTableColumn::new("Eind", tokens.inspector_initial_width * 0.5),
        MacTableColumn::new("Tekst", tokens.inspector_initial_width),
    ];
    MacTableView::new(
        "srt_table",
        &srt_cols,
        step.srt_lines.len(),
        &mut step.selected_srt_row,
    )
    .row_height(tokens.table_row_height)
    .theme(theme)
    .show(ui, |cell_ui, row, col| {
        if let Some((start, end, text)) = step.srt_lines.get(row) {
            let cell_text = match col {
                0 => start,
                1 => end,
                _ => text,
            };
            cell_ui.label(egui::RichText::new(cell_text).color(theme.label()));
        }
    });

    ui.add_space(tokens.panel_padding);
    let platforms = ["YouTube Shorts Tags", "Reels & TikTok #Hashtags"];
    let mut cur_plat = step.selected_platform;
    MacSegmentedControl::new(&platforms, cur_plat)
        .theme(theme)
        .show(ui, |idx| {
            cur_plat = idx;
        });
    step.selected_platform = cur_plat;
    ui.add_space(tokens.row_spacing);

    if step.selected_platform == 0 {
        MacTokenField::new(
            "yt_shorts_tags",
            &mut step.yt_tags,
            &mut step.yt_token_draft,
        )
        .placeholder("Voeg short tag toe...")
        .theme(theme)
        .show(ui);
    } else {
        MacTokenField::new(
            "ig_reels_tags",
            &mut step.ig_hashtags,
            &mut step.ig_token_draft,
        )
        .placeholder("Voeg #hashtag toe...")
        .theme(theme)
        .show(ui);
    }
}
