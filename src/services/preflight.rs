//! 100% Rust / Zero-Python preflight tool verifier, First-Run Diagnostic Wizard, and `yt-dlp` auto-updater (`TC-KRX-026`, `WP-3.2 / TC-KRX-044`).
//!
//! Guarantees that Keryx orchestrates standalone native binaries (`ffmpeg`, `ffprobe`,
//! `yt-dlp`, `deep-filter`, `whisper-cli`, `ollama`) with zero dependency on Python,
//! `pip`, `.venv`, or PyTorch, and provides localized diagnostic remediation hints (`NL/EN/DE/ES`).

use crate::config::{I18nCatalog, StudioLocale};
use crate::error::KeryxError;
use crate::services::{hide_console_window, ProcessFfmpegRunner};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::{Command, Stdio};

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

/// Result of probing a single external native binary during the First-Run Preflight Wizard (`REQ-KRX-044-02`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolProbeStatus {
    /// Logical tool kind.
    pub kind: ExternalToolKind,
    /// Probed executable name or override path.
    pub binary_name: String,
    /// Whether the binary is installed, satisfies Zero-Python, and responded cleanly.
    pub available: bool,
    /// Detected version first line (empty when unavailable).
    pub version_line: String,
    /// Localized remediation hint in `NL/EN/DE/ES` when `available == false`.
    pub remediation_hint: String,
}

/// Complete diagnostic report emitted by [`PreflightVerifier::probe_environment`] (`REQ-KRX-044-02`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreflightReport {
    /// Per-tool probe outcomes for all 6 required native binaries.
    pub tools: Vec<ToolProbeStatus>,
    /// `true` if and only if all 6 tools are available and Zero-Python compliant.
    pub all_required_ready: bool,
    /// Localized summary status line for the Studio header/wizard.
    pub summary_line: String,
}

/// Verifier enforcing the Zero-Python runtime invariant, First-Run preflight probing, and `yt-dlp` self-update command.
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

    /// Probes all 6 required native tools (with optional binary overrides) and returns a localized [`PreflightReport`] (`REQ-KRX-044-02`).
    pub fn probe_environment(
        custom_overrides: Option<&[(ExternalToolKind, String)]>,
        locale: StudioLocale,
    ) -> PreflightReport {
        let catalog = I18nCatalog::for_locale(locale);
        let mut tools = Vec::with_capacity(6);

        for mut spec in Self::required_tools() {
            if let Some(overrides) = custom_overrides {
                if let Some((_, custom_bin)) = overrides.iter().find(|(k, _)| *k == spec.kind) {
                    spec.binary_name = custom_bin.clone();
                }
            }
            tools.push(Self::probe_single_tool(&spec, locale));
        }

        let all_required_ready = tools.iter().all(|t| t.available);
        let summary_line = if all_required_ready {
            catalog.preflight_ok_label
        } else {
            let missing: Vec<&str> = tools
                .iter()
                .filter(|t| !t.available)
                .map(|t| t.binary_name.as_str())
                .collect();
            format!(
                "{}: {}",
                catalog.preflight_missing_label,
                missing.join(", ")
            )
        };

        PreflightReport {
            tools,
            all_required_ready,
            summary_line,
        }
    }

    fn probe_single_tool(spec: &ToolCommandSpec, locale: StudioLocale) -> ToolProbeStatus {
        if let Err(err) = Self::verify_tool_spec(spec) {
            return ToolProbeStatus {
                kind: spec.kind,
                binary_name: spec.binary_name.clone(),
                available: false,
                version_line: String::new(),
                remediation_hint: err.to_string(),
            };
        }

        let resolved = ProcessFfmpegRunner::resolve_media_binary(Path::new(&spec.binary_name));
        let mut cmd = Command::new(&resolved);
        cmd.args(&spec.version_args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        hide_console_window(&mut cmd);

        match cmd.output() {
            Ok(out) if out.status.success() || !out.stdout.is_empty() || !out.stderr.is_empty() => {
                let raw = if !out.stdout.is_empty() {
                    String::from_utf8_lossy(&out.stdout).into_owned()
                } else {
                    String::from_utf8_lossy(&out.stderr).into_owned()
                };
                let first_line = raw.lines().next().unwrap_or("OK").trim().to_string();
                ToolProbeStatus {
                    kind: spec.kind,
                    binary_name: spec.binary_name.clone(),
                    available: true,
                    version_line: first_line,
                    remediation_hint: String::new(),
                }
            }
            _ => ToolProbeStatus {
                kind: spec.kind,
                binary_name: spec.binary_name.clone(),
                available: false,
                version_line: String::new(),
                remediation_hint: Self::localized_remediation_hint(spec.kind, locale),
            },
        }
    }

    fn localized_remediation_hint(kind: ExternalToolKind, locale: StudioLocale) -> String {
        let tool_name = match kind {
            ExternalToolKind::Ffmpeg => "ffmpeg.exe",
            ExternalToolKind::Ffprobe => "ffprobe.exe",
            ExternalToolKind::YtDlp => "yt-dlp.exe",
            ExternalToolKind::DeepFilter => "deep-filter.exe (DeepFilterNet3 Rust CLI)",
            ExternalToolKind::WhisperCli => "whisper-cli.exe / whisper-server.exe (whisper.cpp)",
            ExternalToolKind::Ollama => "ollama.exe (qwen3.5:9b / gemma4)",
        };
        match locale {
            StudioLocale::Nl => format!(
                "Installeer standalone native {tool_name} en voeg deze toe aan PATH (Zero-Python)."
            ),
            StudioLocale::En => format!(
                "Install standalone native {tool_name} and add it to PATH (Zero-Python)."
            ),
            StudioLocale::De => format!(
                "Installieren Sie die native Binärdatei {tool_name} im System-PATH (Zero-Python)."
            ),
            StudioLocale::Es => format!(
                "Instale el binario nativo {tool_name} y agréguelo al PATH del sistema (Zero-Python)."
            ),
        }
    }
}
