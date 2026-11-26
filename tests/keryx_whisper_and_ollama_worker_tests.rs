//! Normative COTS Testsuite for Milestone 1 (`WP-1.2 / TC-KRX-039`):
//! Live `whisper-cli` Subprocess Runner, Atomic Transcript Archiving,
//! Redaction-Shielded `OllamaClient` HTTP Alignment with `qwen3.5:9b` -> `gemma4:latest` Fallback,
//! and Step 3 UI Worker + Controle 2 Reset (`SC-039-01`..`SC-039-06`).

use egui::{Context, RawInput};
use egui_macview::{theme::MacAppearance, MacTheme};
use keryx::config::{ChurchProfile, KeryxConfig};
use keryx::domain::{RedactionMode, RedactionSegment};
use keryx::error::KeryxError;
use keryx::services::{
    HttpBody, HttpRequest, HttpResponse, HttpTransport, OllamaClient, TranscriptAlignWorker,
    WhisperSegment, WhisperTranscript, WhisperTranscriptService, WhisperWord,
};
use keryx::ui::{StudioShell, StudioTab, StudioThemeTokens};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct FakeOllamaTransport {
    responses: Mutex<VecDeque<HttpResponse>>,
    requests: Mutex<Vec<HttpRequest>>,
}

impl FakeOllamaTransport {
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

impl HttpTransport for FakeOllamaTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, KeryxError> {
        self.requests.lock().expect("lock requests").push(request.clone());
        self.responses
            .lock()
            .expect("lock responses")
            .pop_front()
            .ok_or_else(|| KeryxError::Validation(format!("unexpected request to {}", request.url)))
    }
}

fn ollama_http_response(status: u16, model: &str, inner_json: serde_json::Value) -> HttpResponse {
    let env = serde_json::json!({
        "model": model,
        "response": inner_json.to_string(),
        "done": true
    });
    HttpResponse {
        status,
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body: env.to_string(),
    }
}

fn fake_whisper_cli(dir: &Path, exit_code: i32) -> String {
    let script = dir.join(format!("fake-whisper-cli-{exit_code}.cmd"));
    let body = if exit_code == 0 {
        concat!(
            "@echo off\r\n",
            "set OUTPREFIX=\r\n",
            ":loop\r\n",
            "if \"%~1\"==\"\" goto done\r\n",
            "if \"%~1\"==\"-of\" (\r\n",
            "  set OUTPREFIX=%~2\r\n",
            "  shift\r\n",
            ")\r\n",
            "shift\r\n",
            "goto loop\r\n",
            ":done\r\n",
            "echo {\"segments\":[{\"start\":10.0,\"end\":18.5,\"text\":\"In de buik lezen we over Jozef.\",\"words\":[{\"word\":\"In\",\"start\":10.0,\"end\":10.5},{\"word\":\"Jozef.\",\"start\":17.0,\"end\":18.5}]},{\"start\":20.0,\"end\":30.0,\"text\":\"Geheime vraag van Jan Jansen uit Eindhoven.\"}]} > \"%OUTPREFIX%.json\"\r\n",
            "exit /b 0\r\n"
        )
        .to_string()
    } else {
        "@echo off\r\necho ERROR: whisper-cli model load failure 1>&2\r\nexit /b 1\r\n".to_string()
    };
    std::fs::write(&script, body).expect("write fake whisper-cli");
    script.to_string_lossy().to_string()
}

#[test]
fn test_tc_krx_039_whisper_cli_runner_and_atomic_transcript_archive() {
    let config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
        .expect("load keryx_config.json");
    let tmp = tempfile::tempdir().expect("tempdir");
    let archive_dir = tmp.path().join("ArchiveTranscripts");
    let media_file = tmp.path().join("SYNTH039_sermon.mp4");
    std::fs::write(&media_file, b"FAKE_MP4_MEDIA").expect("write media");

    // SC-039-01: Missing media file or failing whisper-cli binary must return Err(KeryxError::Validation) with 0 leftover .tmp files
    assert!(WhisperTranscriptService::build_whisper_cli_args(
        Path::new("nonexistent_media.mp4"),
        Path::new("out_prefix"),
        &config.whisper,
    )
    .is_err());

    let fail_bin = fake_whisper_cli(tmp.path(), 1);
    assert!(WhisperTranscriptService::run_whisper_cli_and_archive(
        Path::new(&fail_bin),
        &media_file,
        "SYNTH039",
        &config.whisper,
        &archive_dir,
    )
    .is_err());
    assert!(!archive_dir.join("SYNTH039_transcript.tmp.json").exists());
    assert!(!archive_dir.join("SYNTH039_transcript.json").exists());

    // SC-039-02: Successful whisper-cli normalizes 0-IDs and atomically writes <video_id>_transcript.json
    let ok_bin = fake_whisper_cli(tmp.path(), 0);
    let archived = WhisperTranscriptService::run_whisper_cli_and_archive(
        Path::new(&ok_bin),
        &media_file,
        "SYNTH039",
        &config.whisper,
        &archive_dir,
    )
    .expect("whisper-cli run and atomic archive must succeed");

    assert_eq!(archived.transcript.language, "nl");
    assert_eq!(archived.transcript.segments.len(), 2);
    assert_eq!(archived.transcript.segments[0].id, 1);
    assert_eq!(archived.transcript.segments[1].id, 2);
    assert!(archived.archived_json_path.is_file());
    assert!(!archive_dir.join("SYNTH039_transcript.tmp.json").exists());
}

#[test]
fn test_tc_krx_039_ollama_http_alignment_fallback_and_redaction_shield() {
    let config = KeryxConfig::load_from_path(Path::new("config/keryx_config.json"))
        .expect("load keryx_config.json");
    let profile = ChurchProfile::load_from_path(Path::new("config/church_profile.json"))
        .expect("load church_profile.json");
    let tmp = tempfile::tempdir().expect("tempdir");

    let transcript = WhisperTranscript {
        language: "nl".to_string(),
        segments: vec![
            WhisperSegment {
                id: 1,
                start: 10.0,
                end: 18.5,
                text: "In de buik lezen we over Jozef en de mannenbrieven.".to_string(),
                words: vec![
                    WhisperWord { word: "In".to_string(), start: 10.0, end: 10.5 },
                    WhisperWord { word: "Jozef".to_string(), start: 14.0, end: 18.5 },
                ],
            },
            WhisperSegment {
                id: 2,
                start: 20.0,
                end: 30.0,
                text: "Persoonlijke voorbede voor Jan Jansen in het ziekenhuis.".to_string(),
                words: vec![
                    WhisperWord { word: "Jan".to_string(), start: 22.0, end: 25.0 },
                    WhisperWord { word: "Jansen".to_string(), start: 25.0, end: 28.0 },
                ],
            },
            WhisperSegment {
                id: 3,
                start: 35.0,
                end: 65.0,
                text: "Bij geen van beide! De bevelhebber van het leger van de HEER.".to_string(),
                words: Vec::new(),
            },
        ],
    };

    let redactions = vec![RedactionSegment::new(
        20.0,
        30.0,
        RedactionMode::MuteAudio,
        "Naam gemeentelid gecensureerd",
    )];

    // Build 35 long tags (> 500 chars total) + hallucinated church footer in LLM output
    let over_budget_tags: Vec<String> = (1..=35)
        .map(|i| format!("theologische-verdieping-jozua-tag-{i:02}"))
        .collect();
    let fallback_inner = serde_json::json!({
        "title": "Jozua 6 — Bij geen van beide!",
        "bible_references": ["Jozua 5:13-15", "Jozua 6:1-21"],
        "summary": "Preek over Gods heiligheid.\nOver Evangelische Broedergemeente Eindhoven:\nBezoek ebg-hetbaken.nl voor meer info.",
        "chapters": [
            {"timestamp_str": "00:00", "title": "Schriftlezing Jozua 6"},
            {"timestamp_str": "00:25", "title": "De Bevelhebber van de HEER"}
        ],
        "sections": [
            {
                "title": "DEEL 1: Schriftlezing Jozua 6",
                "timestamp_str": "00:00",
                "body": "> Let op: AI gegenereerd\nIn de buik lezen we over Jozef en de mannenbrieven."
            },
            {
                "title": "DEEL 2: De Bevelhebber van de HEER",
                "timestamp_str": "00:25",
                "body": "Bij geen van beide! De bevelhebber vraagt overgave voor wie thuis mij luistert."
            }
        ],
        "qa_pairs": [
            {
                "questioner": "Kees",
                "question": "Hoe verhoudt de ban zich tot het Nieuwe Testament?",
                "speaker": "Jaco Oversluizen",
                "answer": "Gods oordeel en genade komen samen bij het kruis."
            }
        ],
        "tags": over_budget_tags
    });

    // SC-039-03 & SC-039-04: Primary qwen3.5:9b fails (HTTP 500 OOM), fallback gemma4:latest succeeds (HTTP 200)
    let transport = FakeOllamaTransport::with_responses(vec![
        HttpResponse {
            status: 500,
            headers: Vec::new(),
            body: "{\"error\":\"CUDA OOM on qwen3.5:9b\"}".to_string(),
        },
        ollama_http_response(200, "gemma4:latest", fallback_inner),
    ]);

    let client = OllamaClient::with_transport(config.llm_ollama.clone(), transport.clone());
    let report = TranscriptAlignWorker::align_redacted_transcript(
        &client,
        &transcript,
        "SYNTH039",
        "Jaco Oversluizen",
        "2026-11-01",
        "https://youtu.be/SYNTH039",
        "Voorbereide preektekst Jozua 6...",
        0.0,
        70.0,
        &redactions,
        &profile,
        config.youtube_oauth.max_tags_total_chars,
        tmp.path(),
    )
    .expect("fallback alignment on gemma4:latest must succeed");

    let reqs = transport.requests();
    assert_eq!(reqs.len(), 2);
    // Verify redaction shield: "Jan Jansen" must NEVER appear in the HTTP prompt sent to Ollama
    for req in &reqs {
        if let HttpBody::Json(ref val) = req.body {
            let prompt_str = val["prompt"].as_str().unwrap_or("");
            assert!(
                !prompt_str.contains("Jan Jansen"),
                "Redacted name leaked into LLM prompt!"
            );
        }
    }

    assert_eq!(report.model_used, "gemma4:latest");
    assert!(!report.spoken_markdown.contains("Jan Jansen"));
    assert!(!report.spoken_markdown.contains("DEEL 1:"));
    assert!(!report.spoken_markdown.contains("> Let op:"));
    assert!(report.spoken_markdown.contains("In de Bijbel lezen we over Jozua en de Amarnabrieven."));
    assert!(report.spoken_markdown.contains("thuis meeluistert"));
    assert!(report.spoken_markdown.contains("**Vraag (Kees uit de zaal):**"));
    assert!(report.spoken_markdown.contains("**Antwoord (Jaco Oversluizen):**"));
    assert!(report.archived_markdown_path.is_file());

    // Verify locked church footer invariant & stripped hallucinated footer
    assert!(!report.youtube_description.contains("Broedergemeente"));
    assert!(!report.youtube_description.contains("ebg-hetbaken.nl"));
    assert!(report.locked_church_footer.contains("https://www.ebghetbaken.nl"));
    assert!(report.locked_church_footer.to_lowercase().contains("evangelische baptistengemeente"));

    // Verify tag budget <= 500
    let joined_tags_len: usize = report.tags.iter().map(|t| t.len()).sum::<usize>() + report.tags.len();
    assert!(joined_tags_len <= config.youtube_oauth.max_tags_total_chars);

    // SC-039-05: Both primary and fallback fail -> returns Err(KeryxError::Validation)
    let fail_transport = FakeOllamaTransport::with_responses(vec![
        HttpResponse { status: 500, headers: Vec::new(), body: "err1".to_string() },
        HttpResponse { status: 503, headers: Vec::new(), body: "err2".to_string() },
    ]);
    let fail_client = OllamaClient::with_transport(config.llm_ollama, fail_transport);
    assert!(TranscriptAlignWorker::align_redacted_transcript(
        &fail_client,
        &transcript,
        "SYNTH039",
        "Jaco Oversluizen",
        "2026-11-01",
        "https://youtu.be/SYNTH039",
        "",
        0.0,
        70.0,
        &redactions,
        &profile,
        500,
        tmp.path(),
    )
    .is_err());
}

#[test]
fn test_tc_krx_039_ui_step3_alignment_worker_and_gate2_reset() {
    let ctx = Context::default();
    let theme = MacTheme::new(MacAppearance::Anthracite);
    let tokens = StudioThemeTokens::default();
    let mut shell = StudioShell::new(theme, tokens);
    let tmp = tempfile::tempdir().expect("tempdir");

    shell.step_text.approve_gate2();
    shell.step_text.mark_youtube_updated();
    assert!(shell.step_text.gate2_approved);
    assert!(shell.step_text.youtube_updated);

    let aligned_json = serde_json::json!({
        "title": "Jozua 6 — De Muren van Jericho",
        "bible_references": ["Jozua 6:1-21"],
        "summary": "Heldere samenvatting van de preek over Jozua 6.",
        "chapters": [
            {"timestamp_str": "00:00", "title": "Inleiding & Schriftlezing"},
            {"timestamp_str": "05:51", "title": "De betekenis van Cherem"}
        ],
        "sections": [
            {
                "title": "Schriftlezing Jozua 6",
                "timestamp_str": "00:00",
                "body": "Gemeente, vandaag openen wij het woord bij Jozua 6."
            }
        ],
        "qa_pairs": [
            {
                "questioner": "Mirjam",
                "question": "Wat betekent dit voor ons gebedsleven?",
                "speaker": "Jaco Oversluizen",
                "answer": "Volharding in geloof en gehoorzaamheid."
            }
        ],
        "tags": ["Jozua 6", "Jericho", "EBG Het Baken"]
    });

    let transport = FakeOllamaTransport::with_responses(vec![ollama_http_response(
        200,
        "qwen3.5:9b",
        aligned_json,
    )]);

    // SC-039-06: Running Step 3 alignment updates StepTextMetadata and automatically resets gate2_approved & youtube_updated
    shell.set_active_tab(StudioTab::TextMetadata);
    shell.spawn_step3_ollama_alignment_with_transport(transport, tmp.path());
    shell.wait_for_step3_text_worker(std::time::Duration::from_secs(10));

    assert!(!shell.step_text.gate2_approved);
    assert!(!shell.step_text.youtube_updated);
    assert_eq!(shell.step_text.youtube_title, "Jozua 6 — De Muren van Jericho");
    assert_eq!(shell.step_text.chapters.len(), 2);
    assert_eq!(shell.step_text.qa_pairs.len(), 1);
    assert!(shell.step_text.markdown_text.contains("Mirjam"));
    shell.validate_invariants().expect("StudioShell invariants must hold after Step 3 alignment");

    let mut out = ctx.run_ui(RawInput::default(), |ui| {
        shell.show(ui);
    });
    out.textures_delta.clear();
}
