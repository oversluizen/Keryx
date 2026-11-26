//! Embedded Non-Blocking HTTP/CORS Bridge Daemon & Static WebApp Server (`LaptopBridgeDaemon`, `SPEC-004` & `SPEC-005`).
//!
//! Runs inside `keryx.exe` on the pastor's laptop (`http://127.0.0.1:8090` by default) so:
//! 1. Opening `http://127.0.0.1:8090/` in any browser serves the compiled WebAssembly Studio (`dist/`)
//!    directly from the laptop (zero CDN delay, zero Mixed-Content blocks).
//! 2. Both `http://127.0.0.1:8090/` and `https://oversluizen.github.io/Keryx/` can read the laptop's
//!    live YouTube OAuth2 upload connection, `sermons.db` catalog (237 sermons), and 64-bar audio waveform,
//!    and can send remote edit/login/publish commands back to the laptop.

use crate::error::KeryxError;
#[cfg(not(target_arch = "wasm32"))]
use crate::services::live_bridge::{BridgeCommandAck, BridgeRemoteCommand};
use crate::services::live_bridge::{BridgeDaemonState, BridgeSessionBundle};
#[cfg(not(target_arch = "wasm32"))]
use std::io::{Read, Write};
#[cfg(not(target_arch = "wasm32"))]
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
#[cfg(not(target_arch = "wasm32"))]
use std::thread::{self, JoinHandle};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

/// Poll sleep interval in milliseconds when no TCP client is waiting on the non-blocking listener.
#[cfg(not(target_arch = "wasm32"))]
const ACCEPT_POLL_SLEEP_MS: u64 = 15;
/// Maximum HTTP request read buffer size in bytes (`256 KiB`).
#[cfg(not(target_arch = "wasm32"))]
const MAX_HTTP_REQ_BYTES: usize = 262_144;
/// Socket read/write timeout in milliseconds for local bridge requests.
#[cfg(not(target_arch = "wasm32"))]
const SOCKET_IO_TIMEOUT_MS: u64 = 2_000;

/// Running HTTP/CORS Bridge Daemon & Static WebApp Server bound to a localhost port (`REQ-KRX-053` & `REQ-KRX-056`).
pub struct LaptopBridgeDaemon {
    base_url: String,
    state: Arc<Mutex<BridgeDaemonState>>,
    stop_flag: Arc<AtomicBool>,
    #[cfg(not(target_arch = "wasm32"))]
    worker: Option<JoinHandle<()>>,
}

impl LaptopBridgeDaemon {
    /// Binds a non-blocking HTTP/CORS Bridge server on `bind_addr`, serving static WebApp files from `"dist"`.
    pub fn start_on(
        bind_addr: &str,
        initial_bundle: BridgeSessionBundle,
    ) -> Result<Self, KeryxError> {
        Self::start_with_static_dir(bind_addr, initial_bundle, Path::new("dist"))
    }

    /// Binds a non-blocking HTTP/CORS Bridge server on `bind_addr`, serving static WebApp files from `static_dir` (`REQ-KRX-056`).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn start_with_static_dir(
        bind_addr: &str,
        initial_bundle: BridgeSessionBundle,
        static_dir: &Path,
    ) -> Result<Self, KeryxError> {
        let listener = TcpListener::bind(bind_addr).map_err(|e| {
            KeryxError::Validation(format!(
                "Kan LaptopBridgeDaemon niet starten op '{bind_addr}': {e}"
            ))
        })?;
        listener.set_nonblocking(true)?;
        let local_addr: SocketAddr = listener.local_addr()?;
        let base_url = format!("http://127.0.0.1:{}", local_addr.port());
        let state = Arc::new(Mutex::new(BridgeDaemonState::new(initial_bundle)));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let static_root = static_dir.to_path_buf();

        let thread_state = Arc::clone(&state);
        let thread_stop = Arc::clone(&stop_flag);
        let worker = thread::spawn(move || {
            run_accept_loop(listener, thread_state, thread_stop, static_root);
        });

        Ok(Self {
            base_url,
            state,
            stop_flag,
            worker: Some(worker),
        })
    }

    /// Stub constructor on `wasm32` targets where the browser acts as the HTTP client rather than the TCP listener.
    #[cfg(target_arch = "wasm32")]
    pub fn start_with_static_dir(
        bind_addr: &str,
        initial_bundle: BridgeSessionBundle,
        _static_dir: &Path,
    ) -> Result<Self, KeryxError> {
        let _ = PathBuf::new();
        Ok(Self {
            base_url: format!("http://{bind_addr}"),
            state: Arc::new(Mutex::new(BridgeDaemonState::new(initial_bundle))),
            stop_flag: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Returns the bound `http://127.0.0.1:<port>` base URL of the running daemon.
    pub fn base_url(&self) -> String {
        self.base_url.clone()
    }

    /// Returns a clone of the shared thread-safe [`BridgeDaemonState`].
    pub fn shared_state(&self) -> Arc<Mutex<BridgeDaemonState>> {
        Arc::clone(&self.state)
    }

    /// Signals the background accept loop to stop and waits for clean shutdown.
    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for LaptopBridgeDaemon {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run_accept_loop(
    listener: TcpListener,
    state: Arc<Mutex<BridgeDaemonState>>,
    stop_flag: Arc<AtomicBool>,
    static_root: PathBuf,
) {
    while !stop_flag.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((mut stream, _peer)) => {
                let _ = stream.set_nonblocking(false);
                let _ =
                    stream.set_read_timeout(Some(Duration::from_millis(SOCKET_IO_TIMEOUT_MS)));
                let _ =
                    stream.set_write_timeout(Some(Duration::from_millis(SOCKET_IO_TIMEOUT_MS)));
                handle_http_client(&mut stream, &state, &static_root);
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(ACCEPT_POLL_SLEEP_MS));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(ACCEPT_POLL_SLEEP_MS));
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn handle_http_client(
    stream: &mut TcpStream,
    state: &Arc<Mutex<BridgeDaemonState>>,
    static_root: &Path,
) {
    let mut buf = vec![0_u8; MAX_HTTP_REQ_BYTES];
    let mut total_read = 0_usize;
    let mut header_end_opt = None;
    let mut content_len = 0_usize;

    loop {
        if total_read >= buf.len() {
            break;
        }
        match stream.read(&mut buf[total_read..]) {
            Ok(0) => break,
            Ok(n) => {
                total_read += n;
                if header_end_opt.is_none() {
                    if let Some(pos) = find_double_crlf(&buf[..total_read]) {
                        header_end_opt = Some(pos);
                        let hdr_str = String::from_utf8_lossy(&buf[..pos]);
                        content_len = parse_content_length(&hdr_str);
                    }
                }
                if let Some(hdr_end) = header_end_opt {
                    if total_read >= hdr_end + content_len {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }
    if total_read == 0 {
        return;
    }

    let req_text = String::from_utf8_lossy(&buf[..total_read]);
    let mut lines = req_text.lines();
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let raw_path = parts.next().unwrap_or_default();
    let clean_path = raw_path.split('?').next().unwrap_or(raw_path);
    if method.eq_ignore_ascii_case("OPTIONS") {
        let _ = write_cors_bytes_response(stream, 204, "No Content", "application/json", b"");
        return;
    }
    if method.eq_ignore_ascii_case("GET") && clean_path.starts_with("/api/bridge/session") {
        let json_body = state
            .lock()
            .ok()
            .and_then(|st| serde_json::to_string(&st.latest_bundle).ok())
            .unwrap_or_else(|| "{}".to_string());
        let _ = write_cors_bytes_response(
            stream,
            200,
            "OK",
            "application/json; charset=utf-8",
            json_body.as_bytes(),
        );
        return;
    }

    if method.eq_ignore_ascii_case("POST") && clean_path.starts_with("/api/bridge/command") {
        let body_slice = header_end_opt
            .and_then(|pos| req_text.get(pos..))
            .unwrap_or_default()
            .trim();
        match serde_json::from_str::<BridgeRemoteCommand>(body_slice) {
            Ok(cmd) => {
                if let Ok(mut st) = state.lock() {
                    if let BridgeRemoteCommand::SyncCheckpoint(ref cp) = cmd {
                        st.latest_bundle.active_checkpoint = (**cp).clone();
                    }
                    st.pending_commands.push_back(cmd);
                }
                let ack = BridgeCommandAck {
                    accepted: true,
                    message_nl: "Opdracht ontvangen en ingepland op Laptop-Bridge".to_string(),
                };
                let body = serde_json::to_string(&ack).unwrap_or_default();
                let _ = write_cors_bytes_response(
                    stream,
                    200,
                    "OK",
                    "application/json; charset=utf-8",
                    body.as_bytes(),
                );
            }
            Err(e) => {
                let ack = BridgeCommandAck {
                    accepted: false,
                    message_nl: format!("Ongeldige opdracht JSON: {e}"),
                };
                let body = serde_json::to_string(&ack).unwrap_or_default();
                let _ = write_cors_bytes_response(
                    stream,
                    400,
                    "Bad Request",
                    "application/json; charset=utf-8",
                    body.as_bytes(),
                );
            }
        }
        return;
    }

    if method.eq_ignore_ascii_case("GET") && !clean_path.starts_with("/api/") {
        let rel = clean_path.trim_start_matches('/');
        let file_name = if rel.is_empty() { "index.html" } else { rel };
        if !file_name.contains("..") {
            let candidate = static_root.join(file_name);
            if let Ok(bytes) = std::fs::read(&candidate) {
                let content_type = if file_name.ends_with(".html") {
                    "text/html; charset=utf-8"
                } else if file_name.ends_with(".js") {
                    "application/javascript; charset=utf-8"
                } else if file_name.ends_with(".wasm") {
                    "application/wasm"
                } else if file_name.ends_with(".css") {
                    "text/css; charset=utf-8"
                } else {
                    "application/octet-stream"
                };
                let _ = write_cors_bytes_response(stream, 200, "OK", content_type, &bytes);
                return;
            }
        }
    }

    let _ = write_cors_bytes_response(
        stream,
        404,
        "Not Found",
        "application/json; charset=utf-8",
        b"{\"error\":\"Onbekend Keryx Bridge endpoint\"}",
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn find_double_crlf(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_content_length(headers: &str) -> usize {
    headers
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        .unwrap_or(0)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_cors_bytes_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store, no-cache, must-revalidate\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, Authorization\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
