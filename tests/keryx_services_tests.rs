//! Normative COTS Testsuite for Keryx Execution, Publishing & Media Services
//! (`TC-KRX-013`..`016`, `TC-KRX-024`..`026`, `TC-KRX-030`, `TC-KRX-032`).
//!
//! Grounded in `SPEC-001-KERYX-ARCHITECTURE-AND-WORKFLOW.md` and `GL-1015`.

use approx::assert_relative_eq;
use keryx::config::{ChurchProfile, KeryxConfig, YouTubeOAuthConfig};
use keryx::domain::ChapterItem;
use keryx::error::KeryxError;
use keryx::services::{
    ExternalToolKind, MediaInspector, OAuthTokenRecord, OllamaClient, OllamaProtocolBuilder,
    PodcastEpisodeMeta, PodcastFeedBuilder, PreflightVerifier, ProcessFfmpegRunner,
    PublishSchedule, ShortSocialPost, SocialPlatform, SocialsPublisher, WhisperSegment,
    WhisperServiceTrait, WhisperTranscript, WhisperTranscriptService, WhisperWord,
    YouTubePayloadBuilder,
};
use std::collections::BTreeMap;
use std::path::Path;

#[test]
fn test_tc_krx_013_ffmpeg_cli_arguments_and_astats_parser() {
    let input = Path::new("input.mp4");
    let audio_out = Path::new("audio.wav");

    let extract_args = ProcessFfmpegRunner::build_extract_audio_args(input, audio_out);
    assert_eq!(extract_args[0], "-y");
    assert_eq!(extract_args[1], "-i");
    assert!(extract_args.contains(&"-vn".to_string()));
    assert!(extract_args.contains(&"pcm_s16le".to_string()));
    assert!(extract_args.contains(&"44100".to_string()));

    let render_args = ProcessFfmpegRunner::build_short_render_args(
        input,
        "filter_spec",
        10.0,
        60.0,
        21,
        192,
        Path::new("short.mp4"),
    );
    assert!(render_args.contains(&"-crf".to_string()));
    assert!(render_args.contains(&"21".to_string()));
    assert!(render_args.contains(&"192k".to_string()));
    assert!(render_args.contains(&"+faststart".to_string()));

    let log = "\
[Parsed_astats_0 @ 000001] pts_time: 1.000
[Parsed_astats_0 @ 000001] Channel: 1
[Parsed_astats_0 @ 000001] RMS level dB: -44.000000
[Parsed_astats_0 @ 000001] pts_time: 351.000
[Parsed_astats_0 @ 000001] Channel: 1
[Parsed_astats_0 @ 000001] RMS level dB: -22.000000";

    let samples = ProcessFfmpegRunner::parse_astats_rms_log(log).unwrap();
    assert_eq!(samples.len(), 2);
    assert_relative_eq!(samples[0].timestamp_seconds, 1.0);
    assert_relative_eq!(samples[0].rms_dbfs, -44.0);
    assert_relative_eq!(samples[1].timestamp_seconds, 351.0);
    assert_relative_eq!(samples[1].rms_dbfs, -22.0);
}

#[test]
fn test_tc_krx_014_ollama_protocol_and_fallback() {
    let config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json")).unwrap();

    let payload = OllamaProtocolBuilder::build_generate_payload(
        &config.llm_ollama.primary_model,
        "Analyseer deze preek",
        "Je bent een theoloog",
        &config.llm_ollama,
    );
    assert_eq!(payload["model"], "qwen3.5:9b");
    assert_eq!(payload["format"], "json");
    assert_eq!(payload["options"]["temperature"], 0.2);
    assert_eq!(payload["options"]["num_ctx"], 16384);

    let boundary_json = r#"{
        "start_seconds": 351.0,
        "end_seconds": 1800.0,
        "confidence": 0.98,
        "rationale": "Preek begint na inleiding op 05:51"
    }"#;
    let boundary = OllamaProtocolBuilder::parse_boundary_response(boundary_json).unwrap();
    assert_relative_eq!(boundary.start_seconds, 351.0);
    assert_relative_eq!(boundary.confidence, 0.98);

    let client = OllamaClient::new(config.llm_ollama);
    let used_models = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let models_clone = used_models.clone();

    let result = client.execute_with_fallback(|model| {
        models_clone.lock().unwrap().push(model.to_string());
        if model == "qwen3.5:9b" {
            Err(KeryxError::Config("OOM on primary model".to_string()))
        } else {
            Ok("fallback_success")
        }
    });

    assert_eq!(result.unwrap(), "fallback_success");
    let called = used_models.lock().unwrap().clone();
    assert_eq!(called, vec!["qwen3.5:9b", "gemma4:latest"]);
}

#[test]
fn test_tc_krx_015_whisper_transcript_and_srt_generation() {
    let transcript = WhisperTranscript {
        language: "nl".to_string(),
        segments: vec![
            WhisperSegment {
                id: 1,
                start: 10.0,
                end: 14.5,
                text: "In de buik lezen we over de beloften aan Jozef".to_string(),
                words: vec![
                    WhisperWord { word: "In".to_string(), start: 10.0, end: 10.5 },
                    WhisperWord { word: "de".to_string(), start: 10.5, end: 10.8 },
                    WhisperWord { word: "buik".to_string(), start: 10.8, end: 11.5 },
                ],
            },
            WhisperSegment {
                id: 2,
                start: 15.0,
                end: 19.0,
                text: "voor iedereen die thuis mij luistert vandaag".to_string(),
                words: Vec::new(),
            },
        ],
    };

    let mut corrections = BTreeMap::new();
    corrections.insert("de buik".to_string(), "de Bijbel".to_string());
    corrections.insert("Jozef".to_string(), "Jozua".to_string());
    corrections.insert(
        "thuis mij luistert".to_string(),
        "thuis meeluistert".to_string(),
    );

    let service = WhisperTranscriptService;
    let srt = service
        .build_srt_for_window(&transcript, 10.0, 20.0, 32, &corrections)
        .unwrap();

    assert!(srt.starts_with("1\n"));
    assert!(srt.contains("00:00:00,000 --> 00:00:04,500"));
    assert!(srt.contains("In de Bijbel lezen we over de\nbeloften aan Jozua"));
    assert!(srt.contains("meeluistert"));
}

#[test]
fn test_tc_krx_016_youtube_oauth_token_and_payload_builder() {
    let config = YouTubeOAuthConfig {
        keyring_service: "SermonProcessor".to_string(),
        keyring_token_key: "youtube_oauth_token".to_string(),
        required_scopes: vec![
            "https://www.googleapis.com/auth/youtube.readonly".to_string(),
            "https://www.googleapis.com/auth/youtube.upload".to_string(),
            "https://www.googleapis.com/auth/youtube.force-ssl".to_string(),
        ],
        max_tags_total_chars: 500,
    };

    let valid_token = OAuthTokenRecord {
        access_token: "ya29.test_token".to_string(),
        token_type: "Bearer".to_string(),
        expires_in: 3600,
        refresh_token: Some("1//refresh".to_string()),
        scope: "https://www.googleapis.com/auth/youtube.readonly https://www.googleapis.com/auth/youtube.upload https://www.googleapis.com/auth/youtube.force-ssl".to_string(),
    };
    assert!(valid_token.has_all_required_scopes(&config));

    let missing_token = OAuthTokenRecord {
        access_token: "ya29.test_token".to_string(),
        token_type: "Bearer".to_string(),
        expires_in: 3600,
        refresh_token: None,
        scope: "https://www.googleapis.com/auth/youtube.readonly https://www.googleapis.com/auth/youtube.upload".to_string(),
    };
    assert!(!missing_token.has_all_required_scopes(&config));

    let insert_body = YouTubePayloadBuilder::build_insert_video_body(
        "Preek Jozua 1",
        "Beschrijving met vergrendelde footer",
        &["preek".to_string(), "jozua".to_string()],
        "29",
        "public",
    );
    assert_eq!(insert_body["snippet"]["title"], "Preek Jozua 1");
    assert_eq!(insert_body["snippet"]["categoryId"], "29");
    assert_eq!(insert_body["status"]["privacyStatus"], "public");

    let update_body = YouTubePayloadBuilder::build_update_video_body(
        "yz3I2ThVNU0",
        "Preek Jozua 1 (Bewerkt)",
        "Nieuwe beschrijving",
        &["preek".to_string()],
        "29",
    );
    assert_eq!(update_body["id"], "yz3I2ThVNU0");
    assert_eq!(update_body["snippet"]["categoryId"], "29");
}

#[test]
fn test_tc_krx_024_podcast_rss_xml_and_r2_upload_descriptors() {
    let profile = ChurchProfile::load_from_path(Path::new("config/church_profile.json")).unwrap();
    let episodes = vec![PodcastEpisodeMeta {
        episode_guid: "ebg-baken-2026-11-01-jozua-6".to_string(),
        title: "Jozua 6 — Cherem en de Ban in het Oude Testament".to_string(),
        speaker: "Ds. Jaco Oversluizen".to_string(),
        description: "Preek over Gods heiligheid & toewijding bij Jericho.".to_string(),
        pub_date_rfc2822: "Sun, 01 Nov 2026 10:00:00 +0100".to_string(),
        audio_url: "https://media.ebghetbaken.nl/episodes/2026-11-01-jozua-6.mp3".to_string(),
        audio_length_bytes: 54_820_192,
        duration_seconds: 2360,
        chapters: vec![
            ChapterItem::new("00:00", "Schriftlezing Jozua 6"),
            ChapterItem::new("05:51", "De betekenis van Cherem"),
        ],
    }];

    let rss_xml = PodcastFeedBuilder::build_rss_xml(
        &profile,
        "https://media.ebghetbaken.nl/podcast.xml",
        "https://media.ebghetbaken.nl/cover.jpg",
        &episodes,
    )
    .expect("RSS 2.0 XML generation must succeed");

    assert!(rss_xml.contains(r#"<rss version="2.0""#));
    assert!(rss_xml.contains("xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\""));
    assert!(rss_xml.contains("<language>nl-NL</language>"));
    assert!(rss_xml.contains("Evangelische Baptistengemeente Het Baken"));
    assert!(rss_xml.contains("https://www.ebghetbaken.nl"));
    assert!(rss_xml.contains("<itunes:author>Ds. Jaco Oversluizen</itunes:author>"));
    assert!(rss_xml.contains(
        r#"<enclosure url="https://media.ebghetbaken.nl/episodes/2026-11-01-jozua-6.mp3" length="54820192" type="audio/mpeg"/>"#
    ));
    assert!(rss_xml.contains("<itunes:duration>00:39:20</itunes:duration>"));
    assert!(rss_xml.contains("00:00 Schriftlezing Jozua 6"));
    assert!(rss_xml.contains("heiligheid &amp; toewijding"));

    let (mp3_desc, xml_desc) = PodcastFeedBuilder::build_r2_upload_descriptors(
        "keryx-baken-podcast",
        "https://media.ebghetbaken.nl",
        "2026-11-01-jozua-6",
    )
    .unwrap();
    assert_eq!(mp3_desc.bucket, "keryx-baken-podcast");
    assert_eq!(mp3_desc.object_key, "episodes/2026-11-01-jozua-6.mp3");
    assert_eq!(mp3_desc.content_type, "audio/mpeg");
    assert_eq!(xml_desc.object_key, "podcast.xml");
    assert_eq!(xml_desc.content_type, "application/rss+xml");
}

#[test]
fn test_tc_krx_025_socials_publisher_four_platforms_and_whatsapp() {
    let post = ShortSocialPost {
        title: "Bij geen van beide! — Wie staat er aan jouw kant?".to_string(),
        caption: "Als Jozua de bevelhebber van het leger van de HEER ontmoet, klinkt een onverwacht antwoord.".to_string(),
        hashtags: vec!["#preek".to_string(), "#jozua".to_string(), "#geloof".to_string()],
        video_url: "https://media.ebghetbaken.nl/shorts/2026-11-01-short-1.mp4".to_string(),
        sermon_youtube_url: "https://youtu.be/YTXGTFGjgu0".to_string(),
        schedule: PublishSchedule::Scheduled {
            publish_at_iso8601: "2026-11-02T19:00:00Z".to_string(),
        },
        platforms: vec![
            SocialPlatform::YouTubeShorts,
            SocialPlatform::InstagramReels,
            SocialPlatform::FacebookReels,
            SocialPlatform::TikTok,
        ],
    };

    let ig_payload = SocialsPublisher::build_instagram_reels_payload(&post, "17841400000").unwrap();
    assert_eq!(ig_payload["media_type"], "REELS");
    assert_eq!(ig_payload["share_to_feed"], true);
    assert_eq!(
        ig_payload["video_url"],
        "https://media.ebghetbaken.nl/shorts/2026-11-01-short-1.mp4"
    );
    assert!(ig_payload["caption"].as_str().unwrap().contains("#preek #jozua #geloof"));

    let fb_payload = SocialsPublisher::build_facebook_reels_payload(&post, "1092837465").unwrap();
    assert_eq!(fb_payload["page_id"], "1092837465");
    assert_eq!(fb_payload["upload_phase"], "start");
    assert_eq!(fb_payload["scheduled_publish_time"], "2026-11-02T19:00:00Z");

    let tt_payload = SocialsPublisher::build_tiktok_publish_payload(&post).unwrap();
    assert_eq!(tt_payload["endpoint"], "/v2/post/publish/video/init/");
    assert_eq!(tt_payload["post_info"]["privacy_level"], "PUBLIC_TO_EVERYONE");
    assert_eq!(tt_payload["source_info"]["source"], "PULL_FROM_URL");

    let yt_payload = SocialsPublisher::build_youtube_short_payload(&post, "29").unwrap();
    assert_eq!(yt_payload["status"]["privacyStatus"], "private");
    assert_eq!(yt_payload["status"]["publishAt"], "2026-11-02T19:00:00Z");
    assert!(yt_payload["snippet"]["title"].as_str().unwrap().contains("#Shorts"));

    let wa_text = SocialsPublisher::format_whatsapp_share_text(
        &post,
        "Ds. Jaco Oversluizen",
        "https://www.ebghetbaken.nl",
    );
    assert!(wa_text.contains("*Bij geen van beide!"));
    assert!(wa_text.contains("Ds. Jaco Oversluizen"));
    assert!(wa_text.contains("https://youtu.be/YTXGTFGjgu0"));
    assert!(wa_text.contains("https://www.ebghetbaken.nl"));

    let mut invalid_post = post.clone();
    invalid_post.video_url = "   ".to_string();
    assert!(SocialsPublisher::build_facebook_reels_payload(&invalid_post, "1092837465").is_err());
    assert!(SocialsPublisher::build_instagram_reels_payload(&invalid_post, "17841400000").is_err());
    assert!(SocialsPublisher::build_tiktok_publish_payload(&invalid_post).is_err());

    let mut invalid_sched = post.clone();
    invalid_sched.schedule = PublishSchedule::Scheduled {
        publish_at_iso8601: "".to_string(),
    };
    assert!(SocialsPublisher::build_youtube_short_payload(&invalid_sched, "29").is_err());
    assert!(SocialsPublisher::build_facebook_reels_payload(&invalid_sched, "1092837465").is_err());
}

#[test]
fn test_tc_krx_026_zero_python_preflight_and_yt_dlp_updater() {
    assert!(PreflightVerifier::has_zero_python_dependency());
    let tools = PreflightVerifier::required_tools();
    assert_eq!(tools.len(), 6);
    assert!(tools.iter().any(|t| t.kind == ExternalToolKind::Ffmpeg));
    assert!(tools.iter().any(|t| t.kind == ExternalToolKind::Ffprobe));
    assert!(tools.iter().any(|t| t.kind == ExternalToolKind::YtDlp));
    assert!(tools.iter().any(|t| t.kind == ExternalToolKind::DeepFilter));
    assert!(tools.iter().any(|t| t.kind == ExternalToolKind::WhisperCli));
    assert!(tools.iter().any(|t| t.kind == ExternalToolKind::Ollama));

    for tool in &tools {
        assert!(PreflightVerifier::verify_tool_spec(tool).is_ok());
    }
    assert_eq!(PreflightVerifier::build_yt_dlp_self_update_args(), vec!["-U".to_string()]);
}

#[test]
fn test_tc_krx_030_media_inspector_ffprobe_parser_and_frame_extraction() {
    let input = Path::new("D:\\Video\\YTXGTFGjgu0_raw.mp4");
    let probe_args = MediaInspector::build_ffprobe_json_args(input);
    assert_eq!(probe_args[0], "-v");
    assert_eq!(probe_args[1], "quiet");
    assert!(probe_args.contains(&"-print_format".to_string()));
    assert!(probe_args.contains(&"json".to_string()));
    assert!(probe_args.contains(&"-show_format".to_string()));
    assert!(probe_args.contains(&"-show_streams".to_string()));

    let sample_probe_json = r#"{
        "streams": [
            { "codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080 },
            { "codec_type": "audio", "codec_name": "aac", "sample_rate": "48000" }
        ],
        "format": { "duration": "2595.420000" }
    }"#;
    let meta = MediaInspector::parse_ffprobe_json(sample_probe_json).unwrap();
    assert_relative_eq!(meta.duration_seconds, 2595.42);
    assert_eq!(meta.width, 1920);
    assert_eq!(meta.height, 1080);
    assert_eq!(meta.video_codec, "h264");
    assert_eq!(meta.audio_codec, "aac");
    assert_eq!(meta.sample_rate_hz, 48000);

    let invalid_probe_json = r#"{"streams": [], "format": {"duration": "0.0"}}"#;
    assert!(MediaInspector::parse_ffprobe_json(invalid_probe_json).is_err());

    let stream_dur_json = r#"{
        "streams": [
            { "codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080, "duration": "1845.25" }
        ]
    }"#;
    let stream_meta = MediaInspector::parse_ffprobe_json(stream_dur_json).unwrap();
    assert_relative_eq!(stream_meta.duration_seconds, 1845.25);

    let frame_out = Path::new("D:\\Video\\frame_840.png");
    assert!(MediaInspector::execute_video_frame_extract(Path::new("ffmpeg"), input, -5.0, frame_out).is_err());
    assert!(MediaInspector::execute_video_frame_extract(Path::new("ffmpeg"), input, f64::NAN, frame_out).is_err());

    let frame_args = MediaInspector::build_video_frame_extract_args(input, 840.0, frame_out);
    assert_eq!(frame_args[0], "-y");
    assert_eq!(frame_args[1], "-ss");
    assert_eq!(frame_args[2], "840.00");
    assert!(frame_args.contains(&"-frames:v".to_string()));
    assert!(frame_args.contains(&"1".to_string()));

    let profile = ChurchProfile::load_from_path(Path::new("config/church_profile.json")).unwrap();
    let filter = keryx::domain::ShortsCompositor::build_stack_filter_complex(
        &profile,
        "input.mp4",
        "logo.png",
        "out",
    );
    let short_preview_out = Path::new("D:\\Video\\short_midpoint_preview.png");
    let short_preview_args = MediaInspector::build_short_midpoint_preview_args(
        input,
        &filter,
        840.0,
        912.0,
        short_preview_out,
    )
    .unwrap();
    assert!(short_preview_args.contains(&"876.00".to_string()));
    assert!(short_preview_args.contains(&"-frames:v".to_string()));
    assert!(MediaInspector::build_short_midpoint_preview_args(
        input,
        &filter,
        900.0,
        840.0,
        short_preview_out
    )
    .is_err());
}

#[test]
fn test_tc_krx_032_waveform_extraction_single_input_compositor_and_live_mp4_probe() {
    let mut pcm_bytes = Vec::new();
    for i in 0..6400 {
        let sample: i16 = if i % 200 < 100 { 12000 } else { 2000 };
        pcm_bytes.extend_from_slice(&sample.to_le_bytes());
    }
    let bars = MediaInspector::compute_waveform_from_pcm_s16le(&pcm_bytes, 64);
    assert_eq!(bars.len(), 64);
    assert!(bars.iter().all(|&b| (0.05..=0.95).contains(&b)));

    let profile = ChurchProfile::load_from_path(Path::new("config/church_profile.json")).unwrap();
    let single_fc = keryx::domain::ShortsCompositor::build_single_input_stack_filter_complex(
        &profile,
        "out",
        Some(84.0),
    );
    assert!(!single_fc.contains("[1:v]"));
    assert!(single_fc.contains("[0:v]crop=390:185:1520:890"));
    assert!(single_fc.ends_with("setsar=1:1,setdar=9/16[out]"));

    let real_mp4 = Path::new("E:\\SermonProcessor\\Temp\\Clips\\YTXGTFGjgu0_sermon.mp4");
    if real_mp4.exists() {
        let probe = MediaInspector::probe_media_file(Path::new("ffprobe"), real_mp4).unwrap();
        assert_relative_eq!(probe.duration_seconds, 3849.0, epsilon = 1.0);
        assert_eq!(probe.width, 1920);
        assert_eq!(probe.height, 1080);

        let tmp = tempfile::tempdir().unwrap();
        let playhead_png = tmp.path().join("live_playhead.png");
        MediaInspector::execute_video_frame_extract(Path::new("ffmpeg"), real_mp4, 2140.0, &playhead_png).unwrap();
        let (pw, ph, prgba) = MediaInspector::decode_image_rgba(&playhead_png).unwrap();
        assert_eq!((pw, ph), (1920, 1080));
        assert_eq!(prgba.len(), (1920 * 1080 * 4) as usize);

        let short_png = tmp.path().join("live_short_9x16.png");
        MediaInspector::execute_short_midpoint_preview(
            Path::new("ffmpeg"),
            real_mp4,
            &single_fc,
            2120.0,
            2180.0,
            &short_png,
        )
        .unwrap();
        let (sw, sh, srgba) = MediaInspector::decode_image_rgba(&short_png).unwrap();
        assert_eq!((sw, sh), (1080, 1920));
        assert_eq!(srgba.len(), (1080 * 1920 * 4) as usize);
    }
}
