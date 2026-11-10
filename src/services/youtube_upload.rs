//! Real resumable `videos.insert` and snippet-preserving `videos.update` (`TC-KRX-037`).
//!
//! Privacy is resolved through [`crate::config::YouTubeApiConfig::resolve_upload_privacy`]:
//! `private` by default, anything else only when explicitly configured.

use crate::error::KeryxError;
use crate::services::http_transport::{HttpBody, HttpMethod, HttpRequest, HttpResponse};
use crate::services::youtube_api::{ensure_success, YouTubeApi};
use crate::services::youtube_client::YouTubePayloadBuilder;
use serde_json::Value;
use std::path::Path;

/// HTTP status YouTube uses for "resume incomplete".
const HTTP_RESUME_INCOMPLETE: u16 = 308;

/// First HTTP status considered a retryable server error.
const HTTP_SERVER_ERROR_MIN: u16 = 500;

/// Snippet fields that `videos.update` accepts and that must be preserved.
const WRITABLE_SNIPPET_FIELDS: [&str; 6] = [
    "title",
    "description",
    "categoryId",
    "tags",
    "defaultLanguage",
    "defaultAudioLanguage",
];

/// Metadata for a new upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadMetadata {
    /// Video title.
    pub title: String,
    /// Full description (including the locked church footer).
    pub description: String,
    /// Tags within the 500-character budget.
    pub tags: Vec<String>,
    /// YouTube category id (`29`).
    pub category_id: String,
    /// Requested privacy status (resolved against the configured policy).
    pub privacy_status: String,
}

fn parse_range_end(resp: &HttpResponse) -> Option<u64> {
    let range = resp.header("range")?;
    range.rsplit('-').next()?.trim().parse::<u64>().ok()
}

fn video_id_from(resp: &HttpResponse) -> Result<String, KeryxError> {
    resp.json_value()?
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| KeryxError::YouTube("Upload voltooid zonder video-ID".to_string()))
}

impl YouTubeApi {
    fn upload_session_url(
        &self,
        meta: &UploadMetadata,
        privacy: &str,
        len: u64,
    ) -> Result<String, KeryxError> {
        let url = format!(
            "{}/videos?uploadType=resumable&part=snippet,status",
            self.config().upload_base_url.trim_end_matches('/')
        );
        let body = YouTubePayloadBuilder::build_insert_video_body(
            &meta.title,
            &meta.description,
            &meta.tags,
            &meta.category_id,
            privacy,
        );
        let resp = self.authorized_send(&|token| {
            HttpRequest::json(HttpMethod::Post, url.clone(), body.clone())
                .with_bearer(token)
                .with_header("X-Upload-Content-Length", len.to_string())
                .with_header("X-Upload-Content-Type", "video/*")
        })?;
        ensure_success(&resp)?;
        resp.header("location").map(str::to_string).ok_or_else(|| {
            KeryxError::YouTube("Geen upload-sessie (Location) ontvangen".to_string())
        })
    }

    fn query_upload_offset(
        &self,
        session: &str,
        len: u64,
    ) -> Result<Result<u64, String>, KeryxError> {
        let resp = self.authorized_send(&|token| {
            HttpRequest::new(HttpMethod::Put, session)
                .with_bearer(token)
                .with_header("Content-Range", format!("bytes */{len}"))
        })?;
        if resp.is_success() {
            return Ok(Err(video_id_from(&resp)?));
        }
        if resp.status == HTTP_RESUME_INCOMPLETE {
            return Ok(Ok(parse_range_end(&resp).map(|e| e + 1).unwrap_or(0)));
        }
        ensure_success(&resp)?;
        Ok(Ok(0))
    }

    /// Uploads `path` with the resumable protocol and returns the new video id.
    pub fn upload_video_resumable(
        &self,
        path: &Path,
        meta: &UploadMetadata,
    ) -> Result<String, KeryxError> {
        let privacy = self.config().resolve_upload_privacy(&meta.privacy_status)?;
        let len = std::fs::metadata(path)
            .map_err(|_| {
                KeryxError::YouTube(format!("Videobestand niet gevonden: {}", path.display()))
            })?
            .len();
        let session = self.upload_session_url(meta, &privacy, len)?;
        let mut offset = 0u64;
        let mut failures = 0u32;
        loop {
            let body = HttpBody::FileRange {
                path: path.to_path_buf(),
                offset,
                length: len - offset,
            };
            let range = format!("bytes {offset}-{}/{len}", len.saturating_sub(1));
            let sent = self.authorized_send(&|token| {
                HttpRequest {
                    method: HttpMethod::Put,
                    url: session.clone(),
                    headers: vec![("Content-Range".to_string(), range.clone())],
                    body: body.clone(),
                }
                .with_bearer(token)
            });
            match sent {
                Ok(resp) if resp.is_success() => return video_id_from(&resp),
                Ok(resp) if resp.status == HTTP_RESUME_INCOMPLETE => {
                    offset = parse_range_end(&resp).map(|e| e + 1).unwrap_or(0);
                    continue;
                }
                Ok(resp) if resp.status < HTTP_SERVER_ERROR_MIN => {
                    ensure_success(&resp)?;
                    return Err(KeryxError::YouTube(format!(
                        "Onverwachte uploadstatus HTTP {}",
                        resp.status
                    )));
                }
                Ok(_) | Err(KeryxError::YouTube(_)) | Err(KeryxError::Io(_)) => {
                    failures += 1;
                    if failures > self.config().upload_max_resume_attempts {
                        return Err(KeryxError::YouTube(format!(
                            "Upload afgebroken na {failures} mislukte pogingen"
                        )));
                    }
                    match self.query_upload_offset(&session, len)? {
                        Ok(next) => offset = next,
                        Err(video_id) => return Ok(video_id),
                    }
                }
                Err(other) => return Err(other),
            }
        }
    }

    /// Replaces only the description of an existing video, preserving the other snippet fields.
    pub fn update_video_description(
        &self,
        video_id: &str,
        description: &str,
    ) -> Result<(), KeryxError> {
        let body =
            self.get_json(&self.api_url("videos", &[("part", "snippet"), ("id", video_id)]))?;
        let current = body
            .pointer("/items/0/snippet")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                KeryxError::YouTube(format!("Video {video_id} niet gevonden op dit kanaal"))
            })?;
        let mut snippet = serde_json::Map::new();
        for key in WRITABLE_SNIPPET_FIELDS {
            if let Some(v) = current.get(key) {
                snippet.insert(key.to_string(), v.clone());
            }
        }
        snippet.insert(
            "description".to_string(),
            Value::String(description.to_string()),
        );
        let payload = serde_json::json!({ "id": video_id, "snippet": snippet });
        let url = self.api_url("videos", &[("part", "snippet")]);
        let resp = self.authorized_send(&|token| {
            HttpRequest::json(HttpMethod::Put, url.clone(), payload.clone()).with_bearer(token)
        })?;
        ensure_success(&resp)
    }
}
