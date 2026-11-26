//! COTS Integration & Combinatorial State Tests for Mijlpaal 4 (`v1.0.0`):
//! - `WP-4.1 / TC-KRX-045`: Live Cloudflare R2 / S3 Podcast Uploader (`rusty-s3` & `quick-xml`) + Meta/TikTok Reels OAuth Publishing
//! - `WP-4.2 / TC-KRX-046`: `StorageLifecyclePolicy` Automatic Disk Space Manager
//!
//! Normative References:
//! - SPEC-001 §14 (`REQ-KRX-045-01`..`04`, `SC-045-01`..`03`)
//! - SPEC-001 §15 (`REQ-KRX-046-01`..`03`, `SC-046-01`..`02`)

use keryx::config::{ChurchProfile, PathsConfig};
use keryx::error::KeryxError;
use keryx::services::{
    HttpRequest, HttpResponse, HttpTransport, PodcastEpisodeMeta, PodcastFeedBuilder,
    PublishSchedule, R2StorageConfig, ShortSocialPost, SocialPlatform, SocialsPublisher,
    StorageLifecycleManager, StorageLifecyclePolicy,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use tempfile::tempdir;

struct RecordingHttpTransport {
    requests: Mutex<Vec<HttpRequest>>,
    responses: Mutex<Vec<HttpResponse>>,
}

impl RecordingHttpTransport {
    fn new(responses: Vec<HttpResponse>) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            responses: Mutex::new(responses),
        }
    }
}

impl HttpTransport for RecordingHttpTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, KeryxError> {
        self.requests
            .lock()
            .expect("lock requests")
            .push(request.clone());
        let mut q = self.responses.lock().expect("lock responses");
        if q.is_empty() {
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: "{}".to_string(),
            })
        } else {
            Ok(q.remove(0))
        }
    }
}

#[test]
fn test_tc_krx_045_gate2_r2_sigv4_podcast_upload_and_quick_xml_rss_merge() {
    // SC-045-01 & SC-045-02: Controle 2 gating, rusty-s3 SigV4 presigned PUT URLs,
    // quick-xml existing episode merge, and ordered MP3 -> podcast.xml upload.
    let profile =
        ChurchProfile::load_from_path(Path::new("config/church_profile.json")).expect("profile");
    let r2_cfg = R2StorageConfig {
        endpoint_url: "https://account123.r2.cloudflarestorage.com".to_string(),
        bucket: "keryx-baken-podcast".to_string(),
        region: "auto".to_string(),
        access_key_id: "AKIAIOSFODNN7EXAMPLE".to_string(),
        secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_string(),
        public_base_url: "https://media.ebghetbaken.nl".to_string(),
    };

    let ep1 = PodcastEpisodeMeta {
        episode_guid: "ebg-2026-10-25".to_string(),
        title: "Jozua 5 — Heilige Grond".to_string(),
        speaker: "Ds. P. de Vries".to_string(),
        description: "Eerdere preek over Jozua 5.".to_string(),
        pub_date_rfc2822: "Sun, 25 Oct 2026 10:00:00 +0100".to_string(),
        audio_url: "https://media.ebghetbaken.nl/episodes/ebg-2026-10-25.mp3".to_string(),
        audio_length_bytes: 12_345_678,
        duration_seconds: 2100,
        chapters: Vec::new(),
    };
    let existing_xml = PodcastFeedBuilder::build_rss_xml(
        &profile,
        "https://media.ebghetbaken.nl/podcast.xml",
        "https://media.ebghetbaken.nl/cover.jpg",
        std::slice::from_ref(&ep1),
    )
    .expect("build initial rss xml");

    let parsed_eps =
        PodcastFeedBuilder::parse_episodes_from_rss_xml(&existing_xml).expect("parse via quick-xml");
    assert_eq!(parsed_eps.len(), 1);
    assert_eq!(parsed_eps[0].episode_guid, "ebg-2026-10-25");
    assert_eq!(parsed_eps[0].title, "Jozua 5 — Heilige Grond");
    assert_eq!(parsed_eps[0].duration_seconds, 2100);

    let ep2 = PodcastEpisodeMeta {
        episode_guid: "ebg-2026-11-01".to_string(),
        title: "Jozua 6 — De Muren van Jericho".to_string(),
        speaker: "Ds. Jaco Oversluizen".to_string(),
        description: "Preek over cherem en de ban.".to_string(),
        pub_date_rfc2822: "Sun, 01 Nov 2026 10:00:00 +0100".to_string(),
        audio_url: "https://media.ebghetbaken.nl/episodes/ebg-2026-11-01.mp3".to_string(),
        audio_length_bytes: 24_000_000,
        duration_seconds: 2450,
        chapters: Vec::new(),
    };

    // SC-045-01: Blocked when Controle 2 (`gate2_approved == false`) is not approved
    let blocked_transport = RecordingHttpTransport::new(Vec::new());
    let blocked_res = PodcastFeedBuilder::publish_episode_and_feed_to_r2(
        &blocked_transport,
        &r2_cfg,
        &profile,
        "https://media.ebghetbaken.nl/podcast.xml",
        "https://media.ebghetbaken.nl/cover.jpg",
        Some(&existing_xml),
        &ep2,
        b"FAKE_MP3_BYTES",
        false,
    );
    assert!(matches!(blocked_res, Err(KeryxError::GateNotApproved { .. })));
    assert!(blocked_transport.requests.lock().expect("lock").is_empty());

    // SC-045-02: Approved Controle 2 merges episodes via quick-xml and uploads MP3 + podcast.xml via SigV4 PUT
    let ok_transport = RecordingHttpTransport::new(vec![
        HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: String::new(),
        },
        HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: String::new(),
        },
    ]);
    let merged_xml = PodcastFeedBuilder::publish_episode_and_feed_to_r2(
        &ok_transport,
        &r2_cfg,
        &profile,
        "https://media.ebghetbaken.nl/podcast.xml",
        "https://media.ebghetbaken.nl/cover.jpg",
        Some(&existing_xml),
        &ep2,
        b"FAKE_MP3_BYTES",
        true,
    )
    .expect("publish episode and feed to R2");

    let merged_eps =
        PodcastFeedBuilder::parse_episodes_from_rss_xml(&merged_xml).expect("parse merged xml");
    assert_eq!(merged_eps.len(), 2);
    assert_eq!(merged_eps[0].episode_guid, "ebg-2026-11-01");
    assert_eq!(merged_eps[1].episode_guid, "ebg-2026-10-25");

    let reqs = ok_transport.requests.lock().expect("lock");
    assert_eq!(reqs.len(), 2);
    assert!(reqs[0].url.contains("episodes/ebg-2026-11-01.mp3"));
    assert!(
        reqs[0].url.contains("X-Amz-Signature="),
        "MP3 PUT URL must be AWS SigV4 presigned via rusty-s3: {}",
        reqs[0].url
    );
    assert_eq!(reqs[0].header("Content-Type"), Some("audio/mpeg"));

    assert!(reqs[1].url.contains("podcast.xml"));
    assert!(reqs[1].url.contains("X-Amz-Signature="));
    assert_eq!(reqs[1].header("Content-Type"), Some("application/rss+xml"));
}

#[test]
fn test_tc_krx_045_gate3_instagram_reels_and_tiktok_live_http_publishing() {
    // SC-045-03: Controle 3 gated Meta Graph Instagram Reels (2-step container + media_publish)
    // and TikTok Content Posting API v2 HTTP execution
    let post = ShortSocialPost {
        title: "Bij geen van beide!".to_string(),
        caption: "Wie staat er aan jouw kant?".to_string(),
        hashtags: vec!["#preek".to_string(), "#jozua".to_string()],
        video_url: "https://media.ebghetbaken.nl/shorts/short_01.mp4".to_string(),
        sermon_youtube_url: "https://youtu.be/YTXGTFGjgu0".to_string(),
        schedule: PublishSchedule::Immediate,
        platforms: vec![SocialPlatform::InstagramReels, SocialPlatform::TikTok],
    };

    // Blocked when Controle 3 (`gate3_approved == false`) is false
    let t_blocked = RecordingHttpTransport::new(Vec::new());
    assert!(matches!(
        SocialsPublisher::publish_instagram_reel(
            &t_blocked,
            "https://graph.facebook.com/v21.0",
            "17841400000000",
            "IG_TOKEN",
            &post,
            false
        ),
        Err(KeryxError::GateNotApproved { .. })
    ));
    assert!(matches!(
        SocialsPublisher::publish_tiktok_video(
            &t_blocked,
            "https://open.tiktokapis.com",
            "TT_TOKEN",
            &post,
            false
        ),
        Err(KeryxError::GateNotApproved { .. })
    ));

    // Approved Controle 3 executes 2-step Instagram Reels publish and 1-step TikTok v2 init
    let t_ok = RecordingHttpTransport::new(vec![
        HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: r#"{"id":"creation_998877"}"#.to_string(),
        },
        HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: r#"{"id":"ig_media_112233"}"#.to_string(),
        },
        HttpResponse {
            status: 200,
            headers: Vec::new(),
            body: r#"{"data":{"publish_id":"tt_pub_445566"}}"#.to_string(),
        },
    ]);

    let ig_media_id = SocialsPublisher::publish_instagram_reel(
        &t_ok,
        "https://graph.facebook.com/v21.0",
        "17841400000000",
        "IG_SECRET_TOKEN",
        &post,
        true,
    )
    .expect("publish instagram reel");
    assert_eq!(ig_media_id, "ig_media_112233");

    let tt_pub_id = SocialsPublisher::publish_tiktok_video(
        &t_ok,
        "https://open.tiktokapis.com",
        "TT_SECRET_TOKEN",
        &post,
        true,
    )
    .expect("publish tiktok video");
    assert_eq!(tt_pub_id, "tt_pub_445566");

    let reqs = t_ok.requests.lock().expect("lock");
    assert_eq!(reqs.len(), 3);
    assert!(reqs[0].url.ends_with("/17841400000000/media"));
    assert!(reqs[1].url.ends_with("/17841400000000/media_publish"));
    assert!(reqs[2].url.ends_with("/v2/post/publish/video/init/"));
}

#[test]
fn test_tc_krx_046_storage_lifecycle_policy_protects_unpublished_and_archives() {
    // SC-046-01 & SC-046-02: StorageLifecyclePolicy prunes old published raw downloads (>30d)
    // and temp audio (>7d), protects unpublished videos even if >30d old, and never touches archives or shorts.
    let root = tempdir().expect("tempdir");
    let dl_dir = root.path().join("Downloads");
    let audio_dir = root.path().join("Audio");
    let clips_dir = root.path().join("Clips");
    let shorts_dir = root.path().join("Shorts");
    let archive_dir = root.path().join("Archive");
    for d in [&dl_dir, &audio_dir, &clips_dir, &shorts_dir, &archive_dir] {
        fs::create_dir_all(d).expect("mkdir");
    }

    let unpub_raw = dl_dir.join("UNPUB01.mp4");
    let pub_raw = dl_dir.join("PUB01.mp4");
    let pub_wav = audio_dir.join("PUB01.wav");
    let archive_tx = archive_dir.join("PUB01_transcript.json");
    let final_short = shorts_dir.join("PUB01_short_1.mp4");

    fs::write(&unpub_raw, vec![1u8; 4096]).expect("write unpub_raw");
    fs::write(&pub_raw, vec![2u8; 8192]).expect("write pub_raw");
    fs::write(&pub_wav, vec![3u8; 2048]).expect("write pub_wav");
    fs::write(&archive_tx, b"{}").expect("write archive_tx");
    fs::write(&final_short, vec![4u8; 1024]).expect("write final_short");

    let paths = PathsConfig {
        database_path: root.path().join("sermons.db").to_string_lossy().to_string(),
        temp_downloads_dir: dl_dir.to_string_lossy().to_string(),
        temp_clips_dir: clips_dir.to_string_lossy().to_string(),
        temp_audio_dir: audio_dir.to_string_lossy().to_string(),
        output_shorts_dir: shorts_dir.to_string_lossy().to_string(),
        archive_transcripts_dir: archive_dir.to_string_lossy().to_string(),
        ..PathsConfig::default()
    };

    let policy = StorageLifecyclePolicy::default();
    let mut published_ids = BTreeSet::new();
    published_ids.insert("PUB01".to_string());

    let mut file_ages_days = BTreeMap::new();
    file_ages_days.insert("UNPUB01.mp4".to_string(), 45u64);
    file_ages_days.insert("PUB01.mp4".to_string(), 45u64);
    file_ages_days.insert("PUB01.wav".to_string(), 10u64);
    file_ages_days.insert("PUB01_transcript.json".to_string(), 90u64);
    file_ages_days.insert("PUB01_short_1.mp4".to_string(), 90u64);

    // 1. Dry-run reports PUB01.mp4 and PUB01.wav, skips UNPUB01.mp4, and deletes nothing
    let dry_report = StorageLifecycleManager::evaluate_and_prune(
        &policy,
        &paths,
        &published_ids,
        &file_ages_days,
        true,
    )
    .expect("dry run");
    assert_eq!(dry_report.pruned_files.len(), 2);
    assert_eq!(dry_report.reclaimed_bytes, 8192 + 2048);
    assert_eq!(dry_report.skipped_protected_files, 1);
    assert!(unpub_raw.is_file());
    assert!(pub_raw.is_file());
    assert!(pub_wav.is_file());

    // 2. Live run deletes PUB01.mp4 and PUB01.wav, preserves UNPUB01.mp4, archive_tx, and final_short
    let live_report = StorageLifecycleManager::evaluate_and_prune(
        &policy,
        &paths,
        &published_ids,
        &file_ages_days,
        false,
    )
    .expect("live prune");
    assert_eq!(live_report.pruned_files.len(), 2);
    assert_eq!(live_report.reclaimed_bytes, 8192 + 2048);
    assert_eq!(live_report.skipped_protected_files, 1);
    assert!(!pub_raw.exists(), "published old raw download must be pruned");
    assert!(!pub_wav.exists(), "published old temp wav must be pruned");
    assert!(unpub_raw.is_file(), "unpublished raw download must be protected");
    assert!(archive_tx.is_file(), "archive transcript must never be touched");
    assert!(final_short.is_file(), "rendered Short MP4 must never be touched");
}
