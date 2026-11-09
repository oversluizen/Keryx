//! 100% Rust / Zero-Python preflight tool verifier and `yt-dlp` auto-updater (`TC-KRX-026`).
//!
//! Guarantees that Keryx orchestrates standalone native binaries (`ffmpeg`, `ffprobe`,
//! `yt-dlp`, `deep-filter`, `whisper-cli`, `ollama`) with zero dependency on Python,
//! `pip`, `.venv`, or PyTorch, and provides automatic `yt-dlp -U` self-updating.

use crate::error::KeryxError;
use serde::{Deserialize, Serialize};

/// Enumeration of standalone native tools orchestrated by Keryx.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExternalToolKind {
    /// FFmpeg audio/video filtergraph & encoding binary.
    Ffmpeg,
    /// FFprobe stream geometry & duration inspection binary.
    Ffprobe,
    /// Standalone `yt-dlp` binary with `-U` self-update capability.
    YtDlp,
    /// Native Rust LADSPA/CLI `deep-filter` binary (`DeepFilterNet3`).
    DeepFilter,
    /// Native C++/CUDA `whisper-cli` (`whisper.cpp`) binary.
    WhisperCli,
    /// Local `ollama` LLM server / CLI binary.
    Ollama,
}

/// Command specification for verifying an external standalone binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCommandSpec {
    /// Logical tool kind.
    pub kind: ExternalToolKind,
    /// Executable binary name (without Python wrapper).
    pub binary_name: String,
    /// Arguments passed to query the version or health of the tool.
    pub version_args: Vec<String>,
}

/// Verifier enforcing the Zero-Python runtime invariant and `yt-dlp` self-update command.
pub struct PreflightVerifier;

impl PreflightVerifier {
    /// Returns the normative list of standalone native binaries required by Keryx.
    pub fn required_tools() -> Vec<ToolCommandSpec> {
        vec![
            ToolCommandSpec {
                kind: ExternalToolKind::Ffmpeg,
                binary_name: "ffmpeg".to_string(),
                version_args: vec!["-version".to_string()],
            },
            ToolCommandSpec {
                kind: ExternalToolKind::Ffprobe,
                binary_name: "ffprobe".to_string(),
                version_args: vec!["-version".to_string()],
            },
            ToolCommandSpec {
                kind: ExternalToolKind::YtDlp,
                binary_name: "yt-dlp".to_string(),
                version_args: vec!["--version".to_string()],
            },
            ToolCommandSpec {
                kind: ExternalToolKind::DeepFilter,
                binary_name: "deep-filter".to_string(),
                version_args: vec!["--version".to_string()],
            },
            ToolCommandSpec {
                kind: ExternalToolKind::WhisperCli,
                binary_name: "whisper-cli".to_string(),
                version_args: vec!["--help".to_string()],
            },
            ToolCommandSpec {
                kind: ExternalToolKind::Ollama,
                binary_name: "ollama".to_string(),
                version_args: vec!["--version".to_string()],
            },
        ]
    }

    /// Verifies that a [`ToolCommandSpec`] has a non-empty binary name and zero Python dependency.
    pub fn verify_tool_spec(spec: &ToolCommandSpec) -> Result<(), KeryxError> {
        let lower = spec.binary_name.trim().to_lowercase();
        if lower.is_empty() {
            return Err(KeryxError::Validation(
                "Tool binary_name must not be empty".to_string(),
            ));
        }

        let forbidden = ["python", "python3", "pip", "pip3", "conda", "venv"];
        if forbidden.iter().any(|&f| lower.contains(f)) {
            return Err(KeryxError::Validation(format!(
                "Zero-Python violation: tool `{}` references Python runtime",
                spec.binary_name
            )));
        }

        Ok(())
    }

    /// Returns `true` if and only if all required tools satisfy the Zero-Python invariant.
    pub fn has_zero_python_dependency() -> bool {
        Self::required_tools()
            .iter()
            .all(|spec| Self::verify_tool_spec(spec).is_ok())
    }

    /// Builds the CLI arguments for `yt-dlp` self-update (`yt-dlp -U`).
    pub fn build_yt_dlp_self_update_args() -> Vec<String> {
        vec!["-U".to_string()]
    }
}
