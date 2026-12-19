use super::{launch, player::Player, transport};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

pub(super) enum Action {
    Connect {
        engine: PathBuf,
    },
    Select {
        locator: Option<Value>,
        focus: bool,
    },
    Write {
        changes: Option<Value>,
        save: bool,
    },
    History {
        method: &'static str,
        uuid: Option<String>,
    },
    Sync,
    Play {
        size: [u32; 2],
        player: Player,
    },
    Stop(Player),
    Script,
}

impl Action {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Connect { .. } => "Waiting for Creator and asset import…",
            Self::Select { .. } => "Opening selection in Creator…",
            Self::Write { save: true, .. } => "Saving in Creator…",
            Self::Write { save: false, .. } => "Applying to Creator…",
            Self::History { method: "undo", .. } => "Undoing in Creator…",
            Self::History { .. } => "Redoing in Creator…",
            Self::Sync => "Reading Creator document…",
            Self::Play { .. } => "Checking scripts and starting game…",
            Self::Stop(_) => "Stopping game…",
            Self::Script => "Opening script…",
        }
    }

    fn changes_document(&self) -> bool {
        matches!(self, Self::Write { .. } | Self::History { .. })
    }
}

pub(super) enum Reply {
    Document {
        doc: Value,
        notice: &'static str,
        refresh: bool,
        applied: Option<Value>,
    },
    Sync(Value),
    Player {
        refreshed: u64,
        reconciled: bool,
    },
    Stopped,
    Script,
}

pub(super) struct Job {
    cancel: Arc<AtomicBool>,
    pub(super) changes_document: bool,
    pub(super) receiver: mpsc::Receiver<Result<Reply, String>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

pub(super) fn spawn(
    root: PathBuf,
    path: String,
    action: Action,
    window: std::sync::Weak<winit::window::Window>,
) -> Result<Job, String> {
    let changes_document = action.changes_document();
    let (tx, receiver) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancelled = cancel.clone();
    std::thread::Builder::new()
        .name("creator-link".into())
        .spawn(move || {
            let started = Instant::now();
            let label = action.label();
            tracing::info!(target: "me_editor::creator_link", operation = label, "Creator Link started");
            let result = execute(&root, &path, action, &cancelled);
            tracing::info!(
                target: "me_editor::creator_link",
                operation = label,
                elapsed_ms = started.elapsed().as_millis() as u64,
                success = result.is_ok(),
                "Creator Link completed"
            );
            if tx.send(result).is_ok()
                && let Some(window) = window.upgrade()
            {
                window.request_redraw();
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Job {
        cancel,
        changes_document,
        receiver,
    })
}

fn connect(root: &Path, engine: &Path, cancelled: &AtomicBool) -> Result<(), String> {
    if !root.join("extensions/mengine-link/main.js").is_file() {
        return Err("Use start-creator.bat to install the project extension first.".into());
    }
    let deadline = Instant::now() + Duration::from_secs(900);
    let mut first = true;
    let mut stable: Option<(Value, Instant)> = None;
    let mut launching = false;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled.".into());
        }
        let now = Instant::now();
        let ready = match transport::request(root, "status", json!({})) {
            Ok(status) if status["assetsReady"] == true && status["document"]["ready"] == true => {
                Some(status["document"]["uuid"].clone())
            }
            Ok(_) => {
                launching = true;
                None
            }
            Err(error) if error.contains("offline") => {
                if first {
                    launch::start_creator(root, engine)?;
                    launching = true;
                }
                None
            }
            // During startup AssetDB reports ready before the scene worker has
            // restored its last tab. Only retry read-only status probes here.
            Err(error)
                if error.contains("busy")
                    || error.contains("timed out")
                    || error.contains("response unavailable")
                    || launching
                        && (error.contains("dirty state")
                            || error.contains("document identity")
                            || error.contains("not ready")) =>
            {
                launching = true;
                None
            }
            Err(error) => return Err(error),
        };
        match ready {
            Some(_) if !launching => return Ok(()),
            Some(uuid) => {
                let interval = if uuid.is_null() {
                    Duration::from_secs(7)
                } else {
                    Duration::from_millis(1800)
                };
                match &stable {
                    Some((id, since)) if id == &uuid => {
                        if since.elapsed() >= interval {
                            return Ok(());
                        }
                    }
                    _ => stable = Some((uuid, now)),
                }
            }
            None => stable = None,
        }
        first = false;
        if Instant::now() >= deadline {
            return Err("Check the project and extension in Creator, then reconnect.".into());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

// A status probe can briefly own Creator's single request slot while a
// game closes. Retry only a definite rejection, never an ambiguous timeout.
fn notify_stopped(
    mut request: impl FnMut() -> Result<Value, String>,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(4);
    let busy = "Creator Link is busy.";
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled.".into());
        }
        match request() {
            Ok(reply) if reply["state"] == "idle" => return Ok(()),
            Ok(_) => return Err("Window closed. Creator did not confirm Stop.".into()),
            Err(e) if e.starts_with(busy) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(format!("Window closed. Could not confirm Stop: {e}")),
        }
    }
}

fn execute(
    root: &Path,
    path: &str,
    action: Action,
    cancelled: &AtomicBool,
) -> Result<Reply, String> {
    let request = |method, params| transport::request(root, method, params);
    let command = |method| request(method, json!({"path":path}));
    let doc = |value, notice, refresh| Reply::Document {
        doc: value,
        notice,
        refresh,
        applied: None,
    };
    let inspect = |node: Value| request("inspect", json!({"path":path,"node":node}));
    match action {
        Action::Connect { engine } => {
            connect(root, &engine, cancelled)?;
            if cancelled.load(Ordering::Acquire) {
                return Err("Cancelled.".into());
            }
            Ok(doc(command("open")?, "Connected", false))
        }
        Action::Select { locator, focus } => {
            let opened = request("open", json!({"path":path,"focus":focus}))?;
            if let Some(node) = locator {
                if cancelled.load(Ordering::Acquire) {
                    return Err("Cancelled.".into());
                }
                Ok(doc(inspect(node)?, "Editing live node", false))
            } else {
                Ok(doc(opened, "Open in Creator", false))
            }
        }
        Action::Write { changes, save } => {
            let applied = changes.map(|params| request("apply", params)).transpose()?;
            if save {
                // The first operation can succeed even when the subsequent save is
                // rejected. Return its live form and never repeat a write on retry.
                match command("save") {
                    Ok(saved) => Ok(Reply::Document {
                        doc: saved,
                        notice: "Saved",
                        refresh: true,
                        applied,
                    }),
                    Err(error) => match applied {
                        Some(mut value) => {
                            value["saveError"] = json!(error);
                            Ok(doc(value, "Applied", false))
                        }
                        None => Err(error),
                    },
                }
            } else {
                Ok(doc(
                    applied.ok_or("No fields changed.")?,
                    "Applied · Save to update the file",
                    false,
                ))
            }
        }
        Action::History { method, uuid } => {
            let state = command(method)?;
            let selected = uuid.and_then(|id| inspect(json!({"uuid":id})).ok());
            Ok(doc(
                selected.unwrap_or(state),
                if method == "undo" {
                    "Undo in Creator"
                } else {
                    "Redo in Creator"
                },
                false,
            ))
        }
        Action::Sync => {
            let document = request("sync", json!({}))?;
            if document["ready"] != true {
                return Err("Creator is still importing or switching documents.".into());
            }
            Ok(Reply::Sync(document))
        }
        Action::Play { size, player } => {
            let game = command("play")?;
            if cancelled.load(Ordering::Acquire) {
                return Err("Cancelled.".into());
            }
            let url = game["url"].as_str().ok_or("Missing Creator game URL.")?;
            if let Err(e) = player.play(url, root, size, cancelled) {
                if !player.running() {
                    let _ = request("stop", json!({}));
                }
                return Err(e);
            }
            Ok(Reply::Player {
                refreshed: game["scripts"]["refreshed"].as_u64().unwrap_or(0),
                reconciled: game["scripts"]["reconciled"] == true,
            })
        }
        Action::Stop(player) => {
            // This local close also works if the user has already closed Creator.
            player.stop()?;
            notify_stopped(|| request("stop", json!({})), cancelled)?;
            Ok(Reply::Stopped)
        }
        Action::Script => {
            command("editScript")?;
            Ok(Reply::Script)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_probe_cannot_swallow_the_stop_notification() {
        let cancelled = AtomicBool::new(false);
        let mut attempts = 0;
        notify_stopped(
            || {
                attempts += 1;
                if attempts == 1 {
                    Err("Creator Link is busy. Wait for the previous operation.".into())
                } else {
                    Ok(json!({"state":"idle"}))
                }
            },
            &cancelled,
        )
        .unwrap();
        assert_eq!(attempts, 2);
    }

    #[test]
    fn stop_distinguishes_cancellation_ambiguous_delivery_and_unexpected_status() {
        let cancelled = AtomicBool::new(false);
        for reply in [
            Err("Creator Link timed out.".to_string()),
            Err("Creator Link is offline.".to_string()),
            Ok(json!({"state":"ready"})),
        ] {
            let mut calls = 0;
            let error = notify_stopped(
                || {
                    calls += 1;
                    reply.clone()
                },
                &cancelled,
            )
            .unwrap_err();
            assert!(error.contains("Window closed"));
            assert_eq!(calls, 1);
        }
        cancelled.store(true, Ordering::Release);
        assert!(notify_stopped(|| panic!("must not send"), &cancelled).is_err());
    }
}
