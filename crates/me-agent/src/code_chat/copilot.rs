//! One explicit request per GitHub Copilot SDK process. No project working directory,
//! editor control channel, inherited API tokens or source code on the command line.
use super::{Completion, MAX_REPLY_BYTES, MAX_REQUEST_BYTES, Request, TIMEOUT_ERROR};
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, Ordering}, mpsc};
use std::time::{Duration, Instant};

const SETUP: &str = "Install Node.js and run npm ci in tools/copilot, or open VS Code Chat.";
const AUTH: &str = "Sign in with Copilot CLI or GitHub CLI, then select GitHub Copilot again.";
const FAILED: &str = "GitHub Copilot could not complete the request. Check the connection and try again.";
const INVALID: &str = "The Copilot bridge returned an invalid response.";
const LARGE: &str = "The Copilot response exceeded the size limit.";
const CANCELLED: &str = "GitHub Copilot request stopped.";
const TIMEOUT: Duration = Duration::from_secs(120);
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Model { pub id: String, pub name: String }

fn label(s: &str) -> bool { !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control) }

pub fn models() -> Result<Request> { start(json!({ "op": "models" }), true) }

pub fn chat(model: &str, messages: Vec<(String, String)>) -> Result<Request> {
    if !label(model) { return Err("Select a GitHub Copilot model first.".into()); }
    if messages.last().is_none_or(|(role, text)| role != "user" || text.trim().is_empty()) {
        return Err("Add a message before sending.".into());
    }
    if messages.len() > 128 || messages.iter().any(|(_, text)| text.trim().is_empty()) ||
        messages.iter().find(|(role, _)| role != "system").is_none_or(|(role, _)| role != "user") {
        return Err("Invalid Copilot chat history.".into());
    }
    let mut payload = Vec::with_capacity(messages.len());
    for (role, content) in messages {
        if !matches!(role.as_str(), "user" | "assistant") && !(role == "system" && payload.is_empty()) {
            return Err("Unsupported message role.".into());
        }
        payload.push(json!({ "role": role, "content": content }));
    }
    start(json!({ "op": "chat", "model": model, "messages": payload }), false)
}

fn start(body: Value, listing: bool) -> Result<Request> {
    let mut payload = serde_json::to_vec(&body).map_err(|_| INVALID)?;
    if payload.len() > MAX_REQUEST_BYTES { return Err("Shorten the conversation or attach less code.".into()); }
    payload.push(b'\n');
    let deadline = Instant::now() + if listing { Duration::from_secs(30) } else { TIMEOUT };
    let (send, receive) = mpsc::channel();
    let cancelled = Arc::new(AtomicBool::new(false));
    let deltas = Arc::new(Mutex::new(String::new()));
    let pending = deltas.clone();
    let stop = cancelled.clone();
    std::thread::Builder::new().name("me-copilot-sdk".into()).spawn(move || {
        let response = launch(payload, listing, pending, &stop, deadline);
        if !stop.load(Ordering::Relaxed) { let _ = send.send(response); }
    }).map_err(|_| SETUP)?;
    Ok(Request { receive: Some(receive), cancelled, deadline, deltas: Some(deltas), partial: String::new() })
}

fn bridge() -> Result<PathBuf> {
    // Installation overrides are process settings, never values from a game or its project file.
    if let Some(dir) = std::env::var_os("ME_COPILOT_SDK_DIR") {
        let file = PathBuf::from(dir).join("bridge.mjs");
        return (file.is_absolute() && file.is_file()).then_some(file).ok_or_else(|| SETUP.into());
    }
    let exe = std::env::current_exe().and_then(|p| p.canonicalize()).map_err(|_| SETUP)?;
    let bin = exe.parent().ok_or(SETUP)?;
    let installed = bin.join("tools/copilot/bridge.mjs");
    if installed.is_file() { return Ok(installed); }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    if let Ok(root) = repo.canonicalize() && exe.starts_with(root.join("target")) {
        let script = root.join("tools/copilot/bridge.mjs");
        if script.is_file() { return Ok(script); }
    }
    Err(SETUP.into())
}

fn node() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("ME_COPILOT_NODE") {
        let path = PathBuf::from(path);
        return (path.is_absolute() && path.is_file()).then_some(path).ok_or_else(|| SETUP.into());
    }
    let cwd = std::env::current_dir().and_then(|dir| dir.canonicalize()).ok();
    let binary = if cfg!(windows) { "node.exe" } else { "node" };
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).filter(|p| p.is_absolute())
        .filter_map(|dir| dir.canonicalize().ok()).filter(|dir| Some(dir) != cwd.as_ref())
        .map(|dir| dir.join(binary)).find(|path| path.is_file()).ok_or_else(|| SETUP.into())
}

fn launch(payload: Vec<u8>, listing: bool, pending: Arc<Mutex<String>>, stop: &AtomicBool, deadline: Instant) -> Result<Completion> {
    static ID: AtomicU64 = AtomicU64::new(0);
    let mut cmd = Command::new(node()?);
    cmd.arg(bridge()?).env_clear();
    for key in ["HOME", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA", "ProgramFiles", "COPILOT_HOME", "GH_CONFIG_DIR", "PATHEXT", "SYSTEMDRIVE", "ComSpec",
                "SystemRoot", "WINDIR", "TEMP", "TMP", "TMPDIR", "LANG", "XDG_CONFIG_HOME", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"] {
        if let Some(value) = std::env::var_os(key) { cmd.env(key, value); }
    }
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let absolute = std::env::split_paths(&paths).filter(|path| path.is_absolute());
    cmd.env("PATH", std::env::join_paths(absolute).map_err(|_| SETUP)?).env("COPILOT_TELEMETRY_DISABLED", "true");
    let work = std::env::temp_dir().join(format!("megine-chat-{}-{}", std::process::id(), ID.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir(&work).map_err(|_| "Could not prepare a temporary Copilot working directory.")?;
    cmd.current_dir(&work);
    let reply = exchange(cmd, payload, listing, pending, stop, deadline);
    let _ = std::fs::remove_dir(work);
    reply
}

enum Event { Ready(ChildStdin), Finished(Result<Completion>) }

// Keep supervision off the UI thread and independent of a stalled pipe. EOF asks
// the bridge to abort the active session before we stop an unresponsive child.
fn exchange(mut cmd: Command, payload: Vec<u8>, listing: bool, pending: Arc<Mutex<String>>, stop: &AtomicBool, deadline: Instant) -> Result<Completion> {
    if stop.load(Ordering::Relaxed) { return Err(CANCELLED.into()); }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| SETUP)?;
    let mut input = child.stdin.take().expect("piped stdin");
    let output = child.stdout.take().expect("piped stdout");
    let (send, receive) = mpsc::channel();
    let io = std::thread::Builder::new().name("me-copilot-pipe".into()).spawn(move || {
        if input.write_all(&payload).is_err() || send.send(Event::Ready(input)).is_err() { return; }
        let _ = send.send(Event::Finished(decode(output, listing, &pending)));
    });
    let mut keep_open = None;
    let reply = loop {
        if stop.load(Ordering::Relaxed) { break Err(CANCELLED.into()); }
        if Instant::now() >= deadline { break Err(TIMEOUT_ERROR.into()); }
        match receive.recv_timeout(Duration::from_millis(25)) {
            Ok(Event::Ready(input)) => keep_open = Some(input),
            Ok(Event::Finished(result)) => break result,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break Err(FAILED.into()),
        }
    };
    drop(receive);
    drop(keep_open);
    let grace = Instant::now() + Duration::from_secs(5);
    while matches!(child.try_wait(), Ok(None)) && Instant::now() < grace { std::thread::sleep(Duration::from_millis(20)); }
    if !matches!(child.try_wait(), Ok(Some(_))) { let _ = child.kill(); }
    let _ = child.wait();
    if let Ok(handle) = io && handle.is_finished() { let _ = handle.join(); }
    reply
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Frame {
    Delta { text: String },
    Text { text: String },
    Models { models: Vec<Model> },
    Error { code: String },
}

fn decode(output: impl Read, listing: bool, pending: &Mutex<String>) -> Result<Completion> {
    // Allow JSON escaping, incremental chunks and one complete final answer.
    const WIRE_LIMIT: usize = 16 * MAX_REPLY_BYTES;
    let mut reader = BufReader::new(output.take(WIRE_LIMIT as u64 + 1));
    let mut frame = Vec::new();
    let mut streamed = 0;
    let mut total = 0;
    loop {
        frame.clear();
        let len = reader.read_until(b'\n', &mut frame).map_err(|_| FAILED)?;
        if len == 0 { return Err(FAILED.into()); }
        total += len;
        if total > WIRE_LIMIT { return Err(LARGE.into()); }
        if frame.last() != Some(&b'\n') { return Err(INVALID.into()); }
        match serde_json::from_slice::<Frame>(&frame).map_err(|_| INVALID)? {
            Frame::Delta { text } if !listing => {
                streamed += text.len();
                if streamed > MAX_REPLY_BYTES { return Err(LARGE.into()); }
                pending.lock().map_err(|_| FAILED)?.push_str(&text);
            }
            Frame::Text { text } if !listing && !text.trim().is_empty() => {
                if text.len() > MAX_REPLY_BYTES { return Err(LARGE.into()); }
                return Ok(Completion::Text(text));
            }
            Frame::Models { models } if listing => {
                if models.is_empty() { return Err("No GitHub Copilot models are available for this account.".into()); }
                let mut ids = std::collections::HashSet::new();
                if models.len() > 512 || models.iter().any(|m| !label(&m.id) || !label(&m.name) || !ids.insert(&m.id)) {
                    return Err(INVALID.into());
                }
                return Ok(Completion::Models(models));
            }
            Frame::Error { code } => return Err(match code.as_str() {
                "auth" => AUTH,
                "setup" => SETUP,
                "timeout" => TIMEOUT_ERROR,
                "model" => "Select GitHub Copilot again to refresh the model list.",
                "blocked" => "Copilot could not start without extra tools or instructions. No prompt was sent.",
                _ => FAILED,
            }.into()),
            _ => return Err(INVALID.into()),
        }
    }
}

#[cfg(test)]
mod tests;
