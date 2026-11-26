//! Normative COTS Testsuite for `WP-WASM / TC-KRX-047`:
//! Optie A Local `whisper-server` HTTP Client (`http://127.0.0.1:8080/inference`),
//! Pure-Rust `hound` PCM Two-Zone Audio Scanner & DSP Restoration Engine,
//! Pure-Rust `image` 1080x1920 9:16 Splitscreen Stack RGBA Compositor,
//! and WebAssembly (`wasm32-unknown-unknown`) + GitHub Pages Workflow (`SC-047-01`..`SC-047-05`).

use approx::assert_relative_eq;
use keryx::config::{ChurchProfile, KeryxConfig};
use keryx::domain::{AudioZoneKind, RedactionMode, RedactionSegment, ShortsCompositor};
use keryx::error::KeryxError;
use keryx::services::{
    HttpBody, HttpRequest, HttpResponse, HttpTransport, PcmDspEngine, WhisperTranscriptService,
};
use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct FakeWhisperServerTransport {
    responses: Mutex<VecDeque<HttpResponse>>,
    requests: Mutex<Vec<HttpRequest>>,
}

impl FakeWhisperServerTransport {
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

impl HttpTransport for FakeWhisperServerTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, KeryxError> {
        self.requests.lock().expect("lock requests").push(request.clone());
        self.responses
            .lock()
            .expect("lock responses")
            .pop_front()
            .ok_or_else(|| KeryxError::Validation(format!("unexpected request to {}", request.url)))
    }
}

/// Generates an in-memory 20-second 16-bit mono PCM `.wav` buffer via `hound`:
/// - `0..10s`: quiet 440 Hz tone at amplitude `300` (`~-40 dBFS`, `ClosedMic`)
/// - `10..20s`: normal 440 Hz tone at amplitude `4000` (`~-18 dBFS`, `OpenMic`)
fn synthesize_two_zone_pcm_wav_bytes(sample_rate: u32) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).expect("wav writer");
        let total_samples = sample_rate * 20;
        let split_sample = sample_rate * 10;
        for i in 0..total_samples {
            let amp: f64 = if i < split_sample { 300.0 } else { 4000.0 };
            let phase = 2.0 * std::f64::consts::PI * 440.0 * (i as f64) / (sample_rate as f64);
            let sample = (amp * phase.sin()).round().clamp(i16::MIN as f64, i16::MAX as f64) as i16;
            writer.write_sample(sample).expect("write sample");
        }
        writer.finalize().expect("finalize wav");
    }
    cursor.into_inner()
}

#[test]
fn test_tc_krx_047_optie_a_whisper_server_http_inference_and_error_handling() {
    let config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
        .expect("load keryx_config.json");
    assert_eq!(config.whisper.server_endpoint_url, "http://127.0.0.1:8080");

    let wav_bytes = synthesize_two_zone_pcm_wav_bytes(8000);
    let server_json = serde_json::json!({
        "task": "transcribe",
        "language": "nl",
        "duration": 20.0,
        "segments": [
            {
                "id": 0,
                "start": 0.5,
                "end": 9.8,
                "text": "Gemeente, vandaag lezen wij Jozua 6 vers zeventien.",
                "words": [
                    {"word": "Gemeente,", "start": 0.5, "end": 1.4},
                    {"word": "Jozua", "start": 4.0, "end": 5.2}
                ]
            },
            {
                "id": 0,
                "start": 10.2,
                "end": 19.5,
                "text": "Bij geen van beide! Ik ben de bevelhebber van het leger van de HEER."
            }
        ]
    });

    // SC-047-01: Optie A whisper-server HTTP inference on http://127.0.0.1:8080/inference
    let transport = FakeWhisperServerTransport::with_responses(vec![HttpResponse {
        status: 200,
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body: server_json.to_string(),
    }]);

    let transcript = WhisperTranscriptService::transcribe_via_server(
        transport.as_ref(),
        &config.whisper.server_endpoint_url,
        &wav_bytes,
        &config.whisper,
    )
    .expect("Optie A whisper-server HTTP transcription must succeed");

    assert_eq!(transcript.language, "nl");
    assert_eq!(transcript.segments.len(), 2);
    assert_eq!(transcript.segments[0].id, 1);
    assert_eq!(transcript.segments[1].id, 2);

    let reqs = transport.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].url, "http://127.0.0.1:8080/inference");
    let ct = reqs[0].header("Content-Type").expect("multipart content-type header");
    assert!(ct.starts_with("multipart/form-data; boundary="));
    if let HttpBody::Bytes(ref body_bytes) = reqs[0].body {
        let body_lossy = String::from_utf8_lossy(body_bytes);
        assert!(body_lossy.contains("name=\"response_format\""));
        assert!(body_lossy.contains("verbose_json"));
        assert!(body_lossy.contains("name=\"language\""));
        assert!(body_lossy.contains("RIFF"));
    } else {
        panic!("expected multipart HttpBody::Bytes");
    }

    // SC-047-02: Unreachable or HTTP 500 whisper-server returns clear Dutch Validation error
    let fail_transport = FakeWhisperServerTransport::with_responses(vec![HttpResponse {
        status: 500,
        headers: Vec::new(),
        body: "whisper-server CUDA error".to_string(),
    }]);
    let err = WhisperTranscriptService::transcribe_via_server(
        fail_transport.as_ref(),
        &config.whisper.server_endpoint_url,
        &wav_bytes,
        &config.whisper,
    )
    .expect_err("HTTP 500 from whisper-server must fail");
    assert!(err.to_string().contains("whisper-server"));
}

#[test]
fn test_tc_krx_047_pure_rust_pcm_two_zone_dsp_and_redaction_engine() {
    let mut config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
        .expect("load keryx_config.json");
    config.audio_restoration.min_zone_duration_seconds = 3.0;

    let raw_wav = synthesize_two_zone_pcm_wav_bytes(8000);
    let redactions = vec![
        RedactionSegment::new(2.0, 4.0, RedactionMode::MuteAudio, "Gedempte naam"),
        RedactionSegment::new(14.0, 16.0, RedactionMode::SpliceCut, "Geknipt intermezzo"),
    ];

    // SC-047-03: Pure-Rust PCM two-zone scan, fixed linear gain, cosine crossfade, MuteAudio & SpliceCut
    let report = PcmDspEngine::scan_and_restore_pcm_wav_bytes(
        &raw_wav,
        0.0,
        20.0,
        &redactions,
        &config.audio_restoration,
    )
    .expect("pure-Rust PCM two-zone scan and restoration must succeed");

    assert_eq!(report.scan.zones.len(), 2);
    assert_eq!(report.scan.zones[0].kind, AudioZoneKind::ClosedMic);
    assert_eq!(report.scan.zones[1].kind, AudioZoneKind::OpenMic);
    assert_relative_eq!(report.scan.zone_split_sec, 10.0, epsilon = 1.0);
    assert_relative_eq!(report.net_duration_sec, 18.0, epsilon = 0.2);

    // Inspect restored WAV via hound: net duration must be 18.0s (20s - 2s SpliceCut),
    // muted window [2..4s] must have RMS == 0.0, and ClosedMic [5..9s] must be boosted > 3x over raw
    let mut reader = hound::WavReader::new(Cursor::new(&report.restored_wav_bytes))
        .expect("read restored wav bytes");
    let sr = reader.spec().sample_rate as usize;
    let samples: Vec<i16> = reader
        .samples::<i16>()
        .collect::<Result<Vec<i16>, _>>()
        .expect("collect restored pcm samples");
    assert_eq!(samples.len(), sr * 18);

    let muted_slice = &samples[sr * 2 + 100..sr * 4 - 100];
    assert!(
        muted_slice.iter().all(|&s| s == 0),
        "MuteAudio interval [2..4s] must be 100% zeroed in pure-Rust PCM DSP engine"
    );

    let boosted_slice = &samples[sr * 5..sr * 9];
    let sum_sq: f64 = boosted_slice.iter().map(|&s| (s as f64) * (s as f64)).sum();
    let boosted_rms = (sum_sq / (boosted_slice.len() as f64)).sqrt();
    assert!(
        boosted_rms > 1500.0,
        "ClosedMic zone must be boosted by fixed linear gain (got RMS {boosted_rms:.1})"
    );
}

#[test]
fn test_tc_krx_047_pure_rust_9x16_splitscreen_stack_rgba_compositor() {
    let profile = ChurchProfile::load_from_path(Path::new("config/church_profile.json"))
        .expect("load church_profile.json");
    let (src_w, src_h) = (1920u32, 1080u32);
    let mut src_rgba = vec![0u8; (src_w * src_h * 4) as usize];

    // Paint distinct RGB colors into slide_rect (Red) and camera_rect (Green)
    for y in 0..src_h {
        for x in 0..src_w {
            let idx = ((y * src_w + x) * 4) as usize;
            let in_slide = x >= profile.source_video_geometry.slide_rect.x
                && x < profile.source_video_geometry.slide_rect.x
                    + profile.source_video_geometry.slide_rect.width
                && y >= profile.source_video_geometry.slide_rect.y
                && y < profile.source_video_geometry.slide_rect.y
                    + profile.source_video_geometry.slide_rect.height;
            let in_cam = x >= profile.source_video_geometry.camera_rect.x
                && x < profile.source_video_geometry.camera_rect.x
                    + profile.source_video_geometry.camera_rect.width
                && y >= profile.source_video_geometry.camera_rect.y
                && y < profile.source_video_geometry.camera_rect.y
                    + profile.source_video_geometry.camera_rect.height;
            if in_slide {
                src_rgba[idx..idx + 4].copy_from_slice(&[220, 40, 40, 255]);
            } else if in_cam {
                src_rgba[idx..idx + 4].copy_from_slice(&[40, 200, 60, 255]);
            } else {
                src_rgba[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }

    // SC-047-04: Pure-Rust 1080x1920 9:16 Splitscreen Stack RGBA composition
    let (out_w, out_h, out_rgba) = ShortsCompositor::compose_9x16_stack_rgba_frame(
        &src_rgba,
        src_w,
        src_h,
        &profile,
        Some(84.0),
    )
    .expect("pure-Rust 9:16 RGBA composition must succeed");

    assert_eq!((out_w, out_h), (1080, 1920));
    assert_eq!(out_rgba.len(), (1080 * 1920 * 4) as usize);

    // Check slide zone center pixel is Red
    let slide_cy = profile.shorts_stack_layout.slide_zone.y
        + profile.shorts_stack_layout.slide_zone.height / 2;
    let slide_px = ((slide_cy * out_w + 540) * 4) as usize;
    assert_eq!(&out_rgba[slide_px..slide_px + 3], &[220, 40, 40]);

    // Check camera zone center pixel is Green
    let cam_cy = profile.shorts_stack_layout.camera_zone.y
        + profile.shorts_stack_layout.camera_zone.height / 2;
    let cam_px = ((cam_cy * out_w + 540) * 4) as usize;
    assert_eq!(&out_rgba[cam_px..cam_px + 3], &[40, 200, 60]);
}

#[test]
fn test_tc_krx_047_wasm_target_assets_and_github_pages_workflow() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let index_html = std::fs::read_to_string(manifest_dir.join("index.html"))
        .expect("index.html must exist for Trunk WASM build");
    assert!(index_html.contains("id=\"keryx_canvas\""));
    assert!(index_html.contains("data-trunk"));

    let trunk_toml = std::fs::read_to_string(manifest_dir.join("Trunk.toml"))
        .expect("Trunk.toml must exist");
    assert!(trunk_toml.contains("index.html"));

    let workflow = std::fs::read_to_string(
        manifest_dir.join(".github/workflows/deploy-wasm-pages.yml"),
    )
    .expect(".github/workflows/deploy-wasm-pages.yml must exist");
    assert!(workflow.contains("wasm32-unknown-unknown"));
    assert!(workflow.contains("trunk build --release"));
    assert!(workflow.contains("actions/deploy-pages"));
}
