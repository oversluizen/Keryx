//! Normative COTS Testsuite for off-thread `yt-dlp` downloads and Controle 2 gated
//! resumable `videos.insert` / `videos.update` (`TC-KRX-036` & `TC-KRX-037`).

use chrono::{Duration as ChronoDuration, Utc};
use keryx::config::{YouTubeApiConfig, YouTubeOAuthConfig};
use keryx::error::KeryxError;
use keryx::services::{
    connect_youtube, DownloadEvent, HttpBody, HttpMethod, HttpRequest, HttpResponse, HttpTransport,
    MemoryCredentialStore, UploadMetadata, YouTubeClient, YouTubeConnectRequest,
    YouTubeServiceTrait, YouTubeSession, YtDlpDownloader,
};
use keryx::ui::youtube_publish::{PublishAction, PublishRequest};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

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
        self.requests.lock().expect("lock requests").clone()
    }
}

impl HttpTransport for FakeTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, KeryxError> {
        self.requests.lock().expect("lock requests").push(request.clone());
        self.responses
            .lock()
            .expect("lock responses")
            .pop_front()
            .ok_or_else(|| KeryxError::YouTube(format!("unexpected request to {}", request.url)))
    }
}

fn json_response(status: u16, body: serde_json::Value) -> HttpResponse {
    HttpResponse {
        status,
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body: body.to_string(),
    }
}

fn oauth_config() -> YouTubeOAuthConfig {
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

fn all_scopes() -> Vec<&'static str> {
    vec![
        "https://www.googleapis.com/auth/youtube.readonly",
        "https://www.googleapis.com/auth/youtube.upload",
        "https://www.googleapis.com/auth/youtube.force-ssl",
    ]
}

fn fake_credential_json(expiry: &str, scopes: &[&str]) -> String {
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

fn channel_response() -> HttpResponse {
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

fn create_production_like_db(dir: &std::path::Path) -> std::path::PathBuf {
    let db = dir.join("sermons.db");
    let conn = rusqlite::Connection::open(&db).expect("open db");
    conn.pragma_update(None, "journal_mode", "WAL").expect("wal");
    conn.execute_batch(
        "CREATE TABLE videos (
            video_id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            published_at DATETIME,
            channel_id TEXT,
            thumbnail_url TEXT,
            status TEXT NOT NULL DEFAULT 'pending',
            video_type TEXT NOT NULL DEFAULT 'uploaded',
            priority TEXT NOT NULL DEFAULT 'track_b',
            local_raw_path TEXT,
            last_error TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE sermons (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            video_id TEXT NOT NULL UNIQUE REFERENCES videos(video_id),
            speaker_name TEXT,
            theme TEXT,
            summary TEXT,
            start_seconds INTEGER,
            end_seconds INTEGER,
            transcript_raw_path TEXT,
            transcript_final_path TEXT,
            clipped_video_path TEXT,
            podcast_path TEXT,
            youtube_upload_id TEXT,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TABLE quota_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            logged_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            operation TEXT NOT NULL,
            units_used INTEGER NOT NULL,
            video_id TEXT REFERENCES videos(video_id)
        );
        PRAGMA user_version = 2;
        INSERT INTO videos (video_id, title, published_at, channel_id, thumbnail_url, status, local_raw_path)
        VALUES ('OLD1', 'Livestream Zondag 1 November 2026', '2026-11-01T11:30:47Z',
                'UCZVxjzcHowyzMP3sWpzGxBw', '', 'uploaded', 'E:\\SermonProcessor\\Temp\\Downloads\\OLD1.mp4');",
    )
    .expect("seed");
    drop(conn);
    db
}

#[test]
fn test_tc_krx_036_yt_dlp_args_are_typed_and_never_overwrite() {
    let dl = YtDlpDownloader::new("yt-dlp", "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/b");
    let out = std::path::Path::new("E:/SermonProcessor/Temp/Downloads");
    let args = dl.build_args("vb7_vxjVwnc", out);
    for flag in ["--newline", "--no-overwrites", "--no-playlist", "--merge-output-format"] {
        assert!(args.iter().any(|a| a == flag));
    }
    assert!(!args.iter().any(|a| a.contains("force-overwrites")));
    let fmt_pos = args.iter().position(|a| a == "-f").unwrap();
    assert_eq!(args[fmt_pos + 1], "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/b");
    let o_pos = args.iter().position(|a| a == "-o").unwrap();
    assert!(args[o_pos + 1].ends_with("vb7_vxjVwnc.%(ext)s"));
    assert!(args.iter().any(|a| a.starts_with("download:KERYX-PROGRESS ")));
    assert_eq!(args.last().unwrap(), "https://www.youtube.com/watch?v=vb7_vxjVwnc");
    assert_eq!(YtDlpDownloader::target_path(out, "vb7_vxjVwnc"), out.join("vb7_vxjVwnc.mp4"));
    for bad in ["", "abc;rm -rf", "../etc", "a b"] {
        assert!(YtDlpDownloader::validate_video_id(bad).is_err());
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
        Some(DownloadEvent::Log("[download] Destination: x.mp4".to_string()))
    );
    assert_eq!(p("   "), None);
}

#[test]
fn test_tc_krx_036_existing_file_is_kept_and_not_redownloaded() {
    let tmp = tempfile::tempdir().unwrap();
    let existing = tmp.path().join("KEEPME00001.mp4");
    std::fs::write(&existing, b"original media").unwrap();
    let dl = YtDlpDownloader::new("keryx-no-such-yt-dlp-binary", "b");
    let mut events = Vec::new();
    let got = dl.download("KEEPME00001", tmp.path(), &mut |e| events.push(e)).unwrap();
    assert_eq!(got, existing);
    assert_eq!(std::fs::read(&existing).unwrap(), b"original media");
    assert!(events.is_empty());
}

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
    std::fs::write(&script, body).expect("write script");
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
            if let DownloadEvent::Progress { fraction: Some(f), .. } = e {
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
    assert!(err.contains("Private video"));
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
    assert!(hub.jobs.downloading.is_some());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while hub.jobs.downloading.is_some() && std::time::Instant::now() < deadline {
        hub.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(hub.jobs.downloading.is_none());
    let (vid, path) = hub.jobs.finished_download.clone().expect("finished");
    assert_eq!(vid, "FAKEVID0003");
    assert_eq!(path, target);
    assert_eq!(hub.jobs.download_fraction, Some(1.0));
}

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
    let no_browser = |_: &str| -> Result<(), KeryxError> { Err(KeryxError::YouTube("no browser".to_string())) };
    let session = connect_youtube(&store, transport.clone(), &request, &no_browser).expect("connect");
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
    let id = session.api.upload_video_resumable(&file, &upload_meta("private")).unwrap();
    assert_eq!(id, "NEWUPLOAD01");
    let reqs = transport.requests();
    assert_eq!(reqs[1].method, HttpMethod::Post);
    assert_eq!(reqs[2].method, HttpMethod::Put);
    assert_eq!(reqs[2].header("Content-Range"), Some("bytes 0-9/10"));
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
    let id = session.api.upload_video_resumable(&file, &upload_meta("private")).unwrap();
    assert_eq!(id, "RESUMED0001");
    let reqs = transport.requests();
    assert_eq!(reqs[3].header("Content-Range"), Some("bytes */10"));
    assert_eq!(reqs[4].header("Content-Range"), Some("bytes 5-9/10"));
    assert!(matches!(reqs[4].body, HttpBody::FileRange { offset: 5, length: 5, .. }));
}

#[test]
fn test_tc_krx_037_public_upload_is_refused_before_any_request() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("ABC_sermon.mp4");
    std::fs::write(&file, b"0123456789").unwrap();
    let (transport, session) = connected_session(vec![]);
    let session = Arc::new(session);
    let err = session.api.upload_video_resumable(&file, &upload_meta("public")).unwrap_err();
    assert!(err.to_string().contains("geweigerd"));
    assert_eq!(transport.requests().len(), 1);

    let client = YouTubeClient::with_session(oauth_config(), session, "29").unwrap();
    assert!(client.insert_video(&file, "t", "d", &[], "public").is_err());
    assert!(client.update_video_description("  ", "d").is_err());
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
    session.api.update_video_description("VID", "nieuwe beschrijving").unwrap();
    let reqs = transport.requests();
    let put = &reqs[2];
    assert_eq!(put.method, HttpMethod::Put);
    match &put.body {
        HttpBody::Json(v) => {
            assert_eq!(v["snippet"]["description"], "nieuwe beschrijving");
            assert_eq!(v["snippet"]["title"], "Titel");
            assert!(v["snippet"].get("publishedAt").is_none());
        }
        other => panic!("expected JSON body, got {other:?}"),
    }
}

#[test]
fn test_tc_krx_037_publish_actions_require_gate2_approval_and_clip_suffix() {
    let theme = egui_macview::MacTheme::new(egui_macview::theme::MacAppearance::Anthracite);
    let mut shell = keryx::ui::StudioShell::new(theme, keryx::ui::StudioThemeTokens::default());
    assert!(!shell.step_text.gate2_approved);
    for action in [PublishAction::UpdateDescription, PublishAction::UploadSermon] {
        assert!(matches!(
            shell.step_text.request_publish(action).unwrap_err(),
            KeryxError::GateNotApproved { .. }
        ));
    }
    shell.step_text.approve_gate2();
    shell.step_ingest.video_path = "E:/SermonProcessor/Temp/Downloads/RAW.mp4".to_string();
    assert!(PublishRequest::from_studio(
        PublishAction::UploadSermon,
        &shell.step_ingest,
        &shell.step_text,
    )
    .is_err());

    shell.step_ingest.video_path = "E:/SermonProcessor/Temp/Clips/ABC_sermon.mp4".to_string();
    let req = PublishRequest::from_studio(
        PublishAction::UploadSermon,
        &shell.step_ingest,
        &shell.step_text,
    )
    .unwrap();
    assert!(req.video_path.ends_with("ABC_sermon.mp4"));
    assert!(req.description.contains(shell.step_text.locked_church_footer.trim()));
}
