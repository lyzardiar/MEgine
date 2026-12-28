//! Asynchronous chat completions for the editor's explicitly configured endpoint.

use serde_json::{Value, json};
use std::io::Read;
use std::net::IpAddr;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc};
use std::time::{Duration, Instant};
use ureq::http::{HeaderValue, Uri, header};

const TIMEOUT: Duration = Duration::from_secs(45);
const TIMEOUT_ERROR: &str = "The model request timed out.";
const MAX_REQUEST_BYTES: usize = 256 * 1024;
const MAX_REPLY_BYTES: usize = 1024 * 1024;

pub struct Config {
    endpoint: Uri,
    model: String,
    auth: Option<HeaderValue>,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let base = std::env::var("ME_COPILOT_BASE_URL").map_err(|_| "Set ME_COPILOT_BASE_URL to the model API base URL.")?;
        let model = std::env::var("ME_COPILOT_MODEL").map_err(|_| "Set ME_COPILOT_MODEL to the requested model ID.")?;
        let mut config = Self::new(&base, &model)?;
        config.auth = match std::env::var("ME_COPILOT_API_KEY") {
            Ok(key) if !key.trim().is_empty() => {
                let mut value = HeaderValue::from_str(&format!("Bearer {}", key.trim())).map_err(|_| "ME_COPILOT_API_KEY cannot be used as an HTTP credential.")?;
                value.set_sensitive(true);
                Some(value)
            }
            Ok(_) | Err(std::env::VarError::NotPresent) => None,
            Err(std::env::VarError::NotUnicode(_)) => return Err("ME_COPILOT_API_KEY cannot be used as an HTTP credential.".into()),
        };
        Ok(config)
    }

    /// An explicit endpoint never inherits credentials from the host environment.
    pub fn new(base: &str, model: &str) -> Result<Self, String> {
        let base = base.trim();
        let model = model.trim();
        if model.is_empty() || model.len() > 256 || model.chars().any(char::is_control) {
            return Err("ME_COPILOT_MODEL must be a valid model ID.".into());
        }
        const INVALID_URL: &str = "ME_COPILOT_BASE_URL must be an absolute HTTP or HTTPS API base URL without credentials, a query or a fragment.";
        if base.len() > 2048 || base.contains(['?', '#']) { return Err(INVALID_URL.into()); }
        let uri: Uri = base.parse().map_err(|_| INVALID_URL)?;
        let authority = uri.authority().filter(|a| !a.as_str().contains('@')).ok_or(INVALID_URL)?;
        let host = authority.host().trim_matches(['[', ']']);
        if host.is_empty() || (authority.as_str() != authority.host() && authority.port_u16().is_none_or(|port| port == 0)) { return Err(INVALID_URL.into()); }
        let base = match uri.scheme_str() {
            Some("https") => base.to_owned(),
            Some("http") if host.eq_ignore_ascii_case("localhost") => format!("http://127.0.0.1{}{}", &authority.as_str()[host.len()..], uri.path()),
            Some("http") if host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()) => base.to_owned(),
            Some("http") => return Err("The model API requires HTTPS outside loopback.".into()),
            _ => return Err(INVALID_URL.into()),
        };
        let endpoint = format!("{}/chat/completions", base.trim_end_matches('/')).parse().map_err(|_| INVALID_URL)?;
        Ok(Self { endpoint, model: model.into(), auth: None })
    }

    pub fn label(&self) -> String { format!("{} · {}", self.model, self.endpoint.authority().expect("configured endpoint has a host")) }

    pub fn start(&self, messages: Vec<(String, String)>) -> Result<Request, String> {
        self.start_request(messages, self.auth.clone())
    }

    fn start_request(&self, messages: Vec<(String, String)>, auth: Option<HeaderValue>) -> Result<Request, String> {
        const TOO_LARGE: &str = "The conversation exceeds the model request size limit.";
        if messages.is_empty() { return Err("Add a message before starting a model request.".into()); }
        let mut remaining = MAX_REQUEST_BYTES;
        let mut payload_messages = Vec::new();
        for (role, content) in messages {
            if !matches!(role.as_str(), "system" | "user" | "assistant") { return Err("The conversation contains an unsupported message role.".into()); }
            remaining = remaining.checked_sub(role.len() + content.len() + 24).ok_or(TOO_LARGE)?;
            payload_messages.push(json!({ "role": role, "content": content }));
        }
        let payload = serde_json::to_vec(&json!({ "messages": payload_messages, "model": self.model, "stream": false })).map_err(|_| "Could not encode the model request.")?;
        if payload.len() > MAX_REQUEST_BYTES { return Err(TOO_LARGE.into()); }
        let endpoint = self.endpoint.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let (send, receive) = mpsc::channel();
        std::thread::Builder::new().name("me-copilot-http".into()).spawn(move || {
            if worker_cancelled.load(Ordering::Relaxed) { return; }
            let result = request_completion(endpoint, payload, auth, &worker_cancelled);
            if !worker_cancelled.load(Ordering::Relaxed) { let _ = send.send(result); }
        }).map_err(|_| "Could not start the model request.")?;
        Ok(Request { receive: Some(receive), cancelled, deadline: Instant::now() + TIMEOUT })
    }
}

pub struct Request {
    receive: Option<mpsc::Receiver<Result<String, String>>>,
    cancelled: Arc<AtomicBool>,
    deadline: Instant,
}

impl Request {
    pub fn poll(&mut self) -> Option<Result<String, String>> {
        let result = match self.receive.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) if Instant::now() < self.deadline => return None,
            Err(mpsc::TryRecvError::Empty) => Err(TIMEOUT_ERROR.into()),
            Err(mpsc::TryRecvError::Disconnected) => Err("The model request ended before returning a reply.".into()),
        };
        self.receive = None;
        self.cancelled.store(true, Ordering::Relaxed);
        Some(result)
    }
}

impl Drop for Request {
    fn drop(&mut self) { self.cancelled.store(true, Ordering::Relaxed); }
}

fn request_completion(endpoint: Uri, payload: Vec<u8>, auth: Option<HeaderValue>, cancelled: &AtomicBool) -> Result<String, String> {
    let config = ureq::Agent::config_builder().proxy(None).max_redirects(0).https_only(endpoint.scheme_str() == Some("https"))
        .timeout_connect(Some(Duration::from_secs(8))).timeout_global(Some(TIMEOUT)).http_status_as_error(false).build();
    let agent = ureq::Agent::new_with_config(config);
    let mut request = agent.post(endpoint).header(header::CONTENT_TYPE, "application/json").header(header::ACCEPT, "application/json");
    if let Some(auth) = auth { request = request.header(header::AUTHORIZATION, auth); }
    let mut response = request.send(payload.as_slice()).map_err(|error| match error {
        ureq::Error::Timeout(_) => TIMEOUT_ERROR,
        _ => "Could not connect to the model API or send the request.",
    })?;
    if !response.status().is_success() { return Err(format!("The model API returned HTTP {}.", response.status().as_u16())); }

    let mut reader = response.body_mut().as_reader().take((MAX_REPLY_BYTES + 1) as u64);
    let mut body = Vec::new();
    let mut buffer = [0; 8192];
    while !cancelled.load(Ordering::Relaxed) {
        let size = reader.read(&mut buffer).map_err(|_| "The model reply ended or could not be read.")?;
        if size == 0 { break; }
        body.extend_from_slice(&buffer[..size]);
    }
    if cancelled.load(Ordering::Relaxed) { return Err("The model request was cancelled.".into()); }
    if body.len() > MAX_REPLY_BYTES { return Err("The model reply exceeds the size limit.".into()); }
    let reply: Value = serde_json::from_slice(&body).map_err(|_| "The model API returned an invalid JSON reply.")?;
    reply["choices"][0]["message"]["content"].as_str().filter(|text| !text.trim().is_empty()).map(str::to_owned)
        .ok_or_else(|| "The model API returned no chat message.".into())
}

#[cfg(test)]
mod tests;
