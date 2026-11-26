//! Local Ollama LLM protocol builder, HTTP `/api/generate` client, and fallback orchestrator (`TC-KRX-014`, `TC-KRX-039`).

use crate::config::{LlmOllamaConfig, TimeScales};
use crate::domain::ChapterItem;
use crate::error::KeryxError;
use crate::services::http_transport::{HttpMethod, HttpRequest, HttpTransport, UreqTransport};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

/// Proposed sermon start and end timestamps based on semantic alignment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SermonBoundaryProposal {
    /// Detected sermon start offset in seconds.
    pub start_seconds: f64,
    /// Detected sermon end offset in seconds.
    pub end_seconds: f64,
    /// Model confidence level between 0.0 and 1.0.
    pub confidence: f64,
    /// Explanation of semantic boundary cues.
    pub rationale: String,
}

/// Analysis containing extracted title, Scripture passages, chapters, and summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SermonAnalysisResult {
    /// Central theme sermon title.
    pub title: String,
    /// Extracted Bible book and chapter references.
    pub bible_references: Vec<String>,
    /// Chronological list of timed chapter markers.
    pub chapters: Vec<ChapterMarkerDto>,
    /// Clean factual sermon summary.
    pub summary: String,
}

/// DTO for chapter serialization within LLM protocol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterMarkerDto {
    /// Formatted timestamp display string (`MM:SS`).
    pub timestamp_str: String,
    /// Chapter title label.
    pub title: String,
}

impl From<ChapterMarkerDto> for ChapterItem {
    fn from(dto: ChapterMarkerDto) -> Self {
        ChapterItem::new(dto.timestamp_str, dto.title)
    }
}

/// DTO for a spoken sermon section returned by Ollama alignment (`TC-KRX-039`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SermonSectionDto {
    /// Section heading title.
    pub title: String,
    /// Formatted start timestamp (`MM:SS`).
    pub timestamp_str: String,
    /// Spoken section body paragraphs.
    pub body: String,
}

/// DTO for a congregation Q&A exchange returned by Ollama alignment (`TC-KRX-039`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QaPairDto {
    /// Name of the questioner from the congregation.
    #[serde(default)]
    pub questioner: String,
    /// Verbatim question text.
    pub question: String,
    /// Name of the answering speaker.
    #[serde(default)]
    pub speaker: String,
    /// Spoken answer text.
    pub answer: String,
}

/// Complete structured alignment envelope returned by Ollama for Step 3 (`TC-KRX-039`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SermonAlignmentEnvelope {
    /// Central sermon title.
    pub title: String,
    /// Scripture references.
    #[serde(default)]
    pub bible_references: Vec<String>,
    /// Sermon summary for YouTube description.
    pub summary: String,
    /// Timed chapter markers.
    #[serde(default)]
    pub chapters: Vec<ChapterMarkerDto>,
    /// Spoken sermon Markdown sections.
    #[serde(default)]
    pub sections: Vec<SermonSectionDto>,
    /// Congregation Q&A exchanges.
    #[serde(default)]
    pub qa_pairs: Vec<QaPairDto>,
    /// Proposed YouTube tags.
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Candidate short excerpt proposed for vertical social video rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShortHighlightProposal {
    /// Hook title for the short.
    pub title: String,
    /// Start offset in seconds.
    pub start_seconds: f64,
    /// End offset in seconds.
    pub end_seconds: f64,
    /// One-line subtitle hook text.
    pub hook_caption: String,
    /// Thematic rationale for selection.
    pub rationale: String,
}

/// Abstract trait for local LLM text reasoning and structuring.
pub trait LlmServiceTrait: Send + Sync {
    /// Analyzes transcript and prepared text to detect sermon boundaries.
    fn detect_boundaries(
        &self,
        transcript_snippet: &str,
        source_text: &str,
    ) -> Result<SermonBoundaryProposal, KeryxError>;

    /// Analyzes complete sermon transcript to extract structure and metadata.
    fn analyze_sermon(
        &self,
        full_transcript: &str,
        source_text: &str,
    ) -> Result<SermonAnalysisResult, KeryxError>;

    /// Identifies high-impact self-contained segments for Shorts.
    fn propose_shorts(
        &self,
        full_transcript: &str,
    ) -> Result<Vec<ShortHighlightProposal>, KeryxError>;
}

/// Builder creating typed JSON payloads for the Ollama `/api/generate` endpoint.
pub struct OllamaProtocolBuilder;

impl OllamaProtocolBuilder {
    /// Constructs the complete Ollama JSON request structure.
    pub fn build_generate_payload(
        model: &str,
        prompt: &str,
        system: &str,
        config: &LlmOllamaConfig,
    ) -> serde_json::Value {
        serde_json::json!({
            "model": model,
            "prompt": prompt,
            "system": system,
            "stream": false,
            "format": "json",
            "options": {
                "temperature": config.temperature,
                "num_ctx": config.context_window_tokens,
            }
        })
    }

    /// Deserializes a boundary proposal JSON string.
    pub fn parse_boundary_response(json_str: &str) -> Result<SermonBoundaryProposal, KeryxError> {
        Ok(serde_json::from_str(json_str)?)
    }

    /// Deserializes an analysis result JSON string.
    pub fn parse_analysis_response(json_str: &str) -> Result<SermonAnalysisResult, KeryxError> {
        Ok(serde_json::from_str(json_str)?)
    }

    /// Deserializes a complete [`SermonAlignmentEnvelope`] JSON string.
    pub fn parse_alignment_envelope(json_str: &str) -> Result<SermonAlignmentEnvelope, KeryxError> {
        Ok(serde_json::from_str(json_str)?)
    }

    /// Deserializes a list of short proposals from a JSON string.
    pub fn parse_shorts_response(
        json_str: &str,
    ) -> Result<Vec<ShortHighlightProposal>, KeryxError> {
        Ok(serde_json::from_str(json_str)?)
    }
}

#[derive(Debug, Deserialize)]
struct OllamaHttpEnvelope {
    #[serde(default)]
    response: String,
}

/// Production Ollama client with deterministic `qwen3.5:9b` -> `gemma4:latest` fallback support (`REQ-KRX-039-02`).
pub struct OllamaClient {
    config: LlmOllamaConfig,
    transport: Arc<dyn HttpTransport>,
}

impl OllamaClient {
    /// Constructs a new Ollama client backed by [`UreqTransport`].
    pub fn new(config: LlmOllamaConfig) -> Self {
        let timeout = Duration::from_secs(TimeScales::seconds_per_minute());
        Self::with_transport(config, Arc::new(UreqTransport::new(timeout)))
    }

    /// Constructs a new Ollama client with an injected [`HttpTransport`] (for deterministic COTS tests).
    pub fn with_transport(config: LlmOllamaConfig, transport: Arc<dyn HttpTransport>) -> Self {
        Self { config, transport }
    }

    /// Resolves the model to use, executing the fallback if primary model query fails.
    pub fn execute_with_fallback<T, F>(&self, op: F) -> Result<T, KeryxError>
    where
        F: Fn(&str) -> Result<T, KeryxError>,
    {
        match op(&self.config.primary_model) {
            Ok(val) => Ok(val),
            Err(_) => op(&self.config.fallback_model),
        }
    }

    /// Executes `POST <endpoint_url>/api/generate` with automatic primary -> fallback model retry.
    pub fn generate_json_with_fallback(
        &self,
        prompt: &str,
        system: &str,
    ) -> Result<(String, String), KeryxError> {
        let url = format!("{}/api/generate", self.config.endpoint_url.trim_end_matches('/'));
        self.execute_with_fallback(|model| {
            let payload =
                OllamaProtocolBuilder::build_generate_payload(model, prompt, system, &self.config);
            let req = HttpRequest::json(HttpMethod::Post, &url, payload);
            let resp = self.transport.send(&req)?;
            if !resp.is_success() {
                return Err(KeryxError::Validation(format!(
                    "Ollama HTTP {} voor model `{model}`: {}",
                    resp.status, resp.body
                )));
            }
            let env: OllamaHttpEnvelope = serde_json::from_str(&resp.body).map_err(|e| {
                KeryxError::Validation(format!("Ongeldige Ollama JSON-envelope ({model}): {e}"))
            })?;
            if env.response.trim().is_empty() {
                return Err(KeryxError::Validation(format!(
                    "Leeg Ollama response-veld voor model `{model}`"
                )));
            }
            Ok((model.to_string(), env.response))
        })
    }

    /// Runs full Step 3 sermon alignment over HTTP `/api/generate` with automatic fallback (`REQ-KRX-039-02`).
    pub fn align_sermon_envelope(
        &self,
        redacted_transcript_text: &str,
        source_script_text: &str,
    ) -> Result<(String, SermonAlignmentEnvelope), KeryxError> {
        let system = "Je bent een gereformeerd/baptistisch redacteur voor Keryx. Geef uitsluitend valide JSON terug met velden: title, bible_references, summary, chapters, sections, qa_pairs, tags.";
        let prompt = format!(
            "VOORBEREIDE BRONTEKST:\n{source_script_text}\n\nGECENSUREERD WHISPER TRANSCRIPT:\n{redacted_transcript_text}"
        );
        let (model_used, raw_json) = self.generate_json_with_fallback(&prompt, system)?;
        let env = OllamaProtocolBuilder::parse_alignment_envelope(&raw_json)?;
        Ok((model_used, env))
    }
}

impl LlmServiceTrait for OllamaClient {
    fn detect_boundaries(
        &self,
        transcript_snippet: &str,
        source_text: &str,
    ) -> Result<SermonBoundaryProposal, KeryxError> {
        let prompt = format!("BRON:\n{source_text}\n\nSNIPPET:\n{transcript_snippet}");
        let (_, json_str) =
            self.generate_json_with_fallback(&prompt, "Detecteer preekgrenzen als JSON.")?;
        OllamaProtocolBuilder::parse_boundary_response(&json_str)
    }

    fn analyze_sermon(
        &self,
        full_transcript: &str,
        source_text: &str,
    ) -> Result<SermonAnalysisResult, KeryxError> {
        let prompt = format!("BRON:\n{source_text}\n\nTRANSCRIPT:\n{full_transcript}");
        let (_, json_str) =
            self.generate_json_with_fallback(&prompt, "Analyseer preekstructuur als JSON.")?;
        OllamaProtocolBuilder::parse_analysis_response(&json_str)
    }

    fn propose_shorts(
        &self,
        full_transcript: &str,
    ) -> Result<Vec<ShortHighlightProposal>, KeryxError> {
        let (_, json_str) = self
            .generate_json_with_fallback(full_transcript, "Stel 1..3 Shorts voor als JSON-array.")?;
        OllamaProtocolBuilder::parse_shorts_response(&json_str)
    }
}
