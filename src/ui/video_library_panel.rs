//! Video Library Overview & Filter Bar panel for Step 1 (`StepIngestCut`).
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-028` & `TC-KRX-031`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::domain::{RedactionMode, VideoFilterStatus};
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::studio_ux_controls::render_step1_player_view;
use crate::ui::theme::StudioThemeTokens;
use egui::Ui;
use egui_macview::{
    MacButtonCell, MacCard, MacDisclosureGroup, MacInputCell, MacPathComponent, MacPathControl,
    MacPopUpButton, MacScrollView, MacSearchField, MacSegmentedControl, MacTableColumn,
    MacTableView, MacTheme, MacThumbnailCell, MacTimelineZone, MacTrimScrubber,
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

    ui.label(
        egui::RichText::new(format!(
            "Video-Overzicht & Selectiefilters  —  Actieve Video: {} ({} van {} opnames):",
            step.active_video_id,
            filtered.len(),
            step.catalog.len()
        ))
        .strong()
        .color(theme.label()),
    );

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
        MacTableColumn::new("Datum", tokens.inspector_initial_width * 0.5),
        MacTableColumn::new("Titel / Bijbeltekst", tokens.inspector_initial_width),
        MacTableColumn::new("Spreker", tokens.inspector_initial_width * 0.5),
        MacTableColumn::new("Duur", tokens.scrubber_height),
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
                    let txt = match col {
                        0 => entry.service_date.clone(),
                        1 => entry.title_and_scripture(),
                        2 => entry.speaker.clone(),
                        3 => entry.formatted_duration(),
                        _ => entry.status.label_nl().to_string(),
                    };
                    let color = if entry.video_id == step.active_video_id {
                        theme.control_accent()
                    } else {
                        theme.label()
                    };
                    cell_ui.label(egui::RichText::new(txt).color(color));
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
                let txt = match col {
                    0 => format!("{:.1}s", seg.start_sec),
                    1 => format!("{:.1}s", seg.end_sec),
                    2 => seg.mode.label_nl().to_string(),
                    _ => seg.reason.clone(),
                };
                cell_ui.label(egui::RichText::new(txt).color(theme.label()));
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

/// Renders the source media path controls, timeline scrubber, and trim summary card for [`StepIngestCut`].
pub fn render_timeline_scrubber_section(
    step: &mut StepIngestCut,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    ui.horizontal(|path_ui| {
        path_ui.label(
            egui::RichText::new("Bronbestanden & Tijdlijn:")
                .strong()
                .color(theme.label()),
        );
        let script_comp = [MacPathComponent::file(&step.script_path)];
        MacPathControl::new("script_path_ctrl", &script_comp)
            .theme(theme)
            .show(path_ui);
        let video_comp = [MacPathComponent::file(&step.video_path)];
        MacPathControl::new("video_path_ctrl", &video_comp)
            .theme(theme)
            .show(path_ui);
    });

    let mut in_sec = step.in_point_sec as f64;
    let mut out_sec = step.out_point_sec as f64;
    let mut playhead_sec = step.playhead_sec as f64;
    let total_dur = step.duration_sec as f64;
    let split_sec = if step.zone_split_sec > 0.0 {
        step.zone_split_sec as f64
    } else {
        total_dur * 0.5
    };

    let mut zones = vec![
        MacTimelineZone::new(0.0, split_sec, "Zone A: ClosedMic"),
        MacTimelineZone::new(split_sec, total_dur, "Zone B: OpenMic"),
    ];
    for seg in &step.redactions {
        zones.push(MacTimelineZone::new(
            seg.start_sec,
            seg.end_sec,
            seg.mode.label_nl(),
        ));
    }

    let scrub_resp = MacTrimScrubber::new(
        "ingest_trim_scrubber",
        total_dur,
        &mut in_sec,
        &mut out_sec,
        &mut playhead_sec,
    )
    .clamp_playhead_to_trim(false)
    .waveform(&step.waveform_samples)
    .zones(&zones)
    .height(tokens.scrubber_height)
    .theme(theme)
    .show(ui);

    step.in_point_sec = in_sec as f32;
    step.out_point_sec = out_sec as f32;
    step.playhead_sec = playhead_sec as f32;
    if scrub_resp.in_point_dragged || scrub_resp.out_point_dragged {
        step.persist_active_step1_edits_to_catalog();
    }
    if scrub_resp.playhead_dragged {
        step.sync_transcript_to_playhead();
        step.trigger_frame_if_idle();
    }

    tokens.row_gap(ui);
    let summary_text = format!(
        "In: {:.1}s  |  Uit: {:.1}s  |  Playhead: {:.1}s  |  Geknipte Duur: {:.1}s  |  Censuur-blokken: {}",
        step.in_point_sec,
        step.out_point_sec,
        step.playhead_sec,
        step.out_point_sec - step.in_point_sec,
        step.redactions.len()
    );
    ui.horizontal(|prev_ui| {
        let tex_id = step.playhead_texture.as_ref().map(|t| t.id());
        let uv_rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        MacThumbnailCell::new()
            .theme(theme)
            .size(egui::Vec2::new(
                tokens.short_preview_height * 0.5,
                tokens.short_preview_width * 0.5,
            ))
            .custom_draw(move |painter, inner_rect| {
                if let Some(id) = tex_id {
                    painter.image(id, inner_rect, uv_rect, egui::Color32::WHITE);
                }
            })
            .show(prev_ui);
        prev_ui.vertical(|info_ui| {
            info_ui
                .label(egui::RichText::new(&step.media_status_nl).color(theme.secondary_label()));
            let inspect_btn = MacButtonCell::new("Inspecteer Video & Ververs Frame op Playhead")
                .enabled(!step.is_inspecting_media)
                .theme(theme);
            if info_ui.add(inspect_btn).clicked() {
                step.spawn_media_inspection();
            }
            MacCard::new()
                .theme(theme)
                .show_content(info_ui, |card_ui, _style| {
                    card_ui.label(egui::RichText::new(&summary_text).color(theme.label()));
                });
            render_step1_player_view(step, info_ui, theme, tokens);
        });
    });
}
