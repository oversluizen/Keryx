//! Live Home-Laptop Bridge Service (`LiveBridgeService`, `BridgeSessionBundle`, `BridgeRemoteCommand`, `SPEC-003` & `SPEC-004`).
//!
//! Connects the GitHub Pages WebAssembly Studio (`https://oversluizen.github.io/Keryx/`)
//! to the pastor's home laptop (`http://127.0.0.1:8090` or a Cloudflare/Tailscale HTTPS tunnel)
//! so the WebApp acts as an identical frontend for the laptop's hard drive (`sermons.db`, `.mp4`),
//! `ffmpeg` pipeline, and existing Windows Credential Manager YouTube OAuth2 upload session.

use crate::domain::VideoCatalogEntry;
use crate::error::KeryxError;
use crate::services::{HttpMethod, HttpRequest, HttpTransport, WorkspaceCheckpoint};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Default local endpoint for the Keryx Home-Laptop Bridge daemon.
pub const DEFAULT_LAPTOP_BRIDGE_URL: &str = "http://127.0.0.1:8090";

/// Complete synchronized studio session bundle served by the home laptop to the web studio (`REQ-KRX-051` & `REQ-KRX-052`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BridgeSessionBundle {
    /// Canonical church name (e.g. `"Evangelische Baptistengemeente Het Baken"`).
    pub church_name: String,
    /// Hostname or label of the home laptop serving the session.
    pub laptop_hostname: String,
    /// Full sermon video catalog discovered on the laptop.
    pub catalog: Vec<VideoCatalogEntry>,
    /// Active 4-step workspace checkpoint state.
    pub active_checkpoint: WorkspaceCheckpoint,
    /// Authentic 64-bar audio-synced RMS waveform profile.
    pub waveform_samples: Vec<f32>,
    /// Whether the laptop holds an active YouTube OAuth2 upload connection (`REQ-KRX-052`).
    #[serde(default)]
    pub youtube_connected: bool,
    /// Verified YouTube channel title on the laptop (e.g. `"EBG Het Baken"`).
    #[serde(default)]
    pub youtube_channel_title: String,
    /// Verified YouTube channel ID on the laptop (e.g. `"UCZVxjzcHowyzMP3sWpzGxBw"`).
    #[serde(default)]
    pub youtube_channel_id: String,
    /// Human-readable Dutch status of the laptop's YouTube connection.
    #[serde(default)]
    pub youtube_status_nl: String,
    /// Whether `ffmpeg` is available on the laptop for audio/video rendering.
    #[serde(default)]
    pub ffmpeg_available: bool,
}

/// Remote command sent from the WebApp frontend to the Laptop Bridge Daemon (`REQ-KRX-054`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BridgeRemoteCommand {
    /// Pushes an updated 4-step [`WorkspaceCheckpoint`] from the WebApp to the laptop.
    SyncCheckpoint(Box<WorkspaceCheckpoint>),
    /// Requests the laptop to initiate or refresh the Google OAuth2 YouTube connection.
    TriggerYouTubeLogin,
    /// Requests the laptop to refresh `sermons.db` from the connected YouTube channel.
    RefreshCatalogFromYouTube,
    /// Requests the laptop to update the YouTube title, description, chapters, and tags of a sermon video.
    UpdateYouTubeMetadata {
        /// Target YouTube video ID.
        video_id: String,
        /// Updated title.
        title: String,
        /// Updated description (including chapters and locked church footer).
        description: String,
        /// Updated tags.
        tags: Vec<String>,
    },
}

/// Acknowledgement returned by `POST /api/bridge/command` (`REQ-KRX-054`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeCommandAck {
    /// Whether the laptop daemon accepted and queued the command.
    pub accepted: bool,
    /// Human-readable Dutch confirmation message.
    pub message_nl: String,
}

/// Shared thread-safe state between the running `LaptopBridgeDaemon` and the laptop's `StudioShell`.
#[derive(Debug, Clone)]
pub struct BridgeDaemonState {
    /// Latest session bundle exported by the laptop's `StudioShell`.
    pub latest_bundle: BridgeSessionBundle,
    /// Queue of remote commands sent by the WebApp frontend waiting to be executed on the laptop.
    pub pending_commands: VecDeque<BridgeRemoteCommand>,
}

impl BridgeDaemonState {
    /// Creates a new shared daemon state seeded with `initial_bundle`.
    pub fn new(initial_bundle: BridgeSessionBundle) -> Self {
        Self {
            latest_bundle: initial_bundle,
            pending_commands: VecDeque::new(),
        }
    }
}

/// Stateless client and payload serializer for the Keryx Home-Laptop Bridge (`REQ-KRX-051` .. `REQ-KRX-054`).
pub struct LiveBridgeService;

impl LiveBridgeService {
    /// Fetches a [`BridgeSessionBundle`] from `GET <bridge_url>/api/bridge/session` over [`HttpTransport`].
    pub fn fetch_session_bundle(
        transport: &dyn HttpTransport,
        bridge_url: &str,
    ) -> Result<BridgeSessionBundle, KeryxError> {
        let base = bridge_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err(KeryxError::Validation(
                "Laptop Bridge URL mag niet leeg zijn".to_string(),
            ));
        }
        let endpoint = format!("{base}/api/bridge/session");
        let req = HttpRequest::new(HttpMethod::Get, endpoint);
        let resp = transport.send(&req)?;
        if !resp.is_success() {
            return Err(KeryxError::Validation(format!(
                "Laptop Bridge op '{base}' gaf HTTP {}: {}",
                resp.status, resp.body
            )));
        }
        serde_json::from_str::<BridgeSessionBundle>(&resp.body).map_err(|e| {
            KeryxError::Validation(format!(
                "Ongeldige BridgeSessionBundle JSON van laptop '{base}': {e}"
            ))
        })
    }

    /// Sends a [`BridgeRemoteCommand`] to `POST <bridge_url>/api/bridge/command` over [`HttpTransport`] (`REQ-KRX-054`).
    pub fn send_remote_command(
        transport: &dyn HttpTransport,
        bridge_url: &str,
        command: &BridgeRemoteCommand,
    ) -> Result<BridgeCommandAck, KeryxError> {
        let base = bridge_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err(KeryxError::Validation(
                "Laptop Bridge URL mag niet leeg zijn".to_string(),
            ));
        }
        let endpoint = format!("{base}/api/bridge/command");
        let payload = serde_json::to_value(command)?;
        let req = HttpRequest::json(HttpMethod::Post, endpoint, payload);
        let resp = transport.send(&req)?;
        if !resp.is_success() {
            return Err(KeryxError::Validation(format!(
                "Laptop Bridge opdracht op '{base}' gaf HTTP {}: {}",
                resp.status, resp.body
            )));
        }
        serde_json::from_str::<BridgeCommandAck>(&resp.body).map_err(|e| {
            KeryxError::Validation(format!(
                "Ongeldige BridgeCommandAck JSON van laptop '{base}': {e}"
            ))
        })
    }
}
