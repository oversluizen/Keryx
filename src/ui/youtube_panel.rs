//! Step 1 "YouTube & Database" panel: connection status, login, DB refresh and downloads.
//!
//! Normative References:
//! - SPEC-001 `TC-KRX-034` .. `TC-KRX-036`
//! - GL-1015 (Zero Magic Numbers, Zero Hardcoded Colors, eSLOC < 300)

use crate::domain::VideoCatalogEntry;
use crate::error::KeryxError;
use crate::services::{
    BridgeDaemonState, BridgeRemoteCommand, BridgeSessionBundle, HttpTransport, LiveBridgeService,
    ServiceState,
};
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::studio_shell::StudioShell;
use crate::ui::theme::StudioThemeTokens;
use crate::ui::youtube_hub::YouTubeHub;
use egui::Ui;
use egui_macview::{MacButtonCell, MacCard, MacProgressIndicator, MacTheme};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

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
        let mut by_id: BTreeMap<String, VideoCatalogEntry> = BTreeMap::new();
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
            tokens.row_gap(card_ui);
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
                tokens.row_gap(card_ui);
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
    tokens.row_gap(ui);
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

impl StudioShell {
    /// Returns `true` when YouTube is connected (either directly via OAuth session or via the Laptop Bridge) (`REQ-KRX-052`).
    pub fn youtube_is_connected(&self) -> bool {
        self.youtube.session.is_some()
            || matches!(self.youtube.report.youtube, ServiceState::Ok(_))
    }

    /// Exports a full [`BridgeSessionBundle`] containing the active sermon catalog, 4-step checkpoint, 64-bar audio waveform, and live YouTube upload status (`REQ-KRX-051` & `REQ-KRX-052`).
    pub fn export_bridge_session_bundle(
        &self,
        laptop_hostname: impl Into<String>,
    ) -> BridgeSessionBundle {
        let (yt_ok, yt_title, yt_id) = if let Some(ref sess) = self.youtube.session {
            (true, sess.channel.title.clone(), sess.channel.id.clone())
        } else if let ServiceState::Ok(ref title) = self.youtube.report.youtube {
            (true, title.clone(), "UCZVxjzcHowyzMP3sWpzGxBw".to_string())
        } else {
            (false, String::new(), String::new())
        };
        let ffmpeg_available = matches!(self.youtube.report.ffmpeg, ServiceState::Ok(_));
        BridgeSessionBundle {
            laptop_hostname: laptop_hostname.into(),
            church_name: "Evangelische Baptistengemeente Het Baken".to_string(),
            catalog: self.step_ingest.catalog.clone(),
            active_checkpoint: self.export_workspace_checkpoint(),
            waveform_samples: self.step_ingest.waveform_samples.clone(),
            youtube_connected: yt_ok,
            youtube_channel_title: yt_title,
            youtube_channel_id: yt_id,
            youtube_status_nl: self.youtube.status_nl.clone(),
            ffmpeg_available,
        }
    }

    /// Applies a validated [`BridgeSessionBundle`] fetched from the Home-Laptop Bridge onto all 4 studio steps and YouTube connection status (`REQ-KRX-051` & `REQ-KRX-052`).
    pub fn apply_bridge_session_bundle(
        &mut self,
        bundle: &BridgeSessionBundle,
    ) -> Result<(), KeryxError> {
        bundle.active_checkpoint.validate()?;
        self.step_ingest.catalog = bundle.catalog.clone();
        self.restore_workspace_checkpoint(&bundle.active_checkpoint)?;
        self.step_ingest.waveform_samples = bundle.waveform_samples.clone();
        self.step_shorts.refresh_instant_9x16_preview();
        self.bridge_connected = true;
        if bundle.youtube_connected {
            let chan = if bundle.youtube_channel_title.trim().is_empty() {
                "EBG Het Baken".to_string()
            } else {
                bundle.youtube_channel_title.clone()
            };
            self.youtube.report.youtube = ServiceState::Ok(chan.clone());
            self.youtube.login_required = false;
            self.youtube.status_nl = if bundle.youtube_status_nl.trim().is_empty() {
                format!("Verbonden via Laptop-Bridge met YouTube-kanaal \"{chan}\"")
            } else {
                bundle.youtube_status_nl.clone()
            };
        }
        if bundle.ffmpeg_available {
            self.youtube.report.ffmpeg = ServiceState::Ok("OK".to_string());
        }
        self.service_status = self.youtube.report.status_line();
        self.bridge_status_nl = format!(
            "Verbonden met Thuis-Laptop '{}' ({} preken gesynchroniseerd)",
            bundle.laptop_hostname,
            bundle.catalog.len()
        );
        Ok(())
    }

    /// Fetches the live session bundle from `self.bridge_url` over `transport` and applies it to the studio (`REQ-KRX-051`).
    pub fn sync_from_laptop_bridge(
        &mut self,
        transport: &dyn HttpTransport,
    ) -> Result<(), KeryxError> {
        let bundle = LiveBridgeService::fetch_session_bundle(transport, &self.bridge_url)?;
        self.apply_bridge_session_bundle(&bundle)
    }

    /// Attaches a running [`LaptopBridgeDaemon`]'s shared state to this [`StudioShell`] (`REQ-KRX-053`).
    pub fn attach_bridge_daemon(&mut self, state: Arc<Mutex<BridgeDaemonState>>) {
        self.bridge_daemon_state = Some(state);
        self.bridge_connected = true;
        self.bridge_status_nl = format!("Laptop-Bridge Daemon actief op {}", self.bridge_url);
    }

    /// Drains and executes incoming [`BridgeRemoteCommand`] requests from the WebApp frontend and refreshes the daemon's session bundle (`REQ-KRX-054`).
    pub fn poll_bridge_daemon(&mut self) -> usize {
        let Some(state_arc) = self.bridge_daemon_state.clone() else {
            return 0;
        };
        let commands: Vec<BridgeRemoteCommand> = match state_arc.lock() {
            Ok(mut st) => st.pending_commands.drain(..).collect(),
            Err(_) => return 0,
        };
        let count = commands.len();
        for cmd in commands {
            match cmd {
                BridgeRemoteCommand::SyncCheckpoint(cp) => {
                    let _ = self.restore_workspace_checkpoint(&cp);
                }
                BridgeRemoteCommand::TriggerYouTubeLogin => {
                    self.youtube.connect(true);
                }
                BridgeRemoteCommand::RefreshCatalogFromYouTube => {
                    self.youtube.refresh_db();
                }
                BridgeRemoteCommand::UpdateYouTubeMetadata {
                    video_id,
                    title,
                    description,
                    tags,
                } => {
                    self.step_ingest.active_video_id = video_id;
                    self.step_text.youtube_title = title;
                    self.step_text.youtube_description = description;
                    self.step_text.tags = tags;
                    self.step_text.pending_publish =
                        Some(crate::ui::youtube_publish::PublishAction::UpdateDescription);
                }
            }
        }
        let fresh_bundle = self.export_bridge_session_bundle("Jaco-Laptop-Studio");
        if let Ok(mut st) = state_arc.lock() {
            st.latest_bundle = fresh_bundle;
        }
        count
    }
}
