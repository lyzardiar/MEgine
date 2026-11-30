//! View-local Canvas input. ECS receiver handles carry their generation.

use crate::canvas::{CanvasDiagnostic, CanvasFrame, CanvasHitDetail, CanvasIssue, CanvasLocalPoint, CanvasView};
use crate::canvas_actions::{ButtonHistory, CanvasClick, sync_demo_counters};
use crate::canvas_layout::LayoutDiagnostic;
use bevy_ecs::prelude::*;
use me_scene::UiButton;
use me_ui::pointer::{ButtonPointer, ButtonState, PointerAction};
use std::collections::{HashMap, HashSet};

pub const MOUSE_POINTER_ID: u64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasReceiver {
    pub entity: Entity,
    pub canvas: Entity,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasPointerSample {
    pub pointer_id: u64,
    pub action: PointerAction,
    /// Physical window coordinates, when the host has a current pointer position.
    pub position: Option<[f32; 2]>,
    /// Host clock or replay timestamp.
    pub time: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasCancelReason {
    Host,
    ViewChanged,
    ViewUnavailable,
    ReceiverInvalid,
    CanvasInvalid(CanvasIssue),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasPointerEvent {
    pub view_id: u64,
    pub sample: CanvasPointerSample,
    pub hit: Option<CanvasHitDetail>,
    pub capture: Option<CanvasReceiver>,
    pub receiver: Option<CanvasReceiver>,
    pub previous_position: Option<[f32; 2]>,
    pub point: Option<CanvasLocalPoint>,
    pub previous_point: Option<CanvasLocalPoint>,
    pub click: Option<CanvasClick>,
    /// The click changed scene activation. The host should refresh extraction before presentation.
    pub layout_changed: bool,
    pub cancel_reason: Option<CanvasCancelReason>,
}

#[derive(Default)]
struct RoutedPointer {
    button: ButtonPointer<CanvasReceiver>,
    position: Option<[f32; 2]>,
    local: Option<CanvasLocalPoint>,
    time: u64,
    /// The Button compatibility path only commits clicks for button-initiated capture.
    button_capture: bool,
}

impl RoutedPointer {
    fn cancel(&mut self, view_id: u64, sample: CanvasPointerSample, reason: CanvasCancelReason) -> CanvasPointerEvent {
        let capture = self.button.captured();
        let event = CanvasPointerEvent {
            view_id, sample: CanvasPointerSample { action: PointerAction::Cancel, ..sample }, hit: None, capture, receiver: capture,
            previous_position: self.position, point: None, previous_point: self.local, click: None,
            layout_changed: false, cancel_reason: capture.map(|_| reason),
        };
        *self = Self::default();
        event
    }
}

/// One runtime per Game view. Feed each viewport/extraction before its queued samples or draw.
#[derive(Resource, Default)]
pub struct CanvasRuntime {
    frame: CanvasFrame,
    pointers: HashMap<u64, RoutedPointer>,
    history: HashMap<Entity, ButtonHistory>,
    cancels: Vec<CanvasPointerEvent>,
    new_diagnostics: Vec<CanvasDiagnostic>,
    previous_diagnostics: Vec<CanvasDiagnostic>,
    previous_layout_diagnostics: HashSet<LayoutDiagnostic>,
}

impl CanvasRuntime {
    pub fn begin_play(&mut self, world: &mut World) {
        self.reset_interaction();
        sync_demo_counters(world);
    }

    pub fn frame(&self) -> &CanvasFrame { &self.frame }

    /// Supply the same extracted camera and target size used to render this frame.
    pub fn layout_frame(&mut self, world: &mut World, view: impl Into<CanvasView>) -> &CanvasFrame {
        let view = view.into();
        let old_id = self.frame.view().map_or(view.id, |old| old.id);
        if old_id != view.id { self.cancel_all(CanvasCancelReason::ViewChanged); }
        self.frame.rebuild(world, view);
        if view.viewport.is_valid() {
            self.record_diagnostics();
        }
        let frame = &self.frame;
        for (&id, pointer) in &mut self.pointers {
            if let Some(capture) = pointer.button.captured() && !valid_capture(frame, world, capture, pointer.button_capture) {
                let sample = CanvasPointerSample { pointer_id: id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
                self.cancels.push(pointer.cancel(view.id, sample, invalidation_reason(frame, capture)));
                continue;
            }
            let hit = pointer.position.and_then(|point| frame.hit_test_detail(point));
            pointer.button.update(enabled_button(world, hit), PointerAction::Move);
        }
        &self.frame
    }

    fn record_diagnostics(&mut self) {
        for now in &self.frame.diagnostics {
            if self.previous_diagnostics.iter().any(|old| {
                old.view_id == now.view_id && old.canvas == now.canvas && old.entity == now.entity
                    && old.mode == now.mode && old.reason == now.reason && old.binding == now.binding
            }) {
                continue;
            }
            tracing::warn!(view_id = now.view_id, canvas_id = now.canvas.to_bits(), node_id = now.entity.to_bits(),
                canvas = %now.name, mode = ?now.mode, binding_id = ?now.binding_id(), reason = ?now.reason, "Canvas layout failed");
            self.new_diagnostics.push(now.clone());
        }
        self.previous_diagnostics.clone_from(&self.frame.diagnostics);

        let mut current = HashSet::new();
        for &warning in self.frame.layout_diagnostics() {
            if current.insert(warning) && !self.previous_layout_diagnostics.contains(&warning) {
                tracing::warn!(view_id = warning.view_id, canvas_id = warning.canvas.to_bits(), node_id = warning.entity.to_bits(),
                    field = warning.field, clamped_to = warning.clamped_to, "Canvas auto layout clamped an invalid value");
            }
        }
        self.previous_layout_diagnostics = current;
    }

    pub fn take_diagnostics(&mut self) -> Vec<CanvasDiagnostic> { std::mem::take(&mut self.new_diagnostics) }
    pub fn take_pointer_cancels(&mut self) -> Vec<CanvasPointerEvent> { std::mem::take(&mut self.cancels) }

    /// Rebuild from the event's own synchronized view, then route the sample.
    pub fn route_pointer_in_view(&mut self, world: &mut World, view: CanvasView, sample: CanvasPointerSample) -> CanvasPointerEvent {
        self.layout_frame(world, view);
        self.route_pointer(world, sample)
    }

    pub fn route_pointer(&mut self, world: &mut World, sample: CanvasPointerSample) -> CanvasPointerEvent {
        let view = self.frame.view();
        let view_id = view.map_or(0, |view| view.id);
        let pointer = self.pointers.entry(sample.pointer_id).or_default();
        if sample.action.cancels_capture() { return pointer.cancel(view_id, sample, CanvasCancelReason::Host); }
        if let Some(capture) = pointer.button.captured() && !valid_capture(&self.frame, world, capture, pointer.button_capture) {
            let cancel = CanvasPointerSample { action: PointerAction::Cancel, ..sample };
            self.cancels.push(pointer.cancel(view_id, cancel, invalidation_reason(&self.frame, capture)));
        }
        let hit = sample.position.and_then(|point| self.frame.hit_test_detail(point));
        let capture_before = pointer.button.captured();
        let action = if view.is_some_and(|view| view.viewport.is_valid()) { sample.action } else { PointerAction::Move };
        let clicked = pointer.button.update(enabled_button(world, hit), action);
        let capture_after = pointer.button.captured();
        let button_capture = pointer.button_capture;
        if capture_before.is_none() && capture_after.is_some() { pointer.button_capture = true; }
        if capture_after.is_none() { pointer.button_capture = false; }
        let capture = capture_before.or(capture_after);
        let receiver = capture.or_else(|| hit.map(|hit| CanvasReceiver { entity: hit.button.unwrap_or(hit.entity), canvas: hit.canvas }));
        let point_for = |position: Option<[f32; 2]>| self.frame.window_to_local(receiver?.entity, position?);
        let point = point_for(sample.position);
        let previous_position = pointer.position;
        let previous_point = point_for(previous_position);
        pointer.position = sample.position;
        pointer.local = point;
        pointer.time = sample.time;
        let mut event = CanvasPointerEvent {
            view_id, sample, hit, capture, receiver, previous_position, point, previous_point, click: None, layout_changed: false, cancel_reason: None,
        };
        if let Some(receiver) = clicked.filter(|_| button_capture) {
            let (click, layout_changed) = self.history.entry(receiver.entity).or_default().dispatch(world, receiver.entity);
            event.click = Some(click);
            event.layout_changed = layout_changed;
            if layout_changed && let Some(view) = view { self.layout_frame(world, view); }
        }
        event
    }

    /// Capture a live receiver explicitly, for controls that consume drag samples.
    pub fn capture_pointer(&mut self, pointer_id: u64, receiver: CanvasReceiver) -> bool {
        if self.frame.owners.get(&receiver.entity) != Some(&receiver.canvas) { return false; }
        let pointer = self.pointers.entry(pointer_id).or_default();
        if pointer.button.captured().is_some_and(|current| current != receiver) { return false; }
        if pointer.button.captured().is_none() {
            pointer.button.capture(receiver);
            pointer.button_capture = false;
        }
        true
    }

    pub fn release_pointer_capture(&mut self, pointer_id: u64) -> Option<CanvasReceiver> {
        let pointer = self.pointers.get_mut(&pointer_id)?;
        pointer.button_capture = false;
        pointer.button.release_capture()
    }

    pub fn cancel_pointer_id(&mut self, pointer_id: u64) -> Option<CanvasPointerEvent> {
        let mut pointer = self.pointers.remove(&pointer_id)?;
        pointer.button.captured()?;
        let sample = CanvasPointerSample { pointer_id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
        Some(pointer.cancel(self.frame.view().map_or(0, |view| view.id), sample, CanvasCancelReason::Host))
    }

    pub fn cancel_pointer(&mut self) {
        self.cancel_all(CanvasCancelReason::Host);
    }

    fn cancel_all(&mut self, reason: CanvasCancelReason) {
        for (id, mut pointer) in self.pointers.drain() {
            if pointer.button.captured().is_none() { continue; }
            let sample = CanvasPointerSample { pointer_id: id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
            self.cancels.push(pointer.cancel(self.frame.view().map_or(0, |view| view.id), sample, reason));
        }
    }

    pub fn reset_interaction(&mut self) {
        self.cancel_pointer();
        self.history.clear();
        self.frame = CanvasFrame::default();
        self.previous_diagnostics.clear();
        self.previous_layout_diagnostics.clear();
        self.new_diagnostics.clear();
    }

    /// Compatibility adapter for the single mouse pointer.
    pub fn handle_pointer(&mut self, world: &mut World, position: Option<[f32; 2]>, action: PointerAction) -> Option<CanvasClick> {
        let event = self.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time: 0 });
        if action.cancels_capture() && event.capture.is_some() { self.cancels.push(event); }
        event.click
    }

    pub fn button_state(&self, entity: Entity, interactable: bool) -> ButtonState {
        if !interactable { return ButtonState::Disabled; }
        match (self.pointers.get(&MOUSE_POINTER_ID), self.frame.owners.get(&entity)) {
            (Some(pointer), Some(&canvas)) => pointer.button.state(CanvasReceiver { entity, canvas }, true),
            _ => ButtonState::Normal,
        }
    }
}

fn enabled_button(world: &World, hit: Option<CanvasHitDetail>) -> Option<CanvasReceiver> {
    let hit = hit?;
    let entity = hit.button?;
    world.get::<UiButton>(entity)?.interactable.then_some(CanvasReceiver { entity, canvas: hit.canvas })
}

fn valid_capture(frame: &CanvasFrame, world: &World, receiver: CanvasReceiver, button: bool) -> bool {
    frame.owners.get(&receiver.entity) == Some(&receiver.canvas) && world.get_entity(receiver.entity).is_ok()
        && (!button || world.get::<UiButton>(receiver.entity).is_some_and(|button| button.interactable))
}

fn invalidation_reason(frame: &CanvasFrame, receiver: CanvasReceiver) -> CanvasCancelReason {
    if frame.view().is_none_or(|view| !view.viewport.is_valid()) {
        return CanvasCancelReason::ViewUnavailable;
    }
    frame.diagnostics().iter().find(|diagnostic| {
        diagnostic.canvas == receiver.canvas && (diagnostic.entity == receiver.canvas || diagnostic.entity == receiver.entity)
    }).map_or(CanvasCancelReason::ReceiverInvalid, |diagnostic| CanvasCancelReason::CanvasInvalid(diagnostic.reason))
}
