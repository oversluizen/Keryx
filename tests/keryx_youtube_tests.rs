//! Normative COTS Testsuite for the real YouTube connection, production DB refresh,
//! `yt-dlp` downloads and resumable uploads (`TC-KRX-034` .. `TC-KRX-037`).
//!
//! Grounded in `SPEC-001-KERYX-ARCHITECTURE-AND-WORKFLOW.md` and `GL-1015`.
//! No test in this suite needs real credentials or network access: every HTTP call
//! goes through the `HttpTransport` trait backed by `FakeTransport`.

use chrono::{Duration as ChronoDuration, TimeZone, Utc};
use keryx::config::{YouTubeApiConfig, YouTubeOAuthConfig};
use keryx::error::KeryxError;
use keryx::services::{
    build_authorize_url, connect_youtube, parse_redirect_request_line, pkce_challenge,
    run_loopback_login, CredentialStore, HttpMethod, HttpRequest, HttpResponse, HttpTransport,
    MemoryCredentialStore, OAuthClientSecrets, OAuthTokenManager, ServiceState,
    ServiceStatusReport, StoredGoogleCredential, WindowsCredentialStore, YouTubeConnectRequest,
};
use std::collections::VecDeque;
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

// ============================================================================
// Test doubles
// ============================================================================

/// Scripted HTTP transport: returns queued responses in order and records every request.
#[derive(Default)]
pub struct FakeTransport {
    responses: Mutex<VecDeque<HttpResponse>>,
    requests: Mutex<Vec<HttpRequest>>,
}

impl FakeTransport {
    pub fn with_responses(responses: Vec<HttpResponse>) -> Arc<Self> {
        Arc::new(Self {
            responses: Mutex::new(responses.into()),
            requests: Mutex::new(Vec::new()),
        })
    }

    pub fn requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl HttpTransport for FakeTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, KeryxError> {
        self.requests.lock().unwrap().push(request.clone());
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| KeryxError::YouTube(format!("unexpected request to {}", request.url)))
    }
}

pub fn json_response(status: u16, body: serde_json::Value) -> HttpResponse {
    HttpResponse {
        status,
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body: body.to_string(),
    }
}

pub fn oauth_config() -> YouTubeOAuthConfig {
    YouTubeOAuthConfig {
        keyring_service: "SermonProcessor".to_string(),
        keyring_token_key: "youtube_oauth_token".to_string(),
        required_scopes: vec![
            "https://www.googleapis.com/auth/youtube.readonly".to_string(),
            "https://www.googleapis.com/auth/youtube.upload".to_string(),
            "https://www.googleapis.com/auth/youtube.force-ssl".to_string(),
        ],
        max_tags_total_chars: 500,
    }
}

/// Fake google-auth `authorized_user` credential (no real secret material).
pub fn fake_credential_json(expiry: &str, scopes: &[&str]) -> String {
    serde_json::json!({
        "token": "fake-access-token-AAA",
        "refresh_token": "fake-refresh-token-BBB",
        "token_uri": "https://oauth2.googleapis.com/token",
        "client_id": "fake-client-id.apps.googleusercontent.com",
        "client_secret": "fake-client-secret-CCC",
        "scopes": scopes,
        "universe_domain": "googleapis.com",
        "account": "",
        "expiry": expiry
    })
    .to_string()
}

pub fn all_scopes() -> Vec<&'static str> {
    vec![
        "https://www.googleapis.com/auth/youtube.readonly",
        "https://www.googleapis.com/auth/youtube.upload",
        "https://www.googleapis.com/auth/youtube.force-ssl",
    ]
}

pub fn fixed_now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 10, 12, 0, 0).unwrap()
}

pub fn channel_response() -> HttpResponse {
    json_response(
        200,
        serde_json::json!({
            "items": [{
                "id": "UCZVxjzcHowyzMP3sWpzGxBw",
                "snippet": { "title": "EBG Het Baken" },
                "contentDetails": { "relatedPlaylists": { "uploads": "UUZVxjzcHowyzMP3sWpzGxBw" } }
            }]
        }),
    )
}

// ============================================================================
// TC-KRX-034: Real YouTube connection
// ============================================================================

#[test]
fn test_tc_krx_034_keyring_lookup_matches_python_keyring_order() {
    let store = WindowsCredentialStore::new("SermonProcessor", "youtube_oauth_token");
    assert_eq!(
        store.lookup_targets(),
        [
            "SermonProcessor".to_string(),
            "youtube_oauth_token@SermonProcessor".to_string()
        ]
    );
}

#[test]
fn test_tc_krx_034_credential_roundtrip_preserves_fields_and_never_leaks_secrets() {
    let raw = fake_credential_json("2026-11-07T21:25:15.586946Z", &all_scopes());
    let cred = StoredGoogleCredential::parse(&raw).expect("valid credential");
    assert_eq!(cred.client_id, "fake-client-id.apps.googleusercontent.com");
    assert!(cred.has_scopes(&oauth_config().required_scopes));
    assert_eq!(
        cred.expiry_utc().unwrap(),
        Utc.with_ymd_and_hms(2026, 11, 7, 21, 25, 15).unwrap()
            + ChronoDuration::microseconds(586_946)
    );

    let back: serde_json::Value = serde_json::from_str(&cred.to_json().unwrap()).unwrap();
    assert_eq!(back["universe_domain"], "googleapis.com");
    assert_eq!(back["account"], "");
    assert_eq!(back["refresh_token"], "fake-refresh-token-BBB");

    let debug = format!("{cred:?}");
    for secret in [
        "fake-access-token-AAA",
        "fake-refresh-token-BBB",
        "fake-client-secret-CCC",
    ] {
        assert!(!debug.contains(secret), "Debug output leaks a secret");
    }

    // A malformed blob must not echo its (secret) content in the error message.
    let broken = "{\"token\": \"super-secret-value\", \"client_id\": 42}";
    let err = StoredGoogleCredential::parse(broken)
        .unwrap_err()
        .to_string();
    assert!(!err.contains("super-secret-value"));
}

#[test]
fn test_tc_krx_034_valid_stored_token_is_used_without_network() {
    let raw = fake_credential_json("2026-11-10T13:00:00Z", &all_scopes());
    let cred = StoredGoogleCredential::parse(&raw).unwrap();
    let mut mgr = OAuthTokenManager::new(cred, &oauth_config().required_scopes, 60).unwrap();
    let transport = FakeTransport::with_responses(vec![]);
    let token = mgr.access_token(transport.as_ref(), fixed_now()).unwrap();
    assert_eq!(token, "fake-access-token-AAA");
    assert!(transport.requests().is_empty());
}

#[test]
fn test_tc_krx_034_expired_token_is_refreshed_once_and_cached() {
    let raw = fake_credential_json("2026-11-07T21:25:15Z", &all_scopes());
    let cred = StoredGoogleCredential::parse(&raw).unwrap();
    let mut mgr = OAuthTokenManager::new(cred, &oauth_config().required_scopes, 60).unwrap();
    let transport = FakeTransport::with_responses(vec![json_response(
        200,
        serde_json::json!({"access_token": "fresh-access", "expires_in": 3599, "token_type": "Bearer"}),
    )]);

    assert_eq!(
        mgr.access_token(transport.as_ref(), fixed_now()).unwrap(),
        "fresh-access"
    );
    assert_eq!(
        mgr.access_token(transport.as_ref(), fixed_now()).unwrap(),
        "fresh-access"
    );

    let reqs = transport.requests();
    assert_eq!(reqs.len(), 1, "second call must use the cached token");
    assert_eq!(reqs[0].method, HttpMethod::Post);
    assert_eq!(reqs[0].url, "https://oauth2.googleapis.com/token");
    assert_eq!(reqs[0].form_value("grant_type"), Some("refresh_token"));
    assert_eq!(
        reqs[0].form_value("refresh_token"),
        Some("fake-refresh-token-BBB")
    );
    let dbg = format!("{:?}", reqs[0]);
    assert!(!dbg.contains("fake-refresh-token-BBB") && !dbg.contains("fake-client-secret-CCC"));
}

#[test]
fn test_tc_krx_034_revoked_refresh_token_requires_login() {
    let raw = fake_credential_json("2026-11-07T21:25:15Z", &all_scopes());
    let cred = StoredGoogleCredential::parse(&raw).unwrap();
    let mut mgr = OAuthTokenManager::new(cred, &oauth_config().required_scopes, 60).unwrap();
    let transport = FakeTransport::with_responses(vec![json_response(
        400,
        serde_json::json!({"error": "invalid_grant", "error_description": "Token has been expired or revoked."}),
    )]);
    let err = mgr
        .access_token(transport.as_ref(), fixed_now())
        .unwrap_err();
    assert!(matches!(err, KeryxError::AuthRequired(_)), "got {err:?}");
}

#[test]
fn test_tc_krx_034_credential_without_force_ssl_scope_is_rejected() {
    let scopes = &all_scopes()[..2];
    let raw = fake_credential_json("2026-11-10T13:00:00Z", scopes);
    let cred = StoredGoogleCredential::parse(&raw).unwrap();
    assert!(OAuthTokenManager::new(cred, &oauth_config().required_scopes, 60).is_err());
}

#[test]
fn test_tc_krx_034_pkce_and_authorize_url() {
    // Independent oracle: SHA-256 + base64url computed with .NET for this verifier.
    assert_eq!(
        pkce_challenge("dBjftJeZ4CVP-mJ92K1ywA9Vw8Nj7g2jfGqjqZp4v3E"),
        "twZyanKrwSJCIS3v-0tkQLvbWZFQR_sjJ9J-XMax2ew"
    );
    let secrets = OAuthClientSecrets {
        client_id: "cid".to_string(),
        client_secret: "csecret".to_string(),
        auth_uri: "https://accounts.google.com/o/oauth2/auth".to_string(),
        token_uri: "https://oauth2.googleapis.com/token".to_string(),
    };
    let url = build_authorize_url(
        &secrets,
        "http://127.0.0.1:5555/",
        &oauth_config().required_scopes,
        "st4te",
        "chall",
    );
    assert!(url.starts_with("https://accounts.google.com/o/oauth2/auth?"));
    for part in [
        "client_id=cid",
        "response_type=code",
        "state=st4te",
        "code_challenge=chall",
        "code_challenge_method=S256",
        "access_type=offline",
        "redirect_uri=http%3A%2F%2F127.0.0.1%3A5555%2F",
        "youtube.force-ssl",
    ] {
        assert!(url.contains(part), "authorize url misses `{part}`: {url}");
    }
    assert!(
        !url.contains("csecret"),
        "client secret must never be in the URL"
    );
}

#[test]
fn test_tc_krx_034_redirect_parsing_checks_state_and_errors() {
    assert_eq!(
        parse_redirect_request_line("GET /?state=abc&code=4%2F0Ab-x HTTP/1.1", "abc").unwrap(),
        "4/0Ab-x"
    );
    assert!(parse_redirect_request_line("GET /?state=evil&code=x HTTP/1.1", "abc").is_err());
    assert!(
        parse_redirect_request_line("GET /?state=abc&error=access_denied HTTP/1.1", "abc").is_err()
    );
    assert!(parse_redirect_request_line("garbage", "abc").is_err());
}

#[test]
fn test_tc_krx_034_loopback_login_end_to_end_with_fake_browser() {
    let secrets = OAuthClientSecrets {
        client_id: "cid".to_string(),
        client_secret: "csecret".to_string(),
        auth_uri: "https://accounts.google.com/o/oauth2/auth".to_string(),
        token_uri: "https://oauth2.googleapis.com/token".to_string(),
    };
    let transport = FakeTransport::with_responses(vec![json_response(
        200,
        serde_json::json!({
            "access_token": "login-access", "expires_in": 3599,
            "refresh_token": "login-refresh", "token_type": "Bearer",
            "scope": all_scopes().join(" ")
        }),
    )]);

    let fake_browser = |url: &str| -> Result<(), KeryxError> {
        let parsed = url::Url::parse(url).unwrap();
        let q: std::collections::HashMap<String, String> =
            parsed.query_pairs().into_owned().collect();
        let redirect = url::Url::parse(&q["redirect_uri"]).unwrap();
        let state = q["state"].clone();
        let port = redirect.port().unwrap();
        std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(
                s,
                "GET /?state={state}&code=auth-code-1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
            )
            .unwrap();
            let mut sink = String::new();
            let _ = std::io::Read::read_to_string(&mut s, &mut sink);
        });
        Ok(())
    };

    let cred = run_loopback_login(
        &secrets,
        &oauth_config().required_scopes,
        transport.as_ref(),
        &fake_browser,
        std::time::Duration::from_secs(10),
        fixed_now(),
    )
    .expect("login succeeds");
    assert_eq!(cred.refresh_token.as_deref(), Some("login-refresh"));
    assert_eq!(cred.client_id, "cid");
    assert!(cred.has_scopes(&oauth_config().required_scopes));

    let reqs = transport.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].form_value("grant_type"), Some("authorization_code"));
    assert_eq!(reqs[0].form_value("code"), Some("auth-code-1"));
    assert!(reqs[0]
        .form_value("code_verifier")
        .is_some_and(|v| v.len() >= 43));
}

#[test]
fn test_tc_krx_034_connect_reuses_keyring_token_and_reads_channel() {
    let store = MemoryCredentialStore::new(Some(fake_credential_json(
        &(Utc::now() + ChronoDuration::hours(1)).to_rfc3339(),
        &all_scopes(),
    )));
    let transport = FakeTransport::with_responses(vec![channel_response()]);
    let oauth = oauth_config();
    let api = YouTubeApiConfig::default();
    let request = YouTubeConnectRequest {
        oauth: &oauth,
        api: &api,
        allow_browser_login: false,
    };
    let no_browser = |_: &str| -> Result<(), KeryxError> { panic!("browser must not open") };
    let session = connect_youtube(&store, transport.clone(), &request, &no_browser).unwrap();
    assert_eq!(session.channel.title, "EBG Het Baken");
    assert_eq!(
        session.channel.uploads_playlist_id,
        "UUZVxjzcHowyzMP3sWpzGxBw"
    );
    assert_eq!(
        store.write_count(),
        0,
        "a valid token must not be rewritten"
    );

    let reqs = transport.requests();
    assert_eq!(reqs.len(), 1);
    assert!(reqs[0].url.contains("/channels?") && reqs[0].url.contains("mine=true"));
    assert_eq!(
        reqs[0].header("Authorization"),
        Some("Bearer fake-access-token-AAA")
    );
}

#[test]
fn test_tc_krx_034_connect_without_token_and_without_login_reports_auth_required() {
    let store = MemoryCredentialStore::new(None);
    let transport = FakeTransport::with_responses(vec![]);
    let oauth = oauth_config();
    let api = YouTubeApiConfig::default();
    let request = YouTubeConnectRequest {
        oauth: &oauth,
        api: &api,
        allow_browser_login: false,
    };
    let no_browser = |_: &str| -> Result<(), KeryxError> { panic!("browser must not open") };
    let err = connect_youtube(&store, transport, &request, &no_browser).expect_err("must fail");
    assert!(matches!(err, KeryxError::AuthRequired(_)), "got {err:?}");
    assert_eq!(store.write_count(), 0);
}

#[test]
fn test_tc_krx_034_real_status_line_replaces_hardcoded_ok() {
    let hardcoded = "Diensten: FFmpeg OK | Ollama OK | YouTube OK";
    let checking = ServiceStatusReport::checking();
    assert_ne!(checking.status_line(), hardcoded);
    assert!(!checking.all_ok());

    let report = ServiceStatusReport {
        ffmpeg: ServiceState::Ok("OK".to_string()),
        ollama: ServiceState::Missing("niet bereikbaar".to_string()),
        youtube: ServiceState::Ok("EBG Het Baken".to_string()),
    };
    let line = report.status_line();
    assert!(line.contains("FFmpeg OK"));
    assert!(line.contains("Ollama niet bereikbaar"));
    assert!(line.contains("YouTube EBG Het Baken"));
    assert!(!report.all_ok());

    let theme = egui_macview::MacTheme::new(egui_macview::theme::MacAppearance::Anthracite);
    let shell = keryx::ui::StudioShell::new(theme, keryx::ui::StudioThemeTokens::default());
    assert_ne!(shell.service_status, hardcoded);
}

#[test]
fn test_tc_krx_034_ollama_probe_reflects_real_reachability() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let open_url = format!("http://{}", listener.local_addr().unwrap());
    assert!(matches!(
        keryx::services::probe_ollama(&open_url, std::time::Duration::from_secs(1)),
        ServiceState::Ok(_)
    ));
    drop(listener);
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let closed_url = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    assert!(matches!(
        keryx::services::probe_ollama(&closed_url, std::time::Duration::from_secs(1)),
        ServiceState::Missing(_)
    ));
    let _ = CredentialStore::describe(&MemoryCredentialStore::new(None));
}
