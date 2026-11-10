//! Step 3 publication actions (Controle 2 gated) and the background publish job (`TC-KRX-037`).
//!
//! Requesting a publication only queues it when Controle 2 is approved. The shell turns the request
//! into a [`PublishRequest`] and the hub runs it off the UI thread with the real YouTube client.

use crate::config::ChurchProfile;
use crate::error::KeryxError;
use crate::services::{YouTubeClient, YouTubeServiceTrait};
use crate::ui::step_ingest_cut::StepIngestCut;
use crate::ui::step_text_metadata::StepTextMetadata;
use crate::ui::youtube_hub::{HubEvent, YouTubeHub};
use crate::ui::youtube_jobs::JobEvent;
use std::path::Path;
use std::thread;

/// Suffix of the cut sermon clip that may be uploaded.
const SERMON_CLIP_SUFFIX: &str = "_sermon.mp4";

/// Fallback YouTube category (Nonprofits & Activism) when the church profile cannot be read.
const FALLBACK_CATEGORY_ID: &str = "29";

/// Publication actions offered in Step 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishAction {
    /// In-place `videos.update` of the source video's description.
    UpdateDescription,
    /// Resumable `videos.insert` of the cut sermon clip.
    UploadSermon,
}

/// Everything the publish job needs, captured on the UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishRequest {
    /// Requested action.
    pub action: PublishAction,
    /// Step 1 source video id (livestream).
    pub source_video_id: String,
    /// Local video file (the `_sermon.mp4` clip for uploads).
    pub video_path: String,
    /// YouTube title.
    pub title: String,
    /// Full description including the locked church footer.
    pub description: String,
    /// Tags.
    pub tags: Vec<String>,
}

impl StepTextMetadata {
    /// Queues a publication action; refused unless Controle 2 is approved.
    pub fn request_publish(&mut self, action: PublishAction) -> Result<(), KeryxError> {
        if !self.gate2_approved {
            return Err(KeryxError::GateNotApproved {
                gate: "Controle 2".to_string(),
                details: "Keur eerst de tekst & YouTube-metadata goed".to_string(),
            });
        }
        self.pending_publish = Some(action);
        Ok(())
    }

    /// Description with the locked church footer appended when it is not already present.
    pub fn full_youtube_description(&self) -> String {
        let footer = self.locked_church_footer.trim();
        if footer.is_empty() || self.youtube_description.contains(footer) {
            self.youtube_description.clone()
        } else {
            format!("{}\n\n{footer}", self.youtube_description.trim_end())
        }
    }
}

impl PublishRequest {
    /// Builds a request from the Step 1 and Step 3 state.
    pub fn from_studio(
        action: PublishAction,
        ingest: &StepIngestCut,
        text: &StepTextMetadata,
    ) -> Result<Self, KeryxError> {
        if !text.gate2_approved {
            return Err(KeryxError::GateNotApproved {
                gate: "Controle 2".to_string(),
                details: "publicatie zonder goedkeuring geweigerd".to_string(),
            });
        }
        if action == PublishAction::UploadSermon && !ingest.video_path.ends_with(SERMON_CLIP_SUFFIX)
        {
            return Err(KeryxError::Validation(format!(
                "Upload vereist de geknipte preekvideo (<id>{SERMON_CLIP_SUFFIX}); geladen is '{}'",
                ingest.video_path
            )));
        }
        Ok(Self {
            action,
            source_video_id: ingest.active_video_id.clone(),
            video_path: ingest.video_path.clone(),
            title: text.youtube_title.clone(),
            description: text.full_youtube_description(),
            tags: text.tags.clone(),
        })
    }
}

/// Publish job updates.
pub enum PublishJobEvent {
    /// Finished successfully.
    Done {
        /// Completed action.
        action: PublishAction,
        /// Affected (or newly created) YouTube video id.
        video_id: String,
        /// Dutch note about DB bookkeeping.
        note: String,
    },
    /// Failed.
    Failed(String),
}

fn run_publish(
    req: &PublishRequest,
    hub_cfg: &crate::config::KeryxConfig,
    client: &YouTubeClient,
    writer: Option<&std::sync::Arc<std::sync::Mutex<crate::storage::ProductionDbWriter>>>,
) -> Result<PublishJobEvent, KeryxError> {
    let api = &hub_cfg.youtube_api;
    let (video_id, units, op) = match req.action {
        PublishAction::UpdateDescription => {
            client.update_video_description(&req.source_video_id, &req.description)?;
            (
                req.source_video_id.clone(),
                api.quota_cost_list + api.quota_cost_update,
                "update_video",
            )
        }
        PublishAction::UploadSermon => (
            client.insert_video(
                Path::new(&req.video_path),
                &req.title,
                &req.description,
                &req.tags,
                &api.upload_privacy_status,
            )?,
            api.quota_cost_upload,
            "upload_video",
        ),
    };
    let note = match writer.map(|w| w.lock()) {
        Some(Ok(mut w)) => {
            let stored = if req.action == PublishAction::UploadSermon {
                w.record_youtube_upload_id(&req.source_video_id, &video_id)?
            } else {
                false
            };
            w.log_quota(op, units, Some(&req.source_video_id))?;
            if stored {
                "upload-ID vastgelegd in sermons.db".to_string()
            } else {
                "quota gelogd".to_string()
            }
        }
        _ => "DB-writer niet beschikbaar".to_string(),
    };
    Ok(PublishJobEvent::Done {
        action: req.action,
        video_id,
        note,
    })
}

impl YouTubeHub {
    /// Runs an approved publication on a worker thread.
    pub fn publish(&mut self, req: PublishRequest) {
        if self.jobs.publishing {
            return;
        }
        let (Some(session), Some(config)) = (self.session.clone(), self.config.clone()) else {
            self.pending_toasts
                .push("Eerst verbinden met YouTube voordat er gepubliceerd kan worden".to_string());
            return;
        };
        let writer = self.production_writer();
        self.jobs.publishing = true;
        self.status_nl = format!(
            "Bezig: {:?} voor {} (privacy: {})…",
            req.action, req.source_video_id, config.youtube_api.upload_privacy_status
        );
        let tx = self.sender();
        thread::spawn(move || {
            let category =
                ChurchProfile::load_from_path(Path::new(&config.paths.church_profile_path))
                    .map(|p| p.youtube_category_id)
                    .unwrap_or_else(|_| FALLBACK_CATEGORY_ID.to_string());
            let event =
                YouTubeClient::with_session(config.youtube_oauth.clone(), session, &category)
                    .and_then(|client| run_publish(&req, &config, &client, writer.as_ref()))
                    .unwrap_or_else(|e| {
                        PublishJobEvent::Failed(format!("Publicatie mislukt: {e}"))
                    });
            let _ = tx.send(HubEvent::Job(JobEvent::Publish(event)));
        });
    }

    /// Applies a publish job event.
    pub fn apply_publish_event(&mut self, event: PublishJobEvent) {
        self.jobs.publishing = false;
        match event {
            PublishJobEvent::Done {
                action,
                video_id,
                note,
            } => {
                self.status_nl = match action {
                    PublishAction::UpdateDescription => {
                        format!("YouTube-beschrijving van {video_id} bijgewerkt ({note})")
                    }
                    PublishAction::UploadSermon => {
                        format!("Preek geüpload als https://youtu.be/{video_id} ({note})")
                    }
                };
                self.jobs.publish_done = Some(action);
            }
            PublishJobEvent::Failed(msg) => {
                self.pending_toasts.push(msg.clone());
                self.status_nl = msg;
            }
        }
    }
}
