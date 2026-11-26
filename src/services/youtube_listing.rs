//! Cheap channel listing: `playlistItems.list` over the uploads playlist + batched `videos.list`
//! (`TC-KRX-035`). About one quota unit per 50 videos for each call type.

use crate::error::KeryxError;
use crate::services::youtube_api::{ChannelInfo, YouTubeApi};
use serde_json::Value;

/// One video of the channel as reported by `videos.list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteVideo {
    /// YouTube video id.
    pub video_id: String,
    /// Current title.
    pub title: String,
    /// `snippet.publishedAt` (RFC 3339, UTC).
    pub published_at: String,
    /// Owning channel id.
    pub channel_id: String,
    /// Best available thumbnail URL (maxres > standard > high > medium > default).
    pub thumbnail_url: String,
    /// `none` for finished videos/streams, `live` or `upcoming` otherwise.
    pub live_broadcast_content: String,
    /// `public`, `unlisted` or `private`.
    pub privacy_status: String,
    /// `liveStreamingDetails.actualStartTime` for (past) livestreams.
    pub actual_start_time: Option<String>,
    /// `liveStreamingDetails.actualEndTime` for finished livestreams.
    pub actual_end_time: Option<String>,
    /// ISO-8601 duration (`contentDetails.duration`, e.g. `PT1H32M5S`).
    pub duration_iso: String,
}

/// Result of a full uploads listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadsListing {
    /// Videos in playlist order (newest first).
    pub videos: Vec<RemoteVideo>,
    /// Quota units spent by the listing.
    pub quota_units: u32,
}

const THUMBNAIL_PREFERENCE: [&str; 5] = ["maxres", "standard", "high", "medium", "default"];

impl RemoteVideo {
    /// Date the old SermonProcessor stores in `videos.published_at`:
    /// the later of `snippet.publishedAt` and `liveStreamingDetails.actualEndTime`.
    pub fn effective_published_at(&self) -> String {
        let parse = |s: &str| chrono::DateTime::parse_from_rfc3339(s).ok();
        match self.actual_end_time.as_deref() {
            Some(end) => match (parse(end), parse(&self.published_at)) {
                (Some(e), Some(p)) if e > p => end.to_string(),
                (Some(_), None) => end.to_string(),
                _ => self.published_at.clone(),
            },
            None => self.published_at.clone(),
        }
    }
}

/// Parses one `videos.list` item; `None` when id or title is missing.
pub fn parse_remote_video(item: &Value) -> Option<RemoteVideo> {
    let text = |ptr: &str| {
        item.pointer(ptr)
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let video_id = text("/id").filter(|s| !s.is_empty())?;
    let title = text("/snippet/title")?;
    let thumbnail_url = THUMBNAIL_PREFERENCE
        .iter()
        .find_map(|k| text(&format!("/snippet/thumbnails/{k}/url")))
        .unwrap_or_default();
    Some(RemoteVideo {
        video_id,
        title,
        published_at: text("/snippet/publishedAt").unwrap_or_default(),
        channel_id: text("/snippet/channelId").unwrap_or_default(),
        thumbnail_url,
        live_broadcast_content: text("/snippet/liveBroadcastContent")
            .unwrap_or_else(|| "none".to_string()),
        privacy_status: text("/status/privacyStatus").unwrap_or_default(),
        actual_start_time: text("/liveStreamingDetails/actualStartTime"),
        actual_end_time: text("/liveStreamingDetails/actualEndTime"),
        duration_iso: text("/contentDetails/duration").unwrap_or_default(),
    })
}

impl YouTubeApi {
    /// Lists all video ids in `playlist_id` (1 unit per page of `page_size`).
    pub fn list_playlist_video_ids(
        &self,
        playlist_id: &str,
    ) -> Result<(Vec<String>, u32), KeryxError> {
        let page_size = self.config().page_size.to_string();
        let mut ids = Vec::new();
        let mut calls = 0;
        let mut token: Option<String> = None;
        while calls < self.config().max_playlist_pages {
            let mut query = vec![
                ("part", "contentDetails"),
                ("playlistId", playlist_id),
                ("maxResults", page_size.as_str()),
            ];
            if let Some(t) = token.as_deref() {
                query.push(("pageToken", t));
            }
            let body = self.get_json(&self.api_url("playlistItems", &query))?;
            calls += 1;
            let items = body.get("items").and_then(Value::as_array);
            ids.extend(items.into_iter().flatten().filter_map(|it| {
                it.pointer("/contentDetails/videoId")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            }));
            token = body
                .get("nextPageToken")
                .and_then(Value::as_str)
                .map(str::to_string);
            if token.is_none() {
                break;
            }
        }
        Ok((ids, calls))
    }

    /// Fetches `videos.list` details in batches of `page_size` ids (1 unit per batch).
    pub fn video_details(&self, ids: &[String]) -> Result<(Vec<RemoteVideo>, u32), KeryxError> {
        let mut out = Vec::with_capacity(ids.len());
        let mut calls = 0;
        for chunk in ids.chunks(self.config().page_size as usize) {
            let joined = chunk.join(",");
            let url = self.api_url(
                "videos",
                &[
                    ("part", "snippet,status,contentDetails,liveStreamingDetails"),
                    ("id", joined.as_str()),
                    ("maxResults", &self.config().page_size.to_string()),
                ],
            );
            let body = self.get_json(&url)?;
            calls += 1;
            let items = body.get("items").and_then(Value::as_array);
            out.extend(items.into_iter().flatten().filter_map(parse_remote_video));
        }
        Ok((out, calls))
    }

    /// Lists every upload and finished livestream of `channel` with details.
    pub fn fetch_channel_uploads(
        &self,
        channel: &ChannelInfo,
    ) -> Result<UploadsListing, KeryxError> {
        if channel.uploads_playlist_id.is_empty() {
            return Err(KeryxError::YouTube(
                "Kanaal heeft geen uploads-playlist".to_string(),
            ));
        }
        let (mut ids, list_calls) = self.list_playlist_video_ids(&channel.uploads_playlist_id)?;
        let mut seen = std::collections::BTreeSet::new();
        ids.retain(|id| seen.insert(id.clone()));
        let (mut videos, detail_calls) = self.video_details(&ids)?;
        let order: std::collections::BTreeMap<&str, usize> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i))
            .collect();
        videos.sort_by_key(|v| {
            order
                .get(v.video_id.as_str())
                .copied()
                .unwrap_or(usize::MAX)
        });
        Ok(UploadsListing {
            videos,
            quota_units: (list_calls + detail_calls) * self.config().quota_cost_list,
        })
    }
}
