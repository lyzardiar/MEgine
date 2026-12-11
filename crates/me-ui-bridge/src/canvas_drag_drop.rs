//! Shared Canvas drag sessions. Pointer capture and authored ECS data have independent lifetimes.

use std::collections::{BTreeMap, HashMap};

use me_ecs::{Entity, ParentEntity, SceneActive, World};
use me_scene::{SceneName, UiDragSource, UiDropZone};
pub use me_script::CanvasDragPhase;
use me_ui::drag_drop::*;

use crate::{CanvasCancelReason, CanvasFrame, CanvasHitDetail, CanvasPointerSample, CanvasReceiver};

pub(crate) mod bindings;
mod trace;
#[cfg(test)]
mod tests;
pub use trace::CanvasDragCounters;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasDropOutcome {
    Committed, RejectedNoTarget, RejectedDisabledTarget, RejectedChannelMismatch, RejectedSelfDrop, RejectedByScript, Cancelled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasDragCancel {
    ReceiverInvalid, CanvasInvalid, Escape, RightClick, FocusLost, Host, ViewChanged, ViewUnavailable,
}

#[derive(Clone, Debug)]
pub struct CanvasDragEvent {
    pub pointer_id: u64,
    pub phase: CanvasDragPhase,
    pub source: CanvasReceiver,
    pub drop_zone: Option<CanvasReceiver>,
    pub channel: String,
    pub payload_tag: String,
    pub payload_quantity: u32,
    pub window_pos: [f32; 2],
    pub source_local_pos: [f32; 2],
    pub drop_local_pos: Option<[f32; 2]>,
    pub drop_count: u32,
    pub outcome: Option<CanvasDropOutcome>,
    pub cancel_reason: Option<CanvasDragCancel>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CanvasDragCapture { #[default] Idle, ButtonPending, DragCapture, ScrollCapture, SuppressedUntilRelease }

#[derive(Clone, Copy, Debug, Default)]
pub struct CanvasDragStatus {
    pub capture: CanvasDragCapture,
    pub active_source: Option<Entity>,
    pub hover_target: Option<Entity>,
    pub ghost_visible: bool,
}

/// A synchronous script adapter. The Drop callback must return false for a veto or fault.
pub type CanvasDragDispatch = fn(&mut World, &CanvasDragEvent) -> bool;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DropZoneVisualOverride { Normal, Accepted, Rejected, Disabled }

#[derive(Clone, Copy, Debug)]
struct Candidate { receiver: CanvasReceiver, rejection: Option<CanvasDropOutcome> }

#[derive(Debug)]
pub(crate) struct PendingDrag {
    pub source: CanvasReceiver,
    pub origin: [f32; 2],
    pub threshold: f32,
    pub policy: DragScrollConflictPolicy,
    pub source_locked: bool,
}

#[derive(Debug)]
pub(crate) struct ActiveDrag {
    press_position: [f32; 2],
    event: CanvasDragEvent,
    hovered: Option<CanvasReceiver>,
    candidate: Option<Candidate>,
    wheeling: bool,
    hit_position: Option<[f32; 2]>,
    preview: Option<crate::canvas_draw::drag::ActiveDragPreview>,
}

pub(crate) enum DragState {
    Pending(PendingDrag),
    Active(Box<ActiveDrag>),
    Suppressed,
}

#[derive(Default)]
pub(crate) struct CanvasDragDropSession {
    pub states: BTreeMap<u64, DragState>,
    pub dispatch: Option<CanvasDragDispatch>,
    deferred: Vec<(u64, Box<ActiveDrag>, CanvasDragCancel)>,
    counts: HashMap<Entity, CanvasDragCounters>,
    trace: std::collections::VecDeque<(u64, String)>,
    trace_sequence: u64,
}

impl CanvasDragDropSession {
    pub fn reset(&mut self) { *self = Self { dispatch: self.dispatch, trace_sequence: self.trace_sequence, ..Self::default() }; }
    pub fn scroll_capture(&mut self, id: u64, captured: bool) { if captured && self.pending(id) { self.states.remove(&id); } }
    pub fn pending(&self, id: u64) -> bool { matches!(self.states.get(&id), Some(DragState::Pending(_))) }
    pub fn active(&self, id: u64) -> Option<CanvasReceiver> {
        match self.states.get(&id)? { DragState::Active(active) => Some(active.event.source), _ => None }
    }

    /// A valid drag source may keep a single pending or active pointer.
    pub fn try_press(&mut self, frame: &CanvasFrame, world: &World, hit: CanvasHitDetail, sample: CanvasPointerSample) -> bool {
        let Some(origin) = sample.position else { return true; };
        let Some(entity) = ancestor(frame, world, hit, |entity| world.get::<UiDragSource>(entity).is_some()) else { return true; };
        let source = CanvasReceiver { entity, canvas: hit.canvas };
        let component = world.get::<UiDragSource>(entity).unwrap();
        if !source_valid(frame, world, source) { return true; }
        if self.states.values().any(|state| match state {
            DragState::Pending(pending) => pending.source.entity == entity,
            DragState::Active(active) => active.event.source.entity == entity,
            _ => false,
        }) { return false; }
        self.states.insert(sample.pointer_id, DragState::Pending(PendingDrag { source, origin,
            threshold: normalize_drag_threshold(component.drag_threshold_px).unwrap_or(DEFAULT_DRAG_THRESHOLD_PX),
            policy: component.scroll_conflict_policy, source_locked: false }));
        true
    }

    pub fn begin(&mut self, frame: &CanvasFrame, world: &mut World, id: u64, position: [f32; 2]) {
        let Some(DragState::Pending(pending)) = self.states.remove(&id) else { return; };
        let source = pending.source;
        let component = world.get::<UiDragSource>(source.entity).unwrap();
        let preview = crate::canvas_draw::drag::ActiveDragPreview::new(frame, world, source, component, pending.origin);
        let mut active = ActiveDrag { press_position: pending.origin, hovered: None, candidate: None, wheeling: false, hit_position: Some(position), preview,
            event: CanvasDragEvent { pointer_id: id, phase: CanvasDragPhase::BeginDrag, source, drop_zone: None,
                channel: normalize_channel(&component.channel).to_owned(), payload_tag: payload_tag(&component.payload_tag),
                payload_quantity: component.payload_quantity, window_pos: position,
                source_local_pos: local(frame, source.entity, position).unwrap_or_default(), drop_local_pos: None,
                drop_count: 0, outcome: None, cancel_reason: None } };
        self.emit(world, &active.event);
        if let Some(component) = world.get::<UiDragSource>(source.entity) {
            active.event.channel = normalize_channel(&component.channel).to_owned();
            active.event.payload_tag = payload_tag(&component.payload_tag);
            active.event.payload_quantity = component.payload_quantity;
        }
        self.states.insert(id, DragState::Active(Box::new(active)));
    }

    pub fn update(&mut self, frame: &CanvasFrame, world: &mut World, id: u64, position: Option<[f32; 2]>, motion: bool, wheel: bool) {
        let Some(DragState::Active(mut active)) = self.states.remove(&id) else { return; };
        active.hit_position = position.filter(|pos| pos.iter().all(|v| v.is_finite()));
        if let Some(position) = active.hit_position {
            active.event.window_pos = position;
            active.event.source_local_pos = local(frame, active.event.source.entity, position).unwrap_or(active.event.source_local_pos);
        }
        if wheel { active.wheeling = false; }
        if motion {
            active.event.phase = CanvasDragPhase::Drag;
            self.emit(world, &active.event);
        }
        if !source_valid(frame, world, active.event.source) {
            self.states.insert(id, DragState::Active(active));
            self.cancel(id, CanvasDragCancel::ReceiverInvalid, true);
            self.flush(frame, world);
            return;
        }
        let candidate = if active.hit_position.is_some() { resolve(frame, world, &active) } else { None };
        let hovered = candidate.filter(|candidate| candidate.rejection.is_none()).map(|candidate| candidate.receiver);
        let changed = active.hovered != hovered;
        if changed {
            if let Some(old) = active.hovered { self.zone_event(frame, world, &active, old, CanvasDragPhase::DropExit); }
            active.hovered = hovered;
            if let Some(new) = hovered { self.zone_event(frame, world, &active, new, CanvasDragPhase::DropEnter); }
        }
        if (motion || wheel || changed) && let Some(zone) = hovered { self.zone_event(frame, world, &active, zone, CanvasDragPhase::DropOver); }
        active.candidate = candidate;
        self.states.insert(id, DragState::Active(active));
    }

    pub fn release(&mut self, frame: &CanvasFrame, world: &mut World, id: u64, position: Option<[f32; 2]>) {
        self.update(frame, world, id, position, false, false);
        let Some(DragState::Active(mut active)) = self.states.remove(&id) else { return; };
        let (outcome, target) = match active.candidate {
            None => (CanvasDropOutcome::RejectedNoTarget, None),
            Some(Candidate { receiver, rejection: Some(rejection) }) => (rejection, Some(receiver)),
            Some(Candidate { receiver, rejection: None }) => {
                if self.zone_event(frame, world, &active, receiver, CanvasDragPhase::Drop) {
                    let counts = self.counts.entry(receiver.entity).or_default();
                    counts.commits = counts.commits.saturating_add(1);
                    let event = zone_payload(frame, &active, receiver, CanvasDragPhase::Drop, counts.commits);
                    me_scene::SceneScriptHost::publish_canvas_drop_count(world, receiver.entity, counts.commits);
                    bindings::commit(world, &event);
                    self.record(world, &event);
                    (CanvasDropOutcome::Committed, Some(receiver))
                } else { (CanvasDropOutcome::RejectedByScript, Some(receiver)) }
            }
        };
        active.event.phase = CanvasDragPhase::EndDrag;
        active.event.outcome = Some(outcome);
        active.event.drop_zone = target;
        active.event.drop_local_pos = target.and_then(|target| local(frame, target.entity, active.event.window_pos));
        active.event.drop_count = target.map_or(0, |zone| self.counters(zone.entity).commits);
        self.emit(world, &active.event);
    }

    pub fn cancel(&mut self, id: u64, reason: CanvasDragCancel, retain_press: bool) -> bool {
        let Some(state) = self.states.remove(&id) else { return false; };
        if let DragState::Active(active) = state { self.deferred.push((id, active, reason)); }
        if retain_press { self.states.insert(id, DragState::Suppressed); }
        true
    }

    pub fn cancel_all(&mut self, reason: CanvasDragCancel, retain_press: bool) -> bool {
        let ids: Vec<_> = self.states.keys().copied().collect();
        for &id in &ids { self.cancel(id, reason, retain_press); }
        !ids.is_empty()
    }

    pub fn flush(&mut self, frame: &CanvasFrame, world: &mut World) {
        for (_, mut active, reason) in std::mem::take(&mut self.deferred) {
            // DragCapture already cancelled the child press. Record the active receiver's cancellation here.
            if reason == CanvasDragCancel::ReceiverInvalid { self.push_trace(format!("Canvas cancel: reason={reason:?}")); }
            if let Some(zone) = active.hovered { self.zone_event(frame, world, &active, zone, CanvasDragPhase::DropExit); }
            active.event.phase = CanvasDragPhase::DragCancel;
            active.event.outcome = Some(CanvasDropOutcome::Cancelled);
            active.event.cancel_reason = Some(reason);
            if world.get_entity(active.event.source.entity).is_ok() { self.emit(world, &active.event); }
            else { self.push_trace(format!("Canvas drag-abort: source=\"<despawned>\" reason={reason:?}")); }
        }
    }

    pub fn reconcile(&mut self, frame: &CanvasFrame, world: &mut World, changed_owners: &std::collections::HashSet<Entity>) -> Vec<(u64, CanvasCancelReason)> {
        let mut invalid = Vec::new();
        for (&id, state) in &self.states {
            let source = match state { DragState::Pending(p) => p.source, DragState::Active(a) => a.event.source, _ => continue };
            let reason = if frame.view().is_none_or(|view| !view.viewport.is_valid()) {
                Some((CanvasDragCancel::ViewUnavailable, CanvasCancelReason::ViewUnavailable))
            } else if changed_owners.contains(&source.canvas) {
                Some((CanvasDragCancel::ViewChanged, CanvasCancelReason::CameraOwnerChanged))
            } else if !source_valid(frame, world, source) {
                let reason = super::canvas_input::drag_receiver_invalidation(frame, source);
                Some((if matches!(reason, CanvasCancelReason::CanvasInvalid(_)) { CanvasDragCancel::CanvasInvalid } else { CanvasDragCancel::ReceiverInvalid }, reason))
            } else { None };
            if let Some((drag, pointer)) = reason { invalid.push((id, drag, pointer)); }
        }
        for &(id, drag, _) in &invalid { self.cancel(id, drag, true); }
        self.flush(frame, world);
        let active: Vec<_> = self.states.iter().filter_map(|(&id, state)| match state {
            DragState::Active(active) if !active.wheeling => Some((id, active.hit_position)), _ => None,
        }).collect();
        for (id, position) in active { self.update(frame, world, id, position, false, false); }
        for state in self.states.values_mut() {
            if let DragState::Active(active) = state {
                let source = active.event.source;
                if frame.node(source.entity).is_some_and(|node| node.clipped_out) { continue; }
                let mut preview = world.get::<UiDragSource>(source.entity).and_then(|component|
                    crate::canvas_draw::drag::ActiveDragPreview::new(frame, world, source, component, active.press_position));
                if let (Some(next), Some(previous)) = (&mut preview, &active.preview) { next.keep_grab_offset(previous); }
                active.preview = preview;
            }
        }
        invalid.into_iter().map(|(id, _, reason)| (id, reason)).collect()
    }

    fn emit(&mut self, world: &mut World, event: &CanvasDragEvent) -> bool {
        self.count_event(event);
        if event.phase != CanvasDragPhase::Drop { self.record(world, event); }
        bindings::source_phase(world, event);
        self.dispatch.unwrap_or(bindings::dispatch)(world, event)
    }

    fn zone_event(&mut self, frame: &CanvasFrame, world: &mut World, active: &ActiveDrag, zone: CanvasReceiver, phase: CanvasDragPhase) -> bool {
        let event = zone_payload(frame, active, zone, phase, self.counters(zone.entity).commits);
        self.emit(world, &event)
    }

    pub fn wheel_position(&mut self, id: u64, position: [f32; 2]) {
        if let Some(DragState::Active(active)) = self.states.get_mut(&id) { active.event.window_pos = position; active.wheeling = true; }
    }

    pub fn status(&self, id: u64) -> Option<CanvasDragStatus> {
        let capture = match self.states.get(&id)? {
            DragState::Pending(_) => CanvasDragCapture::ButtonPending,
            DragState::Suppressed => CanvasDragCapture::SuppressedUntilRelease,
            DragState::Active(active) => return Some(CanvasDragStatus { capture: CanvasDragCapture::DragCapture, active_source: Some(active.event.source.entity),
                hover_target: active.hovered.map(|zone| zone.entity), ghost_visible: active.preview.is_some() }),
        };
        Some(CanvasDragStatus { capture, ..Default::default() })
    }

    pub fn previews(&self) -> impl Iterator<Item = (&crate::canvas_draw::drag::ActiveDragPreview, [f32; 2])> {
        self.states.values().filter_map(|state| match state {
            DragState::Active(active) => Some((active.preview.as_ref()?, active.event.window_pos)), _ => None,
        })
    }

    pub fn visual(&self, frame: &CanvasFrame, entity: Entity, zone: &UiDropZone) -> DropZoneVisualOverride {
        if !zone.interactable || !frame.group_interactable(entity) { return DropZoneVisualOverride::Disabled; }
        let mut reject = false;
        for state in self.states.values() {
            if let DragState::Active(active) = state && let Some(candidate) = active.candidate && candidate.receiver.entity == entity {
                if candidate.rejection.is_none() { return DropZoneVisualOverride::Accepted; }
                reject = true;
            }
        }
        if reject { DropZoneVisualOverride::Rejected } else { DropZoneVisualOverride::Normal }
    }
}

fn zone_payload(frame: &CanvasFrame, active: &ActiveDrag, zone: CanvasReceiver, phase: CanvasDragPhase, count: u32) -> CanvasDragEvent {
    CanvasDragEvent { phase, drop_zone: Some(zone), drop_local_pos: local(frame, zone.entity, active.event.window_pos), drop_count: count, ..active.event.clone() }
}

fn local(frame: &CanvasFrame, entity: Entity, position: [f32; 2]) -> Option<[f32; 2]> {
    Some(frame.window_to_local(entity, position)?.local)
}

fn ancestor(frame: &CanvasFrame, world: &World, hit: CanvasHitDetail, matches: impl Fn(Entity) -> bool) -> Option<Entity> {
    let mut entity = hit.entity;
    loop {
        if frame.owners.get(&entity).copied() != Some(hit.canvas) && entity != hit.canvas { return None; }
        if matches(entity) { return Some(entity); }
        if entity == hit.canvas { return None; }
        entity = world.get::<ParentEntity>(entity)?.0;
    }
}

pub(crate) fn source_valid(frame: &CanvasFrame, world: &World, source: CanvasReceiver) -> bool {
    world.get::<UiDragSource>(source.entity).is_some_and(|component| component.enabled && component.interactable)
        && frame.node(source.entity).is_some_and(|node| node.canvas == source.canvas && node.effective_group.effective_interactable
            && node.effective_group.effective_blocks_raycasts)
        && live_active(world, source.entity)
}

fn live_active(world: &World, entity: Entity) -> bool {
    let mut entity = entity;
    for _ in 0..=world.entities().len() {
        if world.get_entity(entity).is_err() || world.get::<SceneActive>(entity).is_some_and(|active| !active.0) { return false; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return true; };
        entity = parent.0;
    }
    false
}

fn resolve(frame: &CanvasFrame, world: &World, active: &ActiveDrag) -> Option<Candidate> {
    let hit = frame.hit_test_detail_filtered(active.event.window_pos, |entity| live_active(world, entity))?;
    let entity = ancestor(frame, world, hit, |entity| world.get::<UiDropZone>(entity).is_some_and(|zone| zone.enabled))?;
    let zone = world.get::<UiDropZone>(entity)?;
    let mut channels = zone.accepted_channels.clone();
    normalize_accepted_channels(&mut channels);
    let rejection = if !zone.interactable || !frame.group_interactable(entity) || !frame.group_accepts_pointer(entity) {
        Some(CanvasDropOutcome::RejectedDisabledTarget)
    } else if active.event.source.entity == entity && !zone.allow_self_drop {
        Some(CanvasDropOutcome::RejectedSelfDrop)
    } else if !channels.is_empty() && !channels.contains(&active.event.channel)
    {
        Some(CanvasDropOutcome::RejectedChannelMismatch)
    } else { None };
    Some(Candidate { receiver: CanvasReceiver { entity, canvas: hit.canvas }, rejection })
}

fn entity_name(world: &World, entity: Entity) -> &str {
    world.get::<SceneName>(entity).map_or("<despawned>", |name| name.0.as_str())
}

fn payload_tag(tag: &str) -> String {
    let mut tag = tag.to_owned();
    normalize_payload_tag(&mut tag);
    tag
}
