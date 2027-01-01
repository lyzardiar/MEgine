//! Shared Canvas focus admission, movement, recovery and observation.

use crate::{CanvasFrame, CanvasNode, CanvasReceiver, CanvasRuntime, CanvasView};
use crate::canvas_scroll;
use bevy_ecs::prelude::*;
use me_ecs::{ParentEntity, SiblingIndex, SiblingOrdinal, sibling_sort_key};
use me_platform::NavDirection;
use me_script::ScriptCanvasState;
use me_scene::{NavigationMode, RuntimeCanvasEntityBinding as Binding, UiCanvas, UiNavigation, UiScrollbar};
use me_ui::{UiRect, focus_nav::{self, DirectionalNavigation, FocusCandidate}};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CanvasFocusState {
    #[default]
    None,
    Selected,
    Editing,
    Composing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum CanvasFocusIssue {
    FocusFirstSelectedInvalid,
    FocusExplicitTargetMissing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CanvasFocusDiagnostic {
    pub view_id: u64,
    pub canvas: Entity,
    pub entity: Entity,
    pub direction: Option<NavDirection>,
    pub stable_id: u64,
    pub issue: CanvasFocusIssue,
}

type Candidate = FocusCandidate<Entity, usize>;
type SiblingKey = (u32, usize, u32);

#[derive(Clone, Copy)]
struct FocusSnapshot {
    receiver: CanvasReceiver,
    parent: Option<Entity>,
    sibling: SiblingKey,
    center: [f64; 2],
}

#[derive(Default)]
pub(crate) struct CanvasFocus {
    snapshot: Option<FocusSnapshot>,
    pointer_edit: bool,
    ordinary_pointer: bool,
    pub pending_start: bool,
    reported: HashSet<(u64, Entity, Option<NavDirection>, u64, CanvasFocusIssue)>,
    pub diagnostics: Vec<CanvasFocusDiagnostic>,
}

#[derive(Clone, Copy)]
pub(crate) enum FocusMove {
    Tab { backwards: bool },
    Direction(NavDirection),
}

impl CanvasRuntime {
    pub fn focused_entity(&self) -> Option<Entity> { self.focus_receiver().map(|focus| focus.entity) }

    pub(crate) fn focus_receiver(&self) -> Option<CanvasReceiver> { self.focus.snapshot.map(|focus| focus.receiver) }

    pub fn focus_state(&self) -> CanvasFocusState {
        match (self.focused_input(), self.input_is_composing(), self.focused_entity()) {
            (Some(_), true, _) => CanvasFocusState::Composing,
            (Some(_), false, _) => CanvasFocusState::Editing,
            (_, _, Some(_)) => CanvasFocusState::Selected,
            _ => CanvasFocusState::None,
        }
    }

    pub fn take_focus_diagnostics(&mut self) -> Vec<CanvasFocusDiagnostic> { std::mem::take(&mut self.focus.diagnostics) }

    pub(crate) fn clear_focus(&mut self, world: &mut World) {
        self.focus.snapshot = None;
        self.focus.ordinary_pointer = false;
        self.focus.pointer_edit = false;
        self.nav.submit = None;
        self.nav.toggle_confirmed = None;
        self.inputs.blur(world);
    }

    pub(crate) fn pointer_focus(&mut self, world: &World, entity: Entity, editing: bool) {
        self.nav.submit = None;
        self.nav.toggle_confirmed = None;
        let candidate = candidate(self.frame(), world, entity, !editing);
        self.focus.snapshot = candidate.map(|candidate| snapshot(self.frame(), world, candidate));
        self.focus.pointer_edit = editing && self.focus.snapshot.is_some();
        self.focus.ordinary_pointer = false;
    }

    pub(crate) fn ordinary_pointer_focus(&mut self, world: &mut World, entity: Entity) {
        let Some(target) = ordinary_candidate(self.frame(), world, entity) else { return; };
        self.commit_pointer_focus(crate::MOUSE_POINTER_ID);
        self.clear_focus(world);
        self.focus.snapshot = Some(snapshot(self.frame(), world, target));
        self.focus.ordinary_pointer = true;
    }

    pub(crate) fn sync_focus(&mut self, world: &mut World, view: CanvasView) {
        if self.nav.paused { return; }
        if !view.viewport.is_valid() {
            self.clear_focus(world);
            self.nav.clear_holds();
            return;
        }
        if let Some(request) = self.frame.roots.iter().rev().find_map(|root| {
            world.get_mut::<ScriptCanvasState>(root.entity)?.focus_request.take()
        }) {
            self.focus.pending_start = false;
            self.clear_focus(world);
            if let Some(entity) = request { self.select_focus(world, entity, false); }
            return;
        }
        if std::mem::take(&mut self.focus.pending_start) {
            if let Some(entity) = self.resolve_default_focus(world) { self.select_focus(world, entity, false); }
            return;
        }
        let Some(old) = self.focus.snapshot else { return; };
        if self.focus.ordinary_pointer {
            if let Some(current) = ordinary_candidate(self.frame(), world, old.receiver.entity)
                && self.frame().node(current.id).is_some_and(|node| node.canvas == old.receiver.canvas)
            {
                self.focus.snapshot = Some(snapshot(self.frame(), world, current));
            } else { self.clear_focus(world); }
            return;
        }
        let pointer_edit = self.focus.pointer_edit && self.focused_input() == Some(old.receiver.entity);
        if self.focus.pointer_edit && !pointer_edit && !focusable(self.frame(), world, old.receiver.entity)
            && candidate(self.frame(), world, old.receiver.entity, false).is_some()
        {
            self.clear_focus(world);
            return;
        }
        if let Some(current) = candidate(self.frame(), world, old.receiver.entity, !pointer_edit)
            && self.frame().node(current.id).is_some_and(|node| node.canvas == old.receiver.canvas)
        {
            self.focus.snapshot = Some(snapshot(self.frame(), world, current));
            return;
        }
        self.clear_focus(world);
        if let Some(entity) = recover(self.frame(), world, old).or_else(|| self.resolve_default_focus(world)) {
            self.select_focus(world, entity, false);
        }
    }

    pub(crate) fn select_focus(&mut self, world: &mut World, entity: Entity, editing: bool) {
        let Some(target) = candidate(self.frame(), world, entity, true) else { return; };
        if self.focused_entity() != Some(entity) || !editing { self.clear_focus(world); }
        let snap = snapshot(self.frame(), world, target);
        let receiver = snap.receiver;
        self.focus.snapshot = Some(snap);
        self.focus.pointer_edit = false;
        self.focus.ordinary_pointer = false;
        if let Some(view) = self.frame().view() && canvas_scroll::reveal(&mut self.frame, world, entity, view, &self.inputs) {
            self.nav.layout_changed = true;
            self.refresh_pointers(world, view.id);
            if let Some(updated) = candidate(self.frame(), world, entity, true) {
                self.focus.snapshot = Some(snapshot(self.frame(), world, updated));
            } else if world.get::<UiScrollbar>(entity).is_some() {
                self.clear_focus(world);
                return;
            }
        }
        if editing { self.inputs.focus(&self.frame, world, receiver); }
        self.inputs.refresh(&self.frame, world);
    }

    pub(crate) fn move_focus(&mut self, world: &mut World, movement: FocusMove) {
        let current = self.focused_entity();
        let backwards = matches!(movement, FocusMove::Tab { backwards: true } | FocusMove::Direction(NavDirection::Up | NavDirection::Left));
        let target = match (current.filter(|_| !self.focus.ordinary_pointer), movement) {
            (None, _) => self.resolve_default_focus(world).or_else(|| tab_target(self.frame(), world, None, backwards)),
            (Some(entity), FocusMove::Tab { .. }) => tab_target(self.frame(), world, Some(entity), backwards),
            (Some(entity), FocusMove::Direction(direction)) => self.direction_target(world, entity, direction),
        };
        let editing = matches!(movement, FocusMove::Tab { .. });
        if let Some(target) = target && (Some(target) != current || editing) {
            if editing { self.inputs.blur(world); }
            self.select_focus(world, target, editing);
        }
    }

    fn resolve_default_focus(&mut self, world: &World) -> Option<Entity> {
        for index in (0..self.frame().roots.len()).rev() {
            let root = self.frame().roots[index];
            let Some(canvas) = world.get::<UiCanvas>(root.entity).filter(|canvas| canvas.send_navigation_events) else { continue; };
            let binding = canvas.first_selected;
            if let Some(target) = binding.resolve(world)
                && candidate(self.frame(), world, target, true).is_some_and(|candidate| candidate.canvas_priority == index)
            {
                return Some(target);
            }
            self.report_binding(root.entity, root.entity, None, binding, CanvasFocusIssue::FocusFirstSelectedInvalid);
        }
        None
    }

    pub(crate) fn direction_target(&mut self, world: &World, entity: Entity, direction: NavDirection) -> Option<Entity> {
        self.direction_target_filtered(world, entity, direction, None)
    }

    pub(crate) fn direction_target_in_row(&mut self, world: &World, entity: Entity, direction: NavDirection, row: Entity) -> Option<Entity> {
        self.direction_target_filtered(world, entity, direction, Some(row))
    }

    fn direction_target_filtered(&mut self, world: &World, entity: Entity, direction: NavDirection, row: Option<Entity>) -> Option<Entity> {
        let nav = world.get::<UiNavigation>(entity).copied().unwrap_or_default();
        let eligible = |target| row.is_none_or(|row| self.frame().row_owners.get(&target) == Some(&row));
        let mode = match nav.mode {
            NavigationMode::None => return None,
            NavigationMode::Explicit => {
                let binding = match direction {
                    NavDirection::Up => nav.select_on_up,
                    NavDirection::Down => nav.select_on_down,
                    NavDirection::Left => nav.select_on_left,
                    NavDirection::Right => nav.select_on_right,
                };
                if let Some(target) = binding.resolve(world) { return candidate(self.frame(), world, target, true).filter(|c| eligible(c.id)).map(|c| c.id); }
                let canvas = self.frame().node(entity)?.canvas;
                self.report_binding(canvas, entity, Some(direction), binding, CanvasFocusIssue::FocusExplicitTargetMissing);
                return None;
            }
            NavigationMode::Automatic => DirectionalNavigation::Automatic,
            NavigationMode::Horizontal => DirectionalNavigation::Horizontal { wrap_around: row.is_none() && nav.wrap_around },
            NavigationMode::Vertical => DirectionalNavigation::Vertical { wrap_around: row.is_none() && nav.wrap_around },
        };
        let source = candidate(self.frame(), world, entity, true)?;
        focus_nav::directional_neighbor(&source, &candidates(self.frame(), world).filter(|candidate| eligible(candidate.id)).collect::<Vec<_>>(), direction, mode)
    }

    fn report_binding(&mut self, canvas: Entity, entity: Entity, direction: Option<NavDirection>, binding: Binding, issue: CanvasFocusIssue) {
        let stable_id = match binding { Binding::Unassigned => return, Binding::Missing(id) | Binding::Entity { stable_id: id, .. } => id };
        let Some(view) = self.frame().view() else { return; };
        if self.focus.reported.insert((view.id, entity, direction, stable_id, issue)) {
            tracing::warn!(view_id = view.id, canvas_id = canvas.to_bits(), node_id = entity.to_bits(), ?direction, stable_id, ?issue, "Canvas focus diagnostic");
            self.focus.diagnostics.push(CanvasFocusDiagnostic { view_id: view.id, canvas, entity, direction, stable_id, issue });
        }
    }
}

pub(crate) fn focusable(frame: &CanvasFrame, world: &World, entity: Entity) -> bool { candidate(frame, world, entity, true).is_some() }

pub(crate) fn focusable_after_scroll(frame: &CanvasFrame, world: &World, entity: Entity) -> bool { control_candidate_node(frame, world, entity, true).is_some() }

pub(crate) fn has_focus_candidates(frame: &CanvasFrame, world: &World) -> bool { candidates(frame, world).next().is_some() }

fn candidate(frame: &CanvasFrame, world: &World, entity: Entity, navigation: bool) -> Option<Candidate> {
    candidate_geometry(frame, world, entity, control_candidate_node(frame, world, entity, navigation)?)
}

fn control_candidate_node<'a>(frame: &'a CanvasFrame, world: &World, entity: Entity, navigation: bool) -> Option<&'a CanvasNode> {
    if !frame.control_interactable(world, entity) || frame.is_scrollbar_part(world, entity) { return None; }
    candidate_node(frame, world, entity, navigation)
}

pub(crate) fn ordinary_candidate(frame: &CanvasFrame, world: &World, entity: Entity) -> Option<Candidate> {
    if !crate::canvas_input::ordinary_trigger_focus_eligible(frame, world, entity) { return None; }
    candidate_geometry(frame, world, entity, candidate_node(frame, world, entity, false)?)
}

fn candidate_node<'a>(frame: &'a CanvasFrame, world: &World, entity: Entity, navigation: bool) -> Option<&'a CanvasNode> {
    let node = frame.node(entity)?;
    let interactable = node.effective_group.effective_interactable;
    if !interactable || !frame.active_in_world(world, entity, node.canvas) { return None; }
    if let Some(panel) = modal_panel(frame, world)
        && !within_panel(world, entity, panel) { return None; }
    if navigation && (!world.get::<UiCanvas>(node.canvas)?.send_navigation_events
        || world.get::<UiNavigation>(entity).is_some_and(|nav| nav.mode == NavigationMode::None)) { return None; }
    Some(node)
}

fn candidate_geometry(frame: &CanvasFrame, world: &World, entity: Entity, node: &CanvasNode) -> Option<Candidate> {
    let rect = frame.clipped_screen_rect(entity)?;
    Some(Candidate { id: entity, rect, canvas_priority: node.root_index, hierarchy_order: frame.node_indices[&entity], stable_id: me_scene::scene_record_id(world, entity).unwrap_or_else(|| entity.to_bits()) })
}

pub(crate) fn modal_panel(frame: &CanvasFrame, world: &World) -> Option<Entity> {
    frame.roots.iter().rev().find_map(|root| {
        let panel = world.get::<ScriptCanvasState>(root.entity)?.modal?;
        frame.active_in_world(world, panel, root.entity).then_some(panel)
    })
}

pub(crate) fn within_panel(world: &World, mut entity: Entity, panel: Entity) -> bool {
    for _ in 0..world.entities().len() {
        if entity == panel { return true; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return false; };
        entity = parent.0;
    }
    false
}

fn candidates<'a>(frame: &'a CanvasFrame, world: &'a World) -> impl Iterator<Item = Candidate> + 'a {
    frame.nodes.iter().filter_map(|node| candidate(frame, world, node.entity, true))
}

fn tab_target(frame: &CanvasFrame, world: &World, current: Option<Entity>, backwards: bool) -> Option<Entity> {
    focus_nav::tab_step(&focus_nav::tab_order(&candidates(frame, world).collect::<Vec<_>>()), current, backwards)
}

fn center(rect: UiRect) -> [f64; 2] {
    [f64::from(rect.x) + 0.5 * f64::from(rect.width), f64::from(rect.y) + 0.5 * f64::from(rect.height)]
}

fn sibling(world: &World, entity: Entity) -> SiblingKey {
    sibling_sort_key(entity, world.get::<SiblingIndex>(entity), world.get::<SiblingOrdinal>(entity))
}

fn snapshot(frame: &CanvasFrame, world: &World, candidate: Candidate) -> FocusSnapshot {
    FocusSnapshot {
        receiver: CanvasReceiver { canvas: frame.roots[candidate.canvas_priority].entity, entity: candidate.id },
        parent: world.get::<ParentEntity>(candidate.id).map(|parent| parent.0),
        sibling: sibling(world, candidate.id), center: center(candidate.rect),
    }
}

fn recover(frame: &CanvasFrame, world: &World, old: FocusSnapshot) -> Option<Entity> {
    let live = || candidates(frame, world).filter(|c| c.id != old.receiver.entity);
    if let Some(parent) = old.parent.filter(|&parent| world.get_entity(parent).is_ok()) {
        let mut next = None;
        let mut previous = None;
        for candidate in live().filter(|candidate| world.get::<ParentEntity>(candidate.id).is_some_and(|candidate| candidate.0 == parent)) {
            let key = sibling(world, candidate.id);
            if key > old.sibling && next.is_none_or(|(best, _)| key < best) { next = Some((key, candidate.id)); }
            if key < old.sibling && previous.is_none_or(|(best, _)| key > best) { previous = Some((key, candidate.id)); }
        }
        if let Some((_, entity)) = next.or(previous) { return Some(entity); }
    }
    let same_canvas = || live().filter(|c| frame.roots[c.canvas_priority].entity == old.receiver.canvas);
    let distance = |c: &Candidate| {
        let [x, y] = center(c.rect);
        (x - old.center[0]).powi(2) + (y - old.center[1]).powi(2)
    };
    let nearest = same_canvas().map(|c| distance(&c)).min_by(f64::total_cmp)?;
    same_canvas().filter(|c| distance(c) - nearest <= 1e-4).min_by(|a, b| a.rect.y.total_cmp(&b.rect.y)
        .then_with(|| a.rect.x.total_cmp(&b.rect.x))
        .then_with(|| a.hierarchy_order.cmp(&b.hierarchy_order))
        .then_with(|| a.stable_id.cmp(&b.stable_id))).map(|c| c.id)
}
