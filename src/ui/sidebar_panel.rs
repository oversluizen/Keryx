//! Sidebar navigation panel for Keryx Studio.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-018`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::ui::studio_shell::{format_tracked_small_caps, StudioTab};
use crate::ui::theme::StudioThemeTokens;
use egui::CornerRadius;
use egui_macview::{MacOutlineView, MacTheme};

/// Renders the sidebar navigation panel containing services status and workflow steps.
pub fn render_sidebar_panel(
    ui: &mut egui::Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
    active_tab: StudioTab,
    service_status: &str,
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
                    painter.circle_filled(rect.center(), status_rad, theme.system_green());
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
