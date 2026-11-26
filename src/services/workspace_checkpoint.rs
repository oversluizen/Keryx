//! Crash-Safe Workspace Checkpointing, Atomic File Writes & Subprocess Cancel/Watchdog (`WP-2.2 / TC-KRX-042`).
//!
//! Normative References:
//! - SPEC-001 §11 (`REQ-KRX-042-01` .. `REQ-KRX-042-05`)
//! - GL-1015 (Zero `.unwrap()`, Atomic `.tmp` Rename, eSLOC < 300)

use crate::config::TimeScales;
use crate::domain::RedactionSegment;
use crate::error::KeryxError;
use crate::services::hide_console_window;
use crate::ui::parse_iso8601_to_mac_date;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// Current schema version for `keryx_workspace_state.json`.
pub const WORKSPACE_CHECKPOINT_SCHEMA_VERSION: u32 = 1;

/// Polling interval in milliseconds for the subprocess watchdog loop.
const WATCHDOG_POLL_INTERVAL_MS: u64 = 15;

/// Cooperative cancellation token for long-running external media/AI subprocesses (`REQ-KRX-042-03`).
#[derive(Debug, Clone, Default)]
pub struct SubprocessCancelToken {
    cancelled: Arc<AtomicBool>,
}

impl SubprocessCancelToken {
    /// Creates an active (non-cancelled) token.
    pub fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Signals cancellation to any subprocess watchdog observing this token.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Resets the cancellation flag back to `false`.
    pub fn reset(&self) {
        self.cancelled.store(false, Ordering::SeqCst);
    }

    /// Returns `true` if cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// Complete serializable studio workspace checkpoint across Steps 1..4 (`REQ-KRX-042-01`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceCheckpoint {
    /// Format version (`1`).
    pub schema_version: u32,
    /// Active sermon video ID in Step 1.
    pub active_video_id: String,
    /// Active studio tab index (`0 = IngestCut`, `1 = AudioZones`, `2 = TextMetadata`, `3 = ShortsStudio`).
    pub active_tab_index: usize,
    /// Step 1 trim in-point in seconds.
    pub in_point_sec: f32,
    /// Step 1 trim out-point in seconds.
    pub out_point_sec: f32,
    /// Step 1 playhead cursor in seconds.
    pub playhead_sec: f32,
    /// Step 1 pastoral censorship / redaction intervals.
    pub redactions: Vec<RedactionSegment>,
    /// Step 2 two-zone split timestamp in seconds.
    pub zone_split_sec: f32,
    /// Step 2 measured ClosedMic loudness in LUFS.
    pub closed_mic_lufs: f32,
    /// Step 2 measured OpenMic loudness in LUFS.
    pub open_mic_lufs: f32,
    /// Step 2 restored target loudness in LUFS.
    pub restored_lufs: f32,
    /// Step 2 true peak in dBTP.
    pub true_peak_db: f32,
    /// Step 2 Controle 1 approval flag.
    pub gate1_approved: bool,
    /// Step 3 cleaned spoken sermon Markdown text.
    pub markdown_text: String,
    /// Step 3 YouTube video title.
    pub youtube_title: String,
    /// Step 3 YouTube video description.
    pub youtube_description: String,
    /// Step 3 YouTube tags.
    pub tags: Vec<String>,
    /// Step 3 chapter markers `(timecode, title)`.
    pub chapters: Vec<(String, String)>,
    /// Step 3 Q&A exchanges `(question, answer)`.
    pub qa_pairs: Vec<(String, String)>,
    /// Step 3 Controle 2 approval flag.
    pub gate2_approved: bool,
    /// Step 4 selected highlight slot index.
    pub selected_short_idx: usize,
    /// Step 4 Short start timestamp in seconds.
    pub short_start_sec: f32,
    /// Step 4 Short end timestamp in seconds.
    pub short_end_sec: f32,
    /// Step 4 horizontal camera crop focus percentage (`0.0..=100.0`).
    pub camera_crop_x_pct: f32,
    /// Step 4 schedule mode (`0 = Direct`, `1 = Inplannen`, `2 = Concept`).
    pub schedule_mode_idx: usize,
    /// Step 4 RFC-3339 / ISO-8601 UTC publication timestamp.
    pub scheduled_iso8601: String,
    /// Step 4 social caption text.
    pub caption: String,
    /// Step 4 word-timed `.srt` lines `(start_tc, end_tc, text)`.
    pub srt_lines: Vec<(String, String, String)>,
    /// Step 4 Controle 3 approval flag.
    pub gate3_approved: bool,
}

impl WorkspaceCheckpoint {
    /// Validates structural and temporal invariants of the checkpoint (`REQ-KRX-042-01`).
    pub fn validate(&self) -> Result<(), KeryxError> {
        if self.schema_version != WORKSPACE_CHECKPOINT_SCHEMA_VERSION {
            return Err(KeryxError::Validation(format!(
                "Niet-ondersteunde workspace checkpoint schema_version: {}",
                self.schema_version
            )));
        }
        if self.active_tab_index > 3 {
            return Err(KeryxError::Validation(format!(
                "Ongeldige active_tab_index in checkpoint: {}",
                self.active_tab_index
            )));
        }
        if !self.in_point_sec.is_finite()
            || !self.out_point_sec.is_finite()
            || self.in_point_sec < 0.0
            || self.out_point_sec <= self.in_point_sec
        {
            return Err(KeryxError::Validation(format!(
                "Ongeldige In/Uit-grenzen in checkpoint: in={} out={}",
                self.in_point_sec, self.out_point_sec
            )));
        }
        let max_pct = TimeScales::percent_divisor();
        if !self.camera_crop_x_pct.is_finite()
            || !(0.0..=max_pct).contains(&self.camera_crop_x_pct)
        {
            return Err(KeryxError::Validation(format!(
                "Ongeldige camera_crop_x_pct in checkpoint: {}",
                self.camera_crop_x_pct
            )));
        }
        let _ = parse_iso8601_to_mac_date(&self.scheduled_iso8601)?;
        Ok(())
    }
}

/// Stateless service for atomic workspace checkpoint persistence, temp cleanup, and subprocess watchdog execution.
pub struct WorkspaceCheckpointService;

impl WorkspaceCheckpointService {
    /// Atomically serializes `checkpoint` to `<target_path>.tmp`, flushes, and renames to `target_path` (`REQ-KRX-042-01`).
    pub fn save_atomic(
        checkpoint: &WorkspaceCheckpoint,
        target_path: &Path,
    ) -> Result<(), KeryxError> {
        checkpoint.validate()?;
        if let Some(parent) = target_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let tmp_path = PathBuf::from(format!("{}.tmp", target_path.display()));
        let json_bytes = serde_json::to_vec_pretty(checkpoint)?;
        {
            let mut file = File::create(&tmp_path)?;
            file.write_all(&json_bytes)?;
            file.flush()?;
        }
        fs::rename(&tmp_path, target_path)?;
        Ok(())
    }

    /// Reads and validates a [`WorkspaceCheckpoint`] from `target_path` (`REQ-KRX-042-01`).
    pub fn load_checked(target_path: &Path) -> Result<WorkspaceCheckpoint, KeryxError> {
        let raw = fs::read_to_string(target_path)?;
        let cp: WorkspaceCheckpoint = serde_json::from_str(&raw)?;
        cp.validate()?;
        Ok(cp)
    }

    /// Runs an external command with cooperative cancellation and a timeout watchdog (`REQ-KRX-042-03`).
    pub fn run_command_with_watchdog(
        cmd: &mut Command,
        timeout: Duration,
        cancel_token: &SubprocessCancelToken,
        context_nl: &str,
    ) -> Result<Output, KeryxError> {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        hide_console_window(cmd);
        let mut child = cmd.spawn().map_err(|e| {
            KeryxError::Validation(format!("Kan subprocess niet starten ({context_nl}): {e}"))
        })?;
        let start = Instant::now();
        let poll_dur = Duration::from_millis(WATCHDOG_POLL_INTERVAL_MS);

        loop {
            if cancel_token.is_cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(KeryxError::Validation(format!(
                    "Subprocess geannuleerd door gebruiker ({context_nl})"
                )));
            }
            match child.try_wait() {
                Ok(Some(_status)) => return child.wait_with_output().map_err(KeryxError::Io),
                Ok(None) => {
                    if start.elapsed() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(KeryxError::Validation(format!(
                            "Watchdog time-out ({:.1}s) overschreden voor {context_nl}",
                            timeout.as_secs_f64()
                        )));
                    }
                    thread::sleep(poll_dur);
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(KeryxError::Io(e));
                }
            }
        }
    }

    /// Removes temporary `.tmp` and `.tmp.*` staging artifacts inside `dir` while preserving final media outputs (`REQ-KRX-042-04`).
    pub fn cleanup_temp_artifacts(dir: &Path) -> Result<usize, KeryxError> {
        if !dir.exists() {
            return Ok(0);
        }
        let mut removed = 0usize;
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let is_tmp = name.ends_with(".tmp")
                || name.contains(".tmp.")
                || name.ends_with("_tmp.mp4")
                || name.ends_with("_tmp.mp3")
                || name.ends_with("_tmp.wav");
            if is_tmp {
                fs::remove_file(&path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}
