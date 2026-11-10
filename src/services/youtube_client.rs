//! YouTube Data API v3 client abstraction, OAuth2 token validator, and REST payload builder.

use crate::config::YouTubeOAuthConfig;
use crate::error::KeryxError;
use crate::services::youtube_connection::YouTubeSession;
use crate::services::youtube_upload::UploadMetadata;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

/// OAuth 2.0 access token representation stored in system keyring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthTokenRecord {
    /// Bearer access token string.
    pub access_token: String,
    /// Token type (e.g. `Bearer`).
    pub token_type: String,
    /// Lifetime in seconds until expiration.
    pub expires_in: u64,
    /// Refresh token for renewing access.
    pub refresh_token: Option<String>,
    /// Granted scopes string separated by whitespace.
    pub scope: String,
}

impl OAuthTokenRecord {
    /// Verifies whether the granted token scope covers all mandatory YouTube scopes.
    pub fn has_all_required_scopes(&self, config: &YouTubeOAuthConfig) -> bool {
        let granted_scopes: Vec<&str> = self.scope.split_whitespace().collect();
        config
            .required_scopes
            .iter()
            .all(|required| granted_scopes.iter().any(|granted| *granted == required))
    }
}

/// JSON payload generator for YouTube Data API v3 endpoints.
pub struct YouTubePayloadBuilder;

impl YouTubePayloadBuilder {
    /// Constructs the request body for `videos.insert` upload metadata.
    pub fn build_insert_video_body(
        title: &str,
        description: &str,
        tags: &[String],
        category_id: &str,
        privacy_status: &str,
    ) -> serde_json::Value {
        serde_json::json!({
            "snippet": {
                "title": title,
                "description": description,
                "tags": tags,
                "categoryId": category_id,
            },
            "status": {
                "privacyStatus": privacy_status,
            }
        })
    }

    /// Constructs the request body for `videos.update` in-place description metadata updates.
    pub fn build_update_video_body(
        video_id: &str,
        title: &str,
        description: &str,
        tags: &[String],
        category_id: &str,
    ) -> serde_json::Value {
        serde_json::json!({
            "id": video_id,
            "snippet": {
                "title": title,
                "description": description,
                "tags": tags,
                "categoryId": category_id,
            }
        })
    }
}

/// Trait defining YouTube video uploading and in-place description modification.
pub trait YouTubeServiceTrait: Send + Sync {
    /// Uploads a new video file to YouTube with title, description, tags, and privacy.
    fn insert_video(
        &self,
        video_path: &Path,
        title: &str,
        description: &str,
        tags: &[String],
        privacy: &str,
    ) -> Result<String, KeryxError>;

    /// Modifies the description of an existing YouTube video in-place.
    ///
    /// Requires the `youtube.force-ssl` OAuth scope.
    fn update_video_description(&self, video_id: &str, description: &str)
        -> Result<(), KeryxError>;
}

/// Production YouTube client: real resumable `videos.insert` and `videos.update` over an
/// authenticated [`YouTubeSession`] (`TC-KRX-037`). Without a session every call fails.
pub struct YouTubeClient {
    config: YouTubeOAuthConfig,
    session: Option<Arc<YouTubeSession>>,
    category_id: String,
}

impl YouTubeClient {
    /// Creates a client with validated OAuth settings but no session (calls fail until connected).
    pub fn new(config: YouTubeOAuthConfig) -> Result<Self, KeryxError> {
        config.validate_scopes()?;
        Ok(Self {
            config,
            session: None,
            category_id: String::new(),
        })
    }

    /// Creates a client bound to an authenticated session and a YouTube category id.
    pub fn with_session(
        config: YouTubeOAuthConfig,
        session: Arc<YouTubeSession>,
        category_id: &str,
    ) -> Result<Self, KeryxError> {
        config.validate_scopes()?;
        Ok(Self {
            config,
            session: Some(session),
            category_id: category_id.to_string(),
        })
    }

    /// Returns the active OAuth configuration.
    pub fn config(&self) -> &YouTubeOAuthConfig {
        &self.config
    }

    fn session(&self) -> Result<&YouTubeSession, KeryxError> {
        self.session
            .as_deref()
            .ok_or_else(|| KeryxError::AuthRequired("niet verbonden met YouTube".to_string()))
    }
}

impl YouTubeServiceTrait for YouTubeClient {
    fn insert_video(
        &self,
        video_path: &Path,
        title: &str,
        description: &str,
        tags: &[String],
        privacy: &str,
    ) -> Result<String, KeryxError> {
        let session = self.session()?;
        let privacy = session.api.config().resolve_upload_privacy(privacy)?;
        if !video_path.is_file() {
            return Err(KeryxError::YouTube(format!(
                "Video file not found at {}",
                video_path.display()
            )));
        }
        let meta = UploadMetadata {
            title: title.to_string(),
            description: description.to_string(),
            tags: tags.to_vec(),
            category_id: self.category_id.clone(),
            privacy_status: privacy,
        };
        session.api.upload_video_resumable(video_path, &meta)
    }

    fn update_video_description(
        &self,
        video_id: &str,
        description: &str,
    ) -> Result<(), KeryxError> {
        if video_id.trim().is_empty() {
            return Err(KeryxError::YouTube(
                "video_id cannot be empty for description update".to_string(),
            ));
        }
        self.session()?
            .api
            .update_video_description(video_id.trim(), description)
    }
}
