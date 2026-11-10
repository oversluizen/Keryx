//! Background `yt-dlp` download job and `yt-dlp -U` update for the Studio (`TC-KRX-036`).

use crate::services::{DownloadEvent, PreflightVerifier, YtDlpDownloader};
use crate::ui::youtube_hub::{HubEvent, YouTubeHub};
use crate::ui::youtube_jobs::JobEvent;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

/// Download job updates.
pub enum DownloadJobEvent {
    /// Progress of the running download.
    Progress {
        /// Completed fraction when known.
        fraction: Option<f32>,
        /// Bytes downloaded of the current stream.
        bytes: u64,
    },
    /// Download finished (or the file was already present).
    Finished {
        /// Video id.
        video_id: String,
        /// Local `.mp4` path.
        path: PathBuf,
        /// Dutch note about the `local_raw_path` DB write.
        db_note: String,
    },
    /// Download failed.
    Failed(String),
    /// `yt-dlp -U` finished with this (last) output line.
    YtDlpUpdated(String),
}

impl YouTubeHub {
    /// Downloads `video_id` with `yt-dlp` on a worker thread (never overwrites an existing file).
    pub fn download_video(&mut self, video_id: &str) {
        if self.jobs.downloading.is_some() {
            return;
        }
        let Some(config) = self.config.clone() else {
            self.pending_toasts
                .push("Configuratie niet geladen: download niet mogelijk".to_string());
            return;
        };
        if let Err(e) = YtDlpDownloader::validate_video_id(video_id) {
            self.pending_toasts.push(e.to_string());
            return;
        }
        let writer = self.production_writer();
        self.jobs.downloading = Some(video_id.to_string());
        self.jobs.download_fraction = None;
        self.jobs.download_bytes = 0;
        self.jobs.finished_download = None;
        self.status_nl = format!("Downloaden van {video_id} met yt-dlp…");
        let tx = self.sender();
        let vid = video_id.to_string();
        thread::spawn(move || {
            let send = |ev: DownloadJobEvent| {
                let _ = tx.send(HubEvent::Job(JobEvent::Download(ev)));
            };
            let dl = YtDlpDownloader::new(
                &config.youtube_api.yt_dlp_binary,
                &config.youtube_api.yt_dlp_format,
            );
            let out_dir = Path::new(&config.paths.temp_downloads_dir);
            let result = dl.download(&vid, out_dir, &mut |ev| {
                if let DownloadEvent::Progress {
                    fraction,
                    downloaded_bytes,
                } = ev
                {
                    send(DownloadJobEvent::Progress {
                        fraction,
                        bytes: downloaded_bytes,
                    });
                }
            });
            match result {
                Ok(path) => {
                    let db_note = match writer.as_ref().map(|w| w.lock()) {
                        Some(Ok(mut w)) => match w.record_local_raw_path(&vid, &path) {
                            Ok(true) => "pad vastgelegd in sermons.db".to_string(),
                            Ok(false) => "sermons.db had al een pad (ongewijzigd)".to_string(),
                            Err(e) => format!("pad niet vastgelegd: {e}"),
                        },
                        _ => "DB-writer niet beschikbaar".to_string(),
                    };
                    send(DownloadJobEvent::Finished {
                        video_id: vid,
                        path,
                        db_note,
                    });
                }
                Err(e) => send(DownloadJobEvent::Failed(format!(
                    "Download van {vid} mislukt: {e}"
                ))),
            }
        });
    }

    /// Runs `yt-dlp -U` on a worker thread and reports its last output line.
    pub fn update_yt_dlp(&mut self) {
        let Some(config) = self.config.clone() else {
            return;
        };
        if self.jobs.updating_yt_dlp {
            return;
        }
        self.jobs.updating_yt_dlp = true;
        let tx = self.sender();
        thread::spawn(move || {
            let mut cmd = Command::new(&config.youtube_api.yt_dlp_binary);
            cmd.args(PreflightVerifier::build_yt_dlp_self_update_args())
                .stdin(Stdio::null());
            crate::services::hide_console_window(&mut cmd);
            let line = match cmd.output() {
                Ok(out) => {
                    let text = format!(
                        "{}{}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    );
                    text.lines()
                        .last()
                        .unwrap_or("geen uitvoer")
                        .trim()
                        .to_string()
                }
                Err(e) => format!("yt-dlp kon niet starten: {e}"),
            };
            let _ = tx.send(HubEvent::Job(JobEvent::Download(
                DownloadJobEvent::YtDlpUpdated(line),
            )));
        });
    }

    /// Applies a download job event.
    pub fn apply_download_event(&mut self, event: DownloadJobEvent) {
        match event {
            DownloadJobEvent::Progress { fraction, bytes } => {
                self.jobs.download_fraction = fraction;
                self.jobs.download_bytes = bytes;
            }
            DownloadJobEvent::Finished {
                video_id,
                path,
                db_note,
            } => {
                self.jobs.downloading = None;
                self.jobs.download_fraction = Some(1.0);
                self.status_nl = format!("Download klaar: {} ({db_note})", path.display());
                self.jobs.finished_download = Some((video_id, path));
            }
            DownloadJobEvent::Failed(msg) => {
                self.jobs.downloading = None;
                self.pending_toasts.push(msg.clone());
                self.status_nl = msg;
            }
            DownloadJobEvent::YtDlpUpdated(line) => {
                self.jobs.updating_yt_dlp = false;
                self.status_nl = format!("yt-dlp -U: {line}");
            }
        }
    }
}
