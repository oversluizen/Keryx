//! Live Home-Laptop Bridge Service (`LiveBridgeService` & `BridgeSessionBundle`, `SPEC-003` / `REQ-KRX-051`).
//!
//! Connects the GitHub Pages WebAssembly Studio (`https://oversluizen.github.io/Keryx/`)
//! to the pastor's home laptop (`http://127.0.0.1:8090` or a Cloudflare/Tailscale HTTPS tunnel)
//! so the sound and beamer team can inspect and control real sermon recordings, real PCM waveforms,
//! and real two-zone LUFS measurements live in the sanctuary.

use crate::domain::VideoCatalogEntry;
use crate::error::KeryxError;
use crate::services::{HttpMethod, HttpRequest, HttpTransport, WorkspaceCheckpoint};
use serde::{Deserialize, Serialize};

/// Default local endpoint for the Keryx Home-Laptop Bridge daemon.
pub const DEFAULT_LAPTOP_BRIDGE_URL: &str = "http://127.0.0.1:8090";

/// Complete synchronized studio session bundle served by the home laptop to the web studio (`REQ-KRX-051`).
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
}

/// Stateless client and payload serializer for the Keryx Home-Laptop Bridge (`REQ-KRX-051`).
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
}
