//! View-local Canvas input. ECS receiver handles carry their generation.

use crate::canvas::{CanvasDiagnostic, CanvasFrame, CanvasHitDetail, CanvasIssue, CanvasLocalPoint, CanvasView};
use crate::canvas_actions::{ButtonHistory, CanvasClick, sync_demo_counters};
use crate::canvas_layout::LayoutDiagnostic;
use crate::canvas_focus::CanvasFocus;
use crate::canvas_nav_input::CanvasNavState;
use crate::canvas_input_field::{CanvasImeEvent, CanvasInputFields, CanvasInputHistory, CanvasKeySample, CanvasTextResult, input_valid};
use crate::canvas_scroll::{self, CanvasScrollStatus, CanvasWheelResult, CanvasWheelSample, ScrollGesture, ScrollLayout, ScrollTarget};
use crate::CanvasControlDiagnostic;
use bevy_ecs::prelude::*;
use me_platform::MouseButton::Left;
use me_scene::UiButton;
use me_ui::UiRect;
use me_ui::pointer::{ButtonPointer, ButtonState, PointerAction, SelectableVisualState};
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
    ScrollCapture,
    Wheel,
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
    pub scroll: Option<CanvasScrollStatus>,
    pub consumed: bool,
    /// A click or scroll changed layout. Refresh extraction before presentation.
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
    input_press: Option<CanvasReceiver>,
    input_selection: Option<([f32; 2], bool)>,
    control_press: bool,
    scroll: ScrollGesture,
    left_down: bool,
}

impl RoutedPointer {
    fn capture(&self) -> Option<CanvasReceiver> { self.scroll.receiver().or(self.input_press).or_else(|| self.button.captured()) }

    fn cancel_child(&mut self, view_id: u64, sample: CanvasPointerSample, reason: CanvasCancelReason) -> Option<CanvasPointerEvent> {
        let capture = self.input_press.take().or_else(|| self.button.captured())?;
        self.input_selection = None;
        self.button.release_capture();
        self.button_capture = false;
        Some(self.cancel_event(view_id, sample, Some(capture), reason))
    }

    fn cancel(&mut self, view_id: u64, sample: CanvasPointerSample, reason: CanvasCancelReason) -> CanvasPointerEvent {
        let event = self.cancel_event(view_id, sample, self.capture(), reason);
        *self = Self::default();
        event
    }

    fn cancel_event(&self, view_id: u64, sample: CanvasPointerSample, capture: Option<CanvasReceiver>, reason: CanvasCancelReason) -> CanvasPointerEvent {
        CanvasPointerEvent {
            view_id, sample: CanvasPointerSample { action: PointerAction::Cancel, ..sample }, hit: None, capture, receiver: capture,
            previous_position: self.position, point: None, previous_point: self.local, click: None, scroll: None, consumed: capture.is_some(),
            layout_changed: false, cancel_reason: capture.map(|_| reason),
        }
    }
}

/// One runtime per Game view. Feed each viewport/extraction before its queued samples or draw.
#[derive(Resource, Default)]
pub struct CanvasRuntime {
    pub(crate) frame: CanvasFrame,
    pub(crate) focus: CanvasFocus,
    pub(crate) nav: CanvasNavState,
    pub(crate) pointer_clicked: bool,
    pub(crate) pointer_ended_edit: bool,
    pointers: HashMap<u64, RoutedPointer>,
    history: HashMap<Entity, ButtonHistory>,
    cancels: Vec<CanvasPointerEvent>,
    new_diagnostics: Vec<CanvasDiagnostic>,
    previous_diagnostics: Vec<CanvasDiagnostic>,
    previous_layout_diagnostics: HashSet<LayoutDiagnostic>,
    new_control_diagnostics: Vec<CanvasControlDiagnostic>,
    previous_control_diagnostics: Vec<CanvasControlDiagnostic>,
    pub(crate) inputs: CanvasInputFields,
    initialize_scrolls: bool,
    initialized_scrolls: HashMap<Entity, ScrollLayout>,
    previous_content_fit_issues: HashMap<u64, HashSet<(Entity, Entity, crate::ContentFitIssueKind, usize)>>,
    new_content_fit_issues: Vec<(u64, crate::ContentFitIssue)>,
    pub(crate) visual_subpass: bool,
}

impl CanvasRuntime {
    pub fn begin_play(&mut self, world: &mut World) {
        self.reset_interaction();
        self.initialize_scrolls = true;
        self.focus.pending_start = true;
        CanvasInputFields::normalize_scene(world);
        sync_demo_counters(world);
    }

    pub fn frame(&self) -> &CanvasFrame { &self.frame }

    /// Supply the same extracted camera and target size used to render this frame.
    pub fn layout_frame(&mut self, world: &mut World, view: impl Into<CanvasView>) -> &CanvasFrame {
        self.layout_frame_with_text(world, view, None)
    }

    pub fn layout_frame_with_text<'a>(&mut self, world: &mut World, view: impl Into<CanvasView>, text: impl Into<Option<&'a mut me_ui::TextEngine>>) -> &CanvasFrame {
        let view = view.into();
        let mut text = text.into();
        let old_id = self.frame.view().map_or(view.id, |old| old.id);
        if old_id != view.id {
            self.cancel_all(CanvasCancelReason::ViewChanged);
            self.clear_focus();
            self.nav.clear_holds();
            self.pointer_clicked = false;
            self.pointer_ended_edit = false;
        }
        self.frame.rebuild_with_text(world, view, text.as_deref_mut());
        if self.initialize_scrolls && view.viewport.is_valid() {
            if canvas_scroll::reconcile_scrolls(&self.frame, world, &mut self.initialized_scrolls) {
                self.frame.rebuild_with_text(world, view, text.as_deref_mut());
            }
            for &entity in self.initialized_scrolls.keys() {
                if let Some(status) = self.scroll_status(world, entity) { canvas_scroll::store_position(world, status); }
            }
        }
        self.sync_focus(world, view);
        self.inputs.refresh(&self.frame, world);
        if view.viewport.is_valid() {
            self.record_diagnostics(view.id);
        }
        self.refresh_pointers(world, view.id);
        &self.frame
    }

    pub(crate) fn refresh_pointers(&mut self, world: &World, view_id: u64) {
        let frame = &self.frame;
        for (&id, pointer) in &mut self.pointers {
            let sample = CanvasPointerSample { pointer_id: id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
            self.cancels.extend(validate_pointer(frame, world, pointer, view_id, sample));
            let hit = pointer.position.and_then(|point| frame.hit_test_detail(point));
            pointer.button.update((!pointer.scroll.consumes_pointer()).then(|| enabled_button(frame, world, hit)).flatten(), PointerAction::Move);
        }
    }

    fn record_diagnostics(&mut self, view_id: u64) {
        if !self.visual_subpass {
            let previous = self.previous_content_fit_issues.entry(view_id).or_default();
            let mut current = HashSet::new();
            for &issue in self.frame.content_fit_issues() {
                let key = (issue.canvas, issue.entity, issue.kind, issue.axis);
                if current.insert(key) && !previous.contains(&key) {
                    tracing::warn!(view_id, canvas_id = issue.canvas.to_bits(), node_id = issue.entity.to_bits(),
                        parent = ?issue.parent, axis = issue.axis, kind = ?issue.kind, "Canvas content fit diagnostic");
                    self.new_content_fit_issues.push((view_id, issue));
                }
            }
            *previous = current;
        }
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
        for now in &self.frame.control_diagnostics {
            if self.previous_control_diagnostics.contains(now) { continue; }
            tracing::warn!(view_id = now.view_id, canvas_id = now.canvas.to_bits(), node_id = now.entity.to_bits(), issue = ?now.issue, "Canvas control diagnostic");
            self.new_control_diagnostics.push(*now);
        }
        self.previous_control_diagnostics.clone_from(&self.frame.control_diagnostics);
    }

    pub fn take_content_fit_diagnostics(&mut self) -> Vec<(u64, crate::ContentFitIssue)> { std::mem::take(&mut self.new_content_fit_issues) }

    pub fn take_diagnostics(&mut self) -> Vec<CanvasDiagnostic> { std::mem::take(&mut self.new_diagnostics) }
    pub fn take_control_diagnostics(&mut self) -> Vec<CanvasControlDiagnostic> { std::mem::take(&mut self.new_control_diagnostics) }
    pub fn take_pointer_cancels(&mut self) -> Vec<CanvasPointerEvent> { std::mem::take(&mut self.cancels) }

    /// Rebuild from the event's own synchronized view, then route the sample.
    pub fn route_pointer_in_view(&mut self, world: &mut World, view: CanvasView, sample: CanvasPointerSample) -> CanvasPointerEvent {
        self.layout_frame(world, view);
        self.route_pointer(world, sample)
    }

    pub fn route_pointer(&mut self, world: &mut World, sample: CanvasPointerSample) -> CanvasPointerEvent {
        let view = self.frame.view();
        let view_id = view.map_or(0, |view| view.id);
        if self.nav.paused {
            return RoutedPointer::default().cancel_event(view_id, sample, None, CanvasCancelReason::Host);
        }
        let mut pointer = self.pointers.remove(&sample.pointer_id).unwrap_or_default();
        if sample.action.cancels_capture() {
            if sample.action == PointerAction::Cancel { self.nav.submit = None; }
            let mut event = pointer.cancel(view_id, sample, CanvasCancelReason::Host);
            if sample.action != PointerAction::Cancel { event.consumed = false; }
            return event;
        }
        self.cancels.extend(validate_pointer(&self.frame, world, &mut pointer, view_id, sample));
        let hit = sample.position.and_then(|point| self.frame.hit_test_detail(point));
        let capture_before = pointer.capture();
        let action = if view.is_some_and(|view| view.viewport.is_valid()) { sample.action } else { PointerAction::Move };
        let input = sample.position.and_then(|position| enabled_input(&self.frame, world, hit, position));
        let press = action == PointerAction::Press(Left) && !pointer.left_down;
        let release = action == PointerAction::Release(Left);
        let button = enabled_button(&self.frame, world, hit);
        if press {
            self.nav.submit = None;
            let same_input = input.is_some_and(|receiver| self.focused_input() == Some(receiver.entity));
            if !same_input {
                self.pointer_ended_edit |= self.focused_input().is_some();
                self.inputs.blur();
                if input.is_none() && button.is_none() { self.clear_focus(); }
                self.inputs.refresh(&self.frame, world);
            }
            pointer.left_down = true;
            pointer.control_press = input.is_some() || button.is_some();
            pointer.input_press = input;
            pointer.input_selection = input.zip(sample.position).and_then(|(receiver, position)| {
                (same_input && self.inputs.is_text_hit(&self.frame, world, receiver.entity, position)).then_some((position, false))
            });
            if pointer.input_selection.is_none() && let (Some(hit), Some(position)) = (hit, sample.position) {
                let targets = canvas_scroll::candidates(&self.frame, world, hit.entity, position);
                if !targets.is_empty() { pointer.scroll = ScrollGesture::Pending { origin: position.into(), targets }; }
            }
        }
        let (scroll_target, scrolled) = self.route_drag(world, &mut pointer, view_id, sample, action);
        let consumed_scroll = pointer.scroll.consumes_pointer() || scroll_target.is_some();
        let consumed_input = pointer.input_press.is_some();
        if let Some((origin, dragging)) = pointer.input_selection && let Some(position) = sample.position
            && ((action == PointerAction::Move && position != origin) || (release && dragging))
            && let Some(receiver) = pointer.input_press
        {
            if !dragging {
                self.pointer_ended_edit |= self.input_is_composing();
                self.inputs.focus_at(&self.frame, world, receiver, origin);
            }
            self.inputs.extend_selection_at(&self.frame, world, receiver, position);
            pointer.input_selection = Some((origin, true));
        }
        let mut clicked_input = false;
        if release {
            let selecting = pointer.input_selection.is_some_and(|(_, dragging)| dragging);
            if !consumed_scroll && !selecting && input == pointer.input_press && let (Some(input), Some(position)) = (input, sample.position) {
                self.pointer_ended_edit |= self.input_is_composing();
                self.inputs.focus_at(&self.frame, world, input, position);
                self.pointer_focus(world, input.entity, true);
                clicked_input = true;
            }
            if pointer.control_press && !clicked_input && !selecting {
                self.clear_focus();
                self.inputs.refresh(&self.frame, world);
            }
            pointer.input_press = None;
            pointer.input_selection = None;
            pointer.control_press = false;
            pointer.scroll = ScrollGesture::Idle;
            pointer.left_down = false;
        }
        let button_target = if consumed_scroll { None } else { button };
        let clicked = pointer.button.update(button_target, action);
        let button_capture = pointer.button_capture;
        if press && pointer.button.captured().is_some() && capture_before.is_none() { pointer.button_capture = true; }
        if pointer.button.captured().is_none() { pointer.button_capture = false; }
        let capture = scroll_target.map(|target| target.receiver).or_else(|| pointer.capture()).or(capture_before);
        let receiver = capture.or_else(|| hit.map(|hit| CanvasReceiver { entity: hit.input.or(hit.button).unwrap_or(hit.entity), canvas: hit.canvas }));
        let point_for = |position: Option<[f32; 2]>| self.frame.window_to_local(receiver?.entity, position?);
        let point = point_for(sample.position);
        let previous_position = pointer.position;
        let previous_point = point_for(previous_position);
        pointer.position = sample.position;
        pointer.local = point;
        pointer.time = sample.time;
        self.pointers.insert(sample.pointer_id, pointer);
        let ui_left = (press || release) && (hit.is_some() || capture_before.is_some());
        let mut event = CanvasPointerEvent {
            view_id, sample, hit, capture, receiver, previous_position, point, previous_point, click: None,
            scroll: None, consumed: consumed_scroll || consumed_input || ui_left, layout_changed: scrolled, cancel_reason: None,
        };
        if let Some(receiver) = clicked.filter(|_| button_capture && !consumed_scroll && !consumed_input) {
            self.pointer_focus(world, receiver.entity, false);
            self.pointer_clicked = true;
            let (click, layout_changed) = self.dispatch_button_click(world, receiver.entity);
            event.click = Some(click);
            event.layout_changed = layout_changed;
        }
        if event.layout_changed && let Some(view) = view { self.layout_frame(world, view); }
        if let Some(target) = scroll_target { event.scroll = self.store_scroll_position(world, target.receiver.entity); }
        event
    }

    fn route_drag(&mut self, world: &mut World, pointer: &mut RoutedPointer, view_id: u64, sample: CanvasPointerSample, action: PointerAction) -> (Option<ScrollTarget>, bool) {
        if !matches!(action, PointerAction::Move | PointerAction::Release(Left)) { return (None, false); }
        let Some(position) = sample.position else { return (None, false); };
        let mut from = pointer.position.unwrap_or(position);
        if let ScrollGesture::Pending { origin, targets } = &pointer.scroll
            && let Some(upgraded) = canvas_scroll::upgrade_drag(&self.frame, world, *origin, position.into(), targets)
        {
            from = origin.to_array();
            self.cancels.extend(pointer.cancel_child(view_id, sample, CanvasCancelReason::ScrollCapture));
            self.pointer_ended_edit |= self.focused_input().is_some();
            self.clear_focus();
            self.inputs.refresh(&self.frame, world);
            pointer.scroll = upgraded;
        }
        let ScrollGesture::Drag { target, axis } = pointer.scroll else { return (None, false); };
        let (changed, ended) = canvas_scroll::geometry_for(&self.frame, world, target)
            .map_or((false, true), |geometry| geometry.drag(world, &mut self.frame, axis, from, position));
        if ended { pointer.scroll = ScrollGesture::Suppressed; }
        (Some(target), changed)
    }

    pub fn route_wheel(&mut self, world: &mut World, sample: CanvasWheelSample) -> CanvasWheelResult {
        if self.nav.paused { return CanvasWheelResult::default(); }
        let Some(hit) = self.frame.hit_test_detail(sample.position) else { return CanvasWheelResult::default(); };
        let Some((geometry, lines)) = canvas_scroll::wheel_target(&self.frame, world, hit.entity, sample) else { return CanvasWheelResult::default(); };
        let view = self.frame.view().unwrap();
        if let Some(pointer) = self.pointers.get_mut(&sample.pointer_id) && pointer.left_down && !pointer.scroll.consumes_pointer() {
            let cancel = CanvasPointerSample { pointer_id: sample.pointer_id, action: PointerAction::Cancel, position: Some(sample.position), time: sample.time };
            self.cancels.extend(pointer.cancel_child(view.id, cancel, CanvasCancelReason::Wheel));
            pointer.scroll = ScrollGesture::Suppressed;
        }
        let layout_changed = geometry.wheel(world, &mut self.frame.fitted_scrolls, lines);
        if layout_changed { self.layout_frame(world, view); }
        let scroll = self.store_scroll_position(world, geometry.target.receiver.entity);
        CanvasWheelResult { consumed: true, scroll, layout_changed }
    }

    pub fn scroll_status(&self, world: &World, entity: Entity) -> Option<CanvasScrollStatus> {
        Some(canvas_scroll::scroll_geometry(&self.frame, world, entity)?.status())
    }

    pub fn active_scroll_drag(&self, pointer_id: u64) -> Option<CanvasReceiver> {
        self.pointers.get(&pointer_id)?.scroll.receiver()
    }

    fn store_scroll_position(&self, world: &mut World, entity: Entity) -> Option<CanvasScrollStatus> {
        let status = self.scroll_status(world, entity)?;
        canvas_scroll::store_position(world, status);
        Some(status)
    }

    pub fn route_key(&mut self, world: &mut World, sample: CanvasKeySample, clipboard: Option<&str>) -> CanvasTextResult {
        self.inputs.route_key(&self.frame, world, sample, clipboard)
    }

    pub fn route_text(&mut self, world: &mut World, text: &str, time: u64) -> CanvasTextResult {
        self.inputs.route_text(&self.frame, world, text, time)
    }

    pub fn route_ime(&mut self, world: &mut World, event: CanvasImeEvent<'_>, time: u64) -> CanvasTextResult {
        self.inputs.route_ime(&self.frame, world, event, time)
    }

    /// Cancel pointer capture and preedit without reverting committed values.
    pub fn focus_lost(&mut self, world: &World) {
        self.cancel_all(CanvasCancelReason::Host);
        self.clear_focus();
        self.focus.pending_start = false;
        self.nav.clear_holds();
        self.pointer_clicked = false;
        self.pointer_ended_edit = false;
        self.inputs.refresh(&self.frame, world);
    }

    /// Set focus for keyboard or controller navigation using the current Canvas frame.
    /// Returns false for an invalid destination and retains the previous focus.
    pub fn set_input_focus(&mut self, world: &World, entity: Option<Entity>) -> bool {
        if let Some(entity) = entity {
            let Some(node) = self.frame.node(entity) else { return false; };
            if !self.inputs.focus(&self.frame, world, CanvasReceiver { canvas: node.canvas, entity }) { return false; }
            self.pointer_focus(world, entity, true);
        } else {
            self.clear_focus();
        }
        self.inputs.refresh(&self.frame, world);
        true
    }

    pub fn focused_input(&self) -> Option<Entity> { self.inputs.focused() }
    pub fn input_is_composing(&self) -> bool { self.inputs.composing() }
    pub fn input_history(&self, world: &World, entity: Entity) -> CanvasInputHistory { self.inputs.history(world, entity) }
    pub fn ime_cursor_area(&self, world: &World) -> Option<UiRect> { self.inputs.ime_cursor_area(&self.frame, world) }
    pub fn click_count(&self, button: Entity) -> u32 { self.history.get(&button).map_or(0, ButtonHistory::count) }

    pub fn hovered_input(&self, world: &World) -> Option<Entity> {
        let pointer = self.pointers.get(&MOUSE_POINTER_ID)?;
        if pointer.scroll.consumes_pointer() { return None; }
        let position = pointer.position?;
        enabled_input(&self.frame, world, self.frame.hit_test_detail(position), position).map(|receiver| receiver.entity)
    }

    /// Capture a live receiver explicitly, for controls that consume drag samples.
    pub fn capture_pointer(&mut self, pointer_id: u64, receiver: CanvasReceiver) -> bool {
        if self.frame.owners.get(&receiver.entity) != Some(&receiver.canvas) { return false; }
        let pointer = self.pointers.entry(pointer_id).or_default();
        if let Some(current) = pointer.capture() { return current == receiver; }
        if pointer.button.captured().is_none() {
            pointer.button.capture(receiver);
            pointer.button_capture = false;
        }
        true
    }

    pub fn release_pointer_capture(&mut self, pointer_id: u64) -> Option<CanvasReceiver> {
        let pointer = self.pointers.get_mut(&pointer_id)?;
        let capture = pointer.capture()?;
        if !matches!(pointer.scroll, ScrollGesture::Idle) { pointer.scroll = ScrollGesture::Suppressed; }
        pointer.input_press = None;
        pointer.input_selection = None;
        pointer.button_capture = false;
        pointer.button.release_capture();
        Some(capture)
    }

    pub fn cancel_pointer_id(&mut self, pointer_id: u64) -> Option<CanvasPointerEvent> {
        let mut pointer = self.pointers.remove(&pointer_id)?;
        pointer.capture()?;
        let sample = CanvasPointerSample { pointer_id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
        Some(pointer.cancel(self.frame.view().map_or(0, |view| view.id), sample, CanvasCancelReason::Host))
    }

    pub fn cancel_pointer(&mut self) {
        self.cancel_all(CanvasCancelReason::Host);
    }

    fn cancel_all(&mut self, reason: CanvasCancelReason) {
        for (id, mut pointer) in self.pointers.drain() {
            if pointer.capture().is_none() { continue; }
            let sample = CanvasPointerSample { pointer_id: id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
            self.cancels.push(pointer.cancel(self.frame.view().map_or(0, |view| view.id), sample, reason));
        }
    }

    pub fn reset_interaction(&mut self) {
        self.cancel_pointer();
        self.history.clear();
        self.pointer_clicked = false;
        self.pointer_ended_edit = false;
        self.focus = CanvasFocus::default();
        self.nav = CanvasNavState::default();
        self.inputs = CanvasInputFields::default();
        self.initialized_scrolls.clear();
        self.initialize_scrolls = false;
        self.frame = CanvasFrame::default();
        self.previous_diagnostics.clear();
        self.previous_layout_diagnostics.clear();
        self.previous_content_fit_issues.clear();
        self.new_content_fit_issues.clear();
        self.new_diagnostics.clear();
        self.previous_control_diagnostics.clear();
        self.new_control_diagnostics.clear();
    }

    /// Compatibility adapter for the single mouse pointer.
    pub fn handle_pointer(&mut self, world: &mut World, position: Option<[f32; 2]>, action: PointerAction) -> Option<CanvasClick> {
        let event = self.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time: 0 });
        if action.cancels_capture() && event.capture.is_some() { self.cancels.push(event); }
        event.click
    }

    pub(crate) fn dispatch_button_click(&mut self, world: &mut World, entity: Entity) -> (CanvasClick, bool) {
        self.history.entry(entity).or_default().dispatch(world, entity)
    }

    pub(crate) fn pointer_press_active(&self) -> bool { self.pointers.values().any(|pointer| pointer.left_down) }

    pub fn selectable_visual_state(&self, world: &World, entity: Entity) -> SelectableVisualState {
        let hovered_input = world.get::<me_scene::UiInputField>(entity).and_then(|_| self.hovered_input(world));
        self.control_visual_state(world, entity, hovered_input)
    }

    pub(crate) fn control_visual_state(&self, world: &World, entity: Entity, hovered_input: Option<Entity>) -> SelectableVisualState {
        let focused = self.focused_entity() == Some(entity) || self.focused_input() == Some(entity);
        let latched = self.nav.submit.is_some_and(|latch| latch.entity == entity);
        if let Some(field) = world.get::<me_scene::UiInputField>(entity) {
            let hovered = hovered_input == Some(entity);
            let pressed = hovered && self.pointers.get(&MOUSE_POINTER_ID).is_some_and(|pointer| pointer.input_press.is_some_and(|receiver| receiver.entity == entity));
            return SelectableVisualState::resolve(field.interactable, pressed, focused, hovered);
        }
        let enabled = world.get::<UiButton>(entity).is_none_or(|button| button.interactable);
        if let (Some(pointer), Some(&canvas)) = (self.pointers.get(&MOUSE_POINTER_ID), self.frame.owners.get(&entity)) {
            return pointer.button.selectable_state(CanvasReceiver { entity, canvas }, enabled, focused, latched);
        }
        SelectableVisualState::resolve(enabled, latched, focused, false)
    }

    pub fn button_state(&self, entity: Entity, interactable: bool) -> ButtonState {
        if !interactable { return ButtonState::Disabled; }
        match (self.pointers.get(&MOUSE_POINTER_ID), self.frame.owners.get(&entity)) {
            (Some(pointer), Some(&canvas)) => pointer.button.state(CanvasReceiver { entity, canvas }, true),
            _ => ButtonState::Normal,
        }
    }
}

fn validate_pointer(frame: &CanvasFrame, world: &World, pointer: &mut RoutedPointer, view_id: u64, sample: CanvasPointerSample) -> Option<CanvasPointerEvent> {
    let invalid = match &pointer.scroll {
        ScrollGesture::Drag { target, axis } => canvas_scroll::geometry_for(frame, world, *target)
            .is_none_or(|geometry| !geometry.can_drag(*axis)).then_some(target.receiver),
        _ => None,
    }.or_else(|| pointer.input_press.filter(|&receiver| !input_valid(frame, world, receiver)))
        .or_else(|| pointer.button.captured().filter(|&receiver| !valid_capture(frame, world, receiver, pointer.button_capture)));
    let receiver = invalid?;
    let reason = invalidation_reason(frame, receiver);
    let was_down = pointer.left_down;
    let event = pointer.cancel(view_id, sample, reason);
    if was_down {
        pointer.left_down = true;
        pointer.scroll = ScrollGesture::Suppressed;
    }
    Some(event)
}

fn enabled_input(frame: &CanvasFrame, world: &World, hit: Option<CanvasHitDetail>, position: [f32; 2]) -> Option<CanvasReceiver> {
    let hit = hit?;
    let receiver = CanvasReceiver { entity: hit.input?, canvas: hit.canvas };
    if !input_valid(frame, world, receiver) { return None; }
    let point = frame.window_to_local(receiver.entity, position)?;
    (point.in_view && point.in_frustum && point.in_rect && point.in_clip).then_some(receiver)
}

fn enabled_button(frame: &CanvasFrame, world: &World, hit: Option<CanvasHitDetail>) -> Option<CanvasReceiver> {
    let hit = hit?;
    let entity = hit.button?;
    let receiver = CanvasReceiver { entity, canvas: hit.canvas };
    valid_capture(frame, world, receiver, true).then_some(receiver)
}

fn valid_capture(frame: &CanvasFrame, world: &World, receiver: CanvasReceiver, button: bool) -> bool {
    frame.active_in_world(world, receiver.entity, receiver.canvas)
        && (!button || (world.get::<UiButton>(receiver.entity).is_some_and(|button| button.interactable)
            && frame.clipped_screen_rect(receiver.entity).is_some()))
}

fn invalidation_reason(frame: &CanvasFrame, receiver: CanvasReceiver) -> CanvasCancelReason {
    if frame.view().is_none_or(|view| !view.viewport.is_valid()) {
        return CanvasCancelReason::ViewUnavailable;
    }
    frame.diagnostics().iter().find(|diagnostic| {
        diagnostic.canvas == receiver.canvas && (diagnostic.entity == receiver.canvas || diagnostic.entity == receiver.entity)
    }).map_or(CanvasCancelReason::ReceiverInvalid, |diagnostic| CanvasCancelReason::CanvasInvalid(diagnostic.reason))
}
