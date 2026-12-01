//! One read-only receiver analysis and scene-binding adapter for Inspector and Timeline.

use crate::{inspector_panel::script_console, state::{EditorState, FocusPanel}, timeline_2d_actions as tl};
use me_anim::anim2d::{AnimationEventMarker2D, AnimationEventParam2D};
use me_app::App;
use me_ecs::Entity;
use me_scene::animation_2d::{AnimationPlayer2D, AnimationRuntime2D};
use me_script::{ScriptComponents, ScriptHost, SourceLocation};
use std::{collections::{BTreeMap, HashMap}, time::Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReceiverKind {
    Ready, PlayerInactive, BindingMissing, TargetMissing(u64), TargetInactive, NoEnabledScript, MissingEventHandler, Faulted,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MethodCandidate {
    pub function: String,
    /// Stable script slot IDs in runtime dispatch order (authored slot order).
    pub script_slots: Vec<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ReceiverStatus {
    pub kind: ReceiverKind,
    pub target: Option<Entity>,
    pub ready_slots: Vec<u32>,
    pub faulted_slots: Vec<u32>,
}

impl ReceiverStatus {
    fn new(kind: ReceiverKind, target: Option<Entity>) -> Self {
        Self { kind, target, ready_slots: Vec::new(), faulted_slots: Vec::new() }
    }

    pub fn summary(&self, app: &App, marker: &AnimationEventMarker2D) -> String {
        match self.kind {
            ReceiverKind::Ready => format!("Ready · {} receiver(s)", self.ready_slots.len()),
            ReceiverKind::PlayerInactive => "Player inactive".into(),
            ReceiverKind::BindingMissing => format!("Slot {} Unbound", marker.slot),
            ReceiverKind::TargetMissing(id) => format!("Missing (#{id})"),
            ReceiverKind::TargetInactive => "Target Inactive (skipped while inactive)".into(),
            ReceiverKind::NoEnabledScript => format!("No enabled Script on '{}'", self.target.map_or("", |entity| tl::entity_name(&app.world, entity))),
            ReceiverKind::MissingEventHandler => format!("Handler '{}' not found", marker.function),
            ReceiverKind::Faulted => "FAULTED · ROLLBACK".into(),
        }
    }
}

/// Resolve the same stable binding as the runtime and property tracks.
pub(super) fn bound_target(app: &App, owner: Entity, slot: u32) -> Result<Entity, ReceiverKind> {
    if slot == 0 { return Ok(owner); }
    let player = app.world.get::<AnimationPlayer2D>(owner).ok_or(ReceiverKind::PlayerInactive)?;
    let binding = player.bindings().get(&slot).ok_or(ReceiverKind::BindingMissing)?;
    binding.target(&app.world).ok_or(ReceiverKind::TargetMissing(binding.stable_id()))
}

pub(super) struct Receiver {
    target: Entity,
    slots: Vec<ScriptReceiver>,
}

struct ScriptReceiver {
    id: u32,
    methods: std::sync::Arc<[String]>,
    faulted: bool,
}

impl Receiver {
    pub(super) fn read(state: &EditorState, app: &App, owner: Entity, slot: u32) -> Result<Self, ReceiverStatus> {
        let active = app.world.get::<AnimationPlayer2D>(owner).is_some_and(|player| player.enabled)
            && EditorState::is_entity_active(app, owner)
            && (!state.is_playing || app.world.get_resource::<AnimationRuntime2D>().is_none_or(|runtime| runtime.frame(owner).is_some()));
        let target = bound_target(app, owner, slot);
        if !active { return Err(ReceiverStatus::new(ReceiverKind::PlayerInactive, target.ok())); }
        let target = target.map_err(|kind| ReceiverStatus::new(kind, None))?;
        if !EditorState::is_entity_active(app, target) { return Err(ReceiverStatus::new(ReceiverKind::TargetInactive, Some(target))); }
        let host = state.is_playing.then(|| app.world.get_non_send::<ScriptHost>()).flatten();
        let slots = app.world.get::<ScriptComponents>(target).into_iter().flat_map(|scripts| &scripts.slots)
            .filter(|slot| slot.enabled && (slot.script_guid.is_some() || !slot.script_path.is_empty()))
            .map(|slot| ScriptReceiver {
                id: slot.slot_id,
                methods: state.script_ui.event_methods(&state.project_root, slot.script_guid, &slot.script_path).unwrap_or_default(),
                faulted: host.and_then(|host| host.slot_status(target, slot.slot_id)).is_some_and(|status| status.fault.is_some()),
            }).collect();
        Ok(Self { target, slots })
    }

    pub(super) fn status(&self, marker: &AnimationEventMarker2D) -> ReceiverStatus {
        let mut result = ReceiverStatus::new(ReceiverKind::Ready, Some(self.target));
        for slot in &self.slots {
            let matches = slot.methods.iter().any(|method| method == &marker.function);
            if slot.faulted && (matches || slot.methods.is_empty()) { result.faulted_slots.push(slot.id); }
            if matches && !slot.faulted { result.ready_slots.push(slot.id); }
        }
        result.kind = if !result.faulted_slots.is_empty() || !self.slots.is_empty() && self.slots.iter().all(|slot| slot.faulted) {
            if result.faulted_slots.is_empty() { result.faulted_slots.extend(self.slots.iter().map(|slot| slot.id)); }
            ReceiverKind::Faulted
        } else if !result.ready_slots.is_empty() { ReceiverKind::Ready }
        else if self.slots.is_empty() { ReceiverKind::NoEnabledScript }
        else { ReceiverKind::MissingEventHandler };
        result
    }
}

pub(crate) fn receiver_status(state: &EditorState, app: &App, owner: Entity, marker: &AnimationEventMarker2D) -> ReceiverStatus {
    Receiver::read(state, app, owner, marker.slot).map_or_else(|status| status, |receiver| receiver.status(marker))
}

pub(crate) fn receiver_statuses(state: &EditorState, app: &App, owner: Entity, markers: &[AnimationEventMarker2D]) -> Vec<ReceiverStatus> {
    let mut by_slot = HashMap::new();
    markers.iter().map(|marker| {
        match by_slot.entry(marker.slot).or_insert_with(|| Receiver::read(state, app, owner, marker.slot)) {
            Ok(receiver) => receiver.status(marker),
            Err(status) => status.clone(),
        }
    }).collect()
}

pub(crate) fn method_candidates(state: &EditorState, app: &App, owner: Entity, slot: u32) -> Vec<MethodCandidate> {
    let Ok(target) = bound_target(app, owner, slot) else { return Vec::new(); };
    let mut methods = BTreeMap::<String, Vec<u32>>::new();
    for script in app.world.get::<ScriptComponents>(target).into_iter().flat_map(|scripts| &scripts.slots).filter(|slot| slot.enabled) {
        if let Ok(names) = state.script_ui.event_methods(&state.project_root, script.script_guid, &script.script_path) {
            for name in names.iter() { methods.entry(name.clone()).or_default().push(script.slot_id); }
        }
    }
    methods.into_iter().map(|(function, script_slots)| MethodCandidate { function, script_slots }).collect()
}

/// Uses the existing entity picker, including its single scene transaction on confirmation.
pub(crate) fn open_binding_picker(state: &mut EditorState, app: &App, owner: Entity, slot: u32, anchor: &str) -> bool {
    if slot == 0 || state.is_playing || app.world.get::<AnimationPlayer2D>(owner).is_none() { return false; }
    tl::open_picker(state, anchor, Some(owner));
    state.script_ui.event_binding_slot = Some(slot);
    true
}

pub(crate) fn reveal_target(state: &mut EditorState, app: &mut App, target: Entity, inspect_scripts: bool) {
    script_console::reveal_entity(state, app, target, None);
    if inspect_scripts && app.world.get_entity(target).is_ok() {
        state.open_dock_panel("inspector", "Inspector", &["lighting"]);
        if state.inspector_locked { state.locked_entity = Some(target); }
        state.focus_panel = FocusPanel::Inspector;
        state.script_ui.keyboard = Some("OpenAddCompBtn".into());
        state.script_ui.focus_reveal.set(true);
        state.script_ui.flash = Some(("OpenAddCompBtn".into(), Instant::now()));
    }
}

pub(crate) fn copy_handler_stub(state: &mut EditorState, app: &App, target: Entity, marker: &AnimationEventMarker2D) -> bool {
    let stub = AnimationEventMarker2D { tick: 0, slot: 0, function: marker.function.clone(), param: AnimationEventParam2D::None };
    if stub.validate(0).is_err() { return false; }
    state.clipboard_text = format!("{}(param, eventCtx, ctx) {{}}", marker.function);
    let copied = script_console::copy_clipboard(&state.clipboard_text);
    let path = app.world.get::<ScriptComponents>(target).into_iter().flat_map(|scripts| &scripts.slots).filter(|slot| slot.enabled)
        .find_map(|slot| state.script_ui.event_source_path(&state.project_root, slot.script_guid, &slot.script_path).ok());
    if let Some(path) = path.map(|path| state.project_root.join(path)).filter(|path| path.starts_with(&state.assets_root))
        && let Some(parent) = path.parent()
    {
        state.open_folder(parent.to_owned());
        state.selected_asset = Some(path);
        state.script_ui.project_reveal.set(true);
    }
    state.status_message = if copied { "Copied event method stub" } else { "Event method stub available in Editor clipboard" }.into();
    true
}

pub(crate) fn reveal_fault(state: &mut EditorState, app: &mut App, target: Entity, slot: u32) {
    let location: Option<SourceLocation> = app.world.get_non_send::<ScriptHost>().and_then(|host| host.slot_status(target, slot))
        .and_then(|status| status.fault.as_ref()?.location.clone());
    script_console::reveal_entity(state, app, target, Some(slot));
    if let Some(location) = location { crate::script_debug_ui::open_source(state, &location); }
}
