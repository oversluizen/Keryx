//! Background YouTube / service hub for the Studio UI (`TC-KRX-034` .. `TC-KRX-037`).
//!
//! All network, keyring, `yt-dlp` and database work runs on worker threads; the UI thread only
//! polls [`HubEvent`]s each frame. Nothing starts automatically in tests: the desktop entrypoint
//! calls [`YouTubeHub::start`] explicitly.

use crate::config::KeryxConfig;
use crate::error::KeryxError;
use crate::services::{
    connect_youtube, open_system_browser, probe_ffmpeg, probe_ollama, ServiceState,
    ServiceStatusReport, UreqTransport, WindowsCredentialStore, YouTubeConnectRequest,
    YouTubeSession,
};
use crate::ui::youtube_jobs::{JobEvent, JobState};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

/// Messages emitted by hub worker threads.
pub enum HubEvent {
    /// FFmpeg probe finished.
    Ffmpeg(ServiceState),
    /// Ollama probe finished.
    Ollama(ServiceState),
    /// YouTube connection established.
    Connected(Arc<YouTubeSession>),
    /// YouTube connection failed; `login_required` when a browser login would help.
    ConnectFailed {
        /// `true` for [`KeryxError::AuthRequired`].
        login_required: bool,
        /// Dutch, secret-free message.
        message: String,
    },
    /// Background DB refresh / download / publish job update.
    Job(JobEvent),
}

/// UI-side state of the YouTube connection and service probes.
pub struct YouTubeHub {
    /// Loaded configuration (`None` until [`YouTubeHub::start`]).
    pub config: Option<KeryxConfig>,
    /// Active authenticated session.
    pub session: Option<Arc<YouTubeSession>>,
    /// Live service status shown in the sidebar.
    pub report: ServiceStatusReport,
    /// `true` while a connect/login job runs.
    pub connecting: bool,
    /// `true` when the stored token is missing/revoked and a browser login is needed.
    pub login_required: bool,
    /// Last Dutch status/error message for the YouTube panel.
    pub status_nl: String,
    /// Toasts queued for the shell (errors and confirmations).
    pub pending_toasts: Vec<String>,
    /// Background DB refresh, download and publish jobs.
    pub jobs: JobState,
    tx: mpsc::Sender<HubEvent>,
    rx: mpsc::Receiver<HubEvent>,
}

impl Default for YouTubeHub {
    fn default() -> Self {
        Self::new()
    }
}

impl YouTubeHub {
    /// Creates an idle hub (no threads, no network).
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            config: None,
            session: None,
            report: ServiceStatusReport::checking(),
            connecting: false,
            login_required: false,
            status_nl: "YouTube: nog niet verbonden".to_string(),
            pending_toasts: Vec::new(),
            jobs: JobState::default(),
            tx,
            rx,
        }
    }

    /// Sender for additional worker threads.
    pub fn sender(&self) -> mpsc::Sender<HubEvent> {
        self.tx.clone()
    }

    /// `true` while any background job is running (UI keeps repainting to poll).
    pub fn is_busy(&self) -> bool {
        self.jobs.is_busy()
            || self.config.is_some()
                && (self.connecting
                    || matches!(self.report.ffmpeg, ServiceState::Checking)
                    || matches!(self.report.ollama, ServiceState::Checking))
    }

    /// Starts the service probes and a silent (no browser) YouTube connect.
    pub fn start(&mut self, config: KeryxConfig) {
        let ffmpeg_tx = self.tx.clone();
        thread::spawn(move || {
            let _ = ffmpeg_tx.send(HubEvent::Ffmpeg(probe_ffmpeg("ffmpeg")));
        });
        let ollama_tx = self.tx.clone();
        let endpoint = config.llm_ollama.endpoint_url.clone();
        let timeout = Duration::from_millis(config.youtube_api.service_probe_timeout_ms);
        thread::spawn(move || {
            let _ = ollama_tx.send(HubEvent::Ollama(probe_ollama(&endpoint, timeout)));
        });
        self.config = Some(config);
        self.connect(false);
    }

    /// Connects to YouTube; with `allow_browser_login` a browser login may open.
    pub fn connect(&mut self, allow_browser_login: bool) {
        let Some(config) = self.config.clone() else {
            self.status_nl = "YouTube: configuratie niet geladen".to_string();
            return;
        };
        if self.connecting {
            return;
        }
        self.connecting = true;
        self.report.youtube = ServiceState::Checking;
        self.status_nl = if allow_browser_login {
            "Browser geopend voor Google-login…".to_string()
        } else {
            "Verbinden met YouTube…".to_string()
        };
        let tx = self.tx.clone();
        thread::spawn(move || {
            let event = match run_connect(&config, allow_browser_login) {
                Ok(session) => HubEvent::Connected(Arc::new(session)),
                Err(e) => HubEvent::ConnectFailed {
                    login_required: matches!(e, KeryxError::AuthRequired(_)),
                    message: e.to_string(),
                },
            };
            let _ = tx.send(event);
        });
    }

    /// Applies one worker event to the hub state.
    pub fn apply_event(&mut self, event: HubEvent) {
        match event {
            HubEvent::Ffmpeg(s) => self.report.ffmpeg = s,
            HubEvent::Ollama(s) => self.report.ollama = s,
            HubEvent::Connected(session) => {
                self.connecting = false;
                self.login_required = false;
                self.status_nl = format!(
                    "Verbonden met YouTube-kanaal \"{}\" ({})",
                    session.channel.title, session.channel.id
                );
                self.report.youtube = ServiceState::Ok(session.channel.title.clone());
                self.session = Some(session);
            }
            HubEvent::ConnectFailed {
                login_required,
                message,
            } => {
                self.connecting = false;
                self.login_required = login_required;
                self.report.youtube = ServiceState::Missing(if login_required {
                    "login vereist".to_string()
                } else {
                    "fout".to_string()
                });
                self.pending_toasts.push(message.clone());
                self.status_nl = message;
            }
            HubEvent::Job(job) => self.apply_job_event(job),
        }
    }

    /// Drains pending worker events (non-blocking).
    pub fn poll(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            self.apply_event(event);
        }
    }
}

fn run_connect(
    config: &KeryxConfig,
    allow_browser_login: bool,
) -> Result<YouTubeSession, KeryxError> {
    let store = WindowsCredentialStore::new(
        &config.youtube_oauth.keyring_service,
        &config.youtube_oauth.keyring_token_key,
    );
    let transport = Arc::new(UreqTransport::new(Duration::from_secs(
        config.youtube_api.http_timeout_seconds,
    )));
    let request = YouTubeConnectRequest {
        oauth: &config.youtube_oauth,
        api: &config.youtube_api,
        allow_browser_login,
    };
    connect_youtube(&store, transport, &request, &open_system_browser)
}
