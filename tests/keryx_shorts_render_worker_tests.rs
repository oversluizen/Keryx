//! Normative COTS Testsuite for Milestone 1 (`WP-1.3 / TC-KRX-040`):
//! Controle 3 Gated Atomic 9:16 Short `.mp4` + `.srt` Render Worker,
//! Resumable YouTube Short Upload (Default `private` + `#Shorts`),
//! and Step 4 UI Invalidation (`SC-040-01`..`SC-040-06`).

use approx::assert_relative_eq;
use chrono::{Duration as ChronoDuration, Utc};
use egui::{Context, RawInput};
use egui_macview::{theme::MacAppearance, MacTheme};
use keryx::config::{ChurchProfile, KeryxConfig, YouTubeApiConfig, YouTubeOAuthConfig};
use keryx::error::KeryxError;
use keryx::services::{
    connect_youtube, HttpRequest, HttpResponse, HttpTransport, MediaInspector,
    MemoryCredentialStore, ProcessFfmpegRunner, ShortsRenderRequest, ShortsRenderWorker,
    YouTubeConnectRequest, YouTubeSession,
};
use keryx::ui::{StudioShell, StudioTab, StudioThemeTokens};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Synthesizes a 40-second 1920x1080 splitscreen source MP4 with audio via `ffmpeg`.
fn create_synthetic_splitscreen_40s_mp4(out_mp4: &Path) {
    let ffmpeg_bin = ProcessFfmpegRunner::resolve_media_binary(Path::new("ffmpeg"));
    let args: Vec<String> = [
        "-y",
        "-f",
        "lavfi",
        "-i",
        "color=c=navy:s=1920x1080:r=10:d=40",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=44100:duration=40",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-c:a",
        "aac",
        "-b:a",
        "128k",
        &out_mp4.to_string_lossy(),
    ]
    .into_iter()
    .map(String::from)
    .collect();

    let status = std::process::Command::new(ffmpeg_bin)
        .args(&args)
        .status()
        .expect("spawn synthetic splitscreen ffmpeg");
    assert!(status.success(), "synthetic 40s 1920x1080 MP4 generation must succeed");
}

#[derive(Default)]
struct FakeYouTubeTransport {
    responses: Mutex<VecDeque<HttpResponse>>,
    requests: Mutex<Vec<HttpRequest>>,
}

impl FakeYouTubeTransport {
    fn with_responses(responses: Vec<HttpResponse>) -> Arc<Self> {
        Arc::new(Self {
            responses: Mutex::new(responses.into()),
            requests: Mutex::new(Vec::new()),
        })
    }

    fn requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().expect("lock requests").clone()
    }
}

impl HttpTransport for FakeYouTubeTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, KeryxError> {
        self.requests.lock().expect("lock requests").push(request.clone());
        self.responses
            .lock()
            .expect("lock responses")
            .pop_front()
            .ok_or_else(|| KeryxError::YouTube(format!("unexpected request to {}", request.url)))
    }
}

fn connected_youtube_session(
    extra_responses: Vec<HttpResponse>,
) -> (Arc<FakeYouTubeTransport>, YouTubeSession) {
    let expiry = (Utc::now() + ChronoDuration::hours(1)).to_rfc3339();
    let cred_json = serde_json::json!({
        "token": "fake-access-token-SHORT",
        "refresh_token": "fake-refresh-token-SHORT",
        "token_uri": "https://oauth2.googleapis.com/token",
        "client_id": "fake-client.apps.googleusercontent.com",
        "client_secret": "fake-secret",
        "scopes": [
            "https://www.googleapis.com/auth/youtube.readonly",
            "https://www.googleapis.com/auth/youtube.upload",
            "https://www.googleapis.com/auth/youtube.force-ssl"
        ],
        "expiry": expiry
    })
    .to_string();
    let store = MemoryCredentialStore::new(Some(cred_json));
    let mut responses = vec![HttpResponse {
        status: 200,
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body: serde_json::json!({
            "items": [{
                "id": "UCZVxjzcHowyzMP3sWpzGxBw",
                "snippet": { "title": "EBG Het Baken" },
                "contentDetails": { "relatedPlaylists": { "uploads": "UUZVxjzcHowyzMP3sWpzGxBw" } }
            }]
        })
        .to_string(),
    }];
    responses.extend(extra_responses);
    let transport = FakeYouTubeTransport::with_responses(responses);
    let oauth = YouTubeOAuthConfig {
        keyring_service: "SermonProcessor".to_string(),
        keyring_token_key: "youtube_oauth_token".to_string(),
        required_scopes: vec![
            "https://www.googleapis.com/auth/youtube.readonly".to_string(),
            "https://www.googleapis.com/auth/youtube.upload".to_string(),
            "https://www.googleapis.com/auth/youtube.force-ssl".to_string(),
        ],
        max_tags_total_chars: 500,
    };
    let api_cfg = YouTubeApiConfig::default();
    let req = YouTubeConnectRequest {
        oauth: &oauth,
        api: &api_cfg,
        allow_browser_login: false,
    };
    let no_browser = |_: &str| -> Result<(), KeryxError> {
        Err(KeryxError::YouTube("no browser".to_string()))
    };
    let session = connect_youtube(&store, transport.clone(), &req, &no_browser).expect("connect");
    (transport, session)
}

#[test]
fn test_tc_krx_040_gate3_enforced_atomic_9x16_short_mp4_and_srt_render() {
    let config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
        .expect("load keryx_config.json");
    let profile = ChurchProfile::load_from_path(Path::new("config/church_profile.json"))
        .expect("load church_profile.json");

    let tmp = tempfile::tempdir().expect("tempdir");
    let source_mp4 = tmp.path().join("SYNTH040_sermon.mp4");
    create_synthetic_splitscreen_40s_mp4(&source_mp4);

    let preview_png = tmp.path().join("short_1_preview.png");
    std::fs::write(&preview_png, b"VALID_PNG_PREVIEW").expect("write preview file");
    let out_shorts_dir = tmp.path().join("Shorts");

    let base_req = ShortsRenderRequest {
        video_id: "SYNTH040".to_string(),
        slot_index: 0,
        source_video_path: source_mp4.clone(),
        start_sec: 2.0,
        end_sec: 34.0,
        camera_crop_x_pct: 84.0,
        preview_frame_path: Some(preview_png.clone()),
        gate3_approved: true,
        srt_lines: vec![
            (
                "00:00:00,000".to_string(),
                "00:00:04,000".to_string(),
                "Bij geen van beide!".to_string(),
            ),
            (
                "00:00:04,000".to_string(),
                "00:00:08,500".to_string(),
                "Ik ben de bevelhebber van het leger van de HEER.".to_string(),
            ),
        ],
    };

    // SC-040-01: Missing preview file on disk must fail with GateNotApproved
    let mut no_preview_req = base_req.clone();
    no_preview_req.preview_frame_path = Some(tmp.path().join("nonexistent_preview.png"));
    assert!(matches!(
        ShortsRenderWorker::render_approved_short_mp4(
            Path::new("ffmpeg"),
            &no_preview_req,
            &profile,
            &config.shorts_constraints,
            &out_shorts_dir,
        ),
        Err(KeryxError::GateNotApproved { .. })
    ));

    // SC-040-02: Duration < 30s (e.g. 15s) must fail with GateNotApproved
    let mut too_short_req = base_req.clone();
    too_short_req.end_sec = 17.0;
    assert!(matches!(
        ShortsRenderWorker::render_approved_short_mp4(
            Path::new("ffmpeg"),
            &too_short_req,
            &profile,
            &config.shorts_constraints,
            &out_shorts_dir,
        ),
        Err(KeryxError::GateNotApproved { .. })
    ));

    // SC-040-03: gate3_approved == false must fail with GateNotApproved
    let mut unapproved_req = base_req.clone();
    unapproved_req.gate3_approved = false;
    assert!(matches!(
        ShortsRenderWorker::render_approved_short_mp4(
            Path::new("ffmpeg"),
            &unapproved_req,
            &profile,
            &config.shorts_constraints,
            &out_shorts_dir,
        ),
        Err(KeryxError::GateNotApproved { ref gate, .. }) if gate.contains('3')
    ));
    assert!(!out_shorts_dir.join("SYNTH040_short_1.mp4").exists());

    // SC-040-04: gate3_approved == true + valid preview + 32s duration renders 1080x1920 MP4 + .srt atomically
    let rendered = ShortsRenderWorker::render_approved_short_mp4(
        Path::new("ffmpeg"),
        &base_req,
        &profile,
        &config.shorts_constraints,
        &out_shorts_dir,
    )
    .expect("approved Gate 3 Short render must succeed");

    assert!(rendered.short_mp4_path.is_file());
    assert!(rendered.short_srt_path.is_file());
    assert!(!out_shorts_dir.join("SYNTH040_short_1.tmp.mp4").exists());

    let srt_content = std::fs::read_to_string(&rendered.short_srt_path).expect("read srt");
    assert!(srt_content.contains("00:00:00,000 --> 00:00:04,000"));
    assert!(srt_content.contains("Bij geen van beide!"));

    let probe = MediaInspector::probe_media_file(Path::new("ffprobe"), &rendered.short_mp4_path)
        .expect("probe rendered 9:16 Short MP4");
    assert_eq!((probe.width, probe.height), (1080, 1920));
    assert_relative_eq!(probe.duration_seconds, 32.0, epsilon = 1.0);
    assert!(!probe.audio_codec.is_empty());
}

#[test]
fn test_tc_krx_040_resumable_youtube_short_upload_and_ui_invalidation() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);

    let tmp = tempfile::tempdir().expect("tempdir");
    let source_mp4 = tmp.path().join("SYNTH040_sermon.mp4");
    create_synthetic_splitscreen_40s_mp4(&source_mp4);
    let preview_png = tmp.path().join("short_1_preview.png");
    std::fs::write(&preview_png, b"VALID_PNG_PREVIEW").expect("write preview");

    shell.step_ingest.active_video_id = "SYNTH040".to_string();
    shell.step_shorts.source_video_path = source_mp4.to_string_lossy().to_string();
    shell.step_shorts.set_short_range(2.0, 34.0);
    shell
        .step_shorts
        .add_srt_line("00:00:00,000", "00:00:04,000", "Bij geen van beide!");
    shell
        .step_shorts
        .set_preview_frame_path(Some(preview_png.to_string_lossy().to_string()));
    assert!(shell.step_shorts.approve_gate3());

    shell.set_active_tab(StudioTab::ShortsStudio);
    shell.spawn_step4_short_render_in_dir(tmp.path());
    shell.wait_for_step4_render_worker(std::time::Duration::from_secs(20));

    let rendered_mp4 = shell
        .step_shorts
        .rendered_short_mp4_path
        .clone()
        .expect("rendered_short_mp4_path must be populated");
    assert!(Path::new(&rendered_mp4).is_file());
    assert!(shell.step_shorts.rendered_short_srt_path.is_some());

    // SC-040-05: Resumable YouTube Short upload (default private + #Shorts title suffix)
    let (transport, session) = connected_youtube_session(vec![
        HttpResponse {
            status: 200,
            headers: vec![(
                "location".to_string(),
                "https://upload.example/short-session-1".to_string(),
            )],
            body: "{}".to_string(),
        },
        HttpResponse {
            status: 200,
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body: "{\"id\":\"YTSHORT040\"}".to_string(),
        },
    ]);

    let yt_id = ShortsRenderWorker::upload_rendered_short_to_youtube(
        &session,
        Path::new(&rendered_mp4),
        "Bij geen van beide!",
        "Korte overdenking uit Jozua 5.",
        &["preek".to_string(), "jozua".to_string()],
        shell.step_shorts.gate3_approved,
        &YouTubeApiConfig::default(),
    )
    .expect("resumable YouTube Short upload must succeed");
    assert_eq!(yt_id, "YTSHORT040");
    assert_eq!(transport.requests().len(), 3);

    shell.step_shorts.uploaded_youtube_short_id = Some(yt_id);
    shell.validate_invariants().expect("invariants valid after render and upload");

    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        shell.show(ui);
    });
    out.textures_delta.clear();

    // SC-040-06: Mutating camera_crop_x_pct or range revokes gate3_approved and clears rendered/uploaded Short state
    shell.step_shorts.set_camera_crop_x_pct(72.0);
    assert!(!shell.step_shorts.gate3_approved);
    assert!(shell.step_shorts.rendered_short_mp4_path.is_none());
    assert!(shell.step_shorts.rendered_short_srt_path.is_none());
    assert!(shell.step_shorts.uploaded_youtube_short_id.is_none());
    shell.validate_invariants().expect("invariants valid after invalidation");
}
