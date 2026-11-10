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
    build_authorize_url, connect_youtube, parse_redirect_request_line, parse_remote_video,
    pkce_challenge, run_loopback_login, CredentialStore, DownloadEvent, HttpMethod, HttpRequest,
    HttpResponse, HttpTransport, MemoryCredentialStore, OAuthClientSecrets, OAuthTokenManager,
    RemoteVideo, ServiceState, ServiceStatusReport, StoredGoogleCredential, WindowsCredentialStore,
    YouTubeConnectRequest, YtDlpDownloader,
};
use keryx::services::{
    HttpBody, UploadMetadata, YouTubeClient, YouTubeServiceTrait, YouTubeSession,
};
use keryx::storage::ProductionDbWriter;
use keryx::ui::youtube_publish::{PublishAction, PublishRequest};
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

// ============================================================================
// TC-KRX-035: Production DB refresh from YouTube (backup first, additive writes)
// ============================================================================

/// Production v2 schema (verbatim subset of `D:\SermonProcessor\db\sermons.db`).
const PRODUCTION_V2_SCHEMA: &str = "
CREATE TABLE videos (
    video_id        TEXT PRIMARY KEY,
    title           TEXT NOT NULL,
    published_at    DATETIME,
    channel_id      TEXT,
    thumbnail_url   TEXT,
    status          TEXT NOT NULL DEFAULT 'pending',
    video_type      TEXT NOT NULL DEFAULT 'uploaded',
    priority        TEXT NOT NULL DEFAULT 'track_b',
    local_raw_path  TEXT,
    last_error      TEXT,
    created_at      DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at      DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE sermons (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    video_id            TEXT NOT NULL UNIQUE REFERENCES videos(video_id),
    speaker_name        TEXT,
    theme               TEXT,
    summary             TEXT,
    start_seconds       INTEGER,
    end_seconds         INTEGER,
    transcript_raw_path TEXT,
    transcript_final_path TEXT,
    clipped_video_path  TEXT,
    podcast_path        TEXT,
    youtube_upload_id   TEXT,
    created_at          DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at          DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE quota_log (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    logged_at  DATETIME DEFAULT CURRENT_TIMESTAMP,
    operation  TEXT NOT NULL,
    units_used INTEGER NOT NULL,
    video_id   TEXT REFERENCES videos(video_id)
);
CREATE TRIGGER videos_updated_at AFTER UPDATE ON videos
BEGIN
    UPDATE videos SET updated_at = CURRENT_TIMESTAMP WHERE video_id = NEW.video_id;
END;
";

pub fn create_production_like_db(dir: &std::path::Path) -> std::path::PathBuf {
    let db = dir.join("sermons.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.execute_batch(PRODUCTION_V2_SCHEMA).unwrap();
    conn.execute_batch(
        "PRAGMA user_version = 2;
         INSERT INTO videos (video_id, title, published_at, channel_id, thumbnail_url, status, local_raw_path)
         VALUES ('OLD1', 'Livestream Zondag 1 November 2026', '2026-11-01T11:30:47Z',
                 'UCZVxjzcHowyzMP3sWpzGxBw', '', 'uploaded', 'E:\\SermonProcessor\\Temp\\Downloads\\OLD1.mp4');
         INSERT INTO videos (video_id, title, published_at, channel_id, thumbnail_url)
         VALUES ('OLD2', 'Oude titel', '2026-10-25T11:16:29Z', 'UCZVxjzcHowyzMP3sWpzGxBw',
                 'https://i.ytimg.com/vi/OLD2/maxresdefault.jpg');
         INSERT INTO sermons (video_id, youtube_upload_id) VALUES ('OLD1', 'OWNUPLOAD');
         INSERT INTO quota_log (operation, units_used, video_id) VALUES ('upload_video', 1600, 'OLD1');",
    )
    .unwrap();
    // Keep the connection open while the test continues? No: close so the WAL is checkpoint-able.
    drop(conn);
    db
}

pub fn remote(id: &str, title: &str, live: &str) -> RemoteVideo {
    RemoteVideo {
        video_id: id.to_string(),
        title: title.to_string(),
        published_at: "2026-11-08T11:00:00Z".to_string(),
        channel_id: "UCZVxjzcHowyzMP3sWpzGxBw".to_string(),
        thumbnail_url: format!("https://i.ytimg.com/vi/{id}/maxresdefault.jpg"),
        live_broadcast_content: live.to_string(),
        privacy_status: "public".to_string(),
        actual_start_time: None,
        actual_end_time: None,
        duration_iso: "PT1H20M".to_string(),
    }
}

pub fn remote_dated(id: &str, title: &str, published_at: &str) -> RemoteVideo {
    RemoteVideo {
        published_at: published_at.to_string(),
        ..remote(id, title, "none")
    }
}

fn schema_sql(db: &std::path::Path) -> Vec<String> {
    let conn = rusqlite::Connection::open(db).unwrap();
    let mut st = conn
        .prepare("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name")
        .unwrap();
    st.query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .flatten()
        .collect()
}

#[test]
fn test_tc_krx_035_parse_remote_video_from_videos_list_item() {
    let item = serde_json::json!({
        "id": "NEWVID01",
        "snippet": {
            "publishedAt": "2026-11-08T11:02:03Z",
            "channelId": "UCZVxjzcHowyzMP3sWpzGxBw",
            "title": "Livestream Zondag 8 November 2026",
            "liveBroadcastContent": "none",
            "thumbnails": {
                "default": {"url": "https://i.ytimg.com/vi/NEWVID01/default.jpg"},
                "high": {"url": "https://i.ytimg.com/vi/NEWVID01/hqdefault.jpg"},
                "maxres": {"url": "https://i.ytimg.com/vi/NEWVID01/maxresdefault.jpg"}
            }
        },
        "status": {"privacyStatus": "unlisted"}
    });
    let v = parse_remote_video(&item).unwrap();
    assert_eq!(v.video_id, "NEWVID01");
    assert_eq!(v.published_at, "2026-11-08T11:02:03Z");
    assert_eq!(
        v.thumbnail_url,
        "https://i.ytimg.com/vi/NEWVID01/maxresdefault.jpg"
    );
    assert_eq!(v.live_broadcast_content, "none");
    assert_eq!(v.privacy_status, "unlisted");
    assert_eq!(v.effective_published_at(), "2026-11-08T11:02:03Z");
    assert!(parse_remote_video(&serde_json::json!({"snippet": {}})).is_none());

    // Livestreams: the old SermonProcessor stores max(publishedAt, actualEndTime).
    let mut live = item.clone();
    live["snippet"]["publishedAt"] = serde_json::json!("2026-09-03T09:46:11Z");
    live["liveStreamingDetails"] = serde_json::json!({
        "actualStartTime": "2026-11-01T09:30:16Z", "actualEndTime": "2026-11-01T11:30:47Z"
    });
    live["contentDetails"] = serde_json::json!({"duration": "PT2H0M31S"});
    let lv = parse_remote_video(&live).unwrap();
    assert_eq!(lv.effective_published_at(), "2026-11-01T11:30:47Z");
    assert_eq!(lv.duration_iso, "PT2H0M31S");
    let mut late_publish = live.clone();
    late_publish["snippet"]["publishedAt"] = serde_json::json!("2026-11-03T08:00:00Z");
    assert_eq!(
        parse_remote_video(&late_publish)
            .unwrap()
            .effective_published_at(),
        "2026-11-03T08:00:00Z"
    );
}

#[test]
fn test_tc_krx_035_fetch_uploads_pages_and_batches_cheaply() {
    let store = MemoryCredentialStore::new(Some(fake_credential_json(
        &(Utc::now() + ChronoDuration::hours(1)).to_rfc3339(),
        &all_scopes(),
    )));
    let page = |ids: &[&str], next: Option<&str>| {
        let items: Vec<_> = ids
            .iter()
            .map(|id| serde_json::json!({"contentDetails": {"videoId": id}}))
            .collect();
        let mut body = serde_json::json!({ "items": items });
        if let Some(n) = next {
            body["nextPageToken"] = serde_json::json!(n);
        }
        json_response(200, body)
    };
    let details = |ids: &[&str]| {
        let items: Vec<_> = ids
            .iter()
            .map(|id| {
                serde_json::json!({
                    "id": id,
                    "snippet": {"publishedAt": "2026-11-08T11:00:00Z", "channelId": "UCZVxjzcHowyzMP3sWpzGxBw",
                                "title": format!("Video {id}"), "liveBroadcastContent": "none", "thumbnails": {}},
                    "status": {"privacyStatus": "public"}
                })
            })
            .collect();
        json_response(200, serde_json::json!({ "items": items }))
    };
    let transport = FakeTransport::with_responses(vec![
        channel_response(),
        page(&["A", "B"], Some("PAGE2")),
        page(&["C", "A"], None),
        details(&["A", "B", "C"]),
    ]);
    let oauth = oauth_config();
    let api_cfg = YouTubeApiConfig::default();
    let request = YouTubeConnectRequest {
        oauth: &oauth,
        api: &api_cfg,
        allow_browser_login: false,
    };
    let no_browser = |_: &str| -> Result<(), KeryxError> { panic!("no browser") };
    let session = connect_youtube(&store, transport.clone(), &request, &no_browser).unwrap();
    let listing = session.api.fetch_channel_uploads(&session.channel).unwrap();
    assert_eq!(
        listing
            .videos
            .iter()
            .map(|v| v.video_id.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "B", "C"]
    );
    assert_eq!(listing.quota_units, 3, "2 playlist pages + 1 videos.list");

    let reqs = transport.requests();
    assert!(reqs[1].url.contains("/playlistItems?"));
    assert!(reqs[1].url.contains("playlistId=UUZVxjzcHowyzMP3sWpzGxBw"));
    assert!(reqs[1].url.contains("maxResults=50"));
    assert!(reqs[2].url.contains("pageToken=PAGE2"));
    assert!(reqs[3].url.contains("/videos?") && reqs[3].url.contains("id=A%2CB%2CC"));
}

#[test]
fn test_tc_krx_035_sync_backs_up_first_and_writes_additively() {
    let tmp = tempfile::tempdir().unwrap();
    let db = create_production_like_db(tmp.path());
    let backup_dir = tmp.path().join("backups");
    let schema_before = schema_sql(&db);
    // Simulate the old SermonProcessor holding the DB open with un-checkpointed WAL frames.
    let holder = rusqlite::Connection::open(&db).unwrap();
    holder
        .execute(
            "INSERT INTO quota_log (operation, units_used) VALUES ('other_app', 0)",
            [],
        )
        .unwrap();
    assert!(tmp.path().join("sermons.db-wal").exists());

    let mut writer = ProductionDbWriter::new(&db, &backup_dir, 5000);
    assert!(
        writer.backup().is_none(),
        "no backup before the first write"
    );
    let report = writer
        .sync_remote_videos(
            &[
                remote("NEW1", "Livestream Zondag 8 November 2026", "none"),
                remote("OLD1", "Livestream Zondag 1 November 2026", "none"),
                remote("OLD2", "Nieuwe titel", "none"),
                remote("UPCOMING", "Livestream Zondag 15 November 2026", "upcoming"),
                remote("OWNUPLOAD", "Preek 1 November 2026", "none"),
                remote_dated("OLDMISS", "Openbaring 17", "2024-09-08T10:00:00Z"),
            ],
            Some(("list_videos", 3)),
        )
        .unwrap();

    // (a) Backup exists, verified, before the write.
    let backup = writer.backup().expect("backup made").clone();
    assert!(!backup.files.is_empty());
    for f in &backup.files {
        assert!(f.exists(), "backup file {} missing", f.display());
        assert!(f.starts_with(&backup_dir));
    }
    assert!(backup
        .files
        .iter()
        .any(|f| f.to_string_lossy().ends_with(".db")));
    assert!(
        backup
            .files
            .iter()
            .any(|f| f.to_string_lossy().ends_with(".db-wal")),
        "the -wal file must be backed up together with the database"
    );
    drop(holder);
    // The backup is a usable pre-write snapshot.
    let backup_db = backup
        .files
        .iter()
        .find(|f| f.to_string_lossy().ends_with(".db"))
        .unwrap();
    let snap = rusqlite::Connection::open(backup_db).unwrap();
    let (snap_videos, snap_other): (i64, i64) = snap
        .query_row(
            "SELECT (SELECT count(*) FROM videos), (SELECT count(*) FROM quota_log WHERE operation='other_app')",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        (snap_videos, snap_other),
        (2, 1),
        "backup holds the pre-write state incl. WAL frames"
    );
    drop(snap);

    assert_eq!(report.inserted, 1);
    assert_eq!(
        report.updated, 2,
        "OLD1 gets its empty thumbnail filled, OLD2 a new title"
    );
    assert_eq!(report.unchanged, 0);
    assert_eq!(report.skipped_not_finished, 1);
    assert_eq!(report.skipped_own_uploads, 1);
    assert_eq!(
        report.skipped_older_than_catalog, 1,
        "unknown videos older than the tracked window stay out"
    );

    let conn = rusqlite::Connection::open(&db).unwrap();
    let (status, vtype, prio): (String, String, String) = conn
        .query_row(
            "SELECT status, video_type, priority FROM videos WHERE video_id='NEW1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (status.as_str(), vtype.as_str(), prio.as_str()),
        ("pending", "uploaded", "track_b")
    );
    // Pipeline-owned columns of existing rows are untouched.
    let (s1, raw1): (String, String) = conn
        .query_row(
            "SELECT status, local_raw_path FROM videos WHERE video_id='OLD1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(s1, "uploaded");
    assert!(raw1.ends_with("OLD1.mp4"));
    // Existing non-empty thumbnail is not overwritten, an empty one is filled.
    let thumb_old1: String = conn
        .query_row(
            "SELECT thumbnail_url FROM videos WHERE video_id='OLD1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(thumb_old1.ends_with("OLD1/maxresdefault.jpg"));
    let title2: String = conn
        .query_row("SELECT title FROM videos WHERE video_id='OLD2'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(title2, "Nieuwe titel");
    let missing: i64 = conn
        .query_row(
            "SELECT count(*) FROM videos WHERE video_id IN ('UPCOMING','OWNUPLOAD')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(missing, 0);
    let quota: (i64, i64) = conn
        .query_row(
            "SELECT count(*), sum(units_used) FROM quota_log WHERE operation='list_videos'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(quota, (1, 3));
    let total: i64 = conn
        .query_row("SELECT count(*) FROM videos", [], |r| r.get(0))
        .unwrap();
    assert_eq!(total, 3, "never deletes rows");
    drop(conn);

    // (c) No schema change at all.
    assert_eq!(schema_sql(&db), schema_before);

    // Exactly one backup per writer session.
    writer
        .sync_remote_videos(&[remote("NEW2", "x", "none")], None)
        .unwrap();
    assert_eq!(writer.backup().unwrap(), &backup);
    let db_backups = std::fs::read_dir(&backup_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "db"))
        .count();
    assert_eq!(db_backups, 1);
}

#[test]
fn test_tc_krx_035_writer_refuses_without_backup_or_with_foreign_schema() {
    let tmp = tempfile::tempdir().unwrap();
    // Missing database: never created.
    let ghost = tmp.path().join("missing.db");
    let mut writer = ProductionDbWriter::new(&ghost, &tmp.path().join("b"), 5000);
    assert!(writer
        .sync_remote_videos(&[remote("X", "x", "none")], None)
        .is_err());
    assert!(!ghost.exists(), "the writer must never create a database");

    // Backup folder cannot be created (a file is in the way): no write happens.
    let db = create_production_like_db(tmp.path());
    let blocker = tmp.path().join("blocked");
    std::fs::write(&blocker, b"not a dir").unwrap();
    let mut writer = ProductionDbWriter::new(&db, &blocker, 5000);
    assert!(writer
        .sync_remote_videos(&[remote("NEWX", "x", "none")], None)
        .is_err());
    let conn = rusqlite::Connection::open(&db).unwrap();
    let n: i64 = conn
        .query_row(
            "SELECT count(*) FROM videos WHERE video_id='NEWX'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 0);
    drop(conn);

    // Foreign (v3) schema: refuse instead of migrating.
    let other = tmp.path().join("v3.db");
    let repo = keryx::storage::KeryxRepository::open(&other).unwrap();
    repo.migrate().unwrap();
    drop(repo);
    let before = schema_sql(&other);
    let mut writer = ProductionDbWriter::new(&other, &tmp.path().join("b3"), 5000);
    let err = writer
        .sync_remote_videos(&[remote("Y", "y", "none")], None)
        .unwrap_err();
    assert!(err.to_string().contains("schema"), "got {err}");
    assert_eq!(schema_sql(&other), before);
}

#[test]
fn test_tc_krx_035_catalog_merge_keeps_session_edits() {
    let theme = egui_macview::MacTheme::new(egui_macview::theme::MacAppearance::Anthracite);
    let mut shell = keryx::ui::StudioShell::new(theme, keryx::ui::StudioThemeTokens::default());
    let step = &mut shell.step_ingest;
    let before = step.catalog.len();
    assert!(before >= 2, "seeded catalog expected");
    let edited_id = step.catalog[1].video_id.clone();
    step.catalog[1].in_point_sec = 123.0;

    let mut fresh_existing = step.catalog[1].clone();
    fresh_existing.in_point_sec = 0.0;
    fresh_existing.title = "Titel vanaf YouTube".to_string();
    let mut brand_new = step.catalog[0].clone();
    brand_new.video_id = "NEWVID01".to_string();

    let added = step.merge_refreshed_catalog(vec![brand_new, fresh_existing]);
    assert_eq!(added, 1);
    assert_eq!(step.catalog.len(), before + 1, "nothing is dropped");
    assert_eq!(step.catalog[0].video_id, "NEWVID01");
    assert_eq!(step.catalog[1].video_id, edited_id);
    assert_eq!(step.catalog[1].in_point_sec, 123.0, "session edit kept");
    assert_eq!(step.catalog[1].title, "Titel vanaf YouTube");
}

// ============================================================================
// TC-KRX-036: yt-dlp download with progress, off the UI thread
// ============================================================================

#[test]
fn test_tc_krx_036_yt_dlp_args_are_typed_and_never_overwrite() {
    let dl = YtDlpDownloader::new("yt-dlp", "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/b");
    let out = std::path::Path::new("E:/SermonProcessor/Temp/Downloads");
    let args = dl.build_args("vb7_vxjVwnc", out);
    for flag in [
        "--newline",
        "--no-overwrites",
        "--no-playlist",
        "--merge-output-format",
    ] {
        assert!(args.iter().any(|a| a == flag), "missing {flag}");
    }
    assert!(!args.iter().any(|a| a.contains("force-overwrites")));
    let fmt_pos = args.iter().position(|a| a == "-f").unwrap();
    assert_eq!(args[fmt_pos + 1], "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/b");
    let o_pos = args.iter().position(|a| a == "-o").unwrap();
    assert!(args[o_pos + 1].ends_with("vb7_vxjVwnc.%(ext)s"));
    assert!(args
        .iter()
        .any(|a| a.starts_with("download:KERYX-PROGRESS ")));
    assert_eq!(
        args.last().unwrap(),
        "https://www.youtube.com/watch?v=vb7_vxjVwnc"
    );
    assert_eq!(
        YtDlpDownloader::target_path(out, "vb7_vxjVwnc"),
        out.join("vb7_vxjVwnc.mp4")
    );
    for bad in ["", "abc;rm -rf", "../etc", "a b"] {
        assert!(YtDlpDownloader::validate_video_id(bad).is_err(), "{bad:?}");
    }
    assert!(YtDlpDownloader::validate_video_id("-Ab_12").is_ok());
}

#[test]
fn test_tc_krx_036_progress_line_parsing() {
    let p = |line: &str| YtDlpDownloader::parse_line(line);
    assert_eq!(
        p("KERYX-PROGRESS 1048576 4194304 NA"),
        Some(DownloadEvent::Progress {
            fraction: Some(0.25),
            downloaded_bytes: 1_048_576
        })
    );
    assert_eq!(
        p("KERYX-PROGRESS 500 NA 1000"),
        Some(DownloadEvent::Progress {
            fraction: Some(0.5),
            downloaded_bytes: 500
        })
    );
    assert_eq!(
        p("KERYX-PROGRESS 500 NA NA"),
        Some(DownloadEvent::Progress {
            fraction: None,
            downloaded_bytes: 500
        })
    );
    assert_eq!(
        p("[download] Destination: x.mp4"),
        Some(DownloadEvent::Log(
            "[download] Destination: x.mp4".to_string()
        ))
    );
    assert_eq!(p("   "), None);
}

#[test]
fn test_tc_krx_036_existing_file_is_kept_and_not_redownloaded() {
    let tmp = tempfile::tempdir().unwrap();
    let existing = tmp.path().join("KEEPME00001.mp4");
    std::fs::write(&existing, b"original media").unwrap();
    // A binary that cannot exist: if Keryx tried to run it, the call would fail.
    let dl = YtDlpDownloader::new("keryx-no-such-yt-dlp-binary", "b");
    let mut events = Vec::new();
    let got = dl
        .download("KEEPME00001", tmp.path(), &mut |e| events.push(e))
        .unwrap();
    assert_eq!(got, existing);
    assert_eq!(std::fs::read(&existing).unwrap(), b"original media");
    assert!(events.is_empty());
}

/// Writes a fake `yt-dlp` batch script that prints progress and creates the output file.
fn fake_yt_dlp(dir: &std::path::Path, exit_code: i32, out_file: &std::path::Path) -> String {
    let script = dir.join(format!("fake-yt-dlp-{exit_code}.cmd"));
    let body = if exit_code == 0 {
        format!(
            "@echo off\r\necho [youtube] fake start\r\necho KERYX-PROGRESS 0 1000 NA\r\necho KERYX-PROGRESS 500 1000 NA\r\necho KERYX-PROGRESS 1000 1000 NA\r\necho fake-mp4> \"{}\"\r\nexit /b 0\r\n",
            out_file.display()
        )
    } else {
        "@echo off\r\necho KERYX-PROGRESS 10 1000 NA\r\necho ERROR: [youtube] Private video. Sign in 1>&2\r\nexit /b 1\r\n"
            .to_string()
    };
    std::fs::write(&script, body).unwrap();
    script.to_string_lossy().to_string()
}

#[test]
fn test_tc_krx_036_download_reports_progress_and_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let out_dir = tmp.path().join("Downloads");
    std::fs::create_dir_all(&out_dir).unwrap();
    let target = YtDlpDownloader::target_path(&out_dir, "FAKEVID0001");

    let ok_bin = fake_yt_dlp(tmp.path(), 0, &target);
    let mut fractions = Vec::new();
    let got = YtDlpDownloader::new(&ok_bin, "b")
        .download("FAKEVID0001", &out_dir, &mut |e| {
            if let DownloadEvent::Progress {
                fraction: Some(f), ..
            } = e
            {
                fractions.push(f);
            }
        })
        .expect("fake download succeeds");
    assert_eq!(got, target);
    assert!(target.exists());
    assert_eq!(fractions, vec![0.0, 0.5, 1.0]);

    let fail_bin = fake_yt_dlp(tmp.path(), 1, &target);
    let err = YtDlpDownloader::new(&fail_bin, "b")
        .download("FAKEVID0002", &out_dir, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(err.contains("Private video"), "stderr tail expected: {err}");
    assert!(!YtDlpDownloader::target_path(&out_dir, "FAKEVID0002").exists());
}

#[test]
fn test_tc_krx_036_hub_download_runs_off_thread_and_records_empty_raw_path_only() {
    let tmp = tempfile::tempdir().unwrap();
    let db = create_production_like_db(tmp.path());
    {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute(
            "INSERT INTO videos (video_id, title, published_at) VALUES ('FAKEVID0003', 'x', '2026-11-08T10:00:00Z')",
            [],
        )
        .unwrap();
    }
    let out_dir = tmp.path().join("Downloads");
    let target = YtDlpDownloader::target_path(&out_dir, "FAKEVID0003");
    std::fs::create_dir_all(&out_dir).unwrap();
    let bin = fake_yt_dlp(tmp.path(), 0, &target);

    let mut config = keryx::config::KeryxConfig::load_from_path(std::path::Path::new(
        "config/keryx_config.json",
    ))
    .unwrap();
    config.paths.database_path = db.to_string_lossy().to_string();
    config.paths.temp_downloads_dir = out_dir.to_string_lossy().to_string();
    config.production_db.backup_dir =
        Some(tmp.path().join("backups").to_string_lossy().to_string());
    config.youtube_api.yt_dlp_binary = bin;

    let mut hub = keryx::ui::YouTubeHub::new();
    hub.config = Some(config);
    hub.download_video("FAKEVID0003");
    assert!(
        hub.jobs.downloading.is_some(),
        "download runs in the background"
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while hub.jobs.downloading.is_some() && std::time::Instant::now() < deadline {
        hub.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(hub.jobs.downloading.is_none(), "download finished");
    let (vid, path) = hub.jobs.finished_download.clone().expect("finished");
    assert_eq!(vid, "FAKEVID0003");
    assert_eq!(path, target);
    assert_eq!(hub.jobs.download_fraction, Some(1.0));

    let conn = rusqlite::Connection::open(&db).unwrap();
    let raw: String = conn
        .query_row(
            "SELECT local_raw_path FROM videos WHERE video_id='FAKEVID0003'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(std::path::PathBuf::from(raw), target);
    let old1: String = conn
        .query_row(
            "SELECT local_raw_path FROM videos WHERE video_id='OLD1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(old1.ends_with("OLD1.mp4"), "existing raw paths untouched");
    assert!(
        tmp.path().join("backups").exists(),
        "backup before the DB write"
    );
}

// ============================================================================
// TC-KRX-037: Real resumable videos.insert / videos.update, private by default, Gate 2 only
// ============================================================================

fn connected_session(responses: Vec<HttpResponse>) -> (Arc<FakeTransport>, YouTubeSession) {
    let store = MemoryCredentialStore::new(Some(fake_credential_json(
        &(Utc::now() + ChronoDuration::hours(1)).to_rfc3339(),
        &all_scopes(),
    )));
    let mut all = vec![channel_response()];
    all.extend(responses);
    let transport = FakeTransport::with_responses(all);
    let oauth = oauth_config();
    let api_cfg = YouTubeApiConfig::default();
    let request = YouTubeConnectRequest {
        oauth: &oauth,
        api: &api_cfg,
        allow_browser_login: false,
    };
    let no_browser = |_: &str| -> Result<(), KeryxError> { panic!("no browser") };
    let session = connect_youtube(&store, transport.clone(), &request, &no_browser).unwrap();
    (transport, session)
}

fn upload_meta(privacy: &str) -> UploadMetadata {
    UploadMetadata {
        title: "Preek Zondag 8 November 2026".to_string(),
        description: "Beschrijving\n\nFooter".to_string(),
        tags: vec!["preek".to_string()],
        category_id: "29".to_string(),
        privacy_status: privacy.to_string(),
    }
}

fn with_headers(mut resp: HttpResponse, headers: &[(&str, &str)]) -> HttpResponse {
    for (k, v) in headers {
        resp.headers.push((k.to_string(), v.to_string()));
    }
    resp
}

#[test]
fn test_tc_krx_037_privacy_defaults_to_private_and_public_needs_explicit_config() {
    let cfg = YouTubeApiConfig::default();
    assert_eq!(cfg.upload_privacy_status, "private");
    assert_eq!(cfg.resolve_upload_privacy("PRIVATE").unwrap(), "private");
    assert!(cfg.resolve_upload_privacy("public").is_err());
    assert!(cfg.resolve_upload_privacy("unlisted").is_err());
    assert!(cfg.resolve_upload_privacy("bogus").is_err());
    let explicit = YouTubeApiConfig {
        upload_privacy_status: "public".to_string(),
        ..YouTubeApiConfig::default()
    };
    assert_eq!(explicit.resolve_upload_privacy("public").unwrap(), "public");
    assert!(explicit.resolve_upload_privacy("unlisted").is_err());

    let shipped = keryx::config::KeryxConfig::load_from_path(std::path::Path::new(
        "config/keryx_config.json",
    ))
    .unwrap();
    assert_eq!(shipped.youtube_api.upload_privacy_status, "private");
    let profile = keryx::config::ChurchProfile::load_from_path(std::path::Path::new(
        "config/church_profile.json",
    ))
    .unwrap();
    assert_eq!(profile.default_privacy_status, "private");
}

#[test]
fn test_tc_krx_037_resumable_upload_happy_path_is_private() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("ABC_sermon.mp4");
    std::fs::write(&file, b"0123456789").unwrap();
    let (transport, session) = connected_session(vec![
        with_headers(
            json_response(200, serde_json::json!({})),
            &[("location", "https://upload.example/session-1")],
        ),
        json_response(200, serde_json::json!({"id": "NEWUPLOAD01"})),
    ]);
    let id = session
        .api
        .upload_video_resumable(&file, &upload_meta("private"))
        .unwrap();
    assert_eq!(id, "NEWUPLOAD01");
    let reqs = transport.requests();
    let init = &reqs[1];
    assert_eq!(init.method, HttpMethod::Post);
    assert!(init
        .url
        .contains("/upload/youtube/v3/videos?uploadType=resumable"));
    assert!(init.url.contains("part=snippet,status"));
    assert_eq!(init.header("X-Upload-Content-Length"), Some("10"));
    match &init.body {
        HttpBody::Json(v) => {
            assert_eq!(v["status"]["privacyStatus"], "private");
            assert_eq!(v["snippet"]["categoryId"], "29");
        }
        other => panic!("expected JSON init body, got {other:?}"),
    }
    let put = &reqs[2];
    assert_eq!(put.method, HttpMethod::Put);
    assert_eq!(put.url, "https://upload.example/session-1");
    assert_eq!(put.header("Content-Range"), Some("bytes 0-9/10"));
    assert!(matches!(
        put.body,
        HttpBody::FileRange {
            offset: 0,
            length: 10,
            ..
        }
    ));
}

#[test]
fn test_tc_krx_037_interrupted_upload_resumes_from_server_offset() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("ABC_sermon.mp4");
    std::fs::write(&file, b"0123456789").unwrap();
    let (transport, session) = connected_session(vec![
        with_headers(
            json_response(200, serde_json::json!({})),
            &[("location", "https://upload.example/session-2")],
        ),
        json_response(503, serde_json::json!({"error": {"message": "backend"}})),
        with_headers(
            json_response(308, serde_json::json!({})),
            &[("range", "bytes=0-4")],
        ),
        json_response(201, serde_json::json!({"id": "RESUMED0001"})),
    ]);
    let id = session
        .api
        .upload_video_resumable(&file, &upload_meta("private"))
        .unwrap();
    assert_eq!(id, "RESUMED0001");
    let reqs = transport.requests();
    assert_eq!(reqs[3].header("Content-Range"), Some("bytes */10"));
    assert_eq!(reqs[4].header("Content-Range"), Some("bytes 5-9/10"));
    assert!(matches!(
        reqs[4].body,
        HttpBody::FileRange {
            offset: 5,
            length: 5,
            ..
        }
    ));
}

#[test]
fn test_tc_krx_037_public_upload_is_refused_before_any_request() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("ABC_sermon.mp4");
    std::fs::write(&file, b"0123456789").unwrap();
    let (transport, session) = connected_session(vec![]);
    let session = Arc::new(session);
    let err = session
        .api
        .upload_video_resumable(&file, &upload_meta("public"))
        .unwrap_err();
    assert!(err.to_string().contains("geweigerd"), "got {err}");
    assert_eq!(transport.requests().len(), 1, "only the channel check ran");

    let client = YouTubeClient::with_session(oauth_config(), session.clone(), "29").unwrap();
    assert!(client.insert_video(&file, "t", "d", &[], "public").is_err());
    assert!(client.update_video_description("  ", "d").is_err());
    assert_eq!(transport.requests().len(), 1);

    let src = std::fs::read_to_string("src/services/youtube_client.rs").unwrap();
    assert!(
        !src.contains("mock_video_id"),
        "the fake upload id must be gone"
    );
}

#[test]
fn test_tc_krx_037_update_description_preserves_snippet_fields() {
    let (transport, session) = connected_session(vec![
        json_response(
            200,
            serde_json::json!({"items": [{"id": "VID", "snippet": {
                "title": "Titel", "categoryId": "29", "tags": ["a", "b"], "description": "oud",
                "defaultLanguage": "nl", "publishedAt": "2026-11-01T11:30:47Z", "channelId": "UC", "thumbnails": {}
            }}]}),
        ),
        json_response(200, serde_json::json!({"id": "VID"})),
    ]);
    session
        .api
        .update_video_description("VID", "nieuwe beschrijving")
        .unwrap();
    let reqs = transport.requests();
    assert!(reqs[1].url.contains("/videos?") && reqs[1].url.contains("id=VID"));
    let put = &reqs[2];
    assert_eq!(put.method, HttpMethod::Put);
    assert!(put.url.contains("/videos?part=snippet"));
    match &put.body {
        HttpBody::Json(v) => {
            assert_eq!(v["id"], "VID");
            assert_eq!(v["snippet"]["description"], "nieuwe beschrijving");
            assert_eq!(v["snippet"]["title"], "Titel");
            assert_eq!(v["snippet"]["categoryId"], "29");
            assert_eq!(v["snippet"]["tags"], serde_json::json!(["a", "b"]));
            assert_eq!(v["snippet"]["defaultLanguage"], "nl");
            assert!(v["snippet"].get("publishedAt").is_none());
            assert!(v["snippet"].get("thumbnails").is_none());
        }
        other => panic!("expected JSON body, got {other:?}"),
    }
}

#[test]
fn test_tc_krx_037_publish_actions_require_gate2_approval() {
    let theme = egui_macview::MacTheme::new(egui_macview::theme::MacAppearance::Anthracite);
    let mut shell = keryx::ui::StudioShell::new(theme, keryx::ui::StudioThemeTokens::default());
    let step = &mut shell.step_text;
    assert!(!step.gate2_approved);
    for action in [
        PublishAction::UpdateDescription,
        PublishAction::UploadSermon,
    ] {
        let err = step.request_publish(action).unwrap_err();
        assert!(
            matches!(err, KeryxError::GateNotApproved { .. }),
            "got {err:?}"
        );
    }
    assert!(step.pending_publish.is_none());
    step.approve_gate2();
    step.request_publish(PublishAction::UploadSermon).unwrap();
    assert_eq!(step.pending_publish, Some(PublishAction::UploadSermon));
    assert!(!step.youtube_updated, "requesting is not the same as done");
}

#[test]
fn test_tc_krx_037_publish_request_uses_clip_and_locked_footer() {
    let theme = egui_macview::MacTheme::new(egui_macview::theme::MacAppearance::Anthracite);
    let mut shell = keryx::ui::StudioShell::new(theme, keryx::ui::StudioThemeTokens::default());
    shell.step_text.approve_gate2();
    shell.step_ingest.video_path = "E:/SermonProcessor/Temp/Downloads/RAW.mp4".to_string();
    let err = PublishRequest::from_studio(
        PublishAction::UploadSermon,
        &shell.step_ingest,
        &shell.step_text,
    )
    .unwrap_err();
    assert!(err.to_string().contains("_sermon.mp4"), "got {err}");

    shell.step_ingest.video_path = "E:/SermonProcessor/Temp/Clips/ABC_sermon.mp4".to_string();
    let req = PublishRequest::from_studio(
        PublishAction::UploadSermon,
        &shell.step_ingest,
        &shell.step_text,
    )
    .unwrap();
    assert!(req.video_path.ends_with("ABC_sermon.mp4"));
    assert!(req
        .description
        .contains(shell.step_text.locked_church_footer.trim()));
    assert_eq!(req.source_video_id, shell.step_ingest.active_video_id);

    let upd = PublishRequest::from_studio(
        PublishAction::UpdateDescription,
        &shell.step_ingest,
        &shell.step_text,
    )
    .unwrap();
    assert_eq!(upd.action, PublishAction::UpdateDescription);
}
