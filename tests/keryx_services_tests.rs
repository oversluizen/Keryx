//! Normative COTS Testsuite for Keryx Execution Services and Orchestrator (TC-KRX-013 .. TC-KRX-017).
//!
//! Grounded in `SPEC-001-KERYX-ARCHITECTURE-AND-WORKFLOW.md` and `GL-1015`.

use approx::assert_relative_eq;
use keryx::config::{ChurchProfile, KeryxConfig, YouTubeOAuthConfig};
use keryx::domain::KeryxWorkflowState;
use keryx::error::KeryxError;
use keryx::services::{
    FfmpegServiceTrait, LlmServiceTrait, LoudnessSample, OAuthTokenRecord, OllamaClient,
    OllamaProtocolBuilder, PipelineOrchestrator, ProcessFfmpegRunner, SermonAnalysisResult,
    SermonBoundaryProposal, ShortHighlightProposal, WhisperSegment, WhisperServiceTrait,
    WhisperTranscript, WhisperTranscriptService, WhisperWord, YouTubePayloadBuilder,
    YouTubeServiceTrait,
};
use keryx::storage::KeryxRepository;
use std::collections::HashMap;
use std::path::Path;

// Mock implementations for mockall in integration tests
mockall::mock! {
    pub FfmpegService {}
    impl FfmpegServiceTrait for FfmpegService {
        fn extract_audio(&self, input_video: &Path, output_audio: &Path) -> Result<(), KeryxError>;
        fn measure_loudness(&self, input_audio: &Path) -> Result<Vec<LoudnessSample>, KeryxError>;
        fn restore_and_mux(&self, input_video: &Path, filter_complex: &str, output_video: &Path) -> Result<(), KeryxError>;
        fn generate_preview_frame(&self, input_video: &Path, filter_complex: &str, timestamp_seconds: f64, output_image: &Path) -> Result<(), KeryxError>;
        fn render_short(&self, input_video: &Path, filter_complex: &str, start_seconds: f64, duration_seconds: f64, crf: u32, bitrate_kbps: u32, output_mp4: &Path) -> Result<(), KeryxError>;
    }
}

mockall::mock! {
    pub WhisperService {}
    impl WhisperServiceTrait for WhisperService {
        fn transcribe(&self, audio_path: &Path) -> Result<WhisperTranscript, KeryxError>;
        fn build_srt_for_window(&self, transcript: &WhisperTranscript, start_sec: f64, end_sec: f64, max_chars_per_line: usize, corrections: &HashMap<String, String>) -> Result<String, KeryxError>;
    }
}

mockall::mock! {
    pub LlmService {}
    impl LlmServiceTrait for LlmService {
        fn detect_boundaries(&self, transcript_snippet: &str, source_text: &str) -> Result<SermonBoundaryProposal, KeryxError>;
        fn analyze_sermon(&self, full_transcript: &str, source_text: &str) -> Result<SermonAnalysisResult, KeryxError>;
        fn propose_shorts(&self, full_transcript: &str) -> Result<Vec<ShortHighlightProposal>, KeryxError>;
    }
}

mockall::mock! {
    pub YouTubeService {}
    impl YouTubeServiceTrait for YouTubeService {
        fn insert_video(&self, video_path: &Path, title: &str, description: &str, tags: &[String], privacy: &str) -> Result<String, KeryxError>;
        fn update_video_description(&self, video_id: &str, description: &str) -> Result<(), KeryxError>;
    }
}

// ============================================================================
// TC-KRX-013: FFmpeg CLI Invariants & ASTats Parser
// ============================================================================

#[test]
fn test_tc_krx_013_ffmpeg_cli_arguments_and_astats_parser() {
    let input = Path::new("input.mp4");
    let audio_out = Path::new("audio.wav");

    // 1. Audio extraction CLI arguments
    let extract_args = ProcessFfmpegRunner::build_extract_audio_args(input, audio_out);
    assert_eq!(extract_args[0], "-y");
    assert_eq!(extract_args[1], "-i");
    assert!(extract_args.contains(&"-vn".to_string()));
    assert!(extract_args.contains(&"pcm_s16le".to_string()));
    assert!(extract_args.contains(&"44100".to_string()));

    // 2. Short render arguments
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

    // 3. astats RMS log parser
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

// ============================================================================
// TC-KRX-014: Local Ollama LLM Protocol & Fallback
// ============================================================================

#[test]
fn test_tc_krx_014_ollama_protocol_and_fallback() {
    let config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json")).unwrap();

    // 1. JSON Request Payload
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

    // 2. Response parsing
    let boundary_json = r#"{
        "start_seconds": 351.0,
        "end_seconds": 1800.0,
        "confidence": 0.98,
        "rationale": "Preek begint na inleiding op 05:51"
    }"#;
    let boundary = OllamaProtocolBuilder::parse_boundary_response(boundary_json).unwrap();
    assert_relative_eq!(boundary.start_seconds, 351.0);
    assert_relative_eq!(boundary.confidence, 0.98);

    // 3. Fallback logic test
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

// ============================================================================
// TC-KRX-015: Whisper Transcript & Word-Bounded SRT
// ============================================================================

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
                    WhisperWord {
                        word: "In".to_string(),
                        start: 10.0,
                        end: 10.5,
                    },
                    WhisperWord {
                        word: "de".to_string(),
                        start: 10.5,
                        end: 10.8,
                    },
                    WhisperWord {
                        word: "buik".to_string(),
                        start: 10.8,
                        end: 11.5,
                    },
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

    let mut corrections = HashMap::new();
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

    // Invariant: Subtitles are indexed starting at 1
    assert!(srt.starts_with("1\n"));
    // Relative timestamp: starts at 00:00:00,000
    assert!(srt.contains("00:00:00,000 --> 00:00:04,500"));
    // Corrections applied and lines wrapped at max_chars_per_line (32)
    assert!(srt.contains("In de Bijbel lezen we over de\nbeloften aan Jozua"));
    assert!(srt.contains("meeluistert"));
}

// ============================================================================
// TC-KRX-016: YouTube OAuth Token & REST Payload Builder
// ============================================================================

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

    // 1. Token validation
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

    // 2. videos.insert payload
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

    // 3. videos.update payload (in-place description update)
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

// ============================================================================
// TC-KRX-017: End-to-End Pipeline Orchestrator with 3 Gates
// ============================================================================

#[test]
fn test_tc_krx_017_pipeline_orchestrator_gates_lifecycle() {
    let config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json")).unwrap();
    let profile = ChurchProfile::load_from_path(Path::new("config/church_profile.json")).unwrap();
    let repo = KeryxRepository::open_in_memory().unwrap();

    let mut mock_ffmpeg = MockFfmpegService::new();
    let mut mock_whisper = MockWhisperService::new();
    let mut mock_llm = MockLlmService::new();
    let mut mock_yt = MockYouTubeService::new();

    // Expectations setup
    mock_ffmpeg.expect_extract_audio().returning(|_, _| Ok(()));
    mock_ffmpeg.expect_measure_loudness().returning(|_| {
        Ok(vec![
            LoudnessSample {
                timestamp_seconds: 0.0,
                rms_dbfs: -44.0,
            },
            LoudnessSample {
                timestamp_seconds: 351.0,
                rms_dbfs: -22.0,
            },
        ])
    });
    mock_whisper.expect_transcribe().returning(|_| {
        Ok(WhisperTranscript {
            language: "nl".to_string(),
            segments: Vec::new(),
        })
    });
    mock_ffmpeg
        .expect_restore_and_mux()
        .returning(|_, _, _| Ok(()));
    mock_llm.expect_analyze_sermon().returning(|_, _| {
        Ok(SermonAnalysisResult {
            title: "Moed in Onzekere Tijden".to_string(),
            bible_references: vec!["Jozua 1".to_string()],
            chapters: vec![keryx::services::ChapterMarkerDto {
                timestamp_str: "00:00".to_string(),
                title: "Inleiding".to_string(),
            }],
            summary: "Preek samenvatting".to_string(),
        })
    });
    mock_llm.expect_propose_shorts().returning(|_| {
        Ok(vec![ShortHighlightProposal {
            title: "Short1".to_string(),
            start_seconds: 10.0,
            end_seconds: 55.0,
            hook_caption: "Hook".to_string(),
            rationale: "Rationale".to_string(),
        }])
    });
    mock_ffmpeg
        .expect_generate_preview_frame()
        .returning(|_, _, _, _| Ok(()));
    mock_ffmpeg
        .expect_render_short()
        .returning(|_, _, _, _, _, _, _| Ok(()));
    mock_yt
        .expect_update_video_description()
        .returning(|_, _| Ok(()));

    let mut orchestrator = PipelineOrchestrator::new(
        config,
        profile,
        repo,
        mock_whisper,
        mock_ffmpeg,
        mock_llm,
        mock_yt,
    );

    // Initial state: Step 1 & 2
    let video_file = Path::new("livestream.mp4");
    orchestrator
        .step1_and_2_ingest_and_detect_zones(video_file, None)
        .unwrap();
    assert_eq!(
        orchestrator.workflow.current_state,
        KeryxWorkflowState::IngestingAndCutting
    );

    // Step 3 & 4 must fail without Gate 1 approval
    let err1 = orchestrator.step3_and_4_restore_audio_and_align(
        video_file,
        "Jaco Oversluizen",
        "01-11-2026",
        "https://youtu.be/test",
    );
    assert!(matches!(err1, Err(KeryxError::GateNotApproved { .. })));

    // Approve Gate 1 and proceed
    orchestrator.approve_gate1();
    orchestrator
        .step3_and_4_restore_audio_and_align(
            video_file,
            "Jaco Oversluizen",
            "01-11-2026",
            "https://youtu.be/test",
        )
        .unwrap();
    assert_eq!(
        orchestrator.workflow.current_state,
        KeryxWorkflowState::AligningAndMetadata
    );

    // Step 5 must fail without Gate 2 approval
    let err2 = orchestrator.step5_generate_shorts_previews(video_file, Path::new("logo.png"));
    assert!(matches!(err2, Err(KeryxError::GateNotApproved { .. })));

    // Approve Gate 2 and generate previews
    orchestrator.approve_gate2();
    orchestrator
        .step5_generate_shorts_previews(video_file, Path::new("logo.png"))
        .unwrap();
    assert_eq!(
        orchestrator.workflow.current_state,
        KeryxWorkflowState::GeneratingShortsPreviews
    );

    // Step 6 must fail without Gate 3 approval
    let err3 = orchestrator.step6_render_and_publish_shorts(video_file, Some("yz3I2ThVNU0"));
    assert!(matches!(err3, Err(KeryxError::GateNotApproved { .. })));

    // Approve Gate 3 and finalize
    orchestrator.approve_gate3();
    orchestrator
        .step6_render_and_publish_shorts(video_file, Some("yz3I2ThVNU0"))
        .unwrap();
    assert_eq!(
        orchestrator.workflow.current_state,
        KeryxWorkflowState::Completed
    );
}
