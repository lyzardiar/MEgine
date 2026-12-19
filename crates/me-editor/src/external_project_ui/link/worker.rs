use super::{launch, transport};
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
    Play,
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
            Self::Play => "Preparing game…",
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
    Player,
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
            let result = execute(&root, &path, action, &cancelled);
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
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err("Cancelled.".into());
        }
        match transport::request(root, "status", json!({})) {
            Ok(status) => {
                if status["assetsReady"] == true && status["document"]["ready"] == true {
                    return Ok(());
                }
            }
            Err(error) if error.contains("offline") => {
                if first {
                    launch::start_creator(root, engine)?;
                }
            }
            Err(error) if error.contains("busy") || error.contains("timed out") => {}
            Err(error) => return Err(error),
        }
        first = false;
        if Instant::now() >= deadline {
            return Err("Check the project and extension in Creator, then reconnect.".into());
        }
        std::thread::sleep(Duration::from_millis(650));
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
        Action::Select { locator } => {
            let opened = command("open")?;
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
            let state = request("status", json!({}))?;
            if state["assetsReady"] != true || state["document"]["ready"] != true {
                return Err("Creator is still importing or switching documents.".into());
            }
            Ok(Reply::Sync(state["document"].clone()))
        }
        Action::Play => {
            let game = command("play")?;
            if cancelled.load(Ordering::Acquire) {
                return Err("Cancelled.".into());
            }
            let url = game["url"].as_str().ok_or("Missing Creator game URL.")?;
            launch::open_local_game(url, root)?;
            Ok(Reply::Player)
        }
        Action::Script => {
            command("editScript")?;
            Ok(Reply::Script)
        }
    }
}
