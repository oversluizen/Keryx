//! Pure-Rust WebAssembly (`wasm32-unknown-unknown`) storage adapters when native C `rusqlite` is absent (`REQ-KRX-047-04`).

use crate::config::PathsConfig;
use crate::domain::VideoCatalogEntry;
use crate::error::KeryxError;
use crate::services::{RemoteVideo, WhisperTranscript};
use std::path::{Path, PathBuf};

/// Verified backup record stub on `wasm32`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRecord {
    /// Copied backup files.
    pub files: Vec<PathBuf>,
}

/// Stored audio zone record on `wasm32`.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredAudioZone {
    /// Primary key ID.
    pub id: i64,
    /// Foreign key sermon ID.
    pub sermon_id: i64,
    /// Zone kind descriptor.
    pub zone_kind: String,
    /// Start offset in seconds.
    pub start_seconds: f64,
    /// End offset in seconds.
    pub end_seconds: f64,
    /// Average LUFS.
    pub average_lufs: f64,
    /// Linear compensation gain in dB.
    pub gain_db: f64,
}

/// Stored chapter marker record on `wasm32`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredChapter {
    /// Primary key ID.
    pub id: i64,
    /// Foreign key sermon ID.
    pub sermon_id: i64,
    /// Chapter title label.
    pub title: String,
    /// Formatted timestamp (`MM:SS`).
    pub timestamp_str: String,
}

/// Stored short clip record on `wasm32`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredShort {
    /// Primary key ID.
    pub id: i64,
    /// Foreign key sermon ID.
    pub sermon_id: i64,
    /// Short video title.
    pub title: String,
    /// Preview frame path.
    pub preview_path: Option<String>,
    /// Output MP4 path.
    pub output_path: Option<String>,
    /// Production status.
    pub status: String,
}

/// In-memory repository handle on `wasm32`.
#[derive(Clone, Default)]
pub struct KeryxRepository;

/// Sync report on `wasm32`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Inserted count.
    pub inserted: usize,
    /// Updated count.
    pub updated: usize,
    /// Unchanged count.
    pub unchanged: usize,
    /// Skipped live/upcoming count.
    pub skipped_not_finished: usize,
    /// Skipped own uploads count.
    pub skipped_own_uploads: usize,
    /// Skipped older videos count.
    pub skipped_older_than_catalog: usize,
}

/// Catalog loader on `wasm32` (uses in-memory seeded catalog).
pub struct CatalogLoader;

impl CatalogLoader {
    /// Returns an empty live disk catalog on `wasm32` so the UI falls back to the seeded catalog.
    pub fn discover_live_catalog(
        _paths: &PathsConfig,
    ) -> Result<Vec<VideoCatalogEntry>, KeryxError> {
        Ok(Vec::new())
    }

    /// Returns `None` on `wasm32` where local filesystem paths are not directly mounted.
    pub fn find_transcript_path(_video_id: &str, _paths: Option<&PathsConfig>) -> Option<PathBuf> {
        None
    }

    /// Returns `None` on `wasm32` so the in-memory transcript on `VideoCatalogEntry` is used.
    pub fn load_transcript_for_entry(
        _entry: &VideoCatalogEntry,
        _paths: Option<&PathsConfig>,
    ) -> Option<WhisperTranscript> {
        None
    }
}

/// Guarded writer stub on `wasm32`.
pub struct ProductionDbWriter {
    backup: Option<BackupRecord>,
}

impl ProductionDbWriter {
    /// Creates a writer instance on `wasm32`.
    pub fn new(_db_path: &Path, _backup_dir: &Path, _busy_timeout_ms: u64) -> Self {
        Self { backup: None }
    }

    /// Returns the backup record if present.
    pub fn backup(&self) -> Option<&BackupRecord> {
        self.backup.as_ref()
    }

    /// Syncs remote videos (no-op on `wasm32` browser target without local SQLite file).
    pub fn sync_remote_videos(
        &mut self,
        _videos: &[RemoteVideo],
        _quota: Option<(&str, u32)>,
    ) -> Result<SyncReport, KeryxError> {
        Ok(SyncReport::default())
    }

    /// Records a local raw path (returns `Ok(false)` on `wasm32`).
    pub fn record_local_raw_path(
        &mut self,
        _video_id: &str,
        _path: &Path,
    ) -> Result<bool, KeryxError> {
        Ok(false)
    }

    /// Records a YouTube upload ID (returns `Ok(false)` on `wasm32`).
    pub fn record_youtube_upload_id(
        &mut self,
        _source_video_id: &str,
        _uploaded_video_id: &str,
    ) -> Result<bool, KeryxError> {
        Ok(false)
    }

    /// Logs quota usage (no-op on `wasm32`).
    pub fn log_quota(
        &mut self,
        _operation: &str,
        _units: u32,
        _video_id: Option<&str>,
    ) -> Result<(), KeryxError> {
        Ok(())
    }
}
