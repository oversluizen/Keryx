//! Step 1 "YouTube & Database" panel: connection status, login, DB refresh and downloads.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-034` .. `TC-KRX-036`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::domain::VideoCatalogEntry;
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::theme::StudioThemeTokens;
use crate::ui::youtube_hub::YouTubeHub;
use egui::Ui;
use egui_macview::{MacButtonCell, MacCard, MacTheme};
use std::collections::HashMap;

impl StepIngestCut {
    /// Merges a catalog reloaded from `sermons.db` into the session catalog.
    ///
    /// Order follows the fresh catalog (newest first). Entries already in the session keep their
    /// Step 1 edits (in/out points, redactions, transcript) and only take over the fresh title and
    /// workflow status. Session-only entries (e.g. clip-only files) are kept at the end.
    /// Returns the number of newly added videos.
    pub fn merge_refreshed_catalog(&mut self, fresh: Vec<VideoCatalogEntry>) -> usize {
        let old = std::mem::take(&mut self.catalog);
        let mut by_id: HashMap<String, VideoCatalogEntry> = HashMap::with_capacity(old.len());
        let mut old_order = Vec::with_capacity(old.len());
        for e in old {
            old_order.push(e.video_id.clone());
            by_id.insert(e.video_id.clone(), e);
        }
        let mut added = 0;
        for f in fresh {
            match by_id.remove(&f.video_id) {
                Some(mut kept) => {
                    kept.title = f.title;
                    kept.status = f.status;
                    self.catalog.push(kept);
                }
                None => {
                    added += 1;
                    self.catalog.push(f);
                }
            }
        }
        for id in old_order {
            if let Some(e) = by_id.remove(&id) {
                self.catalog.push(e);
            }
        }
        self.selected_video_row.clear();
        added
    }
}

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
    let mut do_refresh = false;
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
                let refresh = MacButtonCell::new("Ververs DB vanaf YouTube")
                    .enabled(hub.session.is_some() && !hub.jobs.refreshing)
                    .theme(theme);
                do_refresh = row.add(refresh).clicked();
            });
        });
    ui.add_space(tokens.row_spacing);
    if do_login {
        hub.connect(true);
    } else if do_connect {
        hub.connect(false);
    }
    if do_refresh {
        hub.refresh_db();
    }
}
