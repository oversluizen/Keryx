//! google-auth `authorized_user` credential format and automatic access-token refresh (`TC-KRX-034`).
//!
//! The old Python SermonProcessor stored `Credentials.to_json()` in the keyring. Keryx parses the
//! same document, keeps unknown fields untouched, and refreshes the short-lived access token in
//! memory only: a refreshed token is never written back to the shared keyring entry.

use crate::error::KeryxError;
use crate::services::http_transport::{HttpRequest, HttpTransport};
use chrono::{DateTime, Duration as ChronoDuration, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;

fn default_token_uri() -> String {
    "https://oauth2.googleapis.com/token".to_string()
}

/// google-auth `authorized_user` JSON document as stored by Python `Credentials.to_json()`.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredGoogleCredential {
    /// Last known access token.
    #[serde(default)]
    pub token: Option<String>,
    /// Long-lived refresh token.
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// OAuth token endpoint.
    #[serde(default = "default_token_uri")]
    pub token_uri: String,
    /// OAuth client id.
    pub client_id: String,
    /// OAuth client secret.
    pub client_secret: String,
    /// Granted scopes.
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Access-token expiry (`YYYY-MM-DDTHH:MM:SS[.ffffff]Z`).
    #[serde(default)]
    pub expiry: Option<String>,
    /// Any other field (`universe_domain`, `account`, ...) preserved verbatim.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl fmt::Debug for StoredGoogleCredential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredGoogleCredential")
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("token_uri", &self.token_uri)
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("scopes", &self.scopes)
            .field("expiry", &self.expiry)
            .finish()
    }
}

impl StoredGoogleCredential {
    /// Parses a credential; the error never echoes the (secret) input.
    pub fn parse(raw: &str) -> Result<Self, KeryxError> {
        serde_json::from_str(raw).map_err(|e| {
            KeryxError::YouTube(format!(
                "OAuth-credential heeft een ongeldig formaat (regel {}, kolom {})",
                e.line(),
                e.column()
            ))
        })
    }

    /// Serialises back to the google-auth JSON format.
    pub fn to_json(&self) -> Result<String, KeryxError> {
        Ok(serde_json::to_string(self)?)
    }

    /// Returns `true` when every scope in `required` was granted.
    pub fn has_scopes(&self, required: &[String]) -> bool {
        required.iter().all(|r| self.scopes.iter().any(|g| g == r))
    }

    /// Parses `expiry` as UTC (google-auth writes naive UTC with a trailing `Z`).
    pub fn expiry_utc(&self) -> Option<DateTime<Utc>> {
        let raw = self.expiry.as_deref()?.trim();
        DateTime::parse_from_rfc3339(raw)
            .map(|d| d.with_timezone(&Utc))
            .ok()
            .or_else(|| {
                chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%dT%H:%M:%S%.f")
                    .ok()
                    .map(|n| n.and_utc())
            })
    }

    /// Formats an expiry instant the way google-auth does (`...%.6fZ`).
    pub fn format_expiry(at: DateTime<Utc>) -> String {
        at.to_rfc3339_opts(SecondsFormat::Micros, true)
    }
}

/// Successful token-endpoint response.
#[derive(Deserialize)]
pub struct TokenEndpointResponse {
    /// New access token.
    pub access_token: String,
    /// Lifetime in seconds.
    pub expires_in: i64,
    /// Rotated refresh token (rare for Google).
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// Granted scopes (space separated).
    #[serde(default)]
    pub scope: Option<String>,
}

/// Interprets a token-endpoint reply; `invalid_grant` maps to [`KeryxError::AuthRequired`].
pub fn parse_token_endpoint_reply(
    resp: &crate::services::HttpResponse,
) -> Result<TokenEndpointResponse, KeryxError> {
    if resp.is_success() {
        return serde_json::from_str(&resp.body).map_err(|e| {
            KeryxError::YouTube(format!(
                "Onverwacht antwoord van het OAuth token-endpoint (regel {})",
                e.line()
            ))
        });
    }
    let err_code = resp
        .json_value()
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
        .unwrap_or_default();
    if err_code == "invalid_grant" || err_code == "invalid_client" || resp.status == 401 {
        return Err(KeryxError::AuthRequired(format!(
            "het opgeslagen YouTube-token is verlopen of ingetrokken ({err_code}); opnieuw inloggen is nodig"
        )));
    }
    Err(KeryxError::YouTube(format!(
        "OAuth token-endpoint gaf HTTP {} ({err_code})",
        resp.status
    )))
}

/// Holds the credential and a cached access token; refreshes automatically.
pub struct OAuthTokenManager {
    credential: StoredGoogleCredential,
    skew: ChronoDuration,
    access: Option<(String, DateTime<Utc>)>,
}

impl OAuthTokenManager {
    /// Creates a manager; rejects credentials missing any `required_scopes` or a refresh token.
    pub fn new(
        credential: StoredGoogleCredential,
        required_scopes: &[String],
        skew_seconds: i64,
    ) -> Result<Self, KeryxError> {
        if !credential.has_scopes(required_scopes) {
            return Err(KeryxError::AuthRequired(
                "het opgeslagen token mist een vereiste scope (readonly, upload of force-ssl)"
                    .to_string(),
            ));
        }
        let access = match (&credential.token, credential.expiry_utc()) {
            (Some(t), Some(exp)) if !t.is_empty() => Some((t.clone(), exp)),
            _ => None,
        };
        Ok(Self {
            credential,
            skew: ChronoDuration::seconds(skew_seconds),
            access,
        })
    }

    /// The underlying credential (secret-free `Debug`).
    pub fn credential(&self) -> &StoredGoogleCredential {
        &self.credential
    }

    /// Returns a valid access token, refreshing it when it expires within the skew window.
    pub fn access_token(
        &mut self,
        transport: &dyn HttpTransport,
        now: DateTime<Utc>,
    ) -> Result<String, KeryxError> {
        if let Some((token, exp)) = &self.access {
            if *exp - self.skew > now {
                return Ok(token.clone());
            }
        }
        self.refresh(transport, now)
    }

    /// Forces a refresh via `grant_type=refresh_token` (in memory only).
    pub fn refresh(
        &mut self,
        transport: &dyn HttpTransport,
        now: DateTime<Utc>,
    ) -> Result<String, KeryxError> {
        let refresh_token = self
            .credential
            .refresh_token
            .clone()
            .filter(|t| !t.is_empty())
            .ok_or_else(|| KeryxError::AuthRequired("geen refresh-token opgeslagen".to_string()))?;
        let req = HttpRequest::post_form(
            self.credential.token_uri.clone(),
            vec![
                ("grant_type".to_string(), "refresh_token".to_string()),
                ("refresh_token".to_string(), refresh_token),
                ("client_id".to_string(), self.credential.client_id.clone()),
                (
                    "client_secret".to_string(),
                    self.credential.client_secret.clone(),
                ),
            ],
        );
        let reply = parse_token_endpoint_reply(&transport.send(&req)?)?;
        let expiry = now + ChronoDuration::seconds(reply.expires_in);
        if let Some(rotated) = reply.refresh_token {
            self.credential.refresh_token = Some(rotated);
        }
        self.credential.token = Some(reply.access_token.clone());
        self.credential.expiry = Some(StoredGoogleCredential::format_expiry(expiry));
        self.access = Some((reply.access_token.clone(), expiry));
        Ok(reply.access_token)
    }

    /// Drops the cached access token so the next call refreshes (after an HTTP 401).
    pub fn invalidate(&mut self) {
        self.access = None;
    }
}
