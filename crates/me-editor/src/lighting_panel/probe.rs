//! Authoring state for the scene-local reflection probe.

use crate::{insp_widgets, kit, scene_document::check_probe_bake_source, state::{EditorState, FocusedInput}, theme_ext::pk, tool_state::LightingTab};
use me_app::App;
use me_render::reflection_probe::{BakedReflectionProbes, MAX_REFLECTION_PROBES, ReflectionProbe, reflection_probe_paths};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree};
use std::{io::{self, Read}, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicBool, Ordering}}, thread::{self, JoinHandle}};

pub(crate) const SECTION: &str = "LightSec_Probe";
const BAKE: &str = "LightProbeBake";
const CANCEL: &str = "LightProbeCancel";
const SLOTS: [(&str, &str); MAX_REFLECTION_PROBES] = [("LightProbeSlot0", "0"), ("LightProbeSlot1", "1"), ("LightProbeSlot2", "2"), ("LightProbeSlot3", "3")];
const RESOLUTIONS: [(&str, &str, u32); 3] = [("LightProbeRes32", "32", 32), ("LightProbeRes64", "64", 64), ("LightProbeRes128", "128", 128)];
const FIELDS: [(&str, &str); 4] = [("LightProbeX", "Position X"), ("LightProbeY", "Position Y"), ("LightProbeZ", "Position Z"), ("LightProbeRadius", "Radius")];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Phase {
    #[default]
    Idle,
    Baking,
    Cancelling,
    Succeeded,
    Cancelled,
    Failed,
}

#[derive(Clone, PartialEq, Eq)]
struct Document {
    root: PathBuf,
    path: PathBuf,
}

impl Document {
    fn matches(&self, state: &EditorState) -> bool {
        self.root == state.project_root && state.active_scene_path.as_ref() == Some(&self.path)
    }
}

struct Job {
    document: Document,
    slot: usize,
    settings: (ReflectionProbe, u32),
    cancel: Arc<AtomicBool>,
    worker: JoinHandle<Result<(), String>>,
}

#[derive(Clone, Copy)]
struct Draft {
    probe: ReflectionProbe,
    resolution: u32,
    saved: bool,
}

impl Default for Draft {
    fn default() -> Self { Self { probe: ReflectionProbe { position: [0.0; 3], radius: 10.0 }, resolution: 64, saved: false } }
}

#[derive(Default)]
pub(crate) struct State {
    document: Option<Document>,
    pending_refresh: Option<Document>,
    slot: usize,
    drafts: [Draft; MAX_REFLECTION_PROBES],
    phase: Phase,
    damaged_pair: bool,
    epoch: u64,
    job: Option<Job>,
    redraw: bool,
}

impl State {
    pub(crate) fn phase(&self) -> Phase {
        self.job.as_ref().map_or(self.phase, |job| if job.cancel.load(Ordering::Relaxed) { Phase::Cancelling } else { Phase::Baking })
    }

    pub(crate) fn draft(&self) -> (ReflectionProbe, u32) {
        let draft = self.drafts[self.slot];
        (draft.probe, draft.resolution)
    }
    pub(crate) fn running(&self) -> bool { self.job.is_some() }
    pub(crate) fn take_redraw(&mut self) -> bool { std::mem::take(&mut self.redraw) }

    pub(crate) fn advance(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.redraw = true;
    }

    fn set_document(&mut self, document: Option<Document>) {
        self.document = document;
        self.pending_refresh = None;
        self.slot = 0;
        self.drafts = Default::default();
        self.phase = Phase::Idle;
        self.damaged_pair = false;
        self.advance();
    }

    fn id(&self, action: &str) -> String { format!("{action}::{}", self.epoch) }

    pub(crate) fn shutdown(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.store(true, Ordering::Relaxed);
            let _ = job.worker.join();
        }
    }
}

impl Drop for State {
    fn drop(&mut self) { self.shutdown(); }
}

fn read_sidecar(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, String> {
    let file = match me_project::open_plain_file(path, false, false) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > limit { return Err(format!("{} exceeds its size limit", path.display())); }
    Ok(Some(bytes))
}

fn read_pair(scene: &Path) -> Result<BakedReflectionProbes, String> {
    let [descriptor, radiance] = reflection_probe_paths(scene);
    match (read_sidecar(&descriptor, 16 * 1024)?, read_sidecar(&radiance, MAX_REFLECTION_PROBES as u64 * 1024 * 1024)?) {
        (None, None) => Ok(BakedReflectionProbes::default()),
        (Some(descriptor), Some(radiance)) => BakedReflectionProbes::decode(&descriptor, &radiance),
        _ => Err("Reflection probe descriptor and radiance must both exist.".into()),
    }
}

pub(crate) fn clear_document(state: &mut EditorState) {
    clear_field(state);
    state.tools.reflection_probe.set_document(None);
}

pub(crate) fn clear_field(state: &mut EditorState) -> bool {
    if state.focused_input != FocusedInput::InspectorNumber || !state.numeric_field.as_deref().is_some_and(is_field) { return false; }
    state.focused_input = FocusedInput::None;
    state.numeric_field = None;
    state.numeric_draft.clear();
    state.ime_preedit.clear();
    state.canvas_replace_draft = false;
    true
}

pub(crate) fn open_document(state: &mut EditorState) {
    clear_document(state);
    let Some(path) = project_scene_path(state).map(Path::to_owned) else { return; };
    let probe = &mut state.tools.reflection_probe;
    probe.document = Some(Document { root: state.project_root.clone(), path: path.clone() });
    match read_pair(&path) {
        Ok(set) => {
            probe.slot = set.iter().next().map_or(0, |(slot, ..)| slot);
            for (slot, settings, resolution) in set.iter() {
                probe.drafts[slot] = Draft { probe: settings, resolution, saved: true };
            }
        }
        Err(error) => {
            probe.damaged_pair = true;
            state.log("WARN", format!("Reflection probe for {}: {error}", path.display()));
        }
    }
}

fn project_scene_path(state: &EditorState) -> Option<&Path> {
    state.active_scene_path.as_deref().filter(|path| crate::scene_document::is_scene_document(path) && path.starts_with(&state.project_root))
}

fn field_index(field: &str) -> Option<usize> { FIELDS.iter().position(|(name, _)| *name == field) }
fn slot_index(action: &str) -> Option<usize> { SLOTS.iter().position(|(name, _)| *name == action) }

pub(crate) fn is_field(field: &str) -> bool { field_index(field).is_some() }

fn action_id(id: &str) -> Option<(&str, u64)> {
    let (action, epoch) = id.split_once("::")?;
    let epoch = epoch.parse().ok()?;
    (matches!(action, BAKE | CANCEL) || is_field(action) || slot_index(action).is_some() || RESOLUTIONS.iter().any(|(name, _, _)| *name == action)).then_some((action, epoch))
}

pub(crate) fn is_action(id: &str) -> bool { action_id(id).is_some() }

pub(crate) fn field_control(id: &str) -> Option<&str> {
    let (field, _) = action_id(id)?;
    is_field(field).then_some(field)
}

fn read_field(probe: ReflectionProbe, index: usize) -> f32 {
    probe.position.get(index).copied().unwrap_or(probe.radius)
}

fn value(field: &str, input: &str) -> Option<f32> {
    crate::inspector_actions::finite_number(input).filter(|value| field != "LightProbeRadius" || *value > 0.0)
}

pub(crate) fn valid_field(field: &str, input: &str) -> bool { value(field, input).is_some() }

pub(crate) fn commit_field(state: &mut EditorState, field: &str) -> bool {
    let Some(index) = field_index(field) else { return false; };
    if blocked(state).is_none() && let Some(value) = value(field, &state.numeric_draft) {
        let probe = &mut state.tools.reflection_probe;
        let next = &mut probe.drafts[probe.slot].probe;
        if index < 3 { next.position[index] = value; } else { next.radius = value; }
        probe.phase = Phase::Idle;
    }
    true
}

fn blocked(state: &EditorState) -> Option<&'static str> {
    let probe = &state.tools.reflection_probe;
    if probe.running() { return Some("A probe bake is in progress."); }
    if probe.document.as_ref().is_none_or(|document| !document.matches(state)) { return Some("Open a saved scene to bake."); }
    state.probe_bake_source().err()
}

fn invalid_draft(state: &EditorState) -> bool {
    state.focused_input == FocusedInput::InspectorNumber
        && state.numeric_field.as_deref().is_some_and(|field| is_field(field) && !valid_field(field, &state.numeric_draft))
}

pub(crate) fn command(state: &mut EditorState, app: &mut App, id: &str) -> bool {
    if id == SECTION {
        if state.tools.light_tab == LightingTab::Environment {
            crate::keyboard::finish_text_focus(state, app);
            if !state.tools.light_folded.remove(SECTION) { state.tools.light_folded.insert(SECTION.into()); }
            state.tools.reflection_probe.advance();
        }
        return true;
    }
    let Some((action, epoch)) = action_id(id) else { return false; };
    let field = field_index(action);
    let resolution = RESOLUTIONS.iter().find(|(name, _, _)| *name == action).map(|(_, _, value)| *value);
    if epoch != state.tools.reflection_probe.epoch
        || state.tools.light_tab != LightingTab::Environment || state.tools.light_folded.contains(SECTION) { return true; }
    if action == CANCEL {
        let probe = &mut state.tools.reflection_probe;
        if let Some(job) = &probe.job && !job.cancel.swap(true, Ordering::Relaxed) { probe.advance(); }
        return true;
    }
    let slot = slot_index(action);
    if blocked(state).is_some() || (action == BAKE || slot.is_some()) && invalid_draft(state) { return true; }
    if let Some(index) = field {
        if state.focused_input == FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(action) { return true; }
        crate::keyboard::finish_text_focus(state, app);
        let (probe, _) = state.tools.reflection_probe.draft();
        state.numeric_field = Some(action.into());
        state.numeric_draft = read_field(probe, index).to_string();
        state.canvas_replace_draft = true;
        state.focused_input = FocusedInput::InspectorNumber;
    } else {
        crate::keyboard::finish_text_focus(state, app);
        let probe = &mut state.tools.reflection_probe;
        if let Some(slot) = slot {
            if slot != probe.slot {
                probe.slot = slot;
                probe.phase = Phase::Idle;
                probe.advance();
            }
        } else if let Some(resolution) = resolution {
            probe.drafts[probe.slot].resolution = resolution;
            probe.phase = Phase::Idle;
        } else if let Err(error) = start(state) {
            state.tools.reflection_probe.phase = Phase::Failed;
            state.tools.reflection_probe.advance();
            state.log("ERR", format!("Reflection probe bake failed: {error}"));
        }
    }
    true
}

fn start(state: &mut EditorState) -> Result<(), String> {
    if let Some(reason) = blocked(state) { return Err(reason.into()); }
    let (relative, revision, identity) = state.probe_bake_source()?;
    let root = state.project_root.clone();
    let relative = relative.to_owned();
    check_probe_bake_source(&root, &relative, revision, identity)?;
    let panel = &mut state.tools.reflection_probe;
    let document = panel.document.clone().ok_or("Open a saved scene to bake.")?;
    let slot = panel.slot;
    let (probe, resolution) = panel.draft();
    let probe = probe.validate()?;
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let worker = thread::Builder::new().name("reflection-probe-bake".into()).stack_size(8 * 1024 * 1024).spawn(move || {
        check_probe_bake_source(&root, &relative, revision, identity)?;
        me_scene::probe_bake::bake_slot(&root, &relative, Some(revision), slot, probe, resolution, &flag)
    }).map_err(|error| format!("Could not start the bake worker: {error}"))?;
    panel.job = Some(Job { document, slot, settings: (probe, resolution), cancel, worker });
    panel.advance();
    Ok(())
}

impl EditorState {
    pub(crate) fn poll_reflection_probe_bake(&mut self) -> bool {
        let path_changed = match &self.tools.reflection_probe.document {
            Some(document) => !document.matches(self),
            None => project_scene_path(self).is_some(),
        };
        if path_changed { open_document(self); }
        let panel = &mut self.tools.reflection_probe;
        if !panel.job.as_ref().is_some_and(|job| job.worker.is_finished()) { return false; }
        let Job { document, slot, settings, worker, .. } = panel.job.take().unwrap();
        let active = document.matches(self);
        let result = worker.join().unwrap_or_else(|_| Err("Bake worker stopped unexpectedly.".into()));
        let panel = &mut self.tools.reflection_probe;
        panel.advance();
        match result {
            Ok(()) => {
                let path = self.rel_path(&document.path);
                if active {
                    let panel = &mut self.tools.reflection_probe;
                    if panel.slot == slot { panel.phase = Phase::Succeeded; }
                    panel.drafts[slot] = Draft { probe: settings.0, resolution: settings.1, saved: true };
                    panel.damaged_pair = false;
                    panel.pending_refresh = Some(document);
                }
                self.log("INFO", format!("Baked reflection probe slot {slot} for {path}"));
            }
            Err(error) if error == me_scene::probe_bake::CANCELLED => {
                if active && panel.slot == slot { panel.phase = Phase::Cancelled; }
                self.log("INFO", format!("Cancelled reflection probe bake for {}", document.path.display()));
            }
            Err(error) => {
                if active && panel.slot == slot { panel.phase = Phase::Failed; }
                self.log("ERR", format!("Reflection probe bake failed for {}: {error}", document.path.display()));
            }
        }
        true
    }

    pub(crate) fn take_reflection_probe_refresh(&mut self) -> bool {
        if self.is_playing { return false; }
        self.tools.reflection_probe.pending_refresh.take().is_some_and(|document| document.matches(self))
    }

    pub(crate) fn reflection_probe_refresh_failed(&mut self, error: String) {
        self.tools.reflection_probe.phase = Phase::Failed;
        self.tools.reflection_probe.advance();
        self.log("ERR", format!("Reflection probe baked, but the viewport reload failed: {error}"));
    }
}

pub(super) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let open = !state.tools.light_folded.contains(SECTION);
    insp_widgets::component_header(tree, state, parent, SECTION, None, "Reflection Probe", open, None);
    if !open { return; }
    let panel = &state.tools.reflection_probe;
    let phase = panel.phase();
    let (probe, resolution) = panel.draft();
    let blocked = blocked(state);
    let editable = blocked.is_none();
    let invalid = invalid_draft(state);
    let body = insp_widgets::section_body(tree, "LightProbeBody");
    tree.add_child(parent, body);
    let (_, row) = insp_widgets::property_rows(tree, body, "LightProbeSlots", "Slot", 112.0, 4.0);
    for (slot, (id, label)) in SLOTS.into_iter().enumerate() {
        let button = button(tree, state, &panel.id(id), label, editable && !invalid, slot == panel.slot);
        let style = tree.get(button).unwrap().style;
        tree.set_style(button, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
        tree.add_child(row, button);
    }
    for (index, (field, label)) in FIELDS.into_iter().enumerate() {
        let (_, row) = insp_widgets::property_rows(tree, body, &format!("{field}Row"), label, 78.0, 4.0);
        let id = panel.id(field);
        if editable {
            insp_widgets::number_box(tree, state, row, &id, read_field(probe, index), None);
        } else {
            let text = kit::text_grow(tree, id, &read_field(probe, index).to_string(), 12.0, pk::MUTED, FontKind::Sans);
            tree.add_child(row, text);
        }
    }
    let (_, row) = insp_widgets::property_rows(tree, body, "LightProbeResolution", "Resolution", 114.0, 4.0);
    for (id, label, size) in RESOLUTIONS {
        let button = button(tree, state, &panel.id(id), label, editable, resolution == size);
        let style = tree.get(button).unwrap().style;
        tree.set_style(button, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
        tree.add_child(row, button);
    }
    let status = match phase {
        Phase::Baking if panel.job.as_ref().is_some_and(|job| !job.document.matches(state)) => "Baking another scene…",
        Phase::Baking => "Baking probe…",
        Phase::Cancelling => "Cancelling…",
        _ if invalid && state.numeric_field.as_deref() == Some("LightProbeRadius") => "Enter a positive radius.",
        _ if invalid => "Enter a finite position.",
        _ if blocked.is_some() => blocked.unwrap_or_default(),
        Phase::Succeeded => "Probe baked.",
        Phase::Cancelled => "Bake cancelled.",
        Phase::Failed => "Bake failed. See Console.",
        Phase::Idle if panel.damaged_pair => "Invalid files. See Console.",
        Phase::Idle if panel.drafts[panel.slot].saved => "Saved probe available.",
        Phase::Idle => "No saved probe.",
    };
    let row = kit::row(tree, "LightProbeActionRow", 26.0, 0.0, [0.0; 2]);
    tree.add_child(body, row);
    let action = if panel.running() {
        button(tree, state, &panel.id(CANCEL), "Cancel Bake", phase == Phase::Baking, false)
    } else {
        button(tree, state, &panel.id(BAKE), "Bake Probe", editable && !invalid, true)
    };
    tree.add_child(row, action);
    let color = if invalid || phase == Phase::Failed || panel.damaged_pair { pk::ERR } else { pk::MUTED };
    let text = kit::text(tree, "LightProbeStatus", status, 11.0, color, FontKind::Sans, None);
    tree.add_child(body, text);
}

fn button(tree: &mut UiTree, state: &EditorState, id: &str, label: &str, enabled: bool, active: bool) -> UiNodeId {
    let id = kit::text_btn(tree, state, id, None, label, false, 22.0, true, enabled && active,
        if !enabled { pk::MUTED } else if active { pk::PINK } else { pk::TEXT });
    if !enabled {
        let style = tree.get(id).unwrap().style;
        tree.set_style(id, UiStyle { hit_test_transparent: true, fill_color: pk::INPUT, ..style });
    }
    id
}

#[cfg(test)]
mod tests;
