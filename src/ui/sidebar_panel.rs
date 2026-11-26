//! Sidebar navigation panel and top chrome for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::services::UreqTransport;
use crate::ui::step_audio_zones::StepAudioZones;
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::step_shorts_studio::StepShortsStudio;
use crate::ui::step_text_metadata::StepTextMetadata;
use crate::ui::studio_shell::{StudioShell, StudioTab};
use crate::ui::theme::StudioThemeTokens;
use crate::ui::youtube_hub::YouTubeHub;
use crate::ui::youtube_panel::render_youtube_panel;
use egui::{pos2, vec2, Align, CornerRadius, Layout, Rect, Stroke, StrokeKind};
use egui_macview::{
    theme::MacAppearance, MacButtonCell, MacCanvasFooter, MacOutlineView, MacScrollView,
    MacSegmentedControl, MacTheme, MacToolbar,
};
use std::time::Duration;

/// Formats uppercase section headers with optical tracking without intermediate allocations.
pub fn format_tracked_small_caps(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for (wi, word) in text.split_whitespace().enumerate() {
        if wi > 0 {
            out.push_str("   ");
        }
        for (ci, ch) in word.chars().enumerate() {
            if ci > 0 {
                out.push('\u{2009}');
            }
            out.extend(ch.to_uppercase());
        }
    }
    out
}

/// Renders the outer window background, compact toolbar, menu bar, and command palette shortcuts.
pub fn render_top_chrome(shell: &mut StudioShell, ui: &mut egui::Ui, full_rect: Rect) -> Rect {
    let theme = shell.theme.clone();
    let tokens = shell.tokens.clone();

    ui.painter_at(full_rect).rect(
        full_rect,
        CornerRadius::ZERO,
        theme.window_background(),
        Stroke::new(1.0, theme.separator()),
        StrokeKind::Inside,
    );

    let toolbar_h = theme.toolbar_metrics().height_compact.points();
    let toolbar_rect = Rect::from_min_size(full_rect.min, vec2(full_rect.width(), toolbar_h));

    let mut appearance_to_switch = None;
    let mut is_max = shell.is_maximized;
    let cur_mode = shell.appearance_idx;
    let control_h = tokens.toolbar_control_height;
    let yt_ok = shell.youtube_is_connected();
    let drawer_open = shell.show_connection_drawer;
    let status_pill_label = if yt_ok {
        "● YouTube: EBG Het Baken  |  Laptop Actief"
    } else if shell.bridge_connected {
        "● Laptop Verbonden  |  Klik voor YouTube Login"
    } else {
        "● Verbind met Laptop & YouTube (Poort 8090)"
    };
    let mut toggle_drawer = false;
    let mut do_sync_bridge = false;

    MacToolbar::new("")
        .id("keryx_main_toolbar")
        .compact(true)
        .theme(&theme)
        .window_controls_style(shell.window_controls_style)
        .maximized(&mut is_max)
        .show_in_rect(ui, toolbar_rect, |tb_ui| {
            let full_area = tb_ui.max_rect();
            if full_area.width() > 0.0 {
                let mut row_ui = tb_ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("toolbar_unified_controls")
                        .max_rect(full_area)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                let pill_btn = MacButtonCell::new(status_pill_label)
                    .selected(yt_ok || drawer_open)
                    .theme(&theme);
                if row_ui.add(pill_btn).clicked() {
                    toggle_drawer = true;
                }
                let sync_btn = MacButtonCell::new("Sync Laptop Bridge")
                    .selected(shell.bridge_connected)
                    .theme(&theme);
                if row_ui.add(sync_btn).clicked() {
                    do_sync_bridge = true;
                }

                row_ui.with_layout(Layout::right_to_left(Align::Center), |right_ui| {
                    let mode_labels = ["Licht", "Antraciet", "Donker"];
                    let mut selected_idx = cur_mode;
                    MacSegmentedControl::new(&mode_labels, selected_idx)
                        .theme(&theme)
                        .height(control_h)
                        .show(right_ui, |idx| {
                            selected_idx = idx;
                        });

                    if selected_idx != cur_mode {
                        appearance_to_switch = Some(match selected_idx {
                            0 => MacAppearance::Aqua,
                            1 => MacAppearance::Anthracite,
                            _ => MacAppearance::DarkAqua,
                        });
                    }
                });
            }
        });

    shell.is_maximized = is_max;
    if toggle_drawer {
        shell.show_connection_drawer = !shell.show_connection_drawer;
    }
    if do_sync_bridge {
        let transport = UreqTransport::new(Duration::from_secs(3));
        if let Err(e) = shell.sync_from_laptop_bridge(&transport) {
            shell.show_connection_drawer = true;
            shell.toast_manager.error(e.to_string());
        }
    }
    if let Some(new_app) = appearance_to_switch {
        shell.set_appearance(new_app, Some(ui.ctx()));
    }

    if ui.input_mut(|i| {
        i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)
            || i.consume_key(egui::Modifiers::CTRL, egui::Key::K)
            || i.consume_key(egui::Modifiers::MAC_CMD, egui::Key::K)
    }) {
        shell.palette.toggle();
    }
    if let Some(action) = shell.palette.show(ui.ctx(), &theme) {
        shell.handle_action(&action);
    }

    Rect::from_min_max(
        pos2(full_rect.min.x, full_rect.min.y + toolbar_h),
        full_rect.max,
    )
}

/// Renders the sidebar navigation panel containing services status and workflow steps.
pub fn render_sidebar_panel(
    ui: &mut egui::Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
    active_tab: StudioTab,
    service_status: &str,
    services_ok: bool,
    tab_to_switch: &mut Option<StudioTab>,
) {
    let avail_rect = ui.available_rect_before_wrap();
    ui.painter_at(avail_rect).rect_filled(
        avail_rect,
        CornerRadius::ZERO,
        theme.window_background(),
    );

    let status_rad = tokens.status_indicator_radius;
    let shrink_val = tokens.thumbnail_icon_shrink;

    MacOutlineView::new("studio_sidebar_outline")
        .theme(theme)
        .show(ui, |tree| {
            let mut dummy = false;
            tree.row("head_status", 0, false, &mut dummy, false, |row| {
                row.header(&format_tracked_small_caps("Diensten & Status"));
            });

            tree.row("row_status", 1, false, &mut dummy, false, |row| {
                row.thumbnail(|painter, rect| {
                    let dot = if services_ok {
                        theme.system_green()
                    } else {
                        theme.system_orange()
                    };
                    painter.circle_filled(rect.center(), status_rad, dot);
                });
                row.label(service_status);
            });

            tree.row("head_workflow", 0, false, &mut dummy, false, |row| {
                row.header(&format_tracked_small_caps("Workflow Stappen"));
            });

            let steps = [
                (StudioTab::IngestCut, "1. Ingest & Knip"),
                (StudioTab::AudioZones, "2. Audio-Zones & Herstel"),
                (StudioTab::TextMetadata, "3. Tekst & YouTube"),
                (StudioTab::ShortsStudio, "4. Shorts Studio"),
            ];

            for (tab, label) in steps {
                let is_sel = active_tab == tab;
                let resp = tree.row(label, 1, false, &mut dummy, is_sel, |row| {
                    row.thumbnail(|painter, rect| {
                        let col = if is_sel {
                            theme.control_accent()
                        } else {
                            theme.secondary_label()
                        };
                        painter.rect_filled(rect.shrink(shrink_val), CornerRadius::same(2), col);
                    });
                    row.label(label);
                });
                if resp.clicked {
                    *tab_to_switch = Some(tab);
                }
            }
        });
}

/// Renders the center scrollable step canvas and the 24pt AppKit canvas footer.
pub fn render_center_canvas_and_footer(
    center_ui: &mut egui::Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
    active_tab: (StudioTab, &str, f32, bool),
    step_ingest: &mut StepIngestCut,
    step_audio: &mut StepAudioZones,
    step_text: &mut StepTextMetadata,
    step_shorts: &mut StepShortsStudio,
    youtube: &mut YouTubeHub,
) {
    let (active_tab, tab_name, zoom_factor, show_connection_drawer) = active_tab;
    let avail_rect = center_ui.available_rect_before_wrap();
    center_ui.painter_at(avail_rect).rect_filled(
        avail_rect,
        CornerRadius::ZERO,
        theme.control_background(),
    );

    let footer_h = tokens.canvas_footer_height;
    let scroll_h = avail_rect.height() - footer_h;
    let scroll_rect = Rect::from_min_size(avail_rect.min, vec2(avail_rect.width(), scroll_h));

    let mut step_ui = center_ui.new_child(
        egui::UiBuilder::new()
            .id_salt("studio_step_canvas")
            .max_rect(scroll_rect)
            .layout(Layout::top_down(Align::Min)),
    );

    MacScrollView::new("studio_center_scroll")
        .theme(theme)
        .vertical(true)
        .horizontal(false)
        .max_height(scroll_h)
        .max_width(avail_rect.width())
        .show(&mut step_ui, |scroll_ui| {
            tokens.panel_gap(scroll_ui);
            if show_connection_drawer {
                render_youtube_panel(youtube, step_ingest, scroll_ui, theme, tokens);
            }
            match active_tab {
                StudioTab::IngestCut => {
                    step_ingest.show(scroll_ui, theme, tokens);
                }
                StudioTab::AudioZones => {
                    step_audio.show(scroll_ui, theme, tokens);
                }
                StudioTab::TextMetadata => {
                    step_text.show(scroll_ui, theme, tokens);
                }
                StudioTab::ShortsStudio => {
                    step_shorts.show(scroll_ui, theme, tokens);
                }
            }
            tokens.panel_gap(scroll_ui);
        });

    let footer_rect = Rect::from_min_size(
        pos2(avail_rect.min.x, avail_rect.max.y - footer_h),
        vec2(avail_rect.width(), footer_h),
    );
    let mut footer_ui = center_ui.new_child(
        egui::UiBuilder::new()
            .id_salt("studio_canvas_footer_ui")
            .max_rect(footer_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );

    let breadcrumbs = ["Keryx Studio", tab_name];
    MacCanvasFooter::new(&breadcrumbs, None, zoom_factor)
        .theme(theme)
        .show(&mut footer_ui, footer_rect.width());
}
