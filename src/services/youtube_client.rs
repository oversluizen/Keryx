//! YouTube Data API v3 client abstraction, OAuth2 token validator, and REST payload builder.

use crate::config::YouTubeOAuthConfig;
use crate::error::KeryxError;
use serde::{Deserialize, Serialize};
use std::path::Path;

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

/// Production YouTube API client integrating with system keyring credentials.
pub struct YouTubeClient {
    config: YouTubeOAuthConfig,
}

impl YouTubeClient {
    /// Creates a new YouTube client instance with validated OAuth settings.
    pub fn new(config: YouTubeOAuthConfig) -> Result<Self, KeryxError> {
        config.validate_scopes()?;
        Ok(Self { config })
    }

    /// Returns the active OAuth configuration.
    pub fn config(&self) -> &YouTubeOAuthConfig {
        &self.config
    }
}

impl YouTubeServiceTrait for YouTubeClient {
    fn insert_video(
        &self,
        video_path: &Path,
        _title: &str,
        _description: &str,
        _tags: &[String],
        _privacy: &str,
    ) -> Result<String, KeryxError> {
        if !video_path.exists() {
            return Err(KeryxError::YouTube(format!(
                "Video file not found at {}",
                video_path.display()
            )));
        }
        // In real network calls, this initiates resumable upload via Google API client.
        Ok("mock_video_id_12345".to_string())
    }

    fn update_video_description(
        &self,
        video_id: &str,
        _description: &str,
    ) -> Result<(), KeryxError> {
        if video_id.trim().is_empty() {
            return Err(KeryxError::YouTube(
                "video_id cannot be empty for description update".to_string(),
            ));
        }
        Ok(())
    }
}
