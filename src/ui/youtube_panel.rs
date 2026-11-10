//! Step 1 "YouTube & Database" panel: connection status, login, DB refresh and downloads.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-034` .. `TC-KRX-036`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::theme::StudioThemeTokens;
use crate::ui::youtube_hub::YouTubeHub;
use egui::Ui;
use egui_macview::{MacButtonCell, MacCard, MacTheme};

/// Renders the YouTube connection card above the video library.
pub fn render_youtube_panel(
    hub: &mut YouTubeHub,
    _step: &mut StepIngestCut,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    let status = hub.status_nl.clone();
    let mut do_connect = false;
    let mut do_login = false;
    MacCard::new()
        .theme(theme)
        .show_content(ui, |card_ui, _style| {
            card_ui.label(
                egui::RichText::new("YouTube & Database")
                    .strong()
                    .color(theme.label()),
            );
            card_ui.label(egui::RichText::new(&status).color(theme.secondary_label()));
            card_ui.add_space(tokens.row_spacing);
            card_ui.horizontal(|row| {
                let idle = !hub.connecting && hub.config.is_some();
                if hub.login_required {
                    let login = MacButtonCell::new("Log in bij YouTube (browser)")
                        .enabled(idle)
                        .theme(theme);
                    do_login = row.add(login).clicked();
                } else if hub.session.is_none() {
                    let retry = MacButtonCell::new("Verbind opnieuw met YouTube")
                        .enabled(idle)
                        .theme(theme);
                    do_connect = row.add(retry).clicked();
                }
            });
        });
    ui.add_space(tokens.row_spacing);
    if do_login {
        hub.connect(true);
    } else if do_connect {
        hub.connect(false);
    }
}
