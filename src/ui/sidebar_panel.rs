//! Sidebar navigation panel and top chrome for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::services::{BridgeRemoteCommand, LiveBridgeService, UreqTransport};
use crate::ui::studio_shell::{StudioShell, StudioTab};
use crate::ui::theme::StudioThemeTokens;
use egui::{pos2, vec2, Align, CornerRadius, Layout, Rect, RichText, Stroke, StrokeKind};
use egui_macview::{
    theme::MacAppearance, MacButtonCell, MacOutlineView, MacSegmentedControl, MacTheme, MacToolbar,
};
use std::time::Duration;

pub use crate::ui::studio_app::{format_tracked_small_caps, render_center_canvas_and_footer};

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
    let mut tab_to_switch = None;
    let mut is_max = shell.is_maximized;
    let cur_mode = shell.appearance_idx;
    let cur_tab_idx = match shell.active_tab {
        StudioTab::IngestCut => 0,
        StudioTab::AudioZones => 1,
        StudioTab::TextMetadata => 2,
        StudioTab::ShortsStudio => 3,
    };
    let control_h = tokens.toolbar_control_height;
    let yt_ok = shell.youtube_is_connected();
    let drawer_open = shell.show_connection_drawer;
    let catalog_count = shell.step_ingest.catalog.len();
    let status_pill_label = if yt_ok {
        format!("● YouTube: EBG Het Baken ({catalog_count} preken)")
    } else if shell.youtube.login_required {
        "🔑 Log Nu In bij YouTube (Google Browser)".to_string()
    } else {
        format!("● Laptop Studio ({catalog_count} preken) — Verbind YouTube")
    };
    let mut click_primary_yt = false;
    let mut toggle_drawer = false;
    let mut do_sync_bridge = false;
    let version_badge = shell.studio_version_badge.clone();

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
                row_ui.label(
                    RichText::new(&version_badge)
                        .size(tokens.font_size_body_pt)
                        .strong()
                        .color(theme.control_accent()),
                );
                let pill_btn = MacButtonCell::new(&status_pill_label)
                    .selected(yt_ok)
                    .theme(&theme);
                if row_ui.add(pill_btn).clicked() {
                    click_primary_yt = true;
                }
                let sync_btn = MacButtonCell::new("⟳ Sync Laptop")
                    .selected(shell.bridge_connected)
                    .theme(&theme);
                if row_ui.add(sync_btn).clicked() {
                    do_sync_bridge = true;
                }
                let drawer_btn = MacButtonCell::new("⚙ Verbinding")
                    .selected(drawer_open)
                    .theme(&theme);
                if row_ui.add(drawer_btn).clicked() {
                    toggle_drawer = true;
                }

                let step_labels = [
                    "1. Preek & Teleprompter",
                    "2. Audio-Herstel (-16 LUFS)",
                    "3. Tekst & YouTube",
                    "4. 9:16 Beamer & Shorts",
                ];
                let mut sel_step = cur_tab_idx;
                MacSegmentedControl::new(&step_labels, sel_step)
                    .theme(&theme)
                    .height(control_h)
                    .show(&mut row_ui, |idx| {
                        sel_step = idx;
                    });
                if sel_step != cur_tab_idx {
                    tab_to_switch = Some(match sel_step {
                        0 => StudioTab::IngestCut,
                        1 => StudioTab::AudioZones,
                        2 => StudioTab::TextMetadata,
                        _ => StudioTab::ShortsStudio,
                    });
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
    if let Some(new_tab) = tab_to_switch {
        shell.set_active_tab(new_tab);
    }
    if click_primary_yt {
        if shell.youtube.config.is_some() {
            shell.youtube.connect(true);
        } else {
            let transport = UreqTransport::new(Duration::from_secs(3));
            let _ = LiveBridgeService::send_remote_command(
                &transport,
                &shell.bridge_url,
                &BridgeRemoteCommand::TriggerYouTubeLogin,
            );
            let _ = shell.sync_from_laptop_bridge(&transport);
        }
        shell.show_connection_drawer = true;
    }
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
