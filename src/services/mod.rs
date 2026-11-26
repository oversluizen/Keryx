//! External services integrations (YouTube API, FFmpeg runner, Ollama, Whisper, and Orchestrator).

pub mod audio_preview_player;
pub mod audio_restoration_worker;
pub mod credential_store;
pub mod ffmpeg_runner;
pub mod http_transport;
pub mod laptop_bridge_daemon;
pub mod live_bridge;
pub mod media_inspector;
pub mod oauth_login;
pub mod oauth_token;
pub mod ollama_client;
pub mod pcm_dsp_engine;
pub mod pipeline_orchestrator;
pub mod podcast_publisher;
pub mod podcast_r2_uploader;
pub mod preflight;
pub mod service_status;
pub mod shorts_render_worker;
pub mod socials_publisher;
pub mod storage_lifecycle;
pub mod transcript_align_worker;
pub mod whisper_runner;
pub mod workspace_checkpoint;
pub mod youtube_api;
pub mod youtube_client;
pub mod youtube_connection;
pub mod youtube_listing;
pub mod youtube_upload;
pub mod yt_dlp_downloader;

pub use audio_preview_player::{AbPreviewReport, AudioPreviewPlayer};
pub use audio_restoration_worker::{
    AudioRestorationWorker, AudioZoneScanReport, RestoredRenderReport, Step2AudioWorkerUpdate,
};
pub use credential_store::{CredentialStore, MemoryCredentialStore, WindowsCredentialStore};
pub use ffmpeg_runner::{FfmpegServiceTrait, LoudnessSample, ProcessFfmpegRunner};
pub use http_transport::{
    HttpBody, HttpMethod, HttpRequest, HttpResponse, HttpTransport, UreqTransport,
};
pub use laptop_bridge_daemon::LaptopBridgeDaemon;
pub use live_bridge::{
    BridgeCommandAck, BridgeDaemonState, BridgeRemoteCommand, BridgeSessionBundle,
    LiveBridgeService, DEFAULT_LAPTOP_BRIDGE_URL,
};
pub use media_inspector::{MediaInspector, MediaProbeMetadata};
pub use oauth_login::{
    build_authorize_url, open_system_browser, parse_redirect_request_line, pkce_challenge,
    random_url_token, run_loopback_login, OAuthClientSecrets,
};
pub use oauth_token::{OAuthTokenManager, StoredGoogleCredential};
pub use ollama_client::{
    ChapterMarkerDto, LlmServiceTrait, OllamaClient, OllamaProtocolBuilder, QaPairDto,
    SermonAlignmentEnvelope, SermonAnalysisResult, SermonBoundaryProposal, SermonSectionDto,
    ShortHighlightProposal,
};
pub use pcm_dsp_engine::{PcmDspEngine, PcmDspReport};
pub use pipeline_orchestrator::PipelineOrchestrator;
pub use podcast_publisher::{
    PodcastChannelTargets, PodcastEpisodeMeta, PodcastFeedBuilder, R2UploadDescriptor,
};
pub use podcast_r2_uploader::R2StorageConfig;
pub use preflight::{
    ExternalToolKind, PreflightReport, PreflightVerifier, ToolCommandSpec, ToolProbeStatus,
};
pub use service_status::{probe_ffmpeg, probe_ollama, ServiceState, ServiceStatusReport};
pub use shorts_render_worker::{
    ShortsRenderReport, ShortsRenderRequest, ShortsRenderWorker, Step4RenderWorkerUpdate,
};
pub use socials_publisher::{PublishSchedule, ShortSocialPost, SocialPlatform, SocialsPublisher};
pub use storage_lifecycle::{
    StorageLifecycleManager, StorageLifecyclePolicy, StoragePruneReport,
    DEFAULT_RAW_DOWNLOADS_RETENTION_DAYS, DEFAULT_TEMP_AUDIO_RETENTION_DAYS,
};
pub use transcript_align_worker::{
    Step3TextWorkerUpdate, TranscriptAlignReport, TranscriptAlignWorker,
};
pub use whisper_runner::{
    WhisperArchiveReport, WhisperSegment, WhisperServiceTrait, WhisperTranscript,
    WhisperTranscriptService, WhisperWord,
};
pub use workspace_checkpoint::{
    SubprocessCancelToken, WorkspaceCheckpoint, WorkspaceCheckpointService,
    WORKSPACE_CHECKPOINT_SCHEMA_VERSION,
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
