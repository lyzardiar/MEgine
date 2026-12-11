//! Contact ownership and focus arbitration for the shared Canvas router.

use super::*;
use crate::canvas_scroll::ScrollAxis;

pub(super) struct TouchRoute {
    pub view_id: u64,
    pub consumed: bool,
}

pub(super) fn touch_dpi(frame: &CanvasFrame, id: u64) -> f32 {
    if id == MOUSE_POINTER_ID { 1.0 } else { frame.view().map_or(1.0, |view| view.viewport.dpi_scale.max(1.0)) }
}

impl CanvasRuntime {
    pub fn pointer_suppressed(&self, id: u64) -> bool {
        self.pointers.get(&id).is_some_and(|pointer| matches!(pointer.scroll, ScrollGesture::Suppressed))
            || matches!(self.drag_drop.states.get(&id), Some(crate::canvas_drag_drop::DragState::Suppressed))
    }

    pub fn slider_writer(&self, entity: Entity) -> Option<u64> {
        self.pointers.iter().find_map(|(&id, pointer)| {
            pointer.slider.pressed_receiver().is_some_and(|receiver| receiver.entity == entity).then_some(id)
        })
    }

    pub(super) fn prepare_pointer_sample(&mut self, sample: CanvasPointerSample) -> Result<CanvasPointerSample, CanvasPointerEvent> {
        let id = sample.pointer_id;
        let view = self.frame.view();
        let view_id = view.map_or(0, |view| view.id);
        if id == MOUSE_POINTER_ID {
            if sample.action == PointerAction::Press(Left) && !self.pointer_down_order.contains(&id) { self.pointer_down_order.push(id); }
            return Ok(sample);
        }
        let position = sample.position.filter(|position| position.iter().all(|coord| coord.is_finite()));
        let reject = |consumed| CanvasPointerEvent { sample, consumed, ..RoutedPointer::default().cancel_event(view_id, sample, None, CanvasCancelReason::Host) };
        if sample.action == PointerAction::Press(Left) && !self.touches.contains_key(&id) {
            let in_slot = view.filter(|view| view.viewport.is_valid()).zip(position).is_some_and(|(view, [x, y])| {
                let slot = view.viewport.window_slot;
                x >= slot.x && y >= slot.y && x < slot.x + slot.width && y < slot.y + slot.height
            });
            if !in_slot || self.nav.paused { return Err(reject(false)); }
            if self.touches.is_empty() { self.touch_focus = Some(id); }
            self.touches.insert(id, TouchRoute { view_id, consumed: false });
            self.pointer_down_order.push(id);
        } else {
            let Some(touch) = self.touches.get(&id).filter(|touch| touch.view_id == view_id) else { return Err(reject(false)); };
            if !matches!(sample.action, PointerAction::Move | PointerAction::Release(Left) | PointerAction::Cancel)
                || sample.action == PointerAction::Move && position.is_none()
            { return Err(reject(touch.consumed)); }
        }
        Ok(CanvasPointerSample { position, ..sample })
    }

    pub(super) fn finish_pointer_sample(&mut self, sample: CanvasPointerSample, event: &mut CanvasPointerEvent) {
        let id = sample.pointer_id;
        let action = sample.action;
        if let Some(touch) = self.touches.get_mut(&id) {
            if action == PointerAction::Press(Left) { touch.consumed = event.consumed; }
            else { event.consumed = touch.consumed; }
        }
        if action == PointerAction::Release(Left) || action.cancels_capture() {
            self.pointer_down_order.retain(|&active| active != id);
            if id != MOUSE_POINTER_ID {
                self.touches.remove(&id);
                self.pointers.remove(&id);
                if self.touch_focus == Some(id) { self.touch_focus = None; }
            }
        }
    }

    pub(super) fn pointer_can_focus(&self, id: u64) -> bool { id == MOUSE_POINTER_ID || self.touch_focus == Some(id) }

    pub(crate) fn commit_pointer_focus(&mut self, id: u64) {
        if id == MOUSE_POINTER_ID { self.touch_focus = None; }
    }

    pub(super) fn scroll_channel_busy(&self, world: &World, except: Option<u64>, owner: Entity, axis: ScrollAxis) -> bool {
        self.pointers.iter().any(|(&other, pointer)| Some(other) != except && (
            matches!(pointer.scroll, ScrollGesture::Drag { target, axis: active } if target.receiver.entity == owner && (active == axis || other == MOUSE_POINTER_ID))
            || pointer.scrollbar.pressed_receiver().and_then(|bar| canvas_scrollbar_input::actionable_status(&self.frame, world, bar.entity))
                .is_some_and(|bar| bar.target.is_some_and(|target| target.scroll_rect == owner) && ScrollAxis::from(bar.axis) == axis)
        ))
    }

    pub(crate) fn scrollbar_busy(&self, world: &World, except: Option<u64>, status: crate::CanvasScrollbarStatus) -> bool {
        self.pointers.iter().any(|(&other, pointer)| Some(other) != except
            && pointer.scrollbar.pressed_receiver().is_some_and(|receiver| receiver == status.receiver))
            || status.target.is_some_and(|target| self.scroll_channel_busy(world, except, target.scroll_rect, status.axis.into()))
    }

    pub(super) fn claim_scroll_channel(&self, world: &World, id: u64, gesture: ScrollGesture) -> ScrollGesture {
        if let ScrollGesture::Drag { target, axis } = gesture
            && (self.scroll_channel_busy(world, Some(id), target.receiver.entity, axis)
                || id == MOUSE_POINTER_ID && self.scroll_channel_busy(world, Some(id), target.receiver.entity, match axis {
                    ScrollAxis::Horizontal => ScrollAxis::Vertical,
                    ScrollAxis::Vertical => ScrollAxis::Horizontal,
                }))
        {
            ScrollGesture::Suppressed
        } else { gesture }
    }

    pub(crate) fn restore_cancelled_sliders(&mut self, world: &mut World) -> bool {
        let mut changed = false;
        for (receiver, value) in std::mem::take(&mut self.slider_rollbacks) {
            let Some(slider) = world.get::<UiSlider>(receiver.entity) else { continue; };
            if slider.value.to_bits() == value.to_bits() { continue; }
            let previous = slider.effective_values().effective_value;
            // Restore the stored value exactly and coalesce the effective value notification.
            let effective = me_scene::normalize_slider(slider.min_value, slider.max_value, slider.whole_numbers, value, slider.step_size).effective_value;
            self.stage_slider(world, crate::canvas_slider::SliderValueChange { receiver, previous, value: effective });
            world.get_mut::<UiSlider>(receiver.entity).unwrap().value = value;
            changed = true;
        }
        changed
    }
}
