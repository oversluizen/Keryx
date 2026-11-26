//! Video Library Overview & Filter Bar panel for Step 1 (`StepIngestCut`).
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-028` & `TC-KRX-031`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::domain::{RedactionMode, VideoFilterStatus};
use crate::ui::apple_typography::{render_clipped_table_cell, render_section_header};
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::theme::StudioThemeTokens;
use egui::Ui;
use egui_macview::{
    MacButtonCell, MacDisclosureGroup, MacInputCell, MacPopUpButton, MacScrollView, MacSearchField,
    MacSegmentedControl, MacTableColumn, MacTableView, MacTheme,
};

/// Renders the Video Library Overview with search bar, workflow status filter, and interactive selection table.
pub fn render_video_library_section(
    step: &mut StepIngestCut,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    let filtered = step.filtered_catalog();
    let prev_sel = step.selected_video_row.iter().next().copied();

    let badge = format!(
        "Actief: {} ({}/{})",
        step.active_video_id,
        filtered.len(),
        step.catalog.len()
    );
    render_section_header(
        ui,
        theme,
        tokens,
        "Kerkdienst-Archief & Selectiefilters",
        Some((&badge, theme.control_accent())),
    );
    tokens.row_gap(ui);

    ui.horizontal(|bar_ui| {
        MacSearchField::new(&mut step.library_filter.search_query)
            .id(egui::Id::unique("video_library_search_field"))
            .placeholder("Zoek op titel, Bijbeltekst, spreker of video-ID...")
            .width(tokens.search_field_width)
            .theme(theme)
            .show(bar_ui);

        tokens.row_gap(bar_ui);

        let status_labels = ["Alle", "Nieuw", "In Bewerking", "Gepubliceerd"];
        let mut status_idx = step.library_filter.status_filter.to_index();
        MacSegmentedControl::new(&status_labels, status_idx)
            .theme(theme)
            .height(tokens.toolbar_control_height)
            .show(bar_ui, |idx| {
                status_idx = idx;
            });
        step.library_filter.status_filter = VideoFilterStatus::from_index(status_idx);
    });

    let cols = [
        MacTableColumn::new("Datum", tokens.scrubber_height * 2.0),
        MacTableColumn::new("Preektitel & Bijbeltekst", tokens.inspector_initial_width),
        MacTableColumn::new("Voorganger", tokens.short_preview_width),
        MacTableColumn::new("Duur", tokens.scrubber_height * (1.0 + 0.5)),
        MacTableColumn::new("Status", tokens.inspector_initial_width * 0.5),
    ];

    MacScrollView::new("video_library_scroll")
        .with_offset(&mut step.library_scroll_offset)
        .theme(theme)
        .vertical(true)
        .horizontal(false)
        .max_height(tokens.library_scroll_max_height)
        .show(ui, |scroll_ui| {
            MacTableView::new(
                "video_library_catalog_table",
                &cols,
                filtered.len(),
                &mut step.selected_video_row,
            )
            .row_height(tokens.table_row_height)
            .theme(theme)
            .show(scroll_ui, |cell_ui, row, col| {
                if let Some(entry) = filtered.get(row) {
                    let (txt, mono, max_c) = match col {
                        0 => (entry.service_date.clone(), true, 12),
                        1 => (entry.title_and_scripture(), false, 44),
                        2 => (entry.speaker.clone(), false, 24),
                        3 => (entry.formatted_duration(), true, 10),
                        _ => (entry.status.label_nl().to_string(), false, 16),
                    };
                    let color = if entry.video_id == step.active_video_id {
                        theme.control_accent()
                    } else {
                        theme.label()
                    };
                    render_clipped_table_cell(cell_ui, tokens, &txt, color, mono, max_c);
                }
            });
        });

    let new_sel = step.selected_video_row.iter().next().copied();
    if new_sel != prev_sel {
        if let Some(row_idx) = new_sel {
            if let Some(chosen) = filtered.get(row_idx) {
                let vid = chosen.video_id.clone();
                step.load_video_by_id(&vid);
            }
        }
    }
}

/// Renders the pastoral censorship & privacy redaction table and input controls inside a `MacDisclosureGroup` (`REQ-KRX-041-03`).
pub fn render_redaction_section(
    step: &mut StepIngestCut,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    let mut is_open = step.redaction_disclosure_open;
    let disc = MacDisclosureGroup::new(
        "step1_redaction_disclosure",
        "Pastorale Censuur & Privacy-Redactie (SpliceCut / MuteAudio)",
        &mut is_open,
    )
    .with_trailing_add_button(true)
    .theme(theme)
    .show(ui, |disc_ui| {
        let cols = [
            MacTableColumn::new("Start (s)", tokens.inspector_initial_width * 0.5),
            MacTableColumn::new("Eind (s)", tokens.inspector_initial_width * 0.5),
            MacTableColumn::new("Actie", tokens.inspector_initial_width * 0.5),
            MacTableColumn::new("Reden", tokens.inspector_initial_width),
        ];
        MacTableView::new(
            "pastoral_redactions_table",
            &cols,
            step.redactions.len(),
            &mut step.selected_redaction_row,
        )
        .row_height(tokens.table_row_height)
        .theme(theme)
        .show(disc_ui, |cell_ui, row, col| {
            if let Some(seg) = step.redactions.get(row) {
                let (txt, mono, max_c) = match col {
                    0 => (format!("{:.1}s", seg.start_sec), true, 12),
                    1 => (format!("{:.1}s", seg.end_sec), true, 12),
                    2 => (seg.mode.label_nl().to_string(), false, 18),
                    _ => (seg.reason.clone(), false, 40),
                };
                render_clipped_table_cell(cell_ui, tokens, &txt, theme.label(), mono, max_c);
            }
        });

        tokens.row_gap(disc_ui);
        disc_ui.horizontal(|row_ui| {
            MacInputCell::new("redact_start_input", &mut step.draft_redact_start_sec)
                .placeholder("Start (s)")
                .width(tokens.short_preview_width * 0.5)
                .theme(theme)
                .show(row_ui);
            MacInputCell::new("redact_end_input", &mut step.draft_redact_end_sec)
                .placeholder("Eind (s)")
                .width(tokens.short_preview_width * 0.5)
                .theme(theme)
                .show(row_ui);
            let modes = ["Wegknippen (Cut)", "Dempen (Mute)"];
            let mut mode_idx = step.draft_redact_mode_idx;
            MacPopUpButton::new(&mut mode_idx, &modes)
                .theme(theme)
                .show(row_ui);
            step.draft_redact_mode_idx = mode_idx;
            MacInputCell::new("redact_reason_input", &mut step.draft_redact_reason)
                .placeholder("Reden (bijv. persoonlijke voorbede / Q&A naam)")
                .width(tokens.short_preview_width)
                .theme(theme)
                .show(row_ui);
        });

        tokens.row_gap(disc_ui);
        disc_ui.horizontal(|btn_ui| {
            let add_btn = MacButtonCell::new("Voeg Censuur-interval Toe").theme(theme);
            if btn_ui.add(add_btn).clicked() {
                let _ = step.add_redaction_from_inputs();
            }
            if let Some(&sel_idx) = step.selected_redaction_row.iter().next() {
                let del_btn = MacButtonCell::new("Verwijder Geselecteerd Interval").theme(theme);
                if btn_ui.add(del_btn).clicked() {
                    step.remove_redaction(sel_idx);
                    step.selected_redaction_row.clear();
                }
            }
        });
    });
    step.redaction_disclosure_open = is_open;
    if disc.trailing_clicked {
        if !step.selected_transcript_segments.is_empty() {
            let mode = if step.draft_redact_mode_idx == 0 {
                RedactionMode::SpliceCut
            } else {
                RedactionMode::MuteAudio
            };
            let _ = step.redact_selected_text(mode, "Toegevoegd via + knop");
        } else {
            let _ = step.add_redaction_from_inputs();
        }
    }
}
