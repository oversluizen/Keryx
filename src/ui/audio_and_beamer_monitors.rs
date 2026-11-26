//! Audio-Synced Timeline Scrubber, Continuous Output VU Meter & Beamerteam 16:9 -> 9:16 Splitscreen Monitors (`SPEC-003`).
//!
//! Normative References:
//! - SPEC-003 §2.2 & §2.3 (`REQ-KRX-049`, `REQ-KRX-050`)
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::config::{ChurchProfile, TimeScales};
use crate::domain::{ShortsCompositor, TextVideoLinker};
use crate::ui::apple_typography::render_section_header;
use crate::ui::media_preview_worker::MediaPreviewWorker;
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::studio_ux_controls::render_step1_player_view;
use crate::ui::theme::StudioThemeTokens;
use egui::{Color32, RichText, Ui, Vec2};
use egui_macview::{
    MacButtonCell, MacCard, MacLevelIndicator, MacLevelIndicatorStyle, MacTheme, MacThumbnailCell,
    MacTimelineZone, MacTrimScrubber,
};

impl StepIngestCut {
    /// Synthesizes a live `640x360` 16:9 HD sermon broadcast monitor frame into `playhead_frame_rgba`
    /// so the Step 1 video monitor is always alive and never an empty gray rectangle (`REQ-KRX-057`).
    pub fn refresh_live_16x9_monitor_frame(&mut self) {
        let Some(profile) = ChurchProfile::load_or_embedded() else {
            return;
        };
        let sermon_title = self
            .catalog
            .iter()
            .find(|e| e.video_id == self.active_video_id)
            .map(|e| format!("{} — {}", e.title_and_scripture(), e.speaker))
            .unwrap_or_else(|| "EBG Het Baken — Kerkdienst".to_string());
        let active_idx =
            TextVideoLinker::segment_index_at_time(&self.transcript, self.playhead_sec as f64)
                .or_else(|| self.selected_transcript_segments.iter().next().copied())
                .unwrap_or(0);
        let spoken_line = self
            .transcript
            .segments
            .get(active_idx)
            .map(|s| s.text.as_str())
            .unwrap_or("Evangelische Baptistengemeente Het Baken");
        let default_focus = TimeScales::percent_divisor() * 0.5;
        if let Ok((src_16x9_rgba, _)) = ShortsCompositor::render_beamer_demo_pair_rgba(
            &profile,
            default_focus,
            &sermon_title,
            spoken_line,
        ) {
            self.playhead_frame_rgba = Some(src_16x9_rgba);
            self.playhead_texture = None;
        }
    }
}

/// Renders the side-by-side 16:9 Beamer Livestream Source Monitor (with Gold/Cyan/Green crop regions)
/// and the 9:16 Vertical Short Splitscreen Monitor (`1080x1920`) for Step 4 (`REQ-KRX-050`).
pub fn render_step4_beamer_monitors(
    step: &mut StepShortsStudio,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    if step.source_overlay_rgba.is_none() || step.preview_frame_rgba.is_none() {
        step.refresh_instant_9x16_preview();
    }
    if step.source_overlay_texture.is_none() {
        if let Some(ref rgba) = step.source_overlay_rgba {
            step.source_overlay_texture = Some(MediaPreviewWorker::upload_rgba_texture(
                ui.ctx(),
                "step4_beamer_source_overlay",
                rgba,
            ));
        }
    }
    render_section_header(
        ui,
        theme,
        tokens,
        "Beamerteam 16:9 Bron-Monitor -> 9:16 Splitscreen Short",
        Some((&step.preview_status_nl, theme.system_green())),
    );
    tokens.row_gap(ui);

    let uv_rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    let src_size = Vec2::new(
        tokens.short_preview_width * 2.0,
        tokens.short_preview_height * 0.5,
    );
    let out_size = Vec2::new(tokens.short_preview_width, tokens.short_preview_height);
    let src_tex_id = step.source_overlay_texture.as_ref().map(|t| t.id());
    let out_tex_id = step.preview_texture.as_ref().map(|t| t.id());

    ui.horizontal(|row| {
        MacCard::new().theme(theme).show_content(row, |c_ui, _| {
            c_ui.label(
                RichText::new("1. 16:9 Kerk-Livestream Bron (Goud=Logo | Cyaan=Beamer-Dia | Groen=Camera-Crop)")
                    .size(tokens.font_size_caption_pt)
                    .strong()
                    .color(theme.label()),
            );
            MacThumbnailCell::new()
                .theme(theme)
                .size(src_size)
                .custom_draw(move |painter, inner_rect| {
                    if let Some(id) = src_tex_id {
                        painter.image(id, inner_rect, uv_rect, Color32::WHITE);
                    }
                })
                .show(c_ui);
        });
        tokens.panel_gap(row);
        MacCard::new().theme(theme).show_content(row, |c_ui, _| {
            c_ui.label(
                RichText::new("2. 9:16 Verticale Short Output (1080×1920 Splitscreen)")
                    .size(tokens.font_size_caption_pt)
                    .strong()
                    .color(theme.system_green()),
            );
            MacThumbnailCell::new()
                .theme(theme)
                .size(out_size)
                .custom_draw(move |painter, inner_rect| {
                    if let Some(id) = out_tex_id {
                        painter.image(id, inner_rect, uv_rect, Color32::WHITE);
                    }
                })
                .show(c_ui);
        });
    });
}

/// Renders the source media path controls, timeline scrubber, and audio-synced trim summary card for [`StepIngestCut`].
pub fn render_timeline_scrubber_section(
    step: &mut StepIngestCut,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    let mut in_sec = step.in_point_sec as f64;
    let mut out_sec = step.out_point_sec as f64;
    let mut playhead_sec = step.playhead_sec as f64;
    let total_dur = step.duration_sec as f64;
    let split_sec = if step.zone_split_sec > 0.0 {
        step.zone_split_sec as f64
    } else {
        total_dur * 0.5
    };
    let (_bar_amp, raw_dbfs, restored_dbfs) = step.current_playhead_audio_levels(
        tokens.default_closed_mic_lufs,
        tokens.default_open_mic_lufs,
        tokens.default_restored_lufs,
    );
    let zone_badge = if (step.playhead_sec as f64) < split_sec {
        ("Zone A: Gesloten Mic", theme.system_orange())
    } else {
        ("Zone B: Open Preekmic", theme.system_green())
    };
    render_section_header(
        ui,
        theme,
        tokens,
        "16:9 Bronmonitor & Twee-Zone Golfvorm-Tijdlijn",
        Some(zone_badge),
    );
    tokens.row_gap(ui);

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
        step.refresh_live_16x9_monitor_frame();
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
    let tex_id = step.playhead_texture.as_ref().map(|t| t.id());
    let uv_rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    MacCard::new().theme(theme).show_content(ui, |monitor_ui, _| {
        monitor_ui.label(
            RichText::new("16:9 HD Kerkdienst-Videomonitor (EBG Het Baken Live Canvas)")
                .size(tokens.font_size_caption_pt)
                .strong()
                .color(theme.control_accent()),
        );
        MacThumbnailCell::new()
            .theme(theme)
            .size(Vec2::new(
                tokens.short_preview_width * 2.0,
                tokens.short_preview_height * 0.5,
            ))
            .custom_draw(move |painter, inner_rect| {
                if let Some(id) = tex_id {
                    painter.image(id, inner_rect, uv_rect, Color32::WHITE);
                }
            })
            .show(monitor_ui);
        render_step1_player_view(step, monitor_ui, theme, tokens);
    });
    tokens.row_gap(ui);
    ui_render_audio_sync_card(
        step,
        ui,
        theme,
        tokens,
        &summary_text,
        raw_dbfs,
        restored_dbfs,
    );
}

/// Renders the Step 1 audio-synced playhead card and continuous VU meter (`REQ-KRX-049`).
pub fn ui_render_audio_sync_card(
    step: &mut StepIngestCut,
    info_ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
    summary_text: &str,
    raw_dbfs: f32,
    restored_dbfs: f32,
) {
    info_ui.horizontal(|top_row| {
        top_row.label(
            RichText::new(&step.media_status_nl)
                .size(tokens.font_size_caption_pt)
                .color(theme.secondary_label()),
        );
        let inspect_btn = MacButtonCell::new("Inspecteer Media")
            .enabled(!step.is_inspecting_media)
            .theme(theme);
        if top_row.add(inspect_btn).clicked() {
            step.spawn_media_inspection();
        }
    });
    MacCard::new()
        .theme(theme)
        .show_content(info_ui, |card_ui, _style| {
            card_ui.label(
                RichText::new(summary_text)
                    .size(tokens.font_size_caption_pt)
                    .monospace()
                    .color(theme.label()),
            );
            card_ui.horizontal(|meter_row| {
                let meter_range = tokens.lufs_meter_min..=tokens.lufs_meter_max;
                meter_row.label(
                    RichText::new(format!(
                        "Audio op Playhead: Ruw {raw_dbfs:.1} dBFS  ->  Hersteld {restored_dbfs:.1} LUFS"
                    ))
                    .size(tokens.font_size_caption_pt)
                    .monospace()
                    .color(theme.secondary_label()),
                );
                MacLevelIndicator::new(restored_dbfs, meter_range)
                    .warning_value(tokens.lufs_warning_thresh)
                    .critical_value(tokens.lufs_critical_thresh)
                    .length(tokens.short_preview_width)
                    .thickness(tokens.level_meter_height)
                    .style(MacLevelIndicatorStyle::Continuous)
                    .theme(theme)
                    .show(meter_row);
            });
        });
}
