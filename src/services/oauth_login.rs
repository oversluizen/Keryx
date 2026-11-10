//! Browser OAuth login via a loopback listener on `127.0.0.1` with PKCE S256 (`TC-KRX-034`).
//!
//! Used only when no usable credential exists or the refresh token was revoked. The client id and
//! secret come from the existing keyring credential or an optional client-secrets JSON file; they
//! are never placed in the authorization URL, logs or errors.

use crate::error::KeryxError;
use crate::services::http_transport::{HttpRequest, HttpTransport};
use crate::services::oauth_token::{parse_token_endpoint_reply, StoredGoogleCredential};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

/// Random bytes behind the PKCE verifier and the `state` value.
const RANDOM_TOKEN_BYTES: usize = 32;

/// Poll interval of the non-blocking loopback listener.
const LOGIN_POLL_INTERVAL_MS: u64 = 50;

/// OAuth "installed app" client.
#[derive(Clone, PartialEq, Eq)]
pub struct OAuthClientSecrets {
    /// Client id.
    pub client_id: String,
    /// Client secret.
    pub client_secret: String,
    /// Authorization endpoint.
    pub auth_uri: String,
    /// Token endpoint.
    pub token_uri: String,
}

impl fmt::Debug for OAuthClientSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthClientSecrets")
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("auth_uri", &self.auth_uri)
            .field("token_uri", &self.token_uri)
            .finish()
    }
}

impl OAuthClientSecrets {
    /// Takes the OAuth client from an existing (possibly revoked) keyring credential.
    pub fn from_credential(cred: &StoredGoogleCredential, auth_uri: &str) -> Self {
        Self {
            client_id: cred.client_id.clone(),
            client_secret: cred.client_secret.clone(),
            auth_uri: auth_uri.to_string(),
            token_uri: cred.token_uri.clone(),
        }
    }

    /// Parses a Google client-secrets JSON (`{"installed": {...}}` or `{"web": {...}}`).
    pub fn from_client_secrets_json(raw: &str) -> Result<Self, KeryxError> {
        let v: serde_json::Value = serde_json::from_str(raw).map_err(|e| {
            KeryxError::Config(format!(
                "client-secrets JSON is ongeldig (regel {})",
                e.line()
            ))
        })?;
        let inner = v
            .get("installed")
            .or_else(|| v.get("web"))
            .ok_or_else(|| KeryxError::Config("client-secrets mist `installed`".to_string()))?;
        let field = |name: &str| -> Result<String, KeryxError> {
            inner
                .get(name)
                .and_then(|x| x.as_str())
                .map(str::to_string)
                .ok_or_else(|| KeryxError::Config(format!("client-secrets mist `{name}`")))
        };
        Ok(Self {
            client_id: field("client_id")?,
            client_secret: field("client_secret")?,
            auth_uri: field("auth_uri")?,
            token_uri: field("token_uri")?,
        })
    }
}

/// Computes the PKCE S256 challenge for `verifier`.
pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Generates a cryptographically random URL-safe token.
pub fn random_url_token() -> Result<String, KeryxError> {
    let mut buf = [0u8; RANDOM_TOKEN_BYTES];
    getrandom::getrandom(&mut buf)
        .map_err(|e| KeryxError::YouTube(format!("Geen systeem-randomness beschikbaar: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

/// Builds the Google authorization URL (offline access, consent prompt, PKCE S256).
pub fn build_authorize_url(
    secrets: &OAuthClientSecrets,
    redirect_uri: &str,
    scopes: &[String],
    state: &str,
    code_challenge: &str,
) -> String {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("client_id", &secrets.client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", &scopes.join(" "))
        .append_pair("state", state)
        .append_pair("code_challenge", code_challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .finish();
    format!("{}?{query}", secrets.auth_uri)
}

/// Extracts the authorization code from the redirect request line, enforcing `state`.
pub fn parse_redirect_request_line(line: &str, expected_state: &str) -> Result<String, KeryxError> {
    let target = line
        .split_whitespace()
        .nth(1)
        .filter(|t| t.starts_with('/'))
        .ok_or_else(|| KeryxError::YouTube("Ongeldige login-redirect ontvangen".to_string()))?;
    let parsed = url::Url::parse(&format!("http://127.0.0.1{target}"))
        .map_err(|_| KeryxError::YouTube("Ongeldige login-redirect URL".to_string()))?;
    let mut state = None;
    let mut code = None;
    let mut error = None;
    for (k, v) in parsed.query_pairs() {
        match k.as_ref() {
            "state" => state = Some(v.into_owned()),
            "code" => code = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            _ => {}
        }
    }
    if state.as_deref() != Some(expected_state) {
        return Err(KeryxError::YouTube(
            "Login geweigerd: `state` komt niet overeen (mogelijke CSRF)".to_string(),
        ));
    }
    if let Some(e) = error {
        return Err(KeryxError::AuthRequired(format!(
            "Google-login afgebroken: {e}"
        )));
    }
    code.filter(|c| !c.is_empty())
        .ok_or_else(|| KeryxError::YouTube("Login-redirect bevat geen code".to_string()))
}

fn wait_for_redirect(
    listener: &TcpListener,
    state: &str,
    timeout: Duration,
) -> Result<String, KeryxError> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + timeout;
    let poll = Duration::from_millis(LOGIN_POLL_INTERVAL_MS);
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                let mut reader = BufReader::new(stream.try_clone()?);
                let mut line = String::new();
                reader.read_line(&mut line)?;
                let result = parse_redirect_request_line(&line, state);
                let page = if result.is_ok() {
                    "Keryx is verbonden met YouTube. U kunt dit venster sluiten."
                } else {
                    "Keryx-login mislukt. Ga terug naar Keryx voor details."
                };
                let mut out = stream;
                let _ = write!(
                    out,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{page}",
                    page.len()
                );
                if line.contains("favicon") {
                    continue;
                }
                return result;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(KeryxError::AuthRequired(
                        "geen login-antwoord van de browser binnen de tijdslimiet".to_string(),
                    ));
                }
                std::thread::sleep(poll);
            }
            Err(e) => return Err(e.into()),
        }
    }
}

/// Runs the complete browser login and returns a google-auth credential ready for the keyring.
pub fn run_loopback_login(
    secrets: &OAuthClientSecrets,
    scopes: &[String],
    transport: &dyn HttpTransport,
    open_browser: &dyn Fn(&str) -> Result<(), KeryxError>,
    timeout: Duration,
    now: DateTime<Utc>,
) -> Result<StoredGoogleCredential, KeryxError> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let redirect_uri = format!("http://127.0.0.1:{}/", listener.local_addr()?.port());
    let verifier = random_url_token()?;
    let state = random_url_token()?;
    let url = build_authorize_url(
        secrets,
        &redirect_uri,
        scopes,
        &state,
        &pkce_challenge(&verifier),
    );
    open_browser(&url)?;
    let code = wait_for_redirect(&listener, &state, timeout)?;
    let req = HttpRequest::post_form(
        secrets.token_uri.clone(),
        vec![
            ("grant_type".to_string(), "authorization_code".to_string()),
            ("code".to_string(), code),
            ("redirect_uri".to_string(), redirect_uri),
            ("client_id".to_string(), secrets.client_id.clone()),
            ("client_secret".to_string(), secrets.client_secret.clone()),
            ("code_verifier".to_string(), verifier),
        ],
    );
    let reply = parse_token_endpoint_reply(&transport.send(&req)?)?;
    let granted: Vec<String> = match reply.scope {
        Some(s) => s.split_whitespace().map(str::to_string).collect(),
        None => scopes.to_vec(),
    };
    let mut extra = serde_json::Map::new();
    extra.insert("universe_domain".to_string(), "googleapis.com".into());
    extra.insert("account".to_string(), "".into());
    Ok(StoredGoogleCredential {
        token: Some(reply.access_token),
        refresh_token: reply.refresh_token,
        token_uri: secrets.token_uri.clone(),
        client_id: secrets.client_id.clone(),
        client_secret: secrets.client_secret.clone(),
        scopes: granted,
        expiry: Some(StoredGoogleCredential::format_expiry(
            now + ChronoDuration::seconds(reply.expires_in),
        )),
        extra,
    })
}

/// Opens `url` in the default Windows browser without a shell.
pub fn open_system_browser(url: &str) -> Result<(), KeryxError> {
    std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .map(|_| ())
        .map_err(|e| KeryxError::YouTube(format!("Kon de browser niet openen: {e}")))
}
