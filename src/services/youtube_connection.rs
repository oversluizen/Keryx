//! Connection orchestration: keyring credential → token manager → channel check, with optional
//! browser-login fallback (`TC-KRX-034`).

use crate::config::{YouTubeApiConfig, YouTubeOAuthConfig};
use crate::error::KeryxError;
use crate::services::credential_store::CredentialStore;
use crate::services::http_transport::HttpTransport;
use crate::services::oauth_login::{run_loopback_login, OAuthClientSecrets};
use crate::services::oauth_token::{OAuthTokenManager, StoredGoogleCredential};
use crate::services::youtube_api::{ChannelInfo, YouTubeApi};
use chrono::Utc;
use std::sync::Arc;
use std::time::Duration;

/// Inputs for [`connect_youtube`].
pub struct YouTubeConnectRequest<'a> {
    /// Keyring names and required scopes.
    pub oauth: &'a YouTubeOAuthConfig,
    /// API endpoints and login settings.
    pub api: &'a YouTubeApiConfig,
    /// Whether a browser login may be started when no usable token exists.
    pub allow_browser_login: bool,
}

/// An authenticated API client plus the verified channel.
pub struct YouTubeSession {
    /// Authorized API client.
    pub api: YouTubeApi,
    /// Channel the token belongs to.
    pub channel: ChannelInfo,
}

impl std::fmt::Debug for YouTubeSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YouTubeSession")
            .field("channel", &self.channel)
            .finish()
    }
}

fn try_session(
    cred: StoredGoogleCredential,
    transport: &Arc<dyn HttpTransport>,
    req: &YouTubeConnectRequest,
) -> Result<YouTubeSession, KeryxError> {
    let mgr = OAuthTokenManager::new(
        cred,
        &req.oauth.required_scopes,
        req.api.token_expiry_skew_seconds,
    )?;
    let api = YouTubeApi::new(Arc::clone(transport), mgr, req.api.clone());
    let channel = api.my_channel()?;
    Ok(YouTubeSession { api, channel })
}

fn client_for_login(
    stored: Option<&StoredGoogleCredential>,
    api: &YouTubeApiConfig,
) -> Result<OAuthClientSecrets, KeryxError> {
    if let Some(cred) = stored.filter(|c| !c.client_id.is_empty() && !c.client_secret.is_empty()) {
        return Ok(OAuthClientSecrets::from_credential(cred, &api.auth_uri));
    }
    let path = api.client_secrets_path.as_deref().ok_or_else(|| {
        KeryxError::AuthRequired(
            "geen OAuth-client bekend: zet youtube_api.client_secrets_path in config/keryx_config.json"
                .to_string(),
        )
    })?;
    OAuthClientSecrets::from_client_secrets_json(&std::fs::read_to_string(path)?)
}

/// Connects to YouTube using the stored credential, falling back to a browser login if allowed.
///
/// The keyring is written only after a successful browser login, never after a token refresh.
pub fn connect_youtube(
    store: &dyn CredentialStore,
    transport: Arc<dyn HttpTransport>,
    req: &YouTubeConnectRequest,
    open_browser: &dyn Fn(&str) -> Result<(), KeryxError>,
) -> Result<YouTubeSession, KeryxError> {
    let stored = match store.read_secret()? {
        Some(raw) => Some(StoredGoogleCredential::parse(&raw)?),
        None => None,
    };
    let first_error = match stored.clone() {
        Some(cred) => match try_session(cred, &transport, req) {
            Ok(session) => return Ok(session),
            Err(e @ KeryxError::AuthRequired(_)) => e,
            Err(e) => return Err(e),
        },
        None => KeryxError::AuthRequired(format!(
            "geen YouTube-token gevonden in {}",
            store.describe()
        )),
    };
    if !req.allow_browser_login {
        return Err(first_error);
    }
    let secrets = client_for_login(stored.as_ref(), req.api)?;
    let fresh = run_loopback_login(
        &secrets,
        &req.oauth.required_scopes,
        transport.as_ref(),
        open_browser,
        Duration::from_secs(req.api.login_timeout_seconds),
        Utc::now(),
    )?;
    if fresh
        .refresh_token
        .as_deref()
        .unwrap_or_default()
        .is_empty()
    {
        return Err(KeryxError::AuthRequired(
            "Google gaf geen refresh-token terug; het bestaande keyring-item is niet gewijzigd"
                .to_string(),
        ));
    }
    let session = try_session(fresh.clone(), &transport, req)?;
    store.write_secret(&fresh.to_json()?)?;
    Ok(session)
}
