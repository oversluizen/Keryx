//! External services integrations (YouTube API, FFmpeg runner, Ollama, Whisper, and Orchestrator).

pub mod ffmpeg_runner;
pub mod ollama_client;
pub mod pipeline_orchestrator;
pub mod whisper_runner;
pub mod youtube_client;

pub use ffmpeg_runner::{FfmpegServiceTrait, LoudnessSample, ProcessFfmpegRunner};
pub use ollama_client::{
    ChapterMarkerDto, LlmServiceTrait, OllamaClient, OllamaProtocolBuilder, SermonAnalysisResult,
    SermonBoundaryProposal, ShortHighlightProposal,
};
pub use pipeline_orchestrator::PipelineOrchestrator;
pub use whisper_runner::{
    WhisperSegment, WhisperServiceTrait, WhisperTranscript, WhisperTranscriptService, WhisperWord,
};
pub use youtube_client::{
    OAuthTokenRecord, YouTubeClient, YouTubePayloadBuilder, YouTubeServiceTrait,
};
