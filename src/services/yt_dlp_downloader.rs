//! Off-UI-thread `yt-dlp.exe` downloads with live progress (`TC-KRX-036`).
//!
//! Standalone `yt-dlp` binary only (zero Python). Existing media files are never overwritten:
//! an existing `<id>.mp4` is reported as already present and `--no-overwrites` is always passed.

use crate::error::KeryxError;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Marker emitted by the custom `--progress-template`.
pub const PROGRESS_MARKER: &str = "KERYX-PROGRESS";

/// Number of trailing `yt-dlp` stderr lines kept for error messages.
const STDERR_TAIL_LINES: usize = 6;

/// Download progress / outcome events.
#[derive(Debug, Clone, PartialEq)]
pub enum DownloadEvent {
    /// Bytes downloaded so far; `fraction` in `0.0..=1.0` when the size is known.
    Progress {
        /// Completed fraction, when known.
        fraction: Option<f32>,
        /// Bytes downloaded of the current stream.
        downloaded_bytes: u64,
    },
    /// Informational `yt-dlp` output line.
    Log(String),
}

/// `yt-dlp` command builder and runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YtDlpDownloader {
    binary: String,
    format: String,
}

impl YtDlpDownloader {
    /// Creates a downloader for `binary` with format selector `format`.
    pub fn new(binary: &str, format: &str) -> Self {
        Self {
            binary: binary.to_string(),
            format: format.to_string(),
        }
    }

    /// Final file location `<out_dir>/<video_id>.mp4` (matches the catalog loader).
    pub fn target_path(out_dir: &Path, video_id: &str) -> PathBuf {
        out_dir.join(format!("{video_id}.mp4"))
    }

    /// Validates a YouTube video id (letters, digits, `-`, `_`).
    pub fn validate_video_id(video_id: &str) -> Result<(), KeryxError> {
        let ok = !video_id.is_empty()
            && video_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if ok {
            Ok(())
        } else {
            Err(KeryxError::Validation(format!(
                "Ongeldige YouTube video-ID: `{video_id}`"
            )))
        }
    }

    /// Typed argument vector (no shell involved).
    pub fn build_args(&self, video_id: &str, out_dir: &Path) -> Vec<String> {
        let template = out_dir.join(format!("{video_id}.%(ext)s"));
        vec![
            "--newline".to_string(),
            "--no-overwrites".to_string(),
            "--no-playlist".to_string(),
            "--no-colors".to_string(),
            "-f".to_string(),
            self.format.clone(),
            "--merge-output-format".to_string(),
            "mp4".to_string(),
            "--progress-template".to_string(),
            format!(
                "download:{PROGRESS_MARKER} %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s"
            ),
            "-o".to_string(),
            template.to_string_lossy().to_string(),
            format!("https://www.youtube.com/watch?v={video_id}"),
        ]
    }

    /// Parses one stdout line; progress lines become [`DownloadEvent::Progress`].
    pub fn parse_line(line: &str) -> Option<DownloadEvent> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        let Some(rest) = trimmed.strip_prefix(PROGRESS_MARKER) else {
            return Some(DownloadEvent::Log(trimmed.to_string()));
        };
        let mut nums = rest
            .split_whitespace()
            .map(|t| t.parse::<f64>().ok().filter(|v| *v >= 0.0));
        let downloaded = nums.next().flatten()?;
        let total = nums.next().flatten();
        let estimate = nums.next().flatten();
        let fraction = total
            .or(estimate)
            .filter(|t| *t > 0.0)
            .map(|t| (downloaded / t).clamp(0.0, 1.0) as f32);
        Some(DownloadEvent::Progress {
            fraction,
            downloaded_bytes: downloaded as u64,
        })
    }

    /// Downloads `video_id` into `out_dir`, reporting events; returns the `.mp4` path.
    ///
    /// Returns `Ok(path)` without running `yt-dlp` when the file already exists.
    pub fn download(
        &self,
        video_id: &str,
        out_dir: &Path,
        on_event: &mut dyn FnMut(DownloadEvent),
    ) -> Result<PathBuf, KeryxError> {
        Self::validate_video_id(video_id)?;
        let target = Self::target_path(out_dir, video_id);
        if target.exists() {
            return Ok(target);
        }
        std::fs::create_dir_all(out_dir)?;
        let mut cmd = Command::new(&self.binary);
        cmd.args(self.build_args(video_id, out_dir))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        crate::services::hide_console_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| {
            KeryxError::Validation(format!("yt-dlp kon niet starten ({}): {e}", self.binary))
        })?;
        let stderr = child.stderr.take();
        let stderr_thread = std::thread::spawn(move || {
            let mut buf = String::new();
            if let Some(mut s) = stderr {
                let _ = s.read_to_string(&mut buf);
            }
            buf
        });
        if let Some(stdout) = child.stdout.take() {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(ev) = Self::parse_line(&line) {
                    on_event(ev);
                }
            }
        }
        let status = child.wait()?;
        let err_text = stderr_thread.join().unwrap_or_default();
        if !status.success() {
            let tail: Vec<&str> = err_text.lines().rev().take(STDERR_TAIL_LINES).collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            return Err(KeryxError::Validation(format!(
                "yt-dlp mislukt ({status}): {}",
                tail.join(" | ")
            )));
        }
        if !target.is_file() {
            return Err(KeryxError::Validation(format!(
                "yt-dlp meldde succes maar {} ontbreekt",
                target.display()
            )));
        }
        Ok(target)
    }
}
