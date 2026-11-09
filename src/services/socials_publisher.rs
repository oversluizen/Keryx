//! Multi-platform vertical shorts publisher (`TC-KRX-025`).
//!
//! Builds deterministic REST payloads for:
//! - **YouTube Shorts** (YouTube Data API v3 `videos.insert` with `publishAt` scheduling)
//! - **Instagram Reels** (Meta Graph API `/{ig-user-id}/media` with `media_type=REELS`)
//! - **Facebook Reels** (Meta Graph Page Reels API `/{page-id}/video_reels`)
//! - **TikTok** (TikTok Content Posting API v2 `/v2/post/publish/video/init/`)
//! - **WhatsApp / Gemeente-app** 1-click announcement share text builder.

use crate::error::KeryxError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Target vertical video social platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SocialPlatform {
    /// YouTube Shorts (`<= 60s` vertical 9:16).
    YouTubeShorts,
    /// Instagram Reels via Meta Graph API.
    InstagramReels,
    /// Facebook Page Reels via Meta Graph API.
    FacebookReels,
    /// TikTok via Content Posting API v2.
    TikTok,
}

/// Publication timing policy selected inside Keryx Controle 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublishSchedule {
    /// Publish publicly immediately after upload completes.
    Immediate,
    /// Upload privately and schedule automatic release at the given ISO-8601 timestamp.
    Scheduled {
        /// ISO-8601 UTC timestamp (e.g. `"2026-11-02T19:00:00Z"`).
        publish_at_iso8601: String,
    },
    /// Upload as private/unlisted draft for final inspection inside the platform studio.
    DraftOnly,
}

/// Complete specification of a vertical Short post across selected social platforms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortSocialPost {
    /// Short hook title.
    pub title: String,
    /// Body caption text.
    pub caption: String,
    /// Hashtags (with or without leading `#`).
    pub hashtags: Vec<String>,
    /// Publicly reachable R2/S3 URL of the rendered 9:16 MP4 (used by Meta/TikTok pull).
    pub video_url: String,
    /// Link to the full sermon on YouTube.
    pub sermon_youtube_url: String,
    /// Publication timing policy.
    pub schedule: PublishSchedule,
    /// Enabled target social platforms.
    pub platforms: Vec<SocialPlatform>,
}

/// Multi-platform social media payload and share-text builder.
pub struct SocialsPublisher;

impl SocialsPublisher {
    /// Formats the combined caption and normalized `#hashtags` block.
    pub fn format_full_caption(post: &ShortSocialPost) -> String {
        let normalized_tags: Vec<String> = post
            .hashtags
            .iter()
            .map(|t| {
                let trimmed = t.trim();
                if trimmed.starts_with('#') {
                    trimmed.to_string()
                } else {
                    format!("#{trimmed}")
                }
            })
            .collect();

        if normalized_tags.is_empty() {
            format!(
                "{}\n\nBekijk de hele preek: {}",
                post.caption.trim(),
                post.sermon_youtube_url
            )
        } else {
            format!(
                "{}\n\nBekijk de hele preek: {}\n\n{}",
                post.caption.trim(),
                post.sermon_youtube_url,
                normalized_tags.join(" ")
            )
        }
    }

    fn validate_schedule(schedule: &PublishSchedule) -> Result<(), KeryxError> {
        if let PublishSchedule::Scheduled { publish_at_iso8601 } = schedule {
            if publish_at_iso8601.trim().is_empty() {
                return Err(KeryxError::Validation(
                    "Scheduled publication requires a non-empty ISO-8601 timestamp".to_string(),
                ));
            }
        }
        Ok(())
    }

    /// Builds the Meta Graph API container creation payload for Instagram Reels.
    pub fn build_instagram_reels_payload(
        post: &ShortSocialPost,
        ig_user_id: &str,
    ) -> Result<Value, KeryxError> {
        Self::validate_schedule(&post.schedule)?;
        if ig_user_id.trim().is_empty() || post.video_url.trim().is_empty() {
            return Err(KeryxError::Validation(
                "Instagram Reels requires non-empty ig_user_id and video_url".to_string(),
            ));
        }

        let full_caption = Self::format_full_caption(post);
        Ok(json!({
            "ig_user_id": ig_user_id,
            "media_type": "REELS",
            "video_url": post.video_url,
            "caption": full_caption,
            "share_to_feed": true
        }))
    }

    /// Builds the Meta Graph API Page Reels payload for Facebook Reels.
    pub fn build_facebook_reels_payload(
        post: &ShortSocialPost,
        fb_page_id: &str,
    ) -> Result<Value, KeryxError> {
        Self::validate_schedule(&post.schedule)?;
        if fb_page_id.trim().is_empty() || post.video_url.trim().is_empty() {
            return Err(KeryxError::Validation(
                "Facebook Reels requires non-empty fb_page_id and video_url".to_string(),
            ));
        }

        let full_caption = Self::format_full_caption(post);
        let (video_state, scheduled_time) = match &post.schedule {
            PublishSchedule::Immediate => ("PUBLISHED", Value::Null),
            PublishSchedule::Scheduled { publish_at_iso8601 } => {
                ("SCHEDULED", Value::String(publish_at_iso8601.clone()))
            }
            PublishSchedule::DraftOnly => ("DRAFT", Value::Null),
        };

        Ok(json!({
            "page_id": fb_page_id,
            "upload_phase": "start",
            "video_url": post.video_url,
            "description": full_caption,
            "video_state": video_state,
            "scheduled_publish_time": scheduled_time
        }))
    }

    /// Builds the TikTok Content Posting API v2 `/v2/post/publish/video/init/` payload.
    pub fn build_tiktok_publish_payload(post: &ShortSocialPost) -> Result<Value, KeryxError> {
        Self::validate_schedule(&post.schedule)?;
        if post.video_url.trim().is_empty() {
            return Err(KeryxError::Validation(
                "TikTok publish requires non-empty video_url".to_string(),
            ));
        }

        let full_caption = Self::format_full_caption(post);
        let privacy_level = match &post.schedule {
            PublishSchedule::DraftOnly => "SELF_ONLY",
            _ => "PUBLIC_TO_EVERYONE",
        };

        Ok(json!({
            "endpoint": "/v2/post/publish/video/init/",
            "post_info": {
                "title": full_caption,
                "privacy_level": privacy_level,
                "disable_duet": false,
                "disable_comment": false,
                "disable_stitch": false
            },
            "source_info": {
                "source": "PULL_FROM_URL",
                "video_url": post.video_url
            }
        }))
    }

    /// Builds the YouTube Data API v3 `videos.insert` payload for a vertical Short with schedule support.
    pub fn build_youtube_short_payload(
        post: &ShortSocialPost,
        category_id: &str,
    ) -> Result<Value, KeryxError> {
        Self::validate_schedule(&post.schedule)?;
        if post.title.trim().is_empty() || category_id.trim().is_empty() {
            return Err(KeryxError::Validation(
                "YouTube Short requires non-empty title and category_id".to_string(),
            ));
        }

        let short_title = if post.title.contains("#Shorts") {
            post.title.clone()
        } else {
            format!("{} #Shorts", post.title.trim())
        };
        let full_caption = Self::format_full_caption(post);

        let status = match &post.schedule {
            PublishSchedule::Immediate => json!({
                "privacyStatus": "public",
                "selfDeclaredMadeForKids": false
            }),
            PublishSchedule::Scheduled { publish_at_iso8601 } => json!({
                "privacyStatus": "private",
                "publishAt": publish_at_iso8601,
                "selfDeclaredMadeForKids": false
            }),
            PublishSchedule::DraftOnly => json!({
                "privacyStatus": "unlisted",
                "selfDeclaredMadeForKids": false
            }),
        };

        Ok(json!({
            "snippet": {
                "title": short_title,
                "description": full_caption,
                "categoryId": category_id
            },
            "status": status
        }))
    }

    /// Formats a ready-to-paste WhatsApp / Gemeente-app announcement message.
    pub fn format_whatsapp_share_text(
        post: &ShortSocialPost,
        speaker: &str,
        church_website: &str,
    ) -> String {
        format!(
            "*{}*\n\
             _Door {} — EBG Het Baken_\n\n\
             {}\n\n\
             Bekijk de volledige preek op YouTube:\n\
             {}\n\n\
             Meer informatie & podcast: {}",
            post.title.trim(),
            speaker.trim(),
            post.caption.trim(),
            post.sermon_youtube_url.trim(),
            church_website.trim()
        )
    }
}
