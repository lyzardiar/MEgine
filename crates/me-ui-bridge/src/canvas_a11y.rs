//! Shared Overlay accessibility publication and main-thread action admission.

use crate::{CanvasReceiver, CanvasRuntime};
use crate::canvas_scrollbar_input::{CanvasScrollbarChangeSource, actionable_status};
use crate::canvas_slider::slider_semantic_change;
use crate::canvas_toggle::ToggleActivation;
use accesskit::{Action, ActionData, ActionRequest, Node, NodeId, TreeId, TreeUpdate};
use bevy_ecs::{prelude::*, world::WorldId};
use me_scene::{InputContentType, UiInputField};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Weak, atomic::{AtomicU64, Ordering}};

pub mod replay;
mod semantics;
use semantics::{Control, Target, action_allowed, action_supported, collect, live_target};

const CANVAS_ID_BIT: u64 = 1 << 63;
static NEXT_NODE_ID: AtomicU64 = AtomicU64::new(CANVAS_ID_BIT);

/// Owned by the host. Call sync on each lifecycle transition and after the Game layout converges.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CanvasA11yHostState {
    #[default]
    Withdrawn,
    Frozen { publish_focus: bool },
    Readable { publish_focus: bool },
    Operable { publish_focus: bool },
}

impl CanvasA11yHostState {
    pub const FROZEN: Self = Self::Frozen { publish_focus: false };
    pub const READABLE: Self = Self::Readable { publish_focus: false };
    pub const OPERABLE: Self = Self::Operable { publish_focus: true };
}

#[derive(Clone, Debug, Default)]
pub struct CanvasA11ySnapshot {
    pub revision: u64,
    /// Flat leaves in reading order, with bounds in window-client physical pixels.
    pub nodes: Vec<(NodeId, Node)>,
    pub focus: Option<NodeId>,
}

impl CanvasA11ySnapshot {
    /// The Canvas namespace must be reserved in the host tree.
    pub fn owns_id(id: NodeId) -> bool { id.0 & CANVAS_ID_BIT != 0 }

    /// Attach to an existing parent in a ROOT update, preserving the host's other children.
    /// Hosts provide a fresh parent and their fallback focus on each publication.
    pub fn attach_to(&self, update: &mut TreeUpdate, parent: NodeId) -> bool {
        if update.tree_id != TreeId::ROOT || Self::owns_id(parent) { return false; }
        let Some((_, parent_node)) = update.nodes.iter_mut().find(|(id, _)| *id == parent) else { return false; };
        let old: HashSet<_> = parent_node.children().iter().copied().filter(|&id| Self::owns_id(id)).collect();
        let children = parent_node.children().iter().copied().filter(|id| !old.contains(id));
        parent_node.set_children(children.chain(self.nodes.iter().map(|(id, _)| *id)).collect::<Vec<_>>());
        update.nodes.retain(|(id, _)| !old.contains(id));
        update.nodes.extend(self.nodes.iter().cloned());
        if let Some(focus) = self.focus { update.focus = focus; }
        else if old.contains(&update.focus) { update.focus = parent; }
        true
    }
}

/// Clone into the native action handler. It holds only admission data, never ECS or node values.
#[derive(Clone, Default)]
pub struct CanvasA11yGate(Arc<RwLock<Admission>>);

#[derive(Default)]
struct Admission {
    enabled: bool,
    session: Option<Session>,
    input_epoch: u64,
    next_serial: u64,
    targets: HashMap<NodeId, Grant>,
    issued: HashSet<u64>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct Session {
    world: WorldId,
    play: u64,
    view: u64,
}

#[derive(Clone, Copy)]
struct Grant {
    serial: u64,
    target: Target,
}

/// Opaque queue item. Clones share the same one-shot ticket, including across frames.
#[derive(Clone)]
pub struct CanvasA11yRequest {
    owner: Weak<RwLock<Admission>>,
    ticket: Arc<Mutex<Option<Command>>>,
    session: Session,
    serial: u64,
    node: NodeId,
    id: u64,
}

impl CanvasA11yRequest {
    pub fn request_id(&self) -> u64 { self.id }
    pub fn view_id(&self) -> u64 { self.session.view }
}

enum Command { Focus, Click, Increment, Decrement, SetNumber(f64), SetText(Box<str>) }

impl Command {
    fn action(&self) -> Action {
        match self {
            Self::Focus => Action::Focus,
            Self::Click => Action::Click,
            Self::Increment => Action::Increment,
            Self::Decrement => Action::Decrement,
            Self::SetNumber(_) | Self::SetText(_) => Action::SetValue,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CanvasA11yPrepareError { Blocked, Stale, Unsupported, InvalidData, Duplicate }

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CanvasA11yDispatch { Applied, NoChange, Duplicate, Stale, Blocked }

impl CanvasA11yGate {
    pub fn prepare(&self, request_id: u64, request: ActionRequest) -> Result<CanvasA11yRequest, CanvasA11yPrepareError> {
        use CanvasA11yPrepareError::*;
        let mut admission = self.0.write();
        let Some(session) = admission.session.filter(|_| admission.enabled) else { return Err(Blocked); };
        if request.target_tree != TreeId::ROOT { return Err(Stale); }
        let grant = *admission.targets.get(&request.target_node).ok_or(Stale)?;
        if admission.issued.contains(&request_id) { return Err(Duplicate); }
        if !action_supported(grant.target, request.action) { return Err(Unsupported); }
        if !action_allowed(grant.target, request.action) { return Err(Blocked); }
        let action = match (request.action, request.data) {
            (Action::Focus, None) => Command::Focus,
            (Action::Click, None) => Command::Click,
            (Action::Increment, None) => Command::Increment,
            (Action::Decrement, None) => Command::Decrement,
            (Action::SetValue, Some(ActionData::NumericValue(value)))
                if matches!(grant.target.control, Control::Slider | Control::Scrollbar { .. }) && value.is_finite() => Command::SetNumber(value),
            (Action::SetValue, Some(ActionData::Value(text)))
                if matches!(grant.target.control, Control::Text { content, .. } if content != InputContentType::Password) => Command::SetText(text),
            _ => return Err(InvalidData),
        };
        admission.issued.insert(request_id);
        Ok(CanvasA11yRequest { owner: Arc::downgrade(&self.0), ticket: Arc::new(Mutex::new(Some(action))),
            session, serial: grant.serial, node: request.target_node, id: request_id })
    }
}

/// One instance per host view. World/view identity and the Canvas play lifetime bound all requests.
#[derive(Default)]
pub struct CanvasA11y {
    gate: CanvasA11yGate,
    snapshot: CanvasA11ySnapshot,
    session: Option<Session>,
    base: Vec<(NodeId, Node)>,
    base_focus: Option<NodeId>,
    ids: HashMap<Entity, (NodeId, Entity)>,
}

impl CanvasA11y {
    pub fn gate(&self) -> CanvasA11yGate { self.gate.clone() }
    pub fn snapshot(&self) -> &CanvasA11ySnapshot { &self.snapshot }

    #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "devtools-probes")))]
    pub(crate) fn published_node(&self, entity: Entity) -> Option<&Node> {
        let (id, _) = self.ids.get(&entity)?;
        self.snapshot.nodes.iter().find_map(|(candidate, node)| (candidate == id).then_some(node))
    }

    /// Publish the converged frame. Frozen keeps the last nodes and focus candidate, with actions suspended.
    pub fn sync(&mut self, runtime: &CanvasRuntime, world: &World, state: CanvasA11yHostState) -> &CanvasA11ySnapshot {
        use CanvasA11yHostState::*;
        let current = session(runtime, world).filter(|_| state != Withdrawn);
        let new_session = self.session != current;
        if new_session {
            self.session = current;
            self.ids.clear();
            self.base.clear();
            self.base_focus = None;
        }
        self.ids.retain(|&entity, _| world.get_entity(entity).is_ok());
        let refresh = current.is_some() && (!matches!(state, Frozen { .. }) || new_session);
        let visible = if refresh { collect(runtime, world) } else { Vec::new() };
        let operable = current.is_some() && matches!(state, Operable { .. }) && runtime.standard.playing && !runtime.nav.paused;
        let mut targets = HashMap::new();
        if refresh {
            self.base_focus = None;
            let mut relations = Vec::new();
            self.base = visible.into_iter().enumerate().map(|(index, (target, node))| {
                let (id, canvas) = self.ids.entry(target.receiver.entity).or_insert_with(|| {
                    let id = NEXT_NODE_ID.fetch_add(1, Ordering::Relaxed);
                    assert!(id >= CANVAS_ID_BIT, "Canvas accessibility node ID space exhausted");
                    (NodeId(id), target.receiver.canvas)
                });
                *canvas = target.receiver.canvas;
                let id = *id;
                if let Some(entity) = target.controlled_entity() { relations.push((index, entity)); }
                let focusable = action_supported(target, Action::Focus);
                // A visible scrollbar remains a known target when its actions are unavailable.
                if operable && (focusable || matches!(target.control, Control::Scrollbar { .. })) { targets.insert(id, target); }
                if focusable && runtime.focused_entity() == Some(target.receiver.entity) { self.base_focus = Some(id); }
                (id, node)
            }).collect();
            if !relations.is_empty() {
                let published: HashSet<_> = self.base.iter().map(|(id, _)| *id).collect();
                for (index, entity) in relations {
                    if let Some(&(id, _)) = self.ids.get(&entity).filter(|(id, _)| published.contains(id)) {
                        self.base[index].1.push_controlled(id);
                    }
                }
            }
        } else if current.is_some() {
            let valid: HashSet<_> = self.ids.iter().filter_map(|(&entity, &(id, canvas))| {
                world.get::<me_scene::UiCanvas>(canvas)?;
                let protected = world.get::<UiInputField>(entity)
                    .is_some_and(|field| field.content_type == InputContentType::Password);
                Some((id, protected))
            }).collect();
            self.base.retain(|(id, node)| {
                valid.contains(&(*id, false)) || (node.role() == accesskit::Role::PasswordInput && valid.contains(&(*id, true)))
            });
            let retained: HashSet<_> = self.base.iter().map(|(id, _)| *id).collect();
            for (_, node) in &mut self.base {
                if node.controls().iter().any(|id| !retained.contains(id)) { node.clear_controls(); }
            }
            self.base_focus = self.base_focus.filter(|id| retained.contains(id));
        }
        let publish_focus = match state {
            Withdrawn => false,
            Frozen { publish_focus } | Readable { publish_focus } | Operable { publish_focus } => publish_focus,
        };
        let focus = self.base_focus.filter(|_| publish_focus);
        let mut nodes = self.base.clone();
        if !operable {
            for (_, node) in &mut nodes {
                node.clear_actions();
                if node.numeric_value().is_some() || node.value().is_some() { node.set_read_only(); }
            }
        }
        let mut admission = self.gate.0.write();
        if new_session { admission.issued.clear(); }
        let mut old = std::mem::take(&mut admission.targets);
        if new_session || admission.input_epoch != runtime.a11y_input_epoch { old.clear(); }
        admission.input_epoch = runtime.a11y_input_epoch;
        admission.enabled = operable;
        admission.session = current;
        for (id, target) in targets {
            let serial = old.remove(&id).filter(|grant| grant.target.same_admission(target)).map_or_else(|| {
                admission.next_serial += 1;
                admission.next_serial
            }, |grant| grant.serial);
            admission.targets.insert(id, Grant { serial, target });
        }
        if self.snapshot.nodes != nodes || self.snapshot.focus != focus || new_session {
            self.snapshot = CanvasA11ySnapshot { revision: self.snapshot.revision + 1, nodes, focus };
        }
        &self.snapshot
    }

    /// Consume on the main thread after layout, before the frame's route_nav_input flush.
    pub fn dispatch(&self, runtime: &mut CanvasRuntime, world: &mut World, request: CanvasA11yRequest) -> CanvasA11yDispatch {
        use CanvasA11yDispatch::*;
        if !request.owner.ptr_eq(&Arc::downgrade(&self.gate.0)) { return Stale; }
        let Some(action) = request.ticket.lock().take() else { return Duplicate; };
        let target = {
            let admission = self.gate.0.read();
            if !admission.enabled || runtime.nav.paused { return Blocked; }
            if Some(request.session) != self.session || Some(request.session) != session(runtime, world)
                || admission.input_epoch != runtime.a11y_input_epoch { return Stale; }
            let Some(grant) = admission.targets.get(&request.node).filter(|grant| grant.serial == request.serial) else { return Stale; };
            grant.target
        };
        let Some((current, _)) = runtime.frame().node(target.receiver.entity)
            .and_then(|node| live_target(runtime, world, crate::canvas_focus::modal_panel(runtime.frame(), world), node))
        else { return Stale; };
        if current.receiver != target.receiver || current.control != target.control { return Stale; }
        if !action_allowed(current, action.action()) { return Blocked; }
        if matches!(current.control, Control::Scrollbar { .. }) && actionable_status(runtime.frame(), world, current.receiver.entity).is_none() {
            return Blocked;
        }
        let boundary = runtime.begin_trigger_input();
        me_base::canvas_layout_probe::input_dispatch();
        let result = dispatch_action(runtime, world, current, action);
        runtime.finish_trigger_boundary(world, boundary);
        result
    }
}

impl Drop for CanvasA11y {
    fn drop(&mut self) { self.gate.0.write().enabled = false; }
}

fn session(runtime: &CanvasRuntime, world: &World) -> Option<Session> {
    let view = runtime.frame().view()?;
    (view.viewport.is_valid() && view.world_preview.is_none() && view.overlay_preview.is_none())
        .then_some(Session { world: world.id(), play: runtime.a11y_session, view: view.id })
}

fn dispatch_action(runtime: &mut CanvasRuntime, world: &mut World, target: Target, action: Command) -> CanvasA11yDispatch {
    use CanvasA11yDispatch::*;
    let entity = target.receiver.entity;
    let changed = match action {
        Command::Focus => {
            if runtime.focused_input() == Some(entity) && runtime.input_is_composing() { return NoChange; }
            if runtime.focused_entity() == Some(entity) && runtime.focused_input().is_none() { return NoChange; }
            runtime.select_focus(world, entity, false);
            return Applied;
        }
        Command::Click => match target.control {
            Control::Button | Control::Toggle => {
                if runtime.confirmed_this_tick.contains(&entity) { return NoChange; }
                let changed = if target.control == Control::Button {
                    let (click, changed) = runtime.dispatch_button_click(world, entity);
                    runtime.semantic_clicks.push(click);
                    changed
                } else {
                    if !runtime.toggle_control(world, entity, ToggleActivation::Confirm { just_pressed: true }) { return NoChange; }
                    true
                };
                runtime.semantic_confirmed_this_tick.insert(entity);
                runtime.refresh_after_nav_callback(world, changed);
                runtime.nav.layout_changed |= changed;
                return Applied;
            }
            Control::Text { .. } => {
                if runtime.focused_input() != Some(entity) {
                    runtime.select_focus(world, entity, true);
                    return if runtime.focused_input() == Some(entity) { Applied } else { Blocked };
                }
                let result = runtime.inputs.confirm_editing(&runtime.frame, world);
                result.submitted || result.value_changed
            }
            Control::Slider | Control::Scrollbar { .. } => return Blocked,
        },
        Command::SetText(text) => runtime.inputs.replace_committed(&runtime.frame, world, entity, &text).value_changed,
        Command::Increment | Command::Decrement | Command::SetNumber(_) => {
            let (value, direction) = match action {
                Command::Increment => (None, 1.0),
                Command::Decrement => (None, -1.0),
                Command::SetNumber(value) => (Some(value), 0.0),
                _ => unreachable!(),
            };
            if matches!(target.control, Control::Scrollbar { .. }) {
                let Some(status) = runtime.frame().scrollbar_status(entity) else { return Blocked; };
                let progress = value.map_or(status.progress + direction as f32 * 0.1, |percent| (percent.clamp(0.0, 100.0) / 100.0) as f32);
                let changed = runtime.set_scrollbar_progress(world, entity, progress, CanvasScrollbarChangeSource::Accessibility);
                runtime.nav.layout_changed |= changed;
                return if changed { Applied } else { NoChange };
            }
            let Some(change) = slider_semantic_change(runtime.frame(), world, target.receiver, value, direction) else { return NoChange; };
            runtime.stage_slider(world, change);
            return Applied;
        }
    };
    runtime.refresh_after_nav_callback(world, changed);
    runtime.nav.layout_changed |= changed;
    if changed { Applied } else { NoChange }
}

#[cfg(test)]
mod tests;
