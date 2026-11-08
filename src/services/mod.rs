//! External services integrations (YouTube API, FFmpeg runner, Ollama).

pub mod youtube_client;

pub use youtube_client::{YouTubeClient, YouTubeServiceTrait};
