//! Explicit opt-in only. Native Creator owns every write, undo record and script launch.
mod fields;
mod form;
mod launch;
pub(super) mod movement;
mod player;
mod transport;
mod worker;

use super::{Content, Selection, State};
use crate::external_projects::cocos::{Node, Scene};
use form::{Caret, Form};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;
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

#[test]
fn game_window_respects_portrait_landscape_and_short_monitors() {
    let [w, h] = player_size(Some([750., 1334.]), Some([1600., 900.]));
    assert!(w < h && h <= 840);
    assert!(((w - 16) as f32 / (h - 89) as f32 - 750. / 1334.).abs() < 0.002);
    let [w, h] = player_size(Some([1920., 1080.]), Some([1280., 720.]));
    assert!(w > h && w < 1280 && h < 720);
    assert_eq!(
        player_size(Some([f32::NAN, 0.]), None),
        player_size(None, None)
    );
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

#[test]
fn startup_play_is_explicit_and_never_retries_a_skipped_launch() {
    let doc = Some("assets/Test.prefab");
    let mut idle = doc.map(|path| Startup {
        document: path.into(),
        play: false,
    });
    assert_eq!(take_startup_play(&mut idle, doc, doc, false), Ok(false));
    assert!(idle.is_none());
    for (selected, opened, dirty, valid) in [
        (doc, doc, false, true),
        (doc, doc, true, false),
        (doc, Some("assets/Other.scene"), false, false),
        (None, doc, false, false),
        (None, None, false, false),
    ] {
        let mut pending = doc.map(|path| Startup {
            document: path.into(),
            play: true,
        });
        let decision = take_startup_play(&mut pending, selected, opened, dirty);
        assert_eq!(decision == Ok(true), valid);
        assert_eq!(take_startup_play(&mut pending, doc, doc, false), Ok(false));
    }
}

#[test]
fn startup_button_and_ctrl_p_share_one_request_and_cancel_during_indexing() {
    use std::fs;
    use winit::keyboard::KeyCode;

    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    let path = "assets/Entry.scene";
    fs::create_dir(root.join("assets")).unwrap();
    fs::create_dir_all(root.join("extensions/mengine-link")).unwrap();
    fs::write(root.join("extensions/mengine-link/main.js"), "").unwrap();
    fs::write(root.join(path), "[]").unwrap();
    let mut state = State::with_registry(super::Registry::memory());
    let enable = |state: &mut State, play| {
        state
            .enable_creator_link(root.into(), root.into(), path.into(), play)
            .unwrap();
    };
    state.registry.set_enabled("cocos.creator", true).unwrap();
    state.registry.start_with(root.into(), "cocos.creator");
    assert!(state.registry.busy());
    for auto_play in [false, true] {
        enable(&mut state, auto_play);
        assert_eq!(state.link.as_ref().unwrap().play_queued(), auto_play);
        assert!(state.link_key(Some(KeyCode::KeyP), true, false, false));
        state.link_command("LinkPlay");
        let link = state.link.as_mut().unwrap();
        assert!(link.job.is_none());
        assert_eq!(
            take_startup_play(&mut link.startup, Some(path), Some(path), false),
            Ok(true)
        );
        assert_eq!(
            take_startup_play(&mut link.startup, Some(path), Some(path), false),
            Ok(false)
        );
        // A later registry job cannot acquire an implicit restart.
        state.link_command("LinkPlay");
        assert!(!state.link.as_ref().unwrap().play_queued());
        assert!(!state.link_busy());
    }
    enable(&mut state, false);
    state.pending = Some(root.into());
    state.show(super::Dialog::Pending, "ExternalCancel");
    assert!(state.opening_creator());
    assert!(state.link_key(Some(KeyCode::KeyP), true, false, false));
    assert!(state.link.as_ref().unwrap().play_queued());
    state.link_command("LinkCancelQueuedPlay");
    assert!(!state.link.as_ref().unwrap().play_queued());
    state.link_command("LinkQueuePlay");
    assert!(state.link.as_ref().unwrap().play_queued());
    state.cancel_dialog();
    assert!(state.link.is_none());
    assert!(!state.opening_creator());

    enable(&mut state, true);
    state.link_command("LinkCancel");
    assert!(!state.link.as_ref().unwrap().play_queued());
    state.link_command("LinkPlay");
    assert!(state.link.as_ref().unwrap().play_queued());
    state.reject_link_refresh();
    state.link_command("LinkPlay");
    assert!(state.link.as_ref().unwrap().startup.is_none());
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

#[test]
fn node_indices_accept_root_and_reject_malformed_or_deep_selections() {
    assert_eq!(node_indices(&json!([])), Some(vec![]));
    assert_eq!(node_indices(&json!([1, 4])), Some(vec![1, 4]));
    for invalid in [
        json!(null),
        json!([-1]),
        json!(["2"]),
        json!([1.2]),
        json!(vec![0; 513]),
    ] {
        assert_eq!(node_indices(&invalid), None);
    }
}

#[test]
fn saved_document_switch_and_inspect_reload_before_using_old_hierarchy() {
    use std::{
        fs,
        time::{Duration, Instant},
    };

    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    fs::create_dir(root.join("assets")).unwrap();
    fs::create_dir_all(root.join("extensions/mengine-link")).unwrap();
    fs::write(root.join("extensions/mengine-link/main.js"), "").unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"Example","creator":{"version":"3.8.5"}}"#,
    )
    .unwrap();
    let a = "assets/A.scene";
    let b = "assets/B.scene";
    let save = |path: &str, name: &str| {
        fs::write(
            root.join(path),
            json!([
                {"__type__":"cc.SceneAsset","scene":{"__id__":1}},
                {"__type__":"cc.Scene","_name":name}
            ])
            .to_string(),
        )
        .unwrap();
    };
    save(a, "First");
    save(b, "Original");

    let mut state = State::with_registry(super::Registry::memory());
    state.registry.set_enabled("cocos.creator", true).unwrap();
    state.registry.start_with(root.to_owned(), "cocos.creator");
    let settle = |state: &mut State| {
        let start = Instant::now();
        while state.registry.busy() {
            state.poll();
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    settle(&mut state);
    state
        .enable_creator_link(root.to_owned(), root.to_owned(), a.into(), false)
        .unwrap();
    state.link.as_mut().unwrap().start = false; // Exercise only the local snapshot.
    state.open_scene_path(a.into());

    save(b, "Revised");
    state.open_scene_path(b.into());
    assert!(state.registry.busy());
    assert!(!state.link_busy());
    settle(&mut state);
    assert_eq!(state.scene().unwrap().name, "Revised");

    // Promote an existing document to linked editing with a different entry.
    state
        .enable_creator_link(root.to_owned(), root.to_owned(), a.into(), false)
        .unwrap();
    state.link_command("LinkPlay");
    let link = state.link.as_mut().unwrap();
    assert_eq!(link.entry, a);
    assert_eq!(
        take_startup_play(&mut link.startup, Some(b), Some(b), false),
        Ok(true)
    );
    link.start = false;

    // A second save after opening must also block any RPC based on the old
    // hierarchy, even when the selected node has a reusable serialized index.
    let scene = state.scene().unwrap();
    state.selected = Some(Selection::Node(scene.node(scene.root).unwrap().id.clone()));
    save(b, "Edited");
    state.link_command("LinkInspect");
    assert!(state.registry.busy());
    assert!(!state.link_busy());
    assert!(state.selected.is_none());
    settle(&mut state);
    assert_eq!(state.scene().unwrap().name, "Edited");
    assert!(state.registry.linked_document_matches(b));
}

#[test]
fn stable_creator_locator_and_restored_selection_validate_distinct_node_identity() {
    use std::{
        fs,
        time::{Duration, Instant},
    };

    let sandbox = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = sandbox.path();
    fs::create_dir(root.join("assets")).unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"name":"Example","creator":{"version":"3.8.5"}}"#,
    )
    .unwrap();
    let scene = "assets/Scene.scene";
    let prefab = "assets/Panel.prefab";
    fs::write(
        root.join(scene),
        json!([
            {"__type__":"cc.SceneAsset","scene":{"__id__":1}},
            {"__type__":"cc.Scene","_name":"Scene","_children":[{"__id__":2},{"__id__":3}]},
            {"__type__":"cc.Node","_name":"Label","_id":"label-a","_parent":{"__id__":1}},
            {"__type__":"cc.Node","_name":"Label","_id":"label-b","_parent":{"__id__":1}}
        ])
        .to_string(),
    )
    .unwrap();
    fs::write(root.join(prefab), json!([
        {"__type__":"cc.Prefab","data":{"__id__":1}},
        {"__type__":"cc.Node","_name":"Panel","_children":[{"__id__":2},{"__id__":3},{"__id__":4}]},
        {"__type__":"cc.Node","_name":"Label","_parent":{"__id__":1},"_prefab":{"__id__":5}},
        {"__type__":"cc.Node","_name":"Label","_parent":{"__id__":1},"_prefab":{"__id__":6}},
        {"__type__":"cc.Node","_name":"Label","_parent":{"__id__":1},"_prefab":{"__id__":7}},
        {"__type__":"cc.PrefabInfo","root":{"__id__":1},"fileId":"unique"},
        {"__type__":"cc.PrefabInfo","root":{"__id__":1},"fileId":"duplicate"},
        {"__type__":"cc.PrefabInfo","root":{"__id__":1},"fileId":"duplicate"}
    ]).to_string()).unwrap();
    let mut state = State::with_registry(super::Registry::memory());
    state.registry.set_enabled("cocos.creator", true).unwrap();
    state.registry.start_with(root.to_owned(), "cocos.creator");
    let settle = |state: &mut State| {
        let start = Instant::now();
        while state.registry.busy() {
            state.poll();
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let form = |path: &str, uuid: &str, file_id: Option<&str>| {
        Form::from_inspection(&json!({
            "path":path,"fileId":file_id,"precondition":"hash",
            "node":{"uuid":uuid,"name":"Label","active":true}
        }))
        .unwrap()
    };
    settle(&mut state);
    state.open_scene_path(scene.into());
    assert!(state.reveal_node(2).is_some());
    assert_eq!(
        state.link_locator().unwrap(),
        json!({"indices":[0],"name":"Label","_id":"label-a"})
    );
    assert!(
        state
            .select_linked_node(&[0], &form(scene, "label-b", None))
            .is_none()
    );
    assert!(
        state
            .select_linked_node(&[0], &form(scene, "label-a", None))
            .is_some()
    );

    state.open_scene_path(prefab.into());
    settle(&mut state);
    assert!(state.reveal_node(2).is_some());
    assert_eq!(
        state.link_locator().unwrap(),
        json!({"indices":[0],"name":"Label","fileId":"unique"})
    );
    assert!(
        state
            .select_linked_node(&[0], &form(prefab, "live-id", Some("duplicate")))
            .is_none()
    );
    assert!(
        state
            .select_linked_node(&[0], &form(prefab, "live-id", Some("unique")))
            .is_some()
    );
    assert!(state.reveal_node(3).is_some());
    assert_eq!(
        state.link_locator().unwrap(),
        json!({"indices":[1],"name":"Label"})
    );
    assert!(
        state
            .select_linked_node(&[1], &form(prefab, "live-id", Some("duplicate")))
            .is_none()
    );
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
    pub(crate) fn block_link_exit(&mut self) -> bool {
        let Some(link) = self.link.as_mut() else {
            return false;
        };
        if link.committing() {
            link.message(true, "Wait for Creator to finish the edit.");
            return true;
        }
        if !link.dirty() {
            return false;
        }
        link.editing = true;
        link.message(true, "Save, Apply or Revert your changes first.");
        self.references = false;
        self.content = Content::Details;
        true
    }

    pub(super) fn block_link_switch(&mut self, path: &str) -> bool {
        if let Some(link) = &mut self.link
            && link.remote_dirty
            && link.open_path.as_deref().is_some_and(|open| open != path)
        {
            link.message(
                true,
                "Save with Ctrl+S before changing documents. Sync after saving in Creator.",
            );
            return true;
        }
        false
    }

    pub(super) fn link_navigation_blocked(&mut self, name: &str) -> bool {
        if self.link.is_none() {
            return false;
        }
        let leave = matches!(
            name,
            super::OPEN_EXTERNAL
                | super::OPEN_NATIVE
                | "ExternalClosePreview"
                | "ExternalDisableConfirm"
        );
        if leave {
            return self.block_link_exit();
        }
        if matches!(name, "ExternalRefresh" | "ExternalRetry") && self.block_link_switch("") {
            return true;
        }
        let navigation = matches!(name, "ExternalRefresh" | "ExternalRetry" | "ExternalLocate")
            || [
                "ExternalNode_",
                "ExternalComponent_",
                "ExternalScene_",
                "ExternalAsset_",
                "ExternalSource_",
                "ExternalTarget_",
            ]
            .iter()
            .any(|p| name.starts_with(p));
        navigation && (self.block_link_exit() || self.link_busy() || self.registry.busy())
    }

    pub(super) fn link_scene_changed(&mut self) {
        if self.link.is_none() {
            return;
        }
        let Some(path) = self.scene().map(|scene| scene.path.clone()) else {
            return;
        };
        let Some(link) = &self.link else { return };
        if link.reload.is_some() || link.dirty() || self.link_busy() || self.registry.busy() {
            return;
        }
        if !self.ensure_linked_snapshot(&path) {
            return;
        }
        let link = self.link.as_mut().unwrap();
        link.form = None;
        link.editing = false;
        if link.connected && link.open_path.as_ref() != Some(&path) {
            link.start(
                path,
                Action::Select {
                    locator: None,
                    focus: false,
                },
            );
        }
    }

    // A newly opened Creator document may have been saved after our index was
    // built. Never inspect a locator derived from that previous hierarchy.
    // A dirty draft remains available for copying/reverting if disk changed.
    fn ensure_linked_snapshot(&mut self, path: &str) -> bool {
        if self.registry.linked_document_matches(path) {
            return true;
        }
        let Some(link) = &mut self.link else {
            return false;
        };
        if link.dirty() {
            link.message(
                true,
                "The saved file changed. Revert the draft and Sync before editing.",
            );
            return false;
        }
        link.form = None;
        link.editing = false;
        link.pending_selection = None;
        if matches!(
            self.selected,
            Some(Selection::Node(_) | Selection::Component(_))
        ) {
            self.selected = None;
            self.targeted_field = None;
        }
        link.message(
            false,
            "File changed. Select the node again after the layout refreshes.",
        );
        self.reload_linked_document(path.to_owned());
        false
    }

    fn reload_linked_document(&mut self, path: String) {
        // A saved prefab may receive new serialized IDs. Keep the node path
        // and updated form until the new tree can confirm its target.
        let locator = self.link_locator();
        if let Some(link) = &mut self.link {
            link.reload = Some(path.clone());
            if link.pending_selection.is_none()
                && let Some(form) = link.form.take()
                && form.path == path
                && let Some(indices) = locator.and_then(|v| node_indices(&v["indices"]))
            {
                link.pending_selection = Some((indices, form));
            }
        }
        if self.registry.start_linked_reload(&path).is_err() {
            self.registry.start_refresh(Some(path));
        }
    }

    pub(super) fn finish_link_refresh(&mut self) {
        let Some(path) = self.link.as_ref().and_then(|link| link.reload.clone()) else {
            return;
        };
        let Some(id) = self
            .session()
            .and_then(|s| s.data.scenes.iter().find(|a| a.path == path))
            .map(|s| s.id.clone())
        else {
            if let Some(l) = &mut self.link {
                l.reload = None;
                l.pending_selection = None;
                l.message(true, "Document no longer indexed. Use Refresh.");
            }
            return;
        };
        if self.selected_scene.as_ref() != Some(&id) {
            self.open_scene(id);
        }
        let link = self.link.as_mut().unwrap();
        link.reload = None;
        link.message(false, "Saved file in sync");
        if let Some((indices, form)) = link.pending_selection.take() {
            if self.select_linked_node(&indices, &form).is_some() {
                let link = self.link.as_mut().unwrap();
                link.editing = true;
                link.form = Some(form);
                link.message(false, "Synced selected node");
            } else {
                self.selected = None;
                let link = self.link.as_mut().unwrap();
                link.editing = false;
                link.form = None;
                link.message(
                    true,
                    "File synced. Select the node again in the updated tree.",
                );
            }
        } else if link.connected && link.open_path.as_ref() != Some(&path) {
            link.start(
                path,
                Action::Select {
                    locator: None,
                    focus: false,
                },
            );
        }
    }

    fn select_linked_node(&mut self, indices: &[usize], form: &Form) -> Option<()> {
        let scene = self.scene().filter(|scene| scene.path == form.path)?;
        let mut node = scene.node(scene.root)?;
        for &ordinal in indices {
            node = scene.node(*node.children.get(ordinal)?)?;
        }
        let identity_matches = match node_identity(scene, node) {
            Some(NodeIdentity::SerializedId(id)) => form.uuid == id,
            Some(NodeIdentity::PrefabFileId(id)) => form.file_id.as_deref() == Some(id),
            None => false,
        };
        if !identity_matches || form.value("name")? != node.name {
            return None;
        }
        self.reveal_node(node.object_index)
    }
    pub(super) fn reject_link_refresh(&mut self) {
        if let Some(link) = &mut self.link {
            if link.reload.take().is_some() {
                link.pending_selection = None;
                link.message(true, "Snapshot out of date. Refresh the project.");
            } else if link.startup.take().is_some() {
                link.message(
                    true,
                    "Startup layout unavailable. Open a document before playing.",
                );
            }
        }
    }
    pub(crate) fn check_creator_changes(&mut self) {
        if self.registry.busy() || self.link_busy() || self.dialog.is_some() {
            return;
        }
        let Some(link) = &self.link else { return };
        let Some(path) = &link.open_path else { return };
        if self.scene().is_none_or(|s| s.path != *path)
            || link.dirty()
            || self.registry.linked_document_matches(path)
        {
            return;
        }
        self.link_command("LinkSync");
    }
    fn play_when_ready(&mut self) {
        let Some(link) = &self.link else { return };
        if link.startup.is_none()
            || !link.connected
            || link.job.is_some()
            || !self.active()
            || self.registry.busy()
            || self.dialog.is_some()
        {
            return;
        }
        let path = self.scene().map(|s| s.path.clone());
        let link = self.link.as_mut().unwrap();
        let dirty = link.remote_dirty || link.dirty();
        match take_startup_play(
            &mut link.startup,
            path.as_deref(),
            link.open_path.as_deref(),
            dirty,
        ) {
            Ok(true) => self.link_command("LinkPlay"),
            Ok(false) => {}
            Err(error) => link.message(true, error),
        }
    }

    pub(super) fn poll_link(&mut self) {
        let Some(link) = &self.link else { return };
        // A trusted CLI link can start Creator while the read-only index is
        // built. Let the very first import finish the index first, since it
        // may create metadata. Ordinary project browsing never starts Creator.
        if link.start
            && !self.active()
            && self.pending.is_some()
            && link.root.join("library").is_dir()
            && let Some(path) = self.startup_scene_path.clone()
            && self
                .pending
                .as_deref()
                .and_then(|p| p.canonicalize().ok())
                .as_ref()
                == Some(&link.root)
        {
            let link = self.link.as_mut().unwrap();
            link.start = false;
            link.start(
                path,
                Action::Connect {
                    engine: link.engine.clone(),
                },
            );
            return;
        }
        if link.start && self.active() && !self.registry.busy() {
            self.link_command("LinkConnect");
            return;
        }
        let Some(job) = link.job.as_ref() else {
            if link.connected && link.player.closed_by_user() {
                self.link_command("LinkStop");
                return;
            }
            self.play_when_ready();
            return;
        };
        let result = match job.receiver.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Creator Link worker stopped.".into()),
            Ok(reply) => reply,
        };
        let link = self.link.as_mut().unwrap();
        link.job = None;
        let was_connected = link.connected;
        match result.and_then(|reply| link.accept(reply)) {
            Ok(Some(path)) => self.reload_linked_document(path),
            Ok(None) => {
                // Connection and indexing can finish in either order. If the
                // index published first, opening the initial native document
                // did not run the usual scene-switch check.
                if !was_connected
                    && self.link.as_ref().is_some_and(|link| link.connected)
                    && !self.registry.busy()
                    && let Some(path) = self.scene().map(|scene| scene.path.clone())
                    && !self.ensure_linked_snapshot(&path)
                {
                    return;
                }
                self.play_when_ready();
            }
            Err(message) => {
                if message.contains("offline") || message.contains("expired") {
                    link.connected = false;
                }
                link.message(true, message);
            }
        }
    }

    fn link_locator(&self) -> Option<Value> {
        let scene = self.scene()?;
        let mut node = match &self.selected {
            Some(Selection::Node(id)) => scene.nodes.iter().find(|n| n.id == *id)?,
            Some(Selection::Component(id)) => {
                scene.node(scene.components.iter().find(|c| c.id == *id)?.node_index)?
            }
            _ => scene.node(scene.root)?,
        };
        let identity = node_identity(scene, node);
        let name = node.name.clone();
        let mut indices = Vec::new();
        while node.object_index != scene.root {
            let parent = scene.node(node.parent?)?;
            indices.push(
                parent
                    .children
                    .iter()
                    .position(|i| *i == node.object_index)?,
            );
            if indices.len() > 512 {
                return None;
            }
            node = parent;
        }
        indices.reverse();
        let mut locator = json!({"indices":indices,"name":name});
        match identity {
            Some(NodeIdentity::SerializedId(id)) => locator["_id"] = json!(id),
            Some(NodeIdentity::PrefabFileId(id)) => locator["fileId"] = json!(id),
            None => {}
        }
        Some(locator)
    }

    pub(super) fn link_script(&self) -> Option<&str> {
        let path = match self.selected.as_ref()? {
            Selection::Asset(id) => self
                .session()?
                .data
                .assets
                .entries()
                .iter()
                .find(|a| a.id == *id)?
                .path
                .as_str(),
            Selection::Component(id) => self
                .scene()?
                .components
                .iter()
                .find(|c| c.id == *id)?
                .script_path
                .as_deref()?,
            Selection::Node(id) => {
                let scene = self.scene()?;
                let mut scripts = scene
                    .components
                    .iter()
                    .filter(|c| c.node_id == *id)
                    .filter_map(|c| c.script_path.as_deref());
                let script = scripts.next()?;
                if scripts.next().is_some() {
                    return None;
                }
                script
            }
        };
        (path.ends_with(".js") || path.ends_with(".ts")).then_some(path)
    }
    pub(super) fn link_command(&mut self, name: &str) {
        let name = if name == "LinkSaveForm" {
            "LinkSave"
        } else {
            name
        };
        // Only a previously authorized link may change the startup request.
        // Neither button executes the game directly or cancels the import.
        if matches!(name, "LinkQueuePlay" | "LinkCancelQueuedPlay") {
            if (self.opening_creator() || self.dialog.is_none() && name == "LinkCancelQueuedPlay")
                && let Some(startup) = self.link.as_mut().and_then(|link| link.startup.as_mut())
            {
                startup.play = name == "LinkQueuePlay";
            }
            return;
        }
        if self.link.is_none() || self.dialog.is_some() {
            return;
        }
        if name == "LinkCancel" {
            let link = self.link.as_mut().unwrap();
            if link.job.as_ref().is_some_and(|job| !job.changes_document) {
                link.job = None;
                link.startup = None;
                link.message(false, "Stopped waiting. Creator remains open.");
            } else if link.play_queued() {
                link.startup.as_mut().unwrap().play = false;
                link.message(false, "Queued Play cancelled.");
            }
            return;
        }
        if name == "LinkStop" {
            if let Some(link) = &mut self.link
                && link.job.is_none()
                && (link.game_running() || link.player.closed_by_user())
            {
                link.start(link.entry.clone(), Action::Stop(link.player.clone()));
            }
            return;
        }
        if name == "LinkPlay"
            && let Some(startup) = self.link.as_mut().and_then(|link| link.startup.as_mut())
        {
            startup.play = true;
            return;
        }
        if self.link_busy() || self.registry.busy() {
            return;
        }
        if name.starts_with("LinkField_") {
            self.select_link_field(name);
            return;
        }
        if !matches!(
            name,
            "LinkApply" | "LinkSave" | "LinkRevert" | "LinkEditTab"
        ) && self.block_link_exit()
        {
            return;
        }
        let mut path = self.scene().map(|s| s.path.clone()).unwrap_or_default();
        let dirty = self.link.as_ref().is_some_and(Link::dirty);
        let inspect = matches!(name, "LinkInspect" | "LinkOpen") || name == "LinkEditTab" && !dirty;
        if !path.is_empty()
            && (inspect || dirty && matches!(name, "LinkApply" | "LinkSave"))
            && !self.ensure_linked_snapshot(&path)
        {
            return;
        }
        let locator = (matches!(name, "LinkInspect" | "LinkEditTab")
            || name == "LinkOpen"
                && matches!(
                    self.selected,
                    Some(Selection::Node(_) | Selection::Component(_))
                ))
        .then(|| self.link_locator())
        .flatten();
        let design = self.scene().and_then(|scene| scene.design_resolution);
        let script = (name == "LinkScript")
            .then(|| self.link_script().map(str::to_owned))
            .flatten();
        let link = self.link.as_mut().unwrap();
        let action = match name {
            "LinkConnect" => {
                link.start = false;
                if path.is_empty() {
                    path.clone_from(&link.entry);
                }
                Action::Connect {
                    engine: link.engine.clone(),
                }
            }
            "LinkOpen" | "LinkInspect" | "LinkEditTab" => {
                self.references = false;
                self.pages.details = 0;
                if name != "LinkOpen" {
                    self.content = Content::Details;
                    link.editing = true;
                    if name == "LinkEditTab" && link.form.is_some() {
                        return;
                    }
                    if locator.is_none() {
                        link.message(true, "Select a node in the hierarchy.");
                        return;
                    }
                }
                link.form = None;
                if path.is_empty() {
                    link.message(true, "Open a scene or prefab first.");
                    return;
                }
                Action::Select {
                    locator,
                    focus: name == "LinkOpen",
                }
            }
            "LinkPlay" | "LinkPlayCurrent" => {
                if name == "LinkPlay" {
                    path.clone_from(&link.entry);
                } else if !path.ends_with(".scene") {
                    link.message(true, "Open a scene to run it, or use Play to run the game.");
                    return;
                }
                let monitor = link
                    .window
                    .upgrade()
                    .and_then(|window| window.current_monitor())
                    .map(|monitor| {
                        let size = monitor.size().to_logical::<f32>(monitor.scale_factor());
                        [size.width, size.height]
                    });
                Action::Play {
                    size: player_size(design, monitor),
                    player: link.player.clone(),
                }
            }
            "LinkScript" => {
                let Some(script) = script else {
                    link.message(true, "Select a script or script component first.");
                    return;
                };
                path = script;
                Action::Script
            }
            "LinkSync" => Action::Sync,
            "LinkRevert" => {
                if let Some(form) = &mut link.form {
                    form.revert();
                }
                link.message(false, "Draft reverted");
                return;
            }
            "LinkUndo" | "LinkRedo" => {
                let uuid = link
                    .form
                    .as_ref()
                    .filter(|f| f.path == path)
                    .map(|f| f.uuid.clone());
                Action::History {
                    method: if name == "LinkUndo" { "undo" } else { "redo" },
                    uuid,
                }
            }
            "LinkApply" | "LinkSave" => {
                let changes = if let Some(form) = link.form.as_ref().filter(|f| f.dirty()) {
                    if form.path != path {
                        link.message(true, "The active document has changed.");
                        return;
                    }
                    let edits = match form.patch() {
                        Ok(v) => v,
                        Err(e) => {
                            link.message(true, e);
                            return;
                        }
                    };
                    Some(
                        json!({"path":form.path,"node":{"uuid":form.uuid},"precondition":form.precondition,"edits":edits}),
                    )
                } else {
                    None
                };
                if changes.is_none() && name == "LinkApply" {
                    link.message(false, "No pending changes");
                    return;
                }
                Action::Write {
                    changes,
                    save: name == "LinkSave",
                }
            }
            _ => return,
        };
        if !matches!(&action, Action::Connect { .. }) {
            link.startup = None;
        }
        link.start(path, action);
    }
}
