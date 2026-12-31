//! PinK editor workflow for host-managed external project sessions.

mod model;
mod host;
mod native;
mod link;
mod input;
mod preferences;
mod view;
mod replay;
mod read_only_link;

#[cfg(test)]
#[path = "external_project_ui/top_menu_pointer_probe.rs"]
mod top_menu_pointer_probe;

use crate::external_projects::{Declaration, Issue, JobResult, Probe, Registry, Report, Session};
use crate::state::{EditorState, OpenMenu};
use me_app::App;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use winit::window::Window;

pub(crate) use host::{browse_directory, command, open_cli, poll_window, render_window, schedule_native};
use host::{focus_file, native_preflight, poll_effect};
pub(crate) use input::{key, motion, pointer, text, wheel};
use model::*;
pub(crate) use preferences::Shortcut;
pub(crate) use replay::verify;
pub(crate) use view::{attach, workspace};

pub(crate) const VIEW_ID: u32 = 318;
pub(crate) const OPEN_NATIVE: &str = "ExternalOpenNative";
pub(crate) const OPEN_EXTERNAL: &str = "ExternalOpenFolder";
pub(crate) const PREFERENCES: &str = "ExternalPreferences";

pub(crate) struct State {
    link: Option<link::Link>,
    pub(crate) preferences: preferences::Preferences,
    thumbnail_prefetch: bool,
    registry: Registry,
    frame_failures: u8,
    dialog: Option<Dialog>,
    underlying: Option<Dialog>,
    path: String,
    select_path: bool,
    ime_preedit: String,
    error: Option<String>,
    native_folder_hint: Option<String>,
    notice: Option<String>,
    blocked: Option<(PathBuf, Probe)>,
    pending: Option<PathBuf>,
    retry_setting: Option<RetrySetting>,
    effect: Option<Effect>,
    selected: Option<Selection>,
    selected_scene: Option<String>,
    explicit_link_scene: Option<String>,
    startup_scene_path: Option<String>,
    project_scenes: bool,
    asset_query: String,
    asset_tree: AssetTree,
    project_open: BTreeSet<String>,
    hierarchy_closed: BTreeSet<String>,
    targeted_field: Option<String>,
    left_tab: LeftTab,
    content: Content,
    references: bool,
    pages: Pages,
    project_scroll: Cell<ScrollWindow>,
    hierarchy_scroll: Cell<ScrollWindow>,
    report_filter: &'static str,
    report_index: Option<usize>,
    session_report: Option<Report>,
    preview: Preview,
    focus: String,
    focus_order: RefCell<Vec<String>>,
    copy_values: RefCell<std::collections::BTreeMap<String, String>>,
    focused_value: Option<String>,
    last_asset_click: Option<(usize, std::time::Instant)>,
    left_width: f32,
    right_width: f32,
    top_ratio: f32,
    drag: Option<Drag>,
}

impl Default for State {
    fn default() -> Self {
        #[cfg(test)]
        let registry = Registry::memory();
        #[cfg(not(test))]
        let registry = Registry::default();
        Self::with_registry(registry)
    }
}

impl State {
    pub(crate) fn with_registry(registry: Registry) -> Self {
        // Resolve once per editor session. In-memory replay has no user directory.
        let thumbnail_prefetch = registry.user_settings_dir()
            .and_then(|dir| std::fs::read_to_string(dir.join(PREFETCH_FILE)).ok())
            .and_then(|value| ron::from_str::<bool>(&value).ok())
            .unwrap_or(true);
        let preferences = preferences::Preferences::load(registry.user_settings_dir());
        Self {
            link: None,
            preferences,
            thumbnail_prefetch,
            registry, dialog: None, underlying: None, path: String::new(), select_path: false, ime_preedit: String::new(), error: None,
            native_folder_hint: None, notice: None, blocked: None, pending: None, retry_setting: None, effect: None, selected: None,
            selected_scene: None, explicit_link_scene: None, startup_scene_path: None, project_scenes: false, asset_query: String::new(), asset_tree: AssetTree::default(),
            project_open: BTreeSet::from(["assets".into()]), hierarchy_closed: BTreeSet::new(),
            targeted_field: None, left_tab: LeftTab::Project, content: Content::Preview, references: false, pages: Pages::default(),
            project_scroll: Cell::new(ScrollWindow::default()), hierarchy_scroll: Cell::new(ScrollWindow::default()),
            report_filter: "all", report_index: None, session_report: None, preview: Preview::default(), focus: String::new(),
            focus_order: RefCell::new(Vec::new()), copy_values: RefCell::new(Default::default()), focused_value: None, last_asset_click: None, left_width: 240.0,
            right_width: 300.0, top_ratio: 0.5, drag: None, frame_failures: 0,
        }
    }

    pub(crate) fn active(&self) -> bool { self.registry.session().is_some() }

    pub(crate) fn release_pointer(&mut self) {
        self.drag = None;
        self.preview.moving = None;
        if let Some(Dialog::CreatorColor(picker)) = &mut self.dialog { picker.release(); }
    }

    pub(crate) fn color_wheel(&self) -> Option<([f32; 4], [f32; 3])> {
        let Some(Dialog::CreatorColor(picker)) = &self.dialog else { return None; };
        Some((picker.color, picker.hsv))
    }

    fn pending_redraw(&mut self, presented: bool) -> bool {
        // Retry a reconfigured surface, but never spin indefinitely while occluded.
        self.frame_failures = if presented { 0 } else { self.frame_failures.saturating_add(1) };
        self.registry.busy() || self.preview.receiver.is_some() || self.effect.is_some()
            || matches!(self.frame_failures, 1 | 2)
    }
    pub(crate) fn routed(&self) -> bool { self.active() || self.dialog.is_some() }
    pub(crate) fn enabled(&self) -> bool { self.registry.list().iter().any(|(_, enabled)| *enabled) }
    pub(crate) fn ime_active(&self) -> bool { self.ime_field().is_some() }
    pub(crate) fn ime_field(&self) -> Option<&'static str> {
        if self.path_focused() { Some("ExternalPath") }
        else if self.search_focused() { Some("ExternalAssetSearch") }
        else if let Some(field) = self.preference_field() { (field != "PrefApiKey").then_some(field) }
        else { self.link_field() }
    }
    fn preference_field(&self) -> Option<&'static str> {
        if !matches!(self.dialog, Some(Dialog::Settings)) { return None; }
        ["PrefEndpoint", "PrefModel", "PrefApiKey"].into_iter().find(|&id| self.focus == id)
    }
    fn search_focused(&self) -> bool { self.active() && self.dialog.is_none() && self.focus == "ExternalAssetSearch" }
    fn path_focused(&self) -> bool { matches!(self.dialog, Some(Dialog::Folder(_))) && self.focus == "ExternalPath" }
    pub(crate) fn set_preedit(&mut self, text: String) { self.ime_preedit = text; }
    fn session(&self) -> Option<&Session> { self.registry.session() }
    fn scene(&self) -> Option<&crate::external_projects::cocos::Scene> {
        let id = self.selected_scene.as_ref()?;
        self.session()?.data.scenes.iter().find(|scene| &scene.id == id)
    }

    fn rebuild_asset_tree(&mut self) {
        if let Some(session) = self.registry.session() {
            let assets = session.data.assets.entries();
            self.asset_tree = AssetTree::new(assets);
            self.asset_tree.update_rows(assets, &self.project_open);
            self.asset_tree.search(assets, &self.asset_query);
        }
    }

    fn search_assets(&mut self) {
        if let Some(session) = self.registry.session() {
            self.asset_tree.search(session.data.assets.entries(), &self.asset_query);
            self.pages.assets = 0;
        }
    }

    fn update_asset_rows(&mut self) {
        if let Some(session) = self.registry.session() {
            self.asset_tree.update_rows(session.data.assets.entries(), &self.project_open);
        }
    }

    fn open_scene(&mut self, id: String) {
        self.notice = None;
        self.explicit_link_scene = Some(id.clone());
        let asset_id = self.session().and_then(|session| {
            let scene = session.data.scenes.iter().find(|scene| scene.id == id)?;
            session.data.assets.entries().iter().find(|asset| asset.path == scene.path).map(|asset| asset.id.clone())
        });
        self.selected = asset_id.map(Selection::Asset);
        self.targeted_field = None;
        self.pages.details = 0;
        if self.selected_scene.as_ref() != Some(&id) {
            self.selected_scene = Some(id);
            self.hierarchy_closed.clear();
            self.pages.nodes = 0;
            self.render_preview();
        }
        self.content = Content::Preview;
        self.link_scene_changed();
    }

    fn open_scene_path(&mut self, path: String) {
        if self.block_link_switch(&path) {return;}
        if let Some(id) = self.session().and_then(|session| session.data.scenes.iter().find(|scene| scene.path == path)).map(|scene| scene.id.clone()) {
            self.open_scene(id);
        } else if path.ends_with(".prefab") {
            if self.link.is_some() && !self.registry.linked_document_matches(&path) {
                if self.registry.start_linked_reload(&path).is_err() {
                    self.registry.start_refresh(Some(path.clone()));
                }
                self.startup_scene_path = Some(path);
                return;
            }
            match self.registry.start_prefab(&path) {
                Ok(()) => self.startup_scene_path = Some(path),
                Err(error) => self.unavailable_scene(error),
            }
        } else {
            self.unavailable_scene(format!("Scene not found in external project: {path}"));
        }
    }

    fn unavailable_scene(&mut self, message: String) {
        eprintln!("{message}");
        self.notice = Some(message.clone());
        if self.scene().is_none() {
            self.preview.receiver = None;
            self.preview.frame = Some(Frame::unavailable(message));
        }
    }

    fn focus(&mut self, id: impl Into<String>) {
        self.focus = id.into();
        self.reset_link_caret();
        self.focused_value = None;
        self.select_path = false;
        self.ime_preedit.clear();
    }

    fn show(&mut self, dialog: Dialog, focus: &str) {
        self.dialog = Some(dialog);
        self.clear_folder_error();
        self.focus(focus);
    }

    fn clear_folder_error(&mut self) {
        self.error = None;
        self.native_folder_hint = None;
    }

    fn set_folder_path(&mut self, path: String) {
        self.path = path;
        self.clear_folder_error();
        self.focus("ExternalPath");
    }

    pub(super) fn native_folder_hint(&self) -> Option<String> { self.native_folder_hint.clone() }

    fn use_native_folder_hint(&mut self) {
        if matches!(self.dialog, Some(Dialog::Folder(Folder::Native))) && let Some(path) = self.native_folder_hint.take() {
            self.set_folder_path(path);
        }
    }

    fn choose_folder(&mut self, kind: Folder) {
        self.path.clear();
        self.show(Dialog::Folder(kind), "ExternalPath");
    }

    fn preferences(&mut self) {
        self.underlying = self.dialog.take();
        self.retry_setting = None;
        self.preferences.begin();
        self.show(Dialog::Settings, "ExternalAdapter_0");
    }

    pub(crate) fn thumbnail_prefetch(&self) -> bool { self.thumbnail_prefetch }

    fn apply_prefetch(&mut self, enabled: bool) {
        self.retry_setting = None;
        if let Some(dir) = self.registry.user_settings_dir() {
            let result = std::fs::create_dir_all(dir).map_err(|error| error.to_string())
                .and_then(|()| me_project::atomic_ron(&dir.join(PREFETCH_FILE), &enabled, true)
                    .map_err(|error| error.to_string()));
            if let Err(error) = result {
                self.retry_setting = Some(RetrySetting::Prefetch(enabled));
                self.show(Dialog::Settings, "ExternalSettingsRetry");
                self.error = Some(format!("Could not save thumbnail preference: {error}"));
                return;
            }
        }
        self.thumbnail_prefetch = enabled;
        self.show(Dialog::Settings, PREFETCH);
    }

    fn apply_enabled(&mut self, id: &'static str, enabled: bool) {
        let had_session = self.active();
        if let Err(error) = self.registry.set_enabled(id, enabled) {
            self.retry_setting = Some(RetrySetting::Adapter(id, enabled));
            self.show(Dialog::Settings, "ExternalSettingsRetry");
            self.error = Some(error);
            return;
        }
        self.retry_setting = None;
        if !enabled {
            self.pending = None;
            self.startup_scene_path = None;
            self.blocked = None;
            self.underlying = None;
            if !self.active() { self.link = None; }
            if had_session && !self.active() { self.clear_view(); }
        }
        self.show(Dialog::Settings, "ExternalAdapter_0");
    }

    fn start_open(&mut self, root: PathBuf) {
        self.startup_scene_path = None;
        self.registry.start_open(root.clone());
        self.pending = Some(root);
        self.blocked = None;
        self.show(Dialog::Pending, "ExternalCancel");
    }

    fn clear_view(&mut self) {
        self.selected = None;
        self.selected_scene = None;
        self.explicit_link_scene = None;
        self.project_scenes = false;
        self.asset_query.clear();
        self.asset_tree = AssetTree::default();
        self.project_open = BTreeSet::from(["assets".into()]);
        self.hierarchy_closed.clear();
        self.targeted_field = None;
        self.left_tab = LeftTab::Project;
        self.content = Content::Preview;
        self.references = false;
        self.pages = Pages::default();
        self.project_scroll.set(ScrollWindow::default());
        self.hierarchy_scroll.set(ScrollWindow::default());
        self.report_index = None;
        self.report_filter = "all";
        self.session_report = None;
        self.notice = None;
        self.preview = Preview::default();
        self.last_asset_click = None;
    }

    fn close(&mut self) {
        self.link = None;
        self.registry.close();
        self.pending = None;
        self.startup_scene_path = None;
        self.blocked = None;
        self.dialog = None;
        self.underlying = None;
        self.effect = None;
        self.clear_view();
        self.focus("Menu_File");
    }

    fn cancel_dialog(&mut self) {
        match self.dialog.take() {
            Some(Dialog::Pending | Dialog::Choice { .. }) => {
                self.registry.cancel();
                self.pending = None;
                self.startup_scene_path = None;
                if !self.active() { self.link = None; }
            }
            Some(Dialog::Disable { .. }) => {
                self.show(Dialog::Settings, "ExternalAdapter_0");
                return;
            }
            Some(Dialog::Settings | Dialog::Folder(Folder::Export)) => {
                self.preferences.end();
                self.dialog = self.underlying.take();
                self.focus(if self.dialog.is_some() { "ExternalCancel" } else { "Menu_File" });
                self.error = None;
                return;
            }
            Some(Dialog::ProbeReport) => {
                self.show(Dialog::Rejected, "ExternalProbeReport");
                return;
            }
            _ => {}
        }
        self.clear_folder_error();
        self.focus("Menu_File");
    }

    fn refresh(&mut self) {
        if !self.registry.busy() {
            self.notice = None;
            self.registry.start_refresh(self.selected_scene.clone());
        }
    }

    fn poll(&mut self) {
        if let Some(result) = self.registry.poll() {
            let settings = matches!(self.dialog, Some(Dialog::Settings | Dialog::Disable { .. }));
            match result {
                JobResult::Opened => {
                    self.check_link_root();
                    self.pending = None;
                    if settings { self.underlying = None; } else { self.dialog = None; }
                    self.clear_view();
                    self.rebuild_asset_tree();
                    self.session_report = self.session().map(Session::report);
                    if let Some(path) = self.startup_scene_path.take() {
                        self.open_scene_path(path);
                        self.project_scenes = view::scene_rows(self).count() > 1;
                    } else if let Some(scene) = self.session().and_then(|session| (session.data.scenes.len() == 1).then(|| &session.data.scenes[0])) {
                        self.selected_scene = Some(scene.id.clone());
                        self.render_preview();
                    }
                    if !settings { self.focus(if self.project_scenes { "ExternalAssetsMode" } else if self.session().is_some_and(|session| session.data.assets.entries().is_empty()) { "ExternalProjectTitle" } else { "ExternalAssetRoot" }); }
                }
                JobResult::Refreshed => {
                    let path = self.startup_scene_path.take();
                    self.sync_refresh(path.is_none());
                    if let Some(path) = path {
                        if let Some(id) = self.session().and_then(|session| session.data.scenes.iter().find(|scene| scene.path == path)).map(|scene| scene.id.clone()) {
                            self.open_scene(id);
                        } else {
                            self.unavailable_scene(format!("Prefab not found in external project: {path}"));
                        }
                    }
                    self.finish_link_refresh();
                }
                JobResult::Rejected(probe) => {
                    self.reject_link_refresh();
                    let scene_path = self.startup_scene_path.take();
                    if let Some(root) = self.pending.take() {
                        if !self.active() { self.link = None; }
                        self.blocked = Some((root, probe));
                        if settings { self.underlying = Some(Dialog::Rejected); } else { self.show(Dialog::Rejected, "ExternalChooseAgain"); }
                    } else {
                        let reason = probe.issues.first().map_or_else(|| probe.status.into(), describe_issue);
                        if let Some(path) = scene_path {
                            self.unavailable_scene(format!("Could not open prefab {path}: {reason}"));
                        } else { self.notice = Some(reason); }
                    }
                }
                JobResult::Choose { root, matches } => {
                    let choice = Dialog::Choice { root, matches, selected: None };
                    if settings { self.underlying = Some(choice); } else { self.show(choice, "ExternalCancel"); }
                }
            }
        }
        self.poll_link();
        self.reconcile_position_draft();
        if let Some(receiver) = &self.preview.receiver {
            match receiver.try_recv() {
                Ok(frame) => {
                    self.preview.receiver = None;
                    if std::mem::take(&mut self.preview.rerender) {
                        self.render_filtered();
                    } else {
                        self.preview.frame = Some(frame);
                        self.preview.serial = self.preview.serial.wrapping_add(1);
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.preview.receiver = None;
                    self.preview.frame = Some(Frame::unavailable("Preview worker stopped."));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    fn sync_refresh(&mut self, render: bool) {
        // A prefab switch uses the same indexed assets. Only a full refresh replaces them.
        if render { self.rebuild_asset_tree(); }
        if self.scene().is_none() { self.selected_scene = None; }
        let keep_selection = match &self.selected {
            None => true,
            Some(Selection::Asset(id)) => self.session().is_some_and(|session| session.data.assets.entries().iter().any(|asset| &asset.id == id)),
            Some(Selection::Node(id)) => self.scene().is_some_and(|scene| scene.nodes.iter().any(|node| &node.id == id && node.stable_id)),
            Some(Selection::Component(id)) => self.scene().is_some_and(|scene| scene.components.iter().any(|component| &component.id == id && component.stable_id)),
        };
        if !keep_selection { self.selected = None; self.targeted_field = None; }
        self.report_index = None;
        self.session_report = self.session().map(Session::report);
        self.notice = None;
        if render { self.render_preview(); }
    }

    fn reveal_node(&mut self, index: usize) -> Option<()> {
        let scene = self.scene()?;
        let node = scene.node(index)?;
        let mut ancestors = Vec::new();
        let mut current = node;
        while let Some(parent) = current.parent {
            if ancestors.len() >= 512 { return None; }
            current = scene.node(parent)?;
            ancestors.push(current.id.clone());
        }
        self.selected = Some(Selection::Node(node.id.clone()));
        self.targeted_field = None;
        self.references = false;
        self.left_tab = LeftTab::Hierarchy;
        self.content = Content::Details;
        for ancestor in ancestors {
            self.hierarchy_closed.remove(&ancestor);
        }
        self.pages.nodes = view::node_rows(self).iter()
            .position(|(node, _)| node.object_index == index)?.saturating_sub(3);
        self.pages.details = 0;
        self.focus(format!("ExternalNode_{index}"));
        Some(())
    }

    fn selection_bounds(&self) -> Option<[f32; 4]> {
        if self.preview.receiver.is_some() { return None; }
        let scene = self.scene()?;
        let index = match self.selected.as_ref()? {
            Selection::Node(id) => scene.nodes.iter().find(|node| &node.id == id)?.object_index,
            Selection::Component(id) => scene.components.iter().find(|comp| &comp.id == id)?.node_index,
            Selection::Asset(_) => return None,
        };
        let (serial, pixels) = self.frame()?;
        if let Some((frame, node, bounds)) = self.preview.outline.get()
            && (serial, index) == (frame, node)
        {
            return bounds;
        }
        let bounds = self.layout_prepared()?.owner_bounds(
            [pixels.width(), pixels.height()], index, &self.preview.suppressed,
        );
        self.preview.outline.set(Some((serial, index, bounds)));
        bounds
    }

    fn toggle_visibility(&mut self, index: Option<usize>) {
        let Some(scene) = self.scene() else { return; };
        let mut hidden = self.preview.hidden.clone();
        if let Some(index) = index {
            let Some(node) = scene.node(index) else { return; };
            if self.preview.suppressed.contains(&index) {
                // Revealing a child also reveals its hidden ancestors.
                let mut current = Some(node);
                while let Some(node) = current {
                    hidden.remove(&node.object_index);
                    current = node.parent.and_then(|parent| scene.node(parent));
                }
            } else {
                hidden.insert(index);
            }
        } else {
            hidden.clear();
        }
        // Traversal stores parents before children. Keep visibility local to the
        // preview and reuse all decoded images when filtering out a branch.
        let mut suppressed = BTreeSet::new();
        for node in &scene.nodes {
            if hidden.contains(&node.object_index) || node.parent.is_some_and(|p| suppressed.contains(&p)) {
                suppressed.insert(node.object_index);
            }
        }
        self.preview.hidden = hidden;
        self.preview.suppressed = suppressed;
        self.content = Content::Preview;
        self.render_filtered();
    }

    fn render_preview(&mut self) {
        self.release_pointer();
        self.preview.moved = None;
        self.preview.hidden.clear();
        self.preview.suppressed.clear();
        self.preview.rerender = false;
        self.preview.receiver = None;
        self.preview.frame = None;
        if let Some((scene_id, frame)) = self.registry.take_viewport() && self.selected_scene.as_deref() == Some(scene_id.as_str()) {
            self.preview.frame = Some(Frame::decoded(frame));
            self.preview.serial = self.preview.serial.wrapping_add(1);
            return;
        }
        self.render_filtered();
    }

    fn render_filtered(&mut self) {
        if self.preview.receiver.is_some() {
            self.preview.rerender = true;
            return;
        }
        let Some(prepared) = self.layout_prepared().cloned() else { return; };
        let hidden = self.preview.suppressed.clone();
        let (send, receive) = mpsc::channel();
        match std::thread::Builder::new().name("external-preview".into()).spawn(move || {
            let [width, height] = prepared.preview_dimensions();
            let frame = prepared.render_visible(width, height, 1.0, &hidden).map_or_else(|error| Frame::unavailable(error.to_string()), Frame::decoded);
            let _ = send.send(frame);
        }) {
            Ok(_) => self.preview.receiver = Some(receive),
            Err(error) => self.preview.frame = Some(Frame::unavailable(error.to_string())),
        }
    }

    pub(crate) fn frame(&self) -> Option<(u64, &Arc<image::RgbaImage>)> {
        Some((self.preview.serial, self.preview.frame.as_ref()?.pixels.as_ref()?))
    }

    fn is_probe_report(&self) -> bool {
        matches!(self.dialog, Some(Dialog::ProbeReport)) || matches!(self.dialog, Some(Dialog::Folder(Folder::Export))) && matches!(self.underlying, Some(Dialog::ProbeReport))
    }

    fn report_issues(&self) -> &[Issue] {
        if self.is_probe_report() { self.blocked.as_ref().map_or(&[], |(_, probe)| &probe.issues) }
        else { self.session_report.as_ref().map_or(&[], |report| &report.issues) }
    }

    fn start_export(&mut self) {
        self.underlying = self.dialog.take();
        self.choose_folder(Folder::Export);
        let suffix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        self.path = crate::external_projects::default_export_dir().join(format!("compatibility-report-{suffix}.json")).to_string_lossy().into_owned();
        self.select_path = true;
    }
}

fn describe_issue(issue: &Issue) -> String {
    let token = issue.raw_token.as_ref().map_or_else(String::new, |value| format!(" · {value}"));
    format!("{} · {}{}{}", issue.code, issue.path, issue.property_path.as_ref().map_or_else(String::new, |field| format!(" · {field}")), token)
}

#[cfg(test)]
#[path = "external_project_ui/tests.rs"]
mod large_project_tests;
