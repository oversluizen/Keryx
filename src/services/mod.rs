//! External services integrations (YouTube API, FFmpeg runner, Ollama, Whisper, and Orchestrator).

pub mod ffmpeg_runner;
pub mod media_inspector;
pub mod ollama_client;
pub mod pipeline_orchestrator;
pub mod podcast_publisher;
pub mod preflight;
pub mod socials_publisher;
pub mod whisper_runner;
pub mod youtube_client;

pub use ffmpeg_runner::{FfmpegServiceTrait, LoudnessSample, ProcessFfmpegRunner};
pub use media_inspector::{MediaInspector, MediaProbeMetadata};
pub use ollama_client::{
    ChapterMarkerDto, LlmServiceTrait, OllamaClient, OllamaProtocolBuilder, SermonAnalysisResult,
    SermonBoundaryProposal, ShortHighlightProposal,
};
pub use pipeline_orchestrator::PipelineOrchestrator;
pub use podcast_publisher::{
    PodcastChannelTargets, PodcastEpisodeMeta, PodcastFeedBuilder, R2UploadDescriptor,
};
pub use preflight::{ExternalToolKind, PreflightVerifier, ToolCommandSpec};
pub use socials_publisher::{PublishSchedule, ShortSocialPost, SocialPlatform, SocialsPublisher};
pub use whisper_runner::{
    WhisperSegment, WhisperServiceTrait, WhisperTranscript, WhisperTranscriptService, WhisperWord,
};
pub use youtube_client::{
    OAuthTokenRecord, YouTubeClient, YouTubePayloadBuilder, YouTubeServiceTrait,
};
