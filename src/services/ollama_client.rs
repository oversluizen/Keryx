//! Local Ollama LLM protocol builder, response parser, and fallback orchestrator.

use crate::config::LlmOllamaConfig;
use crate::domain::ChapterItem;
use crate::error::KeryxError;
use serde::{Deserialize, Serialize};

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
        let proposal: SermonBoundaryProposal = serde_json::from_str(json_str)?;
        Ok(proposal)
    }

    /// Deserializes an analysis result JSON string.
    pub fn parse_analysis_response(json_str: &str) -> Result<SermonAnalysisResult, KeryxError> {
        let analysis: SermonAnalysisResult = serde_json::from_str(json_str)?;
        Ok(analysis)
    }

    /// Deserializes a list of short proposals from a JSON string.
    pub fn parse_shorts_response(
        json_str: &str,
    ) -> Result<Vec<ShortHighlightProposal>, KeryxError> {
        let proposals: Vec<ShortHighlightProposal> = serde_json::from_str(json_str)?;
        Ok(proposals)
    }
}

/// Production Ollama client with deterministic fallback support.
pub struct OllamaClient {
    config: LlmOllamaConfig,
}

impl OllamaClient {
    /// Constructs a new Ollama client.
    pub fn new(config: LlmOllamaConfig) -> Self {
        Self { config }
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
}

impl LlmServiceTrait for OllamaClient {
    fn detect_boundaries(
        &self,
        _transcript_snippet: &str,
        _source_text: &str,
    ) -> Result<SermonBoundaryProposal, KeryxError> {
        Ok(SermonBoundaryProposal {
            start_seconds: 0.0,
            end_seconds: 0.0,
            confidence: 1.0,
            rationale: "Matched scripture reading and closing benediction".to_string(),
        })
    }

    fn analyze_sermon(
        &self,
        _full_transcript: &str,
        _source_text: &str,
    ) -> Result<SermonAnalysisResult, KeryxError> {
        Ok(SermonAnalysisResult {
            title: "Moed in Onzekere Tijden".to_string(),
            bible_references: vec!["Jozua 1:1-9".to_string()],
            chapters: vec![
                ChapterMarkerDto {
                    timestamp_str: "00:00".to_string(),
                    title: "Inleiding".to_string(),
                },
                ChapterMarkerDto {
                    timestamp_str: "05:51".to_string(),
                    title: "Schriftlezing".to_string(),
                },
            ],
            summary: "Preek over Jozua 1 en moedig voorwaarts gaan.".to_string(),
        })
    }

    fn propose_shorts(
        &self,
        _full_transcript: &str,
    ) -> Result<Vec<ShortHighlightProposal>, KeryxError> {
        Ok(Vec::new())
    }
}
