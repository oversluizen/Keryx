//! Authorized YouTube Data API v3 calls (`TC-KRX-034` .. `TC-KRX-037`).
//!
//! Every call obtains a bearer token from [`OAuthTokenManager`] (auto-refresh) and retries once
//! after an HTTP 401 with a forced refresh.

use crate::config::YouTubeApiConfig;
use crate::error::KeryxError;
use crate::services::http_transport::{HttpRequest, HttpResponse, HttpTransport};
use crate::services::oauth_token::OAuthTokenManager;
use chrono::Utc;
use serde_json::Value;
use std::sync::{Arc, Mutex};

/// HTTP status for an expired/invalid bearer token.
const HTTP_UNAUTHORIZED: u16 = 401;

/// The authenticated channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelInfo {
    /// Channel id (`UC...`).
    pub id: String,
    /// Channel title.
    pub title: String,
    /// Playlist containing every upload and finished livestream (`UU...`).
    pub uploads_playlist_id: String,
}

/// Authorized YouTube Data API client.
pub struct YouTubeApi {
    transport: Arc<dyn HttpTransport>,
    tokens: Mutex<OAuthTokenManager>,
    config: YouTubeApiConfig,
}

impl YouTubeApi {
    /// Creates an API client.
    pub fn new(
        transport: Arc<dyn HttpTransport>,
        tokens: OAuthTokenManager,
        config: YouTubeApiConfig,
    ) -> Self {
        Self {
            transport,
            tokens: Mutex::new(tokens),
            config,
        }
    }

    /// Active API configuration.
    pub fn config(&self) -> &YouTubeApiConfig {
        &self.config
    }

    /// Underlying transport.
    pub fn transport(&self) -> &Arc<dyn HttpTransport> {
        &self.transport
    }

    fn token(&self, force_refresh: bool) -> Result<String, KeryxError> {
        let mut mgr = self
            .tokens
            .lock()
            .map_err(|_| KeryxError::YouTube("Token-manager vergrendeling mislukt".to_string()))?;
        if force_refresh {
            mgr.invalidate();
        }
        mgr.access_token(self.transport.as_ref(), Utc::now())
    }

    /// Sends a request built for a bearer token; refreshes and retries once on HTTP 401.
    pub fn authorized_send(
        &self,
        build: &dyn Fn(&str) -> HttpRequest,
    ) -> Result<HttpResponse, KeryxError> {
        let first = self.transport.send(&build(&self.token(false)?))?;
        if first.status != HTTP_UNAUTHORIZED {
            return Ok(first);
        }
        self.transport.send(&build(&self.token(true)?))
    }

    /// Builds `<api_base_url>/<resource>?<query>`.
    pub fn api_url(&self, resource: &str, query: &[(&str, &str)]) -> String {
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in query {
            ser.append_pair(k, v);
        }
        format!(
            "{}/{resource}?{}",
            self.config.api_base_url.trim_end_matches('/'),
            ser.finish()
        )
    }

    /// Authorized `GET` returning the parsed JSON body of a 2xx response.
    pub fn get_json(&self, url: &str) -> Result<Value, KeryxError> {
        let resp = self.authorized_send(&|token| {
            HttpRequest::new(crate::services::HttpMethod::Get, url).with_bearer(token)
        })?;
        ensure_success(&resp)?;
        resp.json_value()
    }

    /// `channels.list?mine=true` (1 quota unit).
    pub fn my_channel(&self) -> Result<ChannelInfo, KeryxError> {
        let url = self.api_url(
            "channels",
            &[("part", "snippet,contentDetails"), ("mine", "true")],
        );
        let body = self.get_json(&url)?;
        let item = body.get("items").and_then(|i| i.get(0)).ok_or_else(|| {
            KeryxError::YouTube("Dit Google-account heeft geen YouTube-kanaal".to_string())
        })?;
        let text = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or_default().to_string();
        Ok(ChannelInfo {
            id: text(item.get("id")),
            title: text(item.pointer("/snippet/title")),
            uploads_playlist_id: text(item.pointer("/contentDetails/relatedPlaylists/uploads")),
        })
    }
}

/// Maps a non-2xx API response to a descriptive (secret-free) error.
pub fn ensure_success(resp: &HttpResponse) -> Result<(), KeryxError> {
    if resp.is_success() {
        return Ok(());
    }
    let parsed = resp.json_value().ok();
    let message = parsed
        .as_ref()
        .and_then(|v| v.pointer("/error/message"))
        .and_then(Value::as_str)
        .unwrap_or("onbekende fout");
    let reason = parsed
        .as_ref()
        .and_then(|v| v.pointer("/error/errors/0/reason"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    if resp.status == HTTP_UNAUTHORIZED {
        return Err(KeryxError::AuthRequired(format!(
            "YouTube weigert het token (HTTP 401): {message}"
        )));
    }
    let hint = if reason == "quotaExceeded" {
        " — dagelijkse YouTube-quota is op (reset om 09:00 NL-tijd)"
    } else {
        ""
    };
    Err(KeryxError::YouTube(format!(
        "YouTube API HTTP {} ({reason}): {message}{hint}",
        resp.status
    )))
}
