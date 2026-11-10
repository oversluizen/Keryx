//! Background YouTube jobs for the Studio: production DB refresh (`TC-KRX-035`).
//!
//! Each job runs on its own worker thread and reports through [`JobEvent`]s on the hub channel.
//! The production DB writer is shared per app session, so the backup happens once per session.

use crate::domain::VideoCatalogEntry;
use crate::error::KeryxError;
use crate::storage::{CatalogLoader, ProductionDbWriter, SyncReport};
use crate::ui::youtube_downloads::DownloadJobEvent;
use crate::ui::youtube_hub::{HubEvent, YouTubeHub};
use crate::ui::youtube_publish::{PublishAction, PublishJobEvent};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

/// Updates emitted by background jobs.
pub enum JobEvent {
    /// DB refresh finished: sync report, first backup file and the reloaded catalog.
    DbRefreshed {
        /// Insert/update counts.
        report: SyncReport,
        /// Quota units spent on the listing.
        quota_units: u32,
        /// Backup `.db` file made for this session.
        backup_db: Option<PathBuf>,
        /// Catalog reloaded from the (updated) production DB.
        catalog: Vec<VideoCatalogEntry>,
    },
    /// A job failed with a Dutch, secret-free message.
    Failed(String),
    /// `yt-dlp` download / update job update.
    Download(DownloadJobEvent),
    /// Publish (upload / description update) job update.
    Publish(PublishJobEvent),
}

/// Job flags and results shared with the UI.
#[derive(Default)]
pub struct JobState {
    /// Session-scoped production DB writer (created on first write job).
    pub writer: Option<Arc<Mutex<ProductionDbWriter>>>,
    /// `true` while a DB refresh runs.
    pub refreshing: bool,
    /// Reloaded catalog waiting to be merged into Step 1 by the shell.
    pub refreshed_catalog: Option<Vec<VideoCatalogEntry>>,
    /// Video id of the running download.
    pub downloading: Option<String>,
    /// Completed fraction of the running download, when known.
    pub download_fraction: Option<f32>,
    /// Bytes downloaded of the current stream.
    pub download_bytes: u64,
    /// Finished download waiting to be applied to the Step 1 catalog by the shell.
    pub finished_download: Option<(String, PathBuf)>,
    /// `true` while `yt-dlp -U` runs.
    pub updating_yt_dlp: bool,
    /// True while a publish job runs.
    pub publishing: bool,
    /// Finished publish action waiting for the shell (marks Step 3).
    pub publish_done: Option<PublishAction>,
}

impl JobState {
    /// `true` while any job runs.
    pub fn is_busy(&self) -> bool {
        self.refreshing || self.downloading.is_some() || self.updating_yt_dlp || self.publishing
    }
}

fn lock_writer(
    writer: &Arc<Mutex<ProductionDbWriter>>,
) -> Result<std::sync::MutexGuard<'_, ProductionDbWriter>, KeryxError> {
    writer
        .lock()
        .map_err(|_| KeryxError::Validation("DB-writer vergrendeling mislukt".to_string()))
}

impl YouTubeHub {
    /// Returns the session-scoped production DB writer, creating it on first use.
    pub fn production_writer(&mut self) -> Option<Arc<Mutex<ProductionDbWriter>>> {
        let config = self.config.as_ref()?;
        if self.jobs.writer.is_none() {
            let db = Path::new(&config.paths.database_path);
            let backup_dir = config.production_db.resolve_backup_dir(db);
            self.jobs.writer = Some(Arc::new(Mutex::new(ProductionDbWriter::new(
                db,
                &backup_dir,
                config.production_db.busy_timeout_ms,
            ))));
        }
        self.jobs.writer.clone()
    }

    /// Refreshes `sermons.db` from the channel's uploads and livestreams, then reloads the catalog.
    pub fn refresh_db(&mut self) {
        if self.jobs.refreshing {
            return;
        }
        let (Some(session), Some(config), Some(writer)) = (
            self.session.clone(),
            self.config.clone(),
            self.production_writer(),
        ) else {
            self.pending_toasts
                .push("Eerst verbinden met YouTube voordat de DB ververst kan worden".to_string());
            return;
        };
        self.jobs.refreshing = true;
        self.status_nl = "DB verversen vanaf YouTube (uploads + livestreams)…".to_string();
        let tx = self.sender();
        thread::spawn(move || {
            let result = (|| -> Result<JobEvent, KeryxError> {
                let listing = session.api.fetch_channel_uploads(&session.channel)?;
                let mut w = lock_writer(&writer)?;
                let report = w.sync_remote_videos(
                    &listing.videos,
                    Some(("list_videos", listing.quota_units)),
                )?;
                let backup_db = w
                    .backup()
                    .and_then(|b| {
                        b.files
                            .iter()
                            .find(|f| f.extension().is_some_and(|e| e == "db"))
                    })
                    .cloned();
                drop(w);
                let catalog = CatalogLoader::discover_live_catalog(&config.paths)?;
                Ok(JobEvent::DbRefreshed {
                    report,
                    quota_units: listing.quota_units,
                    backup_db,
                    catalog,
                })
            })();
            let _ = tx.send(HubEvent::Job(result.unwrap_or_else(|e| {
                JobEvent::Failed(format!("DB verversen mislukt: {e}"))
            })));
        });
    }

    /// Applies a job event to the hub state.
    pub fn apply_job_event(&mut self, event: JobEvent) {
        match event {
            JobEvent::DbRefreshed {
                report,
                quota_units,
                backup_db,
                catalog,
            } => {
                self.jobs.refreshing = false;
                let backup = backup_db
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "-".to_string());
                self.status_nl = format!(
                    "DB ververst: {} nieuw, {} bijgewerkt, {} ongewijzigd, {} lopend/gepland overgeslagen, \
                     {} eigen uploads overgeslagen, {} ouder dan de catalogus overgeslagen ({} quota-units). \
                     Back-up: {backup}",
                    report.inserted,
                    report.updated,
                    report.unchanged,
                    report.skipped_not_finished,
                    report.skipped_own_uploads,
                    report.skipped_older_than_catalog,
                    quota_units
                );
                self.jobs.refreshed_catalog = Some(catalog);
            }
            JobEvent::Failed(msg) => {
                self.jobs.refreshing = false;
                self.pending_toasts.push(msg.clone());
                self.status_nl = msg;
            }
            JobEvent::Download(ev) => self.apply_download_event(ev),
            JobEvent::Publish(ev) => self.apply_publish_event(ev),
        }
    }
}
