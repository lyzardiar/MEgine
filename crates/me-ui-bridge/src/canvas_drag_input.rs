//! Shared drag input and Tooltip capture boundaries.

use super::*;
use super::touch_route::touch_dpi;
use crate::canvas_drag_drop::DragState;
use crate::{CanvasDragCancel, CanvasDragCapture, CanvasDragCounters, CanvasDragDispatch, CanvasDragStatus};
use me_platform::MouseButton;
use me_ui::drag_drop::{DragScrollConflictPolicy, axis_split_scroll_wins, crosses_drag_threshold};

pub use self::boundary::TooltipInputBoundary;
#[path = "canvas_drag_input/boundary.rs"]
mod boundary;
pub(super) use boundary::TooltipInput;

impl CanvasRuntime {
    fn route_canvas_wheel(&mut self, world: &mut World, sample: CanvasWheelSample) -> CanvasWheelResult {
        if self.nav.paused { return CanvasWheelResult::default(); }
        self.refresh_virtual_input(world);
        if self.standard.playing {
            let result = self.standard.dropdown.wheel(&self.frame, world, sample);
            let consumed = result.consumed;
            let layout_changed = self.apply_dropdown(world, result);
            if consumed { return CanvasWheelResult { consumed, layout_changed, scroll: None }; }
            if self.pointers.get(&sample.pointer_id).is_some_and(|pointer| pointer.pressed_row.is_none() && pointer.slider.pressed_receiver().is_some() || pointer.scrollbar.pressed_receiver().is_some()) {
                return CanvasWheelResult { consumed: true, ..Default::default() };
            }
        }
        let Some(hit) = self.frame.hit_test_detail(sample.position) else { return CanvasWheelResult::default(); };
        let bar = self.standard.playing.then(|| canvas_scrollbar_input::hit_owner(&self.frame, world, hit.entity, sample.position)).flatten();
        if let Some(owner) = bar && let Some((target, progress)) = canvas_scrollbar_input::wheel_progress(&self.frame, world, owner, sample) {
            if canvas_scrollbar_input::actionable_status(&self.frame, world, owner).is_some_and(|status| self.scrollbar_busy(world, Some(sample.pointer_id), status)) {
                return CanvasWheelResult { consumed: true, ..Default::default() };
            }
            let layout_changed = self.set_scrollbar_progress(world, owner, progress, CanvasScrollbarChangeSource::TrackWheel);
            return CanvasWheelResult { consumed: true, layout_changed, scroll: self.scroll_status(world, target) };
        }
        if bar.is_none_or(|owner| !self.frame.group_interactable(owner)) && self.frame.hit_shields(hit.entity) {
            return CanvasWheelResult { consumed: true, ..Default::default() };
        }
        let Some((geometry, mut lines)) = canvas_scroll::wheel_target(&self.frame, world, hit.entity, sample) else { return CanvasWheelResult::default(); };
        let owner = geometry.target.receiver.entity;
        if self.scroll_channel_busy(world, Some(sample.pointer_id), owner, canvas_scroll::ScrollAxis::Horizontal) { lines.x = 0.0; }
        if self.scroll_channel_busy(world, Some(sample.pointer_id), owner, canvas_scroll::ScrollAxis::Vertical) { lines.y = 0.0; }
        if lines == me_base::Vec2::ZERO { return CanvasWheelResult { consumed: true, ..Default::default() }; }
        let Some(view) = self.frame.view() else { return CanvasWheelResult::default(); };
        let before = self.viewport_scrollbar_sample(world, geometry.target.receiver.entity);
        let layout_changed = geometry.wheel(world, &mut self.frame.fitted_scrolls, lines);
        if layout_changed && let Some(owner) = self.virtual_list_owner_for_scroll(geometry.target.receiver.entity) {
            self.cancel_virtual_list_presses(owner, CanvasCancelReason::Wheel);
        }
        if self.drag_drop.active(sample.pointer_id).is_none() && let Some(pointer) = self.pointers.get_mut(&sample.pointer_id) && pointer.left_down && pointer.pressed_row.is_none() && !pointer.scroll.consumes_pointer() {
            let cancel = CanvasPointerSample { pointer_id: sample.pointer_id, action: PointerAction::Cancel, position: Some(sample.position), time: sample.time };
            if sample.pointer_id == MOUSE_POINTER_ID { self.triggers.cancel(CanvasCancelReason::Wheel); }
            self.cancels.extend(pointer.cancel_child(view.id, cancel, CanvasCancelReason::Wheel));
            pointer.scroll = ScrollGesture::Suppressed;
        }
        if layout_changed { self.relayout(world, view); }
        let scroll = self.store_scroll_position(world, geometry.target.receiver.entity);
        if layout_changed { self.finish_viewport_scrollbar_sample(world, before, CanvasScrollbarChangeSource::ViewportWheel); }
        CanvasWheelResult { consumed: true, scroll, layout_changed }
    }

}

impl CanvasRuntime {
    pub fn canvas_drag_status(&self, pointer_id: u64) -> CanvasDragStatus {
        if let Some(status) = self.drag_drop.status(pointer_id) { return status; }
        let capture = match self.pointers.get(&pointer_id) {
            Some(pointer) if matches!(pointer.scroll, ScrollGesture::Suppressed) => CanvasDragCapture::SuppressedUntilRelease,
            Some(pointer) if pointer.scroll.receiver().is_some() => CanvasDragCapture::ScrollCapture,
            _ => CanvasDragCapture::Idle,
        };
        CanvasDragStatus { capture, ..Default::default() }
    }

    pub fn canvas_drag_counters(&self, entity: Entity) -> CanvasDragCounters { self.drag_drop.counters(entity) }
    pub fn take_canvas_drag_trace(&mut self) -> Vec<String> { self.drag_drop.take_trace() }

    pub fn canvas_drag_trace_step(&self, world: &World, step: usize, pointer_id: u64) -> Vec<String> {
        self.drag_drop.step(&self.frame, world, step, self.canvas_drag_status(pointer_id))
    }

    pub fn canvas_drag_trace_after<'a>(&'a self, sequence: &mut u64) -> impl Iterator<Item = &'a str> {
        self.drag_drop.trace_after(sequence)
    }

    pub fn set_canvas_drag_dispatch(&mut self, dispatch: Option<CanvasDragDispatch>) { self.drag_drop.dispatch = dispatch; }

    pub fn reset_canvas_drag_silently(&mut self) {
        for id in self.drag_drop.states.keys() { self.pointers.remove(id); }
        self.drag_drop.reset();
        self.tooltip_input.reset();
    }

    pub fn consume_canvas_drag_cancel(&mut self, world: &mut World, reason: CanvasDragCancel) -> bool {
        let retain = !matches!(reason, CanvasDragCancel::ViewChanged | CanvasDragCancel::ViewUnavailable);
        let ids: Vec<_> = self.drag_drop.states.keys().copied().collect();
        let consumed = self.drag_drop.cancel_all(reason, retain);
        if consumed {
            self.tooltip_require_move();
            for id in ids { self.strip_drag_press(id, CanvasCancelReason::Host, retain); }
        }
        self.drag_drop.flush(&self.frame, world);
        consumed
    }

    /// Use when the host holds a mutable world so cancellation callbacks run on the focus-loss sample.
    pub fn focus_lost_with_drag(&mut self, world: &mut World) {
        self.focus_lost(world);
        self.drag_drop.flush(&self.frame, world);
    }

    pub fn tooltip_input_boundary(&self) -> TooltipInputBoundary {
        let suppressed_by_capture = !self.tooltip_input.held.is_empty() || self.open_dropdown().is_some()
            || !self.touches.is_empty() || self.drag_drop.states.contains_key(&MOUSE_POINTER_ID)
            || self.pointers.get(&MOUSE_POINTER_ID).is_some_and(|pointer| pointer.left_down || pointer.active_receiver().is_some());
        TooltipInputBoundary { suppressed_by_capture, ..self.tooltip_input.boundary }
    }

    pub(crate) fn tooltip_require_move(&mut self) { self.tooltip_input.require_move(); }

    pub(super) fn track_tooltip_pointer(&mut self, sample: CanvasPointerSample) {
        let suppressed = self.tooltip_input_boundary().suppressed_by_capture;
        let input = &mut self.tooltip_input;
        match sample.action {
            PointerAction::Press(button) => {
                input.held.insert((sample.pointer_id, button));
                if sample.position.is_some() { input.boundary.position = sample.position; }
                input.require_move();
            }
            PointerAction::Release(button) => { input.held.remove(&(sample.pointer_id, button)); }
            PointerAction::Move => {
                input.boundary.position = sample.position;
                if !suppressed || sample.position.is_none() { input.boundary.requires_external_move = sample.position.is_none(); }
            }
            PointerAction::Cancel => input.reset(),
        }
    }

    fn strip_drag_press(&mut self, id: u64, reason: CanvasCancelReason, retain: bool) {
        if let Some(mut pointer) = self.pointers.remove(&id) {
            let sample = CanvasPointerSample { pointer_id: id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
            self.cancels.extend(pointer.cancel_child(self.frame.view().map_or(0, |view| view.id), sample, reason));
            if retain { pointer.suppress(); self.pointers.insert(id, pointer); }
        }
    }

    pub(super) fn reconcile_drag_layout(&mut self, world: &mut World, changed_owners: &HashSet<Entity>) {
        if self.visual_subpass { return; }
        if self.frame.view().is_none_or(|view| !view.viewport.is_valid()) { self.tooltip_input.reset(); }
        self.tooltip_input.track_scrolls(&self.frame, world);
        let active: HashMap<_, _> = self.pointer_down_order.iter().filter_map(|&id| Some((id, self.drag_drop.active(id)?))).collect();
        for (id, reason) in self.drag_drop.reconcile(&self.frame, world, changed_owners) {
            if let Some(&source) = active.get(&id) && let Some(pointer) = self.pointers.get(&id) {
                let sample = CanvasPointerSample { pointer_id: id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
                self.cancels.push(pointer.cancel_event(self.frame.view().map_or(0, |view| view.id), sample, Some(source), reason));
            }
            self.strip_drag_press(id, reason, true);
        }
    }

    pub(super) fn route_existing_drag(&mut self, world: &mut World, view_id: u64, sample: CanvasPointerSample) -> Option<CanvasPointerEvent> {
        self.drag_drop.flush(&self.frame, world);
        let id = sample.pointer_id;
        let state = self.drag_drop.states.get(&id)?;
        if matches!(state, DragState::Suppressed) {
            if matches!(sample.action, PointerAction::Release(Left) | PointerAction::Cancel) {
                self.drag_drop.states.remove(&id);
                self.pointers.remove(&id);
            }
            return Some(drag_event(view_id, sample, None, false));
        }
        let reason = match sample.action {
            PointerAction::Press(MouseButton::Right) => Some((CanvasDragCancel::RightClick, true)),
            PointerAction::Cancel => Some((CanvasDragCancel::Host, false)),
            _ => None,
        };
        let capture = self.drag_drop.active(id);
        if let Some((reason, retain)) = reason {
            self.drag_drop.cancel(id, reason, retain);
            self.strip_drag_press(id, CanvasCancelReason::Host, retain);
            self.drag_drop.flush(&self.frame, world);
            return Some(CanvasPointerEvent { cancel_reason: capture.map(|_| CanvasCancelReason::Host), ..drag_event(view_id, sample, capture, true) });
        }
        let capture = capture?;
        if !crate::canvas_drag_drop::source_valid(&self.frame, world, capture) {
            self.drag_drop.cancel(id, CanvasDragCancel::ReceiverInvalid, sample.action != PointerAction::Release(Left));
            self.strip_drag_press(id, CanvasCancelReason::ReceiverInvalid, sample.action != PointerAction::Release(Left));
            self.drag_drop.flush(&self.frame, world);
            let cancel = CanvasPointerSample { action: PointerAction::Cancel, ..sample };
            return Some(CanvasPointerEvent { cancel_reason: Some(CanvasCancelReason::ReceiverInvalid), ..drag_event(view_id, cancel, Some(capture), true) });
        }
        match sample.action {
            PointerAction::Move => self.drag_drop.update(&self.frame, world, id, sample.position, true, false),
            PointerAction::Release(Left) => {
                self.drag_drop.release(&self.frame, world, id, sample.position);
                self.pointers.remove(&id);
            }
            _ => return Some(drag_event(view_id, sample, Some(capture), false)),
        }
        if let Some(view) = self.frame.view() { self.relayout(world, view); }
        Some(drag_event(view_id, sample, Some(capture), true))
    }

    pub(super) fn arbitrate_canvas_drag(&mut self, world: &mut World, pointer: &mut RoutedPointer, view_id: u64, sample: CanvasPointerSample) -> Option<CanvasPointerEvent> {
        let id = sample.pointer_id;
        let Some(DragState::Pending(pending)) = self.drag_drop.states.get_mut(&id) else { return None; };
        if sample.action != PointerAction::Move { return None; }
        let position = sample.position?;
        let delta = [position[0] - pending.origin[0], position[1] - pending.origin[1]];
        if !pending.source_locked && pending.policy == DragScrollConflictPolicy::AxisSplit
            && let ScrollGesture::Pending { targets, .. } = &pointer.scroll
            && let Some((&target, geometry)) = targets.iter().find_map(|target| canvas_scroll::pointer_geometry(&self.frame, world, *target).map(|geometry| (target, geometry)))
        {
            use canvas_scroll::ScrollAxis::{Horizontal, Vertical};
            let horizontal = geometry.supports(Horizontal);
            let vertical = geometry.supports(Vertical);
            match axis_split_scroll_wins(delta, pending.threshold, geometry.threshold() * touch_dpi(&self.frame, id), horizontal, vertical) {
                Some(true) => {
                    let axis = if horizontal { Horizontal } else { Vertical };
                    pointer.position = Some(pending.origin);
                    let cancel = pointer.cancel_child(view_id, sample, CanvasCancelReason::ScrollCapture)
                        .unwrap_or_else(|| pointer.cancel_event(view_id, sample, Some(target.receiver), CanvasCancelReason::ScrollCapture));
                    self.cancels.push(cancel);
                    let gesture = if geometry.can_drag(axis) { ScrollGesture::Drag { target, axis } } else { ScrollGesture::Suppressed };
                    pointer.scroll = self.claim_scroll_channel(world, id, gesture);
                    self.drag_drop.states.remove(&id);
                    return None;
                }
                Some(false) => pending.source_locked = true,
                None => return None,
            }
        }
        if !pending.source_locked && !crosses_drag_threshold(delta, pending.threshold) { return None; }
        let source = pending.source;
        if !crate::canvas_drag_drop::source_valid(&self.frame, world, source) {
            self.drag_drop.cancel(id, CanvasDragCancel::ReceiverInvalid, true);
            self.cancels.extend(pointer.cancel_child(view_id, sample, CanvasCancelReason::ReceiverInvalid));
            pointer.suppress();
            return Some(drag_event(view_id, sample, None, true));
        }
        let cancel = pointer.cancel_child(view_id, sample, CanvasCancelReason::DragCapture)
            .unwrap_or_else(|| pointer.cancel_event(view_id, sample, Some(source), CanvasCancelReason::DragCapture));
        self.cancels.push(cancel);
        pointer.scroll = ScrollGesture::Idle;
        pointer.press_hit = None;
        pointer.position = Some(position);
        self.drag_drop.begin(&self.frame, world, id, position);
        self.drag_drop.update(&self.frame, world, id, Some(position), true, false);
        if let Some(view) = self.frame.view() { self.relayout(world, view); }
        Some(drag_event(view_id, sample, Some(source), true))
    }

    pub fn route_wheel(&mut self, world: &mut World, sample: CanvasWheelSample) -> CanvasWheelResult {
        me_base::canvas_layout_probe::input_dispatch();
        self.publish_script_scrolls_before_input(world);
        self.refresh_sibling_order(world);
        let boundary = self.begin_trigger_input();
        self.tooltip_require_move();
        let id = sample.pointer_id;
        let pending = self.drag_drop.pending(id);
        let active = self.drag_drop.active(id).is_some();
        if pending {
            self.drag_drop.cancel(id, CanvasDragCancel::Host, true);
            self.strip_drag_press(id, CanvasCancelReason::Wheel, true);
        }
        if active { self.drag_drop.wheel_position(id, sample.position); }
        let mut result = self.route_canvas_wheel(world, sample);
        if active { self.drag_drop.update(&self.frame, world, id, Some(sample.position), false, true); }
        result.consumed |= pending || active;
        self.finish_trigger_boundary(world, boundary);
        result.layout_changed |= self.refresh_sibling_order(world);
        result
    }
}

fn drag_event(view_id: u64, sample: CanvasPointerSample, capture: Option<CanvasReceiver>, layout_changed: bool) -> CanvasPointerEvent {
    CanvasPointerEvent { capture, receiver: capture, layout_changed, cancel_reason: None, ..RoutedPointer::suppressed_event(view_id, sample) }
}
