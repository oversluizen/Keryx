//! Minimal blocking HTTP abstraction for Google OAuth and the YouTube Data API (`TC-KRX-034`).
//!
//! All network traffic goes through [`HttpTransport`] so tests use fakes and never need real
//! credentials. `Debug` output of requests redacts the `Authorization` header and every form
//! value, because form bodies carry refresh tokens and client secrets.

use crate::error::KeryxError;
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::Duration;

/// HTTP verbs used by Keryx.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    /// `GET`
    Get,
    /// `POST`
    Post,
    /// `PUT`
    Put,
}

impl HttpMethod {
    fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
        }
    }
}

/// Request body variants (`Debug` redacts form values, which carry secrets).
#[derive(Clone, PartialEq)]
pub enum HttpBody {
    /// No body.
    Empty,
    /// `application/x-www-form-urlencoded` fields.
    Form(Vec<(String, String)>),
    /// `application/json` document.
    Json(serde_json::Value),
    /// Raw binary payload (e.g. `multipart/form-data` audio upload for `whisper-server`).
    Bytes(Vec<u8>),
    /// A byte range of a local file (resumable uploads).
    FileRange {
        /// Source file.
        path: PathBuf,
        /// First byte to send.
        offset: u64,
        /// Number of bytes to send.
        length: u64,
    },
}

/// Outgoing HTTP request.
#[derive(Clone, PartialEq)]
pub struct HttpRequest {
    /// HTTP verb.
    pub method: HttpMethod,
    /// Absolute URL including query string (never contains secrets).
    pub url: String,
    /// Extra headers.
    pub headers: Vec<(String, String)>,
    /// Body payload.
    pub body: HttpBody,
}

impl HttpRequest {
    /// Creates a request without body.
    pub fn new(method: HttpMethod, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            body: HttpBody::Empty,
        }
    }

    /// Creates a form-encoded `POST`.
    pub fn post_form(url: impl Into<String>, fields: Vec<(String, String)>) -> Self {
        Self {
            body: HttpBody::Form(fields),
            ..Self::new(HttpMethod::Post, url)
        }
    }

    /// Creates a JSON request.
    pub fn json(method: HttpMethod, url: impl Into<String>, value: serde_json::Value) -> Self {
        Self {
            body: HttpBody::Json(value),
            ..Self::new(method, url)
        }
    }

    /// Adds a header.
    pub fn with_header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    /// Adds an `Authorization: Bearer` header.
    pub fn with_bearer(self, access_token: &str) -> Self {
        self.with_header("Authorization", format!("Bearer {access_token}"))
    }

    /// Returns the first header value matching `name` (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// Returns a form field value, if the body is a form.
    pub fn form_value(&self, name: &str) -> Option<&str> {
        match &self.body {
            HttpBody::Form(fields) => fields
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str()),
            _ => None,
        }
    }
}

impl fmt::Debug for HttpBody {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpBody::Empty => write!(f, "empty"),
            HttpBody::Form(fields) => {
                let keys: Vec<&str> = fields.iter().map(|(k, _)| k.as_str()).collect();
                write!(f, "form(keys={keys:?}, values=<redacted>)")
            }
            HttpBody::Json(v) => write!(f, "json({v})"),
            HttpBody::Bytes(b) => write!(f, "bytes(len={})", b.len()),
            HttpBody::FileRange {
                path,
                offset,
                length,
            } => write!(f, "file({}, offset={offset}, len={length})", path.display()),
        }
    }
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<String> = self
            .headers
            .iter()
            .map(|(k, v)| {
                if k.eq_ignore_ascii_case("authorization") {
                    format!("{k}: <redacted>")
                } else {
                    format!("{k}: {v}")
                }
            })
            .collect();
        let body = format!("{:?}", self.body);
        write!(
            f,
            "HttpRequest {{ {} {}, headers: {headers:?}, body: {body} }}",
            self.method.as_str(),
            self.url
        )
    }
}

/// Received HTTP response (any status code; non-2xx is not an error at this layer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Status code.
    pub status: u16,
    /// Response headers (lower-case names).
    pub headers: Vec<(String, String)>,
    /// Response body as text.
    pub body: String,
}

impl HttpResponse {
    /// Returns `true` for 2xx statuses.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Returns the first header value matching `name` (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// Parses the body as JSON.
    pub fn json_value(&self) -> Result<serde_json::Value, KeryxError> {
        serde_json::from_str(&self.body).map_err(|e| {
            KeryxError::YouTube(format!(
                "Ongeldig JSON-antwoord (HTTP {}): {e}",
                self.status
            ))
        })
    }
}

fn find_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Blocking HTTP transport.
pub trait HttpTransport: Send + Sync {
    /// Sends `request` and returns the response for every HTTP status.
    ///
    /// Returns `Err` only for transport failures (DNS, TLS, timeouts, I/O).
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, KeryxError>;
}

/// Production transport backed by `ureq` with rustls on native targets.
#[cfg(not(target_arch = "wasm32"))]
pub struct UreqTransport {
    agent: ureq::Agent,
}

#[cfg(not(target_arch = "wasm32"))]
impl UreqTransport {
    /// Creates a transport with a global request timeout.
    pub fn new(timeout: Duration) -> Self {
        Self {
            agent: ureq::AgentBuilder::new().timeout(timeout).build(),
        }
    }

    fn convert(resp: ureq::Response) -> Result<HttpResponse, KeryxError> {
        let status = resp.status();
        let headers = resp
            .headers_names()
            .into_iter()
            .filter_map(|n| resp.header(&n).map(|v| (n.to_lowercase(), v.to_string())))
            .collect();
        let body = resp.into_string()?;
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl HttpTransport for UreqTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, KeryxError> {
        let mut req = self.agent.request(request.method.as_str(), &request.url);
        for (k, v) in &request.headers {
            req = req.set(k, v);
        }
        let result = match &request.body {
            HttpBody::Empty if request.method == HttpMethod::Get => req.call(),
            HttpBody::Empty => req.send_bytes(&[]),
            HttpBody::Form(fields) => {
                let pairs: Vec<(&str, &str)> = fields
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                req.send_form(&pairs)
            }
            HttpBody::Json(v) => req.send_json(v.clone()),
            HttpBody::Bytes(b) => req.send_bytes(b),
            HttpBody::FileRange {
                path,
                offset,
                length,
            } => {
                let mut file = File::open(path)?;
                file.seek(SeekFrom::Start(*offset))?;
                req.set("Content-Length", &length.to_string())
                    .send(file.take(*length))
            }
        };
        match result {
            Ok(resp) | Err(ureq::Error::Status(_, resp)) => Self::convert(resp),
            Err(ureq::Error::Transport(t)) => Err(KeryxError::YouTube(format!(
                "Netwerkfout bij {} {}: {}",
                request.method.as_str(),
                request.url,
                t.kind()
            ))),
        }
    }
}

/// WebAssembly (`wasm32-unknown-unknown`) HTTP transport adapter (`REQ-KRX-047-04`).
#[cfg(target_arch = "wasm32")]
pub struct UreqTransport {
    _timeout: Duration,
}

#[cfg(target_arch = "wasm32")]
impl UreqTransport {
    /// Creates a transport with a configured request timeout on `wasm32`.
    pub fn new(timeout: Duration) -> Self {
        Self { _timeout: timeout }
    }
}

#[cfg(target_arch = "wasm32")]
impl HttpTransport for UreqTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, KeryxError> {
        let xhr = web_sys::XmlHttpRequest::new().map_err(|_| {
            KeryxError::YouTube("Kan XmlHttpRequest niet aanmaken in browser".to_string())
        })?;
        xhr.open_with_async(request.method.as_str(), &request.url, false)
            .map_err(|_| {
                KeryxError::YouTube(format!(
                    "Browser XHR open mislukt voor {} {}",
                    request.method.as_str(),
                    request.url
                ))
            })?;
        for (k, v) in &request.headers {
            let _ = xhr.set_request_header(k, v);
        }
        match &request.body {
            HttpBody::Empty => {
                xhr.send().map_err(|_| {
                    KeryxError::YouTube(format!(
                        "Laptop-Bridge niet bereikbaar op {} (start keryx.exe op je laptop)",
                        request.url
                    ))
                })?;
            }
            HttpBody::Json(val) => {
                let _ = xhr.set_request_header("Content-Type", "application/json");
                let body_str = val.to_string();
                xhr.send_with_opt_str(Some(&body_str)).map_err(|_| {
                    KeryxError::YouTube(format!(
                        "Laptop-Bridge verzenden mislukt naar {}",
                        request.url
                    ))
                })?;
            }
            HttpBody::Form(fields) => {
                let _ = xhr.set_request_header("Content-Type", "application/x-www-form-urlencoded");
                let mut ser = url::form_urlencoded::Serializer::new(String::new());
                for (k, v) in fields {
                    ser.append_pair(k, v);
                }
                let encoded = ser.finish();
                xhr.send_with_opt_str(Some(&encoded)).map_err(|_| {
                    KeryxError::YouTube(format!("Form-request mislukt naar {}", request.url))
                })?;
            }
            _ => {
                xhr.send().map_err(|_| {
                    KeryxError::YouTube(format!("Request mislukt naar {}", request.url))
                })?;
            }
        }
        let status = xhr.status().unwrap_or(500);
        let body = xhr.response_text().ok().flatten().unwrap_or_default();
        Ok(HttpResponse {
            status,
            headers: Vec::new(),
            body,
        })
    }
}
