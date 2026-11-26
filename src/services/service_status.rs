//! Real FFmpeg / Ollama / YouTube status for the Studio sidebar (`TC-KRX-034`).
//!
//! Replaces the former hard-coded `"Diensten: FFmpeg OK | Ollama OK | YouTube OK"` line.

use std::net::{TcpStream, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::time::Duration;

/// State of one external service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceState {
    /// Not determined yet (check running).
    Checking,
    /// Available; payload is a short label (e.g. `OK` or the channel title).
    Ok(String),
    /// Not available; payload is a short Dutch reason.
    Missing(String),
}

impl ServiceState {
    fn label(&self) -> String {
        match self {
            Self::Checking => "controleren…".to_string(),
            Self::Ok(s) | Self::Missing(s) => s.clone(),
        }
    }

    /// `true` for [`ServiceState::Ok`].
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }
}

/// Combined service status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceStatusReport {
    /// `ffmpeg` executable on PATH.
    pub ffmpeg: ServiceState,
    /// Local Ollama server reachability.
    pub ollama: ServiceState,
    /// YouTube connection (channel title when connected).
    pub youtube: ServiceState,
}

impl ServiceStatusReport {
    /// All services in the [`ServiceState::Checking`] state.
    pub fn checking() -> Self {
        Self {
            ffmpeg: ServiceState::Checking,
            ollama: ServiceState::Checking,
            youtube: ServiceState::Checking,
        }
    }

    /// One-line Dutch summary for the sidebar.
    pub fn status_line(&self) -> String {
        format!(
            "Diensten: FFmpeg {} | Ollama {} | YouTube {}",
            self.ffmpeg.label(),
            self.ollama.label(),
            self.youtube.label()
        )
    }

    /// `true` only when every service is available.
    pub fn all_ok(&self) -> bool {
        self.ffmpeg.is_ok() && self.ollama.is_ok() && self.youtube.is_ok()
    }
}

/// Checks that `binary -version` runs successfully (no console window on Windows).
pub fn probe_ffmpeg(binary: &str) -> ServiceState {
    let resolved = crate::services::ProcessFfmpegRunner::resolve_media_binary(std::path::Path::new(binary));
    let mut cmd = Command::new(resolved);
    cmd.arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::services::hide_console_window(&mut cmd);
    match cmd.status() {
        Ok(s) if s.success() => ServiceState::Ok("OK".to_string()),
        Ok(_) => ServiceState::Missing("fout".to_string()),
        Err(_) => ServiceState::Missing("niet gevonden".to_string()),
    }
}

/// Checks TCP reachability of the Ollama endpoint (`http://host:port`).
pub fn probe_ollama(endpoint_url: &str, timeout: Duration) -> ServiceState {
    let Ok(parsed) = url::Url::parse(endpoint_url) else {
        return ServiceState::Missing("ongeldige URL".to_string());
    };
    let (Some(host), Some(port)) = (parsed.host_str(), parsed.port_or_known_default()) else {
        return ServiceState::Missing("ongeldige URL".to_string());
    };
    let reachable = (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut addrs| addrs.next())
        .is_some_and(|addr| TcpStream::connect_timeout(&addr, timeout).is_ok());
    if reachable {
        ServiceState::Ok("OK".to_string())
    } else {
        ServiceState::Missing("niet bereikbaar".to_string())
    }
}
