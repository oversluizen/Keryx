//! External services integrations (YouTube API, FFmpeg runner, Ollama, Whisper, and Orchestrator).

pub mod credential_store;
pub mod ffmpeg_runner;
pub mod http_transport;
pub mod media_inspector;
pub mod oauth_login;
pub mod oauth_token;
pub mod ollama_client;
pub mod pipeline_orchestrator;
pub mod podcast_publisher;
pub mod preflight;
pub mod service_status;
pub mod socials_publisher;
pub mod whisper_runner;
pub mod youtube_api;
pub mod youtube_client;
pub mod youtube_connection;
pub mod youtube_listing;
pub mod youtube_upload;
pub mod yt_dlp_downloader;

pub use credential_store::{CredentialStore, MemoryCredentialStore, WindowsCredentialStore};
pub use ffmpeg_runner::{FfmpegServiceTrait, LoudnessSample, ProcessFfmpegRunner};
pub use http_transport::{
    HttpBody, HttpMethod, HttpRequest, HttpResponse, HttpTransport, UreqTransport,
};
pub use media_inspector::{MediaInspector, MediaProbeMetadata};
pub use oauth_login::{
    build_authorize_url, open_system_browser, parse_redirect_request_line, pkce_challenge,
    random_url_token, run_loopback_login, OAuthClientSecrets,
};
pub use oauth_token::{OAuthTokenManager, StoredGoogleCredential};
pub use ollama_client::{
    ChapterMarkerDto, LlmServiceTrait, OllamaClient, OllamaProtocolBuilder, SermonAnalysisResult,
    SermonBoundaryProposal, ShortHighlightProposal,
};
pub use pipeline_orchestrator::PipelineOrchestrator;
pub use podcast_publisher::{
    PodcastChannelTargets, PodcastEpisodeMeta, PodcastFeedBuilder, R2UploadDescriptor,
};
pub use preflight::{ExternalToolKind, PreflightVerifier, ToolCommandSpec};
pub use service_status::{probe_ffmpeg, probe_ollama, ServiceState, ServiceStatusReport};
pub use socials_publisher::{PublishSchedule, ShortSocialPost, SocialPlatform, SocialsPublisher};
pub use whisper_runner::{
    WhisperSegment, WhisperServiceTrait, WhisperTranscript, WhisperTranscriptService, WhisperWord,
};
pub use youtube_api::{ensure_success, ChannelInfo, YouTubeApi};
pub use youtube_client::{
    OAuthTokenRecord, YouTubeClient, YouTubePayloadBuilder, YouTubeServiceTrait,
};
pub use youtube_connection::{connect_youtube, YouTubeConnectRequest, YouTubeSession};
pub use youtube_listing::{parse_remote_video, RemoteVideo, UploadsListing};
pub use youtube_upload::UploadMetadata;
pub use yt_dlp_downloader::{DownloadEvent, YtDlpDownloader, PROGRESS_MARKER};

/// Suppresses the console window of a spawned child process on Windows (`CREATE_NO_WINDOW`).
pub fn hide_console_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}
