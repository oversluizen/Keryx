//! Normative COTS Testsuite for Production DB Refresh from YouTube with Verified Backup
//! and Additive Transactional Writes (`TC-KRX-035`).

use chrono::{Duration as ChronoDuration, Utc};
use keryx::config::{YouTubeApiConfig, YouTubeOAuthConfig};
use keryx::error::KeryxError;
use keryx::services::{
    connect_youtube, parse_remote_video, HttpRequest, HttpResponse, HttpTransport,
    MemoryCredentialStore, RemoteVideo, YouTubeConnectRequest,
};
use keryx::storage::ProductionDbWriter;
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
    let conn = rusqlite::Connection::open(&db).expect("open db");
    conn.pragma_update(None, "journal_mode", "WAL").expect("wal");
    conn.execute_batch(PRODUCTION_V2_SCHEMA).expect("schema");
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
    .expect("seed");
    drop(conn);
    db
}

fn remote(id: &str, title: &str, live: &str) -> RemoteVideo {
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

fn remote_dated(id: &str, title: &str, published_at: &str) -> RemoteVideo {
    RemoteVideo {
        published_at: published_at.to_string(),
        ..remote(id, title, "none")
    }
}

fn schema_sql(db: &std::path::Path) -> Vec<String> {
    let conn = rusqlite::Connection::open(db).expect("open db");
    let mut st = conn
        .prepare("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name")
        .expect("prepare");
    st.query_map([], |r| r.get::<_, String>(0))
        .expect("query")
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
    assert_eq!(v.thumbnail_url, "https://i.ytimg.com/vi/NEWVID01/maxresdefault.jpg");
    assert_eq!(v.live_broadcast_content, "none");
    assert_eq!(v.privacy_status, "unlisted");
    assert_eq!(v.effective_published_at(), "2026-11-08T11:02:03Z");
    assert!(parse_remote_video(&serde_json::json!({"snippet": {}})).is_none());

    let mut live = item.clone();
    live["snippet"]["publishedAt"] = serde_json::json!("2026-09-03T09:46:11Z");
    live["liveStreamingDetails"] = serde_json::json!({
        "actualStartTime": "2026-11-01T09:30:16Z", "actualEndTime": "2026-11-01T11:30:47Z"
    });
    live["contentDetails"] = serde_json::json!({"duration": "PT2H0M31S"});
    let lv = parse_remote_video(&live).unwrap();
    assert_eq!(lv.effective_published_at(), "2026-11-01T11:30:47Z");
    assert_eq!(lv.duration_iso, "PT2H0M31S");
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
        listing.videos.iter().map(|v| v.video_id.as_str()).collect::<Vec<_>>(),
        vec!["A", "B", "C"]
    );
    assert_eq!(listing.quota_units, 3);

    let reqs = transport.requests();
    assert!(reqs[1].url.contains("/playlistItems?"));
    assert!(reqs[2].url.contains("pageToken=PAGE2"));
    assert!(reqs[3].url.contains("/videos?") && reqs[3].url.contains("id=A%2CB%2CC"));
}

#[test]
fn test_tc_krx_035_sync_backs_up_first_and_writes_additively() {
    let tmp = tempfile::tempdir().unwrap();
    let db = create_production_like_db(tmp.path());
    let backup_dir = tmp.path().join("backups");
    let schema_before = schema_sql(&db);
    let holder = rusqlite::Connection::open(&db).unwrap();
    holder
        .execute("INSERT INTO quota_log (operation, units_used) VALUES ('other_app', 0)", [])
        .unwrap();
    assert!(tmp.path().join("sermons.db-wal").exists());

    let mut writer = ProductionDbWriter::new(&db, &backup_dir, 5000);
    assert!(writer.backup().is_none());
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

    let backup = writer.backup().expect("backup made").clone();
    assert!(!backup.files.is_empty());
    assert!(backup.files.iter().any(|f| f.to_string_lossy().ends_with(".db")));
    assert!(backup.files.iter().any(|f| f.to_string_lossy().ends_with(".db-wal")));
    drop(holder);

    let backup_db = backup.files.iter().find(|f| f.to_string_lossy().ends_with(".db")).unwrap();
    let snap = rusqlite::Connection::open(backup_db).unwrap();
    let (snap_videos, snap_other): (i64, i64) = snap
        .query_row(
            "SELECT (SELECT count(*) FROM videos), (SELECT count(*) FROM quota_log WHERE operation='other_app')",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((snap_videos, snap_other), (2, 1));
    drop(snap);

    assert_eq!(report.inserted, 1);
    assert_eq!(report.updated, 2);
    assert_eq!(report.unchanged, 0);
    assert_eq!(report.skipped_not_finished, 1);
    assert_eq!(report.skipped_own_uploads, 1);
    assert_eq!(report.skipped_older_than_catalog, 1);

    let conn = rusqlite::Connection::open(&db).unwrap();
    let (status, vtype, prio): (String, String, String) = conn
        .query_row(
            "SELECT status, video_type, priority FROM videos WHERE video_id='NEW1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!((status.as_str(), vtype.as_str(), prio.as_str()), ("pending", "uploaded", "track_b"));
    drop(conn);

    assert_eq!(schema_sql(&db), schema_before);
    writer.sync_remote_videos(&[remote("NEW2", "x", "none")], None).unwrap();
    assert_eq!(writer.backup().unwrap(), &backup);
}

#[test]
fn test_tc_krx_035_writer_refuses_without_backup_or_with_foreign_schema() {
    let tmp = tempfile::tempdir().unwrap();
    let ghost = tmp.path().join("missing.db");
    let mut writer = ProductionDbWriter::new(&ghost, &tmp.path().join("b"), 5000);
    assert!(writer.sync_remote_videos(&[remote("X", "x", "none")], None).is_err());
    assert!(!ghost.exists());

    let db = create_production_like_db(tmp.path());
    let blocker = tmp.path().join("blocked");
    std::fs::write(&blocker, b"not a dir").unwrap();
    let mut writer = ProductionDbWriter::new(&db, &blocker, 5000);
    assert!(writer.sync_remote_videos(&[remote("NEWX", "x", "none")], None).is_err());

    let other = tmp.path().join("v3.db");
    let repo = keryx::storage::KeryxRepository::open(&other).unwrap();
    repo.migrate().unwrap();
    drop(repo);
    let before = schema_sql(&other);
    let mut writer = ProductionDbWriter::new(&other, &tmp.path().join("b3"), 5000);
    let err = writer.sync_remote_videos(&[remote("Y", "y", "none")], None).unwrap_err();
    assert!(err.to_string().contains("schema"));
    assert_eq!(schema_sql(&other), before);
}

#[test]
fn test_tc_krx_035_catalog_merge_keeps_session_edits() {
    let theme = egui_macview::MacTheme::new(egui_macview::theme::MacAppearance::Anthracite);
    let mut shell = keryx::ui::StudioShell::new(theme, keryx::ui::StudioThemeTokens::default());
    let step = &mut shell.step_ingest;
    let before = step.catalog.len();
    let edited_id = step.catalog[1].video_id.clone();
    step.catalog[1].in_point_sec = 123.0;

    let mut fresh_existing = step.catalog[1].clone();
    fresh_existing.in_point_sec = 0.0;
    fresh_existing.title = "Titel vanaf YouTube".to_string();
    let mut brand_new = step.catalog[0].clone();
    brand_new.video_id = "NEWVID01".to_string();

    let added = step.merge_refreshed_catalog(vec![brand_new, fresh_existing]);
    assert_eq!(added, 1);
    assert_eq!(step.catalog.len(), before + 1);
    assert_eq!(step.catalog[0].video_id, "NEWVID01");
    assert_eq!(step.catalog[1].video_id, edited_id);
    assert_eq!(step.catalog[1].in_point_sec, 123.0);
    assert_eq!(step.catalog[1].title, "Titel vanaf YouTube");
}
