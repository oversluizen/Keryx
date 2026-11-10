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
use egui_macview::{MacButtonCell, MacCard, MacProgressIndicator, MacTheme};
use std::collections::HashMap;

/// Bytes per MiB for the download progress label.
const BYTES_PER_MEBIBYTE: u64 = 1024 * 1024;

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

    /// Points the catalog entry (and the loaded video, when active) at a finished download.
    pub fn apply_finished_download(&mut self, video_id: &str, path: &std::path::Path) {
        let path_str = path.to_string_lossy().to_string();
        if let Some(e) = self.catalog.iter_mut().find(|e| e.video_id == video_id) {
            e.video_path = path_str.clone();
        }
        if self.active_video_id == video_id {
            self.video_path = path_str;
            self.spawn_media_inspection();
        }
    }
}

/// Renders the YouTube connection card above the video library.
pub fn render_youtube_panel(
    hub: &mut YouTubeHub,
    step: &mut StepIngestCut,
    ui: &mut Ui,
    theme: &MacTheme,
    tokens: &StudioThemeTokens,
) {
    let status = hub.status_nl.clone();
    let mut do_connect = false;
    let mut do_login = false;
    let mut do_refresh = false;
    let mut do_download = false;
    let mut do_update = false;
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
                let local_exists = std::path::Path::new(&step.video_path).is_file();
                let dl_label = format!("Download {} (yt-dlp)", step.active_video_id);
                let download = MacButtonCell::new(&dl_label)
                    .enabled(
                        hub.config.is_some() && hub.jobs.downloading.is_none() && !local_exists,
                    )
                    .theme(theme);
                do_download = row.add(download).clicked();
                let update = MacButtonCell::new("yt-dlp bijwerken (-U)")
                    .enabled(hub.config.is_some() && !hub.jobs.updating_yt_dlp)
                    .theme(theme);
                do_update = row.add(update).clicked();
            });
            if let Some(vid) = hub.jobs.downloading.clone() {
                card_ui.add_space(tokens.row_spacing);
                let mb = hub.jobs.download_bytes / BYTES_PER_MEBIBYTE;
                let label = format!("{vid}: {mb} MiB");
                let bar = match hub.jobs.download_fraction {
                    Some(f) => MacProgressIndicator::bar(f).show_percentage(true),
                    None => MacProgressIndicator::new().indeterminate(card_ui.input(|i| i.time)),
                };
                bar.label(&label)
                    .width(tokens.search_field_width)
                    .theme(theme)
                    .show(card_ui);
            }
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
    if do_download {
        hub.download_video(&step.active_video_id);
    }
    if do_update {
        hub.update_yt_dlp();
    }
}
