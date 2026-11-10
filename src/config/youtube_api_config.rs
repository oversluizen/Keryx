//! YouTube Data API, OAuth login, upload privacy and production-DB write settings (`TC-KRX-034` .. `TC-KRX-037`).
//!
//! Every field has a serde default so existing `config/keryx_config.json` files keep loading.
//! Secrets are never stored here: tokens and OAuth client secrets are read at runtime from the
//! Windows Credential Manager (or an optional client-secrets JSON file path).

use crate::error::KeryxError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Privacy statuses accepted by the YouTube Data API.
pub const YOUTUBE_PRIVACY_VALUES: [&str; 3] = ["private", "unlisted", "public"];

/// The only privacy status that is always allowed without an explicit configuration choice.
pub const YOUTUBE_SAFE_PRIVACY: &str = "private";

/// YouTube Data API v3 endpoints, OAuth login, quota costs and upload policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct YouTubeApiConfig {
    /// Privacy status for every upload. Defaults to `private`; `public` must be set explicitly.
    pub upload_privacy_status: String,
    /// Optional path to a Google "installed app" client-secrets JSON, used only for a fresh
    /// browser login when the keyring credential holds no OAuth client.
    pub client_secrets_path: Option<String>,
    /// Base URL of the YouTube Data API v3.
    pub api_base_url: String,
    /// Base URL for resumable media uploads.
    pub upload_base_url: String,
    /// Google OAuth 2.0 authorization endpoint (browser login).
    pub auth_uri: String,
    /// Google OAuth 2.0 token endpoint (fallback when the credential has none).
    pub token_uri: String,
    /// Refresh the access token this many seconds before its expiry.
    pub token_expiry_skew_seconds: i64,
    /// HTTP timeout for regular API calls.
    pub http_timeout_seconds: u64,
    /// HTTP timeout for a single resumable upload request.
    pub upload_timeout_seconds: u64,
    /// Maximum time to wait for the browser login redirect.
    pub login_timeout_seconds: u64,
    /// Items per page for `playlistItems.list` / ids per `videos.list` batch (API maximum 50).
    pub page_size: u32,
    /// Safety cap on the number of `playlistItems.list` pages per refresh.
    pub max_playlist_pages: u32,
    /// Maximum resume attempts for an interrupted resumable upload.
    pub upload_max_resume_attempts: u32,
    /// Quota cost of one list call (`channels`, `playlistItems`, `videos`).
    pub quota_cost_list: u32,
    /// Quota cost of `videos.update`.
    pub quota_cost_update: u32,
    /// Quota cost of `videos.insert`.
    pub quota_cost_upload: u32,
    /// Standalone `yt-dlp` executable (name on PATH or absolute path).
    pub yt_dlp_binary: String,
    /// `yt-dlp` format selector producing an `.mp4`.
    pub yt_dlp_format: String,
    /// Timeout for the Ollama TCP reachability probe.
    pub service_probe_timeout_ms: u64,
}

impl Default for YouTubeApiConfig {
    fn default() -> Self {
        Self {
            upload_privacy_status: YOUTUBE_SAFE_PRIVACY.to_string(),
            client_secrets_path: None,
            api_base_url: "https://www.googleapis.com/youtube/v3".to_string(),
            upload_base_url: "https://www.googleapis.com/upload/youtube/v3".to_string(),
            auth_uri: "https://accounts.google.com/o/oauth2/auth".to_string(),
            token_uri: "https://oauth2.googleapis.com/token".to_string(),
            token_expiry_skew_seconds: 60,
            http_timeout_seconds: 30,
            upload_timeout_seconds: 3600,
            login_timeout_seconds: 300,
            page_size: 50,
            max_playlist_pages: 40,
            upload_max_resume_attempts: 5,
            quota_cost_list: 1,
            quota_cost_update: 50,
            quota_cost_upload: 1600,
            yt_dlp_binary: "yt-dlp".to_string(),
            yt_dlp_format:
                "bv*[height<=1080][ext=mp4]+ba[ext=m4a]/b[height<=1080][ext=mp4]/b[height<=1080]/b"
                    .to_string(),
            service_probe_timeout_ms: 800,
        }
    }
}

impl YouTubeApiConfig {
    /// Validates the privacy value and numeric limits.
    pub fn validate(&self) -> Result<(), KeryxError> {
        let privacy = self.upload_privacy_status.trim();
        if !YOUTUBE_PRIVACY_VALUES.contains(&privacy) {
            return Err(KeryxError::Validation(format!(
                "youtube_api.upload_privacy_status must be one of {YOUTUBE_PRIVACY_VALUES:?}, got `{privacy}`"
            )));
        }
        if self.page_size == 0 || self.page_size > 50 {
            return Err(KeryxError::Validation(
                "youtube_api.page_size must be within 1..=50".to_string(),
            ));
        }
        Ok(())
    }

    /// Resolves the privacy status for an upload request.
    ///
    /// `private` is always allowed. Any other value is only allowed when it equals the
    /// explicitly configured `upload_privacy_status`, so nothing goes public by accident.
    pub fn resolve_upload_privacy(&self, requested: &str) -> Result<String, KeryxError> {
        let requested = requested.trim().to_lowercase();
        if requested == YOUTUBE_SAFE_PRIVACY {
            return Ok(requested);
        }
        if !YOUTUBE_PRIVACY_VALUES.contains(&requested.as_str()) {
            return Err(KeryxError::Validation(format!(
                "Onbekende privacystatus `{requested}`"
            )));
        }
        if requested == self.upload_privacy_status.trim().to_lowercase() {
            return Ok(requested);
        }
        Err(KeryxError::Validation(format!(
            "Upload met privacy `{requested}` geweigerd: youtube_api.upload_privacy_status staat op `{}`. \
             Wijzig dit expliciet in config/keryx_config.json om niet-privé te uploaden.",
            self.upload_privacy_status
        )))
    }
}

/// Write policy for the shared production `sermons.db`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProductionDbConfig {
    /// Backup folder; when `None`, `<database dir>/backups` is used.
    pub backup_dir: Option<String>,
    /// SQLite busy timeout while the old SermonProcessor may hold a lock.
    pub busy_timeout_ms: u64,
}

impl Default for ProductionDbConfig {
    fn default() -> Self {
        Self {
            backup_dir: None,
            busy_timeout_ms: 5000,
        }
    }
}

impl ProductionDbConfig {
    /// Resolves the backup directory for `database_path`.
    pub fn resolve_backup_dir(&self, database_path: &Path) -> PathBuf {
        match &self.backup_dir {
            Some(dir) if !dir.trim().is_empty() => PathBuf::from(dir),
            _ => database_path
                .parent()
                .map(|p| p.join("backups"))
                .unwrap_or_else(|| PathBuf::from("backups")),
        }
    }
}
