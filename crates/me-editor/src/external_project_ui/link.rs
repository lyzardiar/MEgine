//! Explicit opt-in only. Native Creator owns every write, undo record and script launch.
mod commands;
mod fields;
mod form;
mod launch;
pub(super) mod movement;
mod player;
mod sync;
#[cfg(test)]
mod tests;
mod transport;
mod worker;

use super::{Selection, State};
use crate::external_projects::cocos::{Node, Scene};
use form::{Caret, Form};
use serde_json::Value;
use std::path::PathBuf;
use worker::{Action, Job, Reply};

pub(super) struct Link {
    root: PathBuf,
    engine: PathBuf,
    pub(super) entry: String,
    pub(super) status: String,
    pub(super) error: bool,
    pub(super) connected: bool,
    pub(super) editing: bool,
    pub(super) remote_dirty: bool,
    pub(super) form: Option<Form>,
    pub(super) caret: Caret,
    player: player::Player,
    job: Option<Job>,
    pub(super) window: std::sync::Weak<winit::window::Window>,
    start: bool,
    startup: Option<Startup>,
    open_path: Option<String>,
    reload: Option<String>,
    pending_selection: Option<(Vec<usize>, Form)>,
}

// Chromium window sizes use logical pixels. Reserve space for the OS frame,
// taskbar and Creator debug tools so portrait games fit without a resize.
fn player_size(design: Option<[f32; 2]>, monitor: Option<[f32; 2]>) -> [u32; 2] {
    let [w, h] = design
        .filter(|d| d.iter().all(|v| v.is_finite() && *v > 0.))
        .unwrap_or([960., 540.]);
    let [mw, mh] = monitor.unwrap_or([1366., 768.]);
    let available_w = (mw - 72.).clamp(280., 1840.);
    let available_h = (mh - 174.).clamp(220., 1334.);
    let scale = (available_w / w).min(available_h / h).min(1.);
    [
        (w * scale).clamp(280., available_w).round() as u32 + 16,
        (h * scale).clamp(220., available_h).round() as u32 + 89,
    ]
}

// Retain the original requested document throughout the initial connection and
// layout import. CLI auto-play and explicit Play share a single request.
struct Startup {
    document: String,
    play: bool,
}

// Consume the startup session once, even on failure. A reconnect or
// switching to another document later must never start an old game request.
fn take_startup_play(
    pending: &mut Option<Startup>,
    selected: Option<&str>,
    opened: Option<&str>,
    dirty: bool,
) -> Result<bool, &'static str> {
    let Some(startup) = pending.take().filter(|startup| startup.play) else {
        return Ok(false);
    };
    if dirty {
        return Err("Save changes before running the game.");
    }
    if selected != Some(startup.document.as_str()) || selected != opened {
        return Err("Startup document changed. Press Play when ready.");
    }
    Ok(true)
}

fn node_indices(value: &Value) -> Option<Vec<usize>> {
    let parts = value.as_array().filter(|v| v.len() <= 512)?;
    parts
        .iter()
        .map(|v| usize::try_from(v.as_u64()?).ok())
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
enum NodeIdentity<'a> {
    SerializedId(&'a str),
    PrefabFileId(&'a str),
}

fn prefab_file_id(scene: &Scene, index: usize) -> Option<&str> {
    let node = scene.objects.get(index)?;
    let info_index = usize::try_from(node["_prefab"]["__id__"].as_u64()?).ok()?;
    let info = scene.objects.get(info_index)?;
    if info["__type__"] != "cc.PrefabInfo" || info["instance"].get("__id__").is_some() {
        return None;
    }
    info["fileId"].as_str().filter(|id| !id.is_empty())
}

fn node_identity<'a>(scene: &'a Scene, node: &Node) -> Option<NodeIdentity<'a>> {
    // The effective hierarchy may contain expanded prefab objects whose IDs
    // belong to a template rather than this native document. Only validate
    // identities which still originate from the serialized hierarchy.
    let serialized = scene.serialized.as_deref().unwrap_or(scene);
    let raw = serialized.node(node.object_index)?;
    if scene.path.ends_with(".scene") {
        if raw.stable_id && node.stable_id && raw.serialized_id == node.serialized_id {
            return Some(NodeIdentity::SerializedId(raw.serialized_id.as_deref()?));
        }
    } else if scene.path.ends_with(".prefab") {
        let file_id = prefab_file_id(serialized, raw.object_index)?;
        if prefab_file_id(scene, node.object_index) == Some(file_id)
            && scene
                .nodes
                .iter()
                .filter(|node| prefab_file_id(scene, node.object_index) == Some(file_id))
                .take(2)
                .count()
                == 1
        {
            return Some(NodeIdentity::PrefabFileId(file_id));
        }
    }
    None
}

impl Link {
    pub(super) fn startup_document(&self) -> Option<&str> {
        self.startup.as_ref().map(|value| value.document.as_str())
    }
    pub(super) fn startup_play_available(&self) -> bool {
        self.startup.is_some()
    }
    pub(super) fn play_queued(&self) -> bool {
        self.startup.as_ref().is_some_and(|startup| startup.play)
    }
    pub(super) fn game_running(&self) -> bool {
        self.player.running()
    }
    pub(super) fn committing(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.changes_document)
    }
    pub(super) fn dirty(&self) -> bool {
        self.form.as_ref().is_some_and(Form::dirty)
    }
    fn message(&mut self, error: bool, s: impl Into<String>) {
        if error {
            self.startup = None;
        }
        self.status = s.into();
        self.error = error;
    }
    fn start(&mut self, path: String, action: Action) {
        if self.job.is_some() {
            return;
        }
        self.message(false, action.label());
        match worker::spawn(self.root.clone(), path, action, self.window.clone()) {
            Ok(job) => self.job = Some(job),
            Err(e) => self.message(true, e),
        }
    }
    fn set_document(&mut self, doc: &Value) -> Result<String, String> {
        let path = doc["path"]
            .as_str()
            .filter(|p| {
                p.starts_with("assets/")
                    && (p.ends_with(".scene") || p.ends_with(".prefab"))
                    && !p.contains(['\\', ':'])
                    && p.split('/').all(|c| !matches!(c, "" | "." | ".."))
            })
            .ok_or("Open a saved scene or prefab in Creator.")?
            .to_owned();
        self.remote_dirty = doc["dirty"] == true;
        if self.open_path.as_ref() != Some(&path) {
            self.form = None;
        }
        self.open_path = Some(path.clone());
        self.connected = true;
        Ok(path)
    }
    fn accept(&mut self, reply: Reply) -> Result<Option<String>, String> {
        match reply {
            Reply::Document {
                doc,
                notice,
                refresh,
                applied,
            } => {
                let path = self.set_document(&doc)?;
                let inspected = applied.as_ref().unwrap_or(&doc);
                if inspected.get("node").is_some() {
                    self.form = Some(Form::from_inspection(inspected)?);
                    self.editing = true;
                } else if !refresh {
                    self.form = None;
                }
                if let Some(error) = doc["saveError"].as_str() {
                    return Err(format!("Applied but not saved. {error}"));
                }
                self.message(false, notice);
                if refresh {
                    return Ok(Some(path));
                }
            }
            Reply::Sync(document) => {
                let path = self.set_document(&document)?;
                if self.remote_dirty {
                    return Err("Save with Ctrl+S before syncing the file.".into());
                }
                self.form = None;
                self.editing = false;
                self.pending_selection = if document.get("node").is_some() {
                    let indices =
                        node_indices(&document["indices"]).ok_or("Invalid Creator node path.")?;
                    Some((indices, Form::from_inspection(&document)?))
                } else {
                    None
                };
                self.message(false, "Syncing from Creator…");
                return Ok(Some(path));
            }
            Reply::Player {
                refreshed,
                reconciled,
            } => {
                if reconciled {
                    self.message(false, "Assets refreshed · game opened in Edge");
                } else if refreshed > 0 {
                    self.message(
                        false,
                        format!("Updated scripts · {refreshed} · game opened in Edge"),
                    );
                } else {
                    self.message(false, "Game opened in Edge · Ctrl+. to stop");
                }
            }
            Reply::Stopped => self.message(false, "Game stopped"),
            Reply::Script => self.message(false, "Script opened via Creator"),
        }
        Ok(None)
    }
}

impl State {
    pub(crate) fn enable_creator_link(
        &mut self,
        root: PathBuf,
        engine: PathBuf,
        entry: String,
        play: bool,
    ) -> Result<(), String> {
        let root = root.canonicalize().map_err(|e| e.to_string())?;
        let engine = engine.canonicalize().map_err(|e| e.to_string())?;
        if !root.join("extensions/mengine-link/main.js").is_file() {
            return Err(
                "The MEngine Link project extension is missing. Use start-creator.bat.".into(),
            );
        }
        let scene = root
            .join(&entry)
            .canonicalize()
            .map_err(|e| format!("{entry}: {e}"))?;
        if !scene.starts_with(root.join("assets")) || !scene.is_file() {
            return Err("Invalid Creator start scene.".into());
        }
        self.right_width = self.right_width.max(368.);
        self.link = Some(Link {
            startup: Some(Startup {
                document: self
                    .startup_scene_path
                    .clone()
                    // The read-only view has already consumed its startup path.
                    .or_else(|| self.scene().map(|scene| scene.path.clone()))
                    .unwrap_or_else(|| entry.clone()),
                play,
            }),
            root,
            engine,
            entry,
            status: "Indexing project…".into(),
            error: false,
            connected: false,
            editing: false,
            remote_dirty: false,
            form: None,
            caret: Caret::default(),
            player: player::Player::default(),
            job: None,
            window: std::sync::Weak::new(),
            start: true,
            open_path: None,
            reload: None,
            pending_selection: None,
        });
        Ok(())
    }

    pub(super) fn check_link_root(&mut self) {
        if let Some(link) = &self.link
            && self
                .session()
                .and_then(|s| s.root.canonicalize().ok())
                .as_ref()
                != Some(&link.root)
        {
            self.link = None;
        }
    }

    pub(super) fn opening_creator(&self) -> bool {
        !self.active()
            && self.pending.is_some()
            && matches!(self.dialog, Some(super::Dialog::Pending))
            && self.link.is_some()
    }

    pub(super) fn link_busy(&self) -> bool {
        self.link.as_ref().is_some_and(|l| l.job.is_some())
    }

    pub(super) fn editing_link(&self) -> bool {
        self.link.as_ref().is_some_and(|l| l.editing) && !self.references
    }
}
