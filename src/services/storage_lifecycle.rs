//! `StorageLifecyclePolicy` Automatic Disk Space Manager (`WP-4.2 / TC-KRX-046`).
//!
//! Normative References:
//! - SPEC-001 §15 (`REQ-KRX-046-01` .. `REQ-KRX-046-03`)
//! - GL-1015 (BTreeSet/BTreeMap Determinism, Zero Unwrap, eSLOC < 300)

use crate::config::PathsConfig;
use crate::error::KeryxError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Default retention threshold in days for raw 2-4 GB livestream downloads (`30` days).
pub const DEFAULT_RAW_DOWNLOADS_RETENTION_DAYS: u64 = 30;

/// Default retention threshold in days for intermediate `.wav` audio files (`7` days).
pub const DEFAULT_TEMP_AUDIO_RETENTION_DAYS: u64 = 7;

/// Configurable disk space lifecycle and retention policy (`REQ-KRX-046-01`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageLifecyclePolicy {
    /// Retention period in days for raw downloads in `temp_downloads_dir`.
    pub raw_downloads_retention_days: u64,
    /// Retention period in days for intermediate audio files in `temp_audio_dir`.
    pub temp_audio_retention_days: u64,
    /// When `true`, files belonging to a video not yet marked `Published` are never deleted.
    pub protect_unpublished_videos: bool,
}

impl Default for StorageLifecyclePolicy {
    fn default() -> Self {
        Self {
            raw_downloads_retention_days: DEFAULT_RAW_DOWNLOADS_RETENTION_DAYS,
            temp_audio_retention_days: DEFAULT_TEMP_AUDIO_RETENTION_DAYS,
            protect_unpublished_videos: true,
        }
    }
}

/// Summary report emitted by [`StorageLifecycleManager::evaluate_and_prune`] (`REQ-KRX-046-02`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoragePruneReport {
    /// Files eligible for pruning (and deleted when `dry_run == false`).
    pub pruned_files: Vec<PathBuf>,
    /// Total disk space in bytes reclaimed (or reclaimable in `dry_run`).
    pub reclaimed_bytes: u64,
    /// Number of old files skipped because their sermon is not yet published.
    pub skipped_protected_files: usize,
}

/// Stateless manager evaluating and pruning temporary media directories while protecting archives and unpublished sermons.
pub struct StorageLifecycleManager;

impl StorageLifecycleManager {
    /// Evaluates `temp_downloads_dir` and `temp_audio_dir` against `policy` (`REQ-KRX-046-02`).
    ///
    /// Never inspects or modifies `archive_transcripts_dir`, `output_shorts_dir`, or `sermons.db`.
    pub fn evaluate_and_prune(
        policy: &StorageLifecyclePolicy,
        paths: &PathsConfig,
        published_video_ids: &BTreeSet<String>,
        file_ages_days: &BTreeMap<String, u64>,
        dry_run: bool,
    ) -> Result<StoragePruneReport, KeryxError> {
        let mut report = StoragePruneReport::default();
        Self::scan_directory(
            Path::new(&paths.temp_downloads_dir),
            policy.raw_downloads_retention_days,
            policy.protect_unpublished_videos,
            published_video_ids,
            file_ages_days,
            dry_run,
            &mut report,
        )?;
        Self::scan_directory(
            Path::new(&paths.temp_audio_dir),
            policy.temp_audio_retention_days,
            policy.protect_unpublished_videos,
            published_video_ids,
            file_ages_days,
            dry_run,
            &mut report,
        )?;
        Ok(report)
    }

    fn scan_directory(
        dir: &Path,
        retention_days: u64,
        protect_unpublished: bool,
        published_video_ids: &BTreeSet<String>,
        file_ages_days: &BTreeMap<String, u64>,
        dry_run: bool,
        report: &mut StoragePruneReport,
    ) -> Result<(), KeryxError> {
        if !dir.exists() {
            return Ok(());
        }
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|item| item.path()))
            .filter(|p| p.is_file())
            .collect();
        entries.sort();

        for path in entries {
            let file_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string();
            let age_days = file_ages_days.get(&file_name).copied().unwrap_or(0);
            if age_days < retention_days {
                continue;
            }

            let video_id = Self::extract_video_id_stem(&file_name);
            if protect_unpublished && !published_video_ids.contains(&video_id) {
                report.skipped_protected_files += 1;
                continue;
            }

            let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if !dry_run {
                fs::remove_file(&path)?;
            }
            report.reclaimed_bytes += size_bytes;
            report.pruned_files.push(path);
        }
        Ok(())
    }

    fn extract_video_id_stem(file_name: &str) -> String {
        let base = file_name.split('.').next().unwrap_or(file_name);
        base.trim_end_matches("_raw")
            .trim_end_matches("_sermon")
            .trim_end_matches("_podcast")
            .to_string()
    }
}
