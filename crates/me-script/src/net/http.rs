//! Non-blocking background HTTP/HTTPS client backed by `ureq`.

use super::{ParsedUrl, resolve_redirect_url, validate_headers};
use std::{
    collections::{HashMap, VecDeque},
    io::Read,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};
use ureq::http::{Method, Request, header};

pub(crate) const MAX_HTTP_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const MAX_HTTP_REQUEST_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const MAX_ACTIVE_HTTP_REQUESTS: usize = 16;
pub(crate) const DEFAULT_HTTP_TIMEOUT_MS: u64 = 10_000;
pub(crate) const MIN_HTTP_TIMEOUT_MS: u64 = 100;
pub(crate) const MAX_HTTP_TIMEOUT_MS: u64 = 60_000;
pub(crate) const DEFAULT_MAX_REDIRECTS: u32 = 5;
pub(crate) const MAX_HTTP_REDIRECTS: u32 = 5;
pub(crate) const MAX_POLL_BATCH: usize = 16;
const MAX_COMPLETED_BUFFER: usize = 64;

#[derive(Clone, Debug)]
pub(crate) struct HttpRequest {
    pub(crate) url: String,
    pub(crate) method: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Option<Vec<u8>>,
    pub(crate) timeout_ms: Option<u64>,
    pub(crate) max_redirects: Option<u32>,
}

#[derive(Clone, Debug)]
pub(crate) struct HttpResponse {
    pub(crate) id: u64,
    pub(crate) ok: bool,
    pub(crate) status: u16,
    pub(crate) status_text: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: String,
    pub(crate) error: Option<String>,
    pub(crate) cancelled: bool,
}

impl HttpResponse {
    fn failure(id: u64, error: String, cancelled: bool) -> Self {
        Self {
            id,
            ok: false,
            status: 0,
            status_text: String::new(),
            headers: Vec::new(),
            body: String::new(),
            error: Some(error),
            cancelled,
        }
    }
}

pub(crate) struct HttpClient {
    next_id: u64,
    loopback_only: bool,
    global_cancel: Arc<AtomicBool>,
    active: HashMap<u64, Arc<AtomicBool>>,
    tx: SyncSender<HttpResponse>,
    rx: Receiver<HttpResponse>,
    completed: VecDeque<HttpResponse>,
}

impl HttpClient {
    pub(crate) fn with_loopback_only(loopback_only: bool) -> Self {
        let (tx, rx) = mpsc::sync_channel(MAX_ACTIVE_HTTP_REQUESTS * 2);
        Self {
            next_id: 1,
            loopback_only,
            global_cancel: Arc::new(AtomicBool::new(false)),
            active: HashMap::new(),
            tx,
            rx,
            completed: VecDeque::new(),
        }
    }

    pub(crate) fn request(&mut self, req: HttpRequest) -> Result<u64, String> {
        self.drain_channel();
        if self.active.len() >= MAX_ACTIVE_HTTP_REQUESTS {
            return Err(format!(
                "Maximum concurrent HTTP requests reached ({MAX_ACTIVE_HTTP_REQUESTS})"
            ));
        }

        let method = normalize_method(&req.method)?;
        let parsed = ParsedUrl::parse(&req.url, &["http", "https"], false)?;
        parsed.check_loopback(self.loopback_only)?;
        validate_headers(&req.headers)?;

        if let Some(body) = req.body.as_ref()
            && body.len() > MAX_HTTP_REQUEST_BYTES
        {
            return Err(format!(
                "HTTP request body exceeds {} bytes limit",
                MAX_HTTP_REQUEST_BYTES
            ));
        }

        let timeout_ms = match req.timeout_ms {
            Some(ms) if (MIN_HTTP_TIMEOUT_MS..=MAX_HTTP_TIMEOUT_MS).contains(&ms) => ms,
            Some(_) => {
                return Err(format!(
                    "HTTP timeoutMs must be between {MIN_HTTP_TIMEOUT_MS} and {MAX_HTTP_TIMEOUT_MS}"
                ));
            }
            None => DEFAULT_HTTP_TIMEOUT_MS,
        };
        let max_redirects = match req.max_redirects {
            Some(n) if n <= MAX_HTTP_REDIRECTS => n,
            Some(_) => {
                return Err(format!(
                    "HTTP maxRedirects must be between 0 and {MAX_HTTP_REDIRECTS}"
                ));
            }
            None => DEFAULT_MAX_REDIRECTS,
        };

        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);

        let cancel = Arc::new(AtomicBool::new(false));
        let global_cancel = Arc::clone(&self.global_cancel);
        let worker_cancel = Arc::clone(&cancel);
        let tx = self.tx.clone();
        let loopback_only = self.loopback_only;
        let headers = req.headers;
        let body = req.body;
        let timeout = Duration::from_millis(timeout_ms);

        thread::Builder::new()
            .name("me-net-http".into())
            .spawn(move || {
                let response = execute_request(
                    id,
                    parsed,
                    method,
                    headers,
                    body,
                    timeout,
                    max_redirects,
                    loopback_only,
                    &worker_cancel,
                    &global_cancel,
                );
                let _ = tx.try_send(response);
            })
            .map_err(|err| format!("Failed to spawn HTTP worker thread: {err}"))?;

        self.active.insert(id, cancel);
        Ok(id)
    }

    pub(crate) fn poll_one(&mut self, id: u64) -> Option<HttpResponse> {
        self.drain_channel();
        let pos = self.completed.iter().position(|resp| resp.id == id)?;
        self.completed.remove(pos)
    }

    pub(crate) fn poll_all(&mut self) -> Vec<HttpResponse> {
        self.drain_channel();
        let count = self.completed.len().min(MAX_POLL_BATCH);
        self.completed.drain(..count).collect()
    }

    pub(crate) fn cancel(&mut self, id: u64) -> bool {
        self.drain_channel();
        let Some(flag) = self.active.remove(&id) else {
            return false;
        };
        flag.store(true, Ordering::Release);
        if self.completed.len() >= MAX_COMPLETED_BUFFER {
            self.completed.pop_front();
        }
        self.completed
            .push_back(HttpResponse::failure(id, "HTTP request was cancelled".into(), true));
        true
    }

    pub(crate) fn active_count(&mut self) -> usize {
        self.drain_channel();
        self.active.len()
    }

    fn drain_channel(&mut self) {
        loop {
            match self.rx.try_recv() {
                Ok(resp) => {
                    // Ignore delayed responses for requests already cancelled and evicted.
                    if self.active.remove(&resp.id).is_none() {
                        continue;
                    }
                    if self.completed.len() >= MAX_COMPLETED_BUFFER {
                        self.completed.pop_front();
                    }
                    self.completed.push_back(resp);
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
    }
}

impl Drop for HttpClient {
    fn drop(&mut self) {
        self.global_cancel.store(true, Ordering::Release);
        for flag in self.active.values() {
            flag.store(true, Ordering::Release);
        }
    }
}

fn normalize_method(raw: &str) -> Result<String, String> {
    let upper = raw.trim().to_ascii_uppercase();
    match upper.as_str() {
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" => Ok(upper),
        _ => Err(format!("Unsupported HTTP method: {raw}")),
    }
}

fn parse_method(method: &str) -> Result<Method, String> {
    match method {
        "GET" => Ok(Method::GET),
        "POST" => Ok(Method::POST),
        "PUT" => Ok(Method::PUT),
        "PATCH" => Ok(Method::PATCH),
        "DELETE" => Ok(Method::DELETE),
        "HEAD" => Ok(Method::HEAD),
        _ => Err(format!("Unsupported HTTP method: {method}")),
    }
}

fn is_cancelled(cancel: &AtomicBool, global: &AtomicBool) -> bool {
    cancel.load(Ordering::Acquire) || global.load(Ordering::Acquire)
}

fn shared_agent(loopback_only: bool) -> &'static ureq::Agent {
    static NORMAL: OnceLock<ureq::Agent> = OnceLock::new();
    static LOOPBACK: OnceLock<ureq::Agent> = OnceLock::new();
    let slot = if loopback_only { &LOOPBACK } else { &NORMAL };
    slot.get_or_init(|| {
        let mut builder = ureq::Agent::config_builder()
            .https_only(false)
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .max_response_header_size(32 * 1024);
        if loopback_only {
            // Prevent pooled sockets from bypassing per-hop DNS rebinding checks.
            builder = builder.max_idle_connections(0);
        }
        ureq::Agent::new_with_config(builder.build())
    })
}

#[allow(clippy::too_many_arguments)]
fn execute_request(
    id: u64,
    mut current_url: ParsedUrl,
    mut method: String,
    mut headers: Vec<(String, String)>,
    mut body: Option<Vec<u8>>,
    timeout: Duration,
    max_redirects: u32,
    loopback_only: bool,
    cancel: &AtomicBool,
    global_cancel: &AtomicBool,
) -> HttpResponse {
    let deadline = Instant::now() + timeout;
    let agent = shared_agent(loopback_only);

    for redirects in 0..=max_redirects {
        if is_cancelled(cancel, global_cancel) {
            return HttpResponse::failure(id, "HTTP request was cancelled".into(), true);
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) else {
            return HttpResponse::failure(id, "HTTP request timed out".into(), false);
        };

        if loopback_only
            && let Err(err) = super::resolve_checked_addrs(&current_url, true)
        {
            return HttpResponse::failure(id, err, false);
        }

        let parsed_method = match parse_method(&method) {
            Ok(m) => m,
            Err(err) => return HttpResponse::failure(id, err, false),
        };
        let mut builder = Request::builder()
            .method(parsed_method)
            .uri(current_url.to_url_string());
        for (name, value) in &headers {
            builder = builder.header(name.as_str(), value.as_str());
        }

        let result = match body.as_deref() {
            Some(bytes) => match builder.body(bytes) {
                Ok(req) => {
                    let req = agent
                        .configure_request(req)
                        .timeout_global(Some(remaining))
                        .timeout_per_call(Some(remaining))
                        .timeout_connect(Some(remaining.min(Duration::from_secs(3))))
                        .timeout_recv_response(Some(remaining))
                        .timeout_recv_body(Some(remaining))
                        .build();
                    agent.run(req)
                }
                Err(err) => return HttpResponse::failure(id, format!("Invalid HTTP request: {err}"), false),
            },
            None => match builder.body(()) {
                Ok(req) => {
                    let req = agent
                        .configure_request(req)
                        .timeout_global(Some(remaining))
                        .timeout_per_call(Some(remaining))
                        .timeout_connect(Some(remaining.min(Duration::from_secs(3))))
                        .timeout_recv_response(Some(remaining))
                        .timeout_recv_body(Some(remaining))
                        .build();
                    agent.run(req)
                }
                Err(err) => return HttpResponse::failure(id, format!("Invalid HTTP request: {err}"), false),
            },
        };

        if is_cancelled(cancel, global_cancel) {
            return HttpResponse::failure(id, "HTTP request was cancelled".into(), true);
        }

        let mut response = match result {
            Ok(resp) => resp,
            Err(ureq::Error::Timeout(_)) => {
                return HttpResponse::failure(id, "HTTP request timed out".into(), false);
            }
            Err(err) => {
                return HttpResponse::failure(id, format!("HTTP request failed: {err}"), false);
            }
        };

        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if redirects == max_redirects {
                return HttpResponse::failure(id, "Too many HTTP redirects".into(), false);
            }
            let Some(location) = response
                .headers()
                .get(header::LOCATION)
                .and_then(|v| v.to_str().ok())
            else {
                return HttpResponse::failure(id, "Redirect response missing Location header".into(), false);
            };
            let next_raw = match resolve_redirect_url(&current_url, location) {
                Ok(url) => url,
                Err(err) => return HttpResponse::failure(id, err, false),
            };
            let next_url = match ParsedUrl::parse(&next_raw, &["http", "https"], false) {
                Ok(url) => url,
                Err(err) => return HttpResponse::failure(id, format!("Invalid redirect target: {err}"), false),
            };
            if let Err(err) = next_url.check_loopback(loopback_only) {
                return HttpResponse::failure(id, err, false);
            }
            if next_url.origin_key() != current_url.origin_key() {
                headers.retain(|(name, _)| {
                    !matches!(
                        name.to_ascii_lowercase().as_str(),
                        "authorization" | "proxy-authorization" | "cookie" | "host"
                    )
                });
            }
            if status == 303 || (matches!(status, 301 | 302) && method == "POST") {
                method = "GET".into();
                body = None;
                headers.retain(|(name, _)| {
                    !name.eq_ignore_ascii_case("content-length")
                        && !name.eq_ignore_ascii_case("content-type")
                });
            }
            current_url = next_url;
            continue;
        }

        let status_text = response
            .status()
            .canonical_reason()
            .unwrap_or("")
            .to_owned();
        let resp_headers: Vec<(String, String)> = response
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                let text = value.to_str().ok()?;
                Some((name.as_str().to_owned(), text.to_owned()))
            })
            .collect();

        let body_text = if method == "HEAD" || matches!(status, 204 | 304) || (100..200).contains(&status) {
            String::new()
        } else {
            match read_response_body(&mut response, deadline, cancel, global_cancel) {
                Ok(text) => text,
                Err((err, cancelled)) => return HttpResponse::failure(id, err, cancelled),
            }
        };

        return HttpResponse {
            id,
            ok: (200..300).contains(&status),
            status,
            status_text,
            headers: resp_headers,
            body: body_text,
            error: None,
            cancelled: false,
        };
    }

    HttpResponse::failure(id, "Too many HTTP redirects".into(), false)
}

fn read_response_body(
    response: &mut ureq::http::Response<ureq::Body>,
    deadline: Instant,
    cancel: &AtomicBool,
    global_cancel: &AtomicBool,
) -> Result<String, (String, bool)> {
    let mut reader = response
        .body_mut()
        .as_reader()
        .take((MAX_HTTP_RESPONSE_BYTES + 1) as u64);
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 8192];

    loop {
        if is_cancelled(cancel, global_cancel) {
            return Err(("HTTP request was cancelled".into(), true));
        }
        if Instant::now() >= deadline {
            return Err(("HTTP request timed out".into(), false));
        }
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                bytes.extend_from_slice(&chunk[..n]);
                if bytes.len() > MAX_HTTP_RESPONSE_BYTES {
                    return Err((
                        format!("HTTP response body exceeds {MAX_HTTP_RESPONSE_BYTES} bytes limit"),
                        false,
                    ));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) if err.kind() == std::io::ErrorKind::TimedOut => {
                return Err(("HTTP request timed out".into(), false));
            }
            Err(err) => {
                return Err((format!("Failed to read HTTP response body: {err}"), false));
            }
        }
    }

    String::from_utf8(bytes)
        .map_err(|_| ("HTTP response body is not valid UTF-8".into(), false))
}
