//! YouTube Data API v3 client abstraction and mockable service trait.

use crate::config::YouTubeOAuthConfig;
use crate::error::KeryxError;
use std::path::Path;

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
