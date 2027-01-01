//! Shared pointer dispatch and ScrollRect drag arbitration.

use super::*;
use super::touch_route::touch_dpi;
use crate::canvas_toggle::ToggleActivation;
use me_ecs::ParentEntity;
use me_platform::MouseButton;
use me_scene::{UiDropdown, UiToggle};

impl CanvasRuntime {
    pub fn route_pointer(&mut self, world: &mut World, sample: CanvasPointerSample) -> CanvasPointerEvent {
        me_base::canvas_layout_probe::input_dispatch();
        self.publish_script_scrolls_before_input(world);
        self.refresh_sibling_order(world);
        if self.restore_cancelled_sliders(world) && let Some(view) = self.frame.view() { self.relayout(world, view); }
        let sample = match self.prepare_pointer_sample(sample) { Ok(sample) => sample, Err(ignored) => return ignored };
        let touch = sample.pointer_id != MOUSE_POINTER_ID;
        if touch && sample.action == PointerAction::Press(Left) { self.tooltip_require_move(); }
        let previous_touch_position = touch.then(|| self.pointers.get(&sample.pointer_id).and_then(|pointer| pointer.position)).flatten();
        let touch_drag = touch && (self.drag_drop.pending(sample.pointer_id) || self.drag_drop.active(sample.pointer_id).is_some());
        let touch_hit = if touch_drag || touch && self.pointer_suppressed(sample.pointer_id) {
            sample.position.and_then(|position| self.frame.hit_test_detail_touch(world, position))
        } else { None };
        let boundary = self.begin_trigger_input();
        let cancel_start = self.cancels.len();
        let trace_hit = if boundary {
            self.note_trigger_pointer(sample);
            sample.position.filter(|_| self.open_dropdown().is_none()).and_then(|point| self.frame.hit_test_detail(point))
        } else { None };
        let end_revision = self.inputs.end_callback_revision;
        let mut event = self.route_canvas_pointer(world, sample);
        if event.sample.action != PointerAction::Cancel && event.hit.is_none() { event.hit = touch_hit; }
        if touch && event.sample.action != PointerAction::Cancel && event.receiver.is_some() {
            let point = |position| self.frame.window_to_touch_local(event.receiver?.entity, position?);
            event.previous_position = previous_touch_position;
            event.previous_point = point(previous_touch_position);
            event.point = point(sample.position);
            if let Some(pointer) = self.pointers.get_mut(&sample.pointer_id) {
                if sample.position.is_some() { pointer.position = sample.position; }
                pointer.local = event.point;
                pointer.time = sample.time;
            }
        }
        if boundary && sample.pointer_id == MOUSE_POINTER_ID {
            let cancelled = self.cancels[cancel_start..].iter().find(|event| event.sample.pointer_id == MOUSE_POINTER_ID)
                .and_then(|event| event.cancel_reason);
            if let Some(reason) = cancelled.or(event.cancel_reason) { self.triggers.cancel(reason); }
            self.revalidate_trigger_press(world);
        }
        if boundary {
            let cancel = self.cancels[cancel_start..].iter().find(|event| event.sample.pointer_id == sample.pointer_id)
                .and_then(|event| event.cancel_reason).or(event.cancel_reason);
            self.record_trigger_route(world, sample, trace_hit, &event, cancel);
        }
        self.finish_trigger_boundary(world, boundary);
        if boundary && sample.pointer_id == MOUSE_POINTER_ID && sample.action == PointerAction::Release(Left) {
            self.triggers.finish_release();
        }
        if self.inputs.end_callback_revision != end_revision && !event.layout_changed && let Some(view) = self.frame.view() {
            self.relayout(world, view);
            event.layout_changed = true;
        }
        event.layout_changed |= self.refresh_sibling_order(world);
        self.finish_pointer_sample(sample, &mut event);
        if !touch && sample.action == PointerAction::Move { self.update_tooltip_pointer(world); }
        else { self.advance_tooltip(world, 0.0); }
        event
    }

    fn route_canvas_pointer(&mut self, world: &mut World, sample: CanvasPointerSample) -> CanvasPointerEvent {
        self.refresh_virtual_input(world);
        if !self.touches.is_empty() && let Some(view) = self.frame.view() {
            self.reconcile_drag_layout(world, &HashSet::new());
            self.refresh_pointers(world, view.id);
            if self.restore_cancelled_sliders(world) { self.relayout(world, view); }
        }
        let view = self.frame.view();
        let view_id = view.map_or(0, |view| view.id);
        if self.nav.paused {
            return RoutedPointer::default().cancel_event(view_id, sample, None, CanvasCancelReason::Host);
        }
        let id = sample.pointer_id;
        let mouse = id == MOUSE_POINTER_ID;
        let focus_allowed = self.pointer_can_focus(id);
        if mouse { self.track_tooltip_pointer(sample); }
        if let Some(event) = self.route_existing_drag(world, view_id, sample) { return event; }
        if sample.action == PointerAction::Release(Left) && self.pointers.get(&sample.pointer_id).is_some_and(|pointer| pointer.link.capture().is_some())
            && let Some(view) = view { self.relayout(world, view); }
        if self.pointers.get(&sample.pointer_id).is_some_and(|pointer| matches!(pointer.scroll, ScrollGesture::Suppressed)) {
            if matches!(sample.action, PointerAction::Release(Left) | PointerAction::Cancel) {
                self.pointers.remove(&sample.pointer_id);
            }
            if sample.action != PointerAction::Cancel {
                return RoutedPointer::suppressed_event(view_id, sample);
            }
        }
        if self.standard.playing && (mouse || sample.action == PointerAction::Press(Left) || self.touches.get(&id).is_some_and(|touch| touch.consumed)) {
            let modal_capture = self.standard.dropdown.capture_press(id);
            let mut modal = self.standard.dropdown.pointer(&self.frame, world, sample);
            if !focus_allowed { modal.focus = None; }
            if modal.focus.is_some() { self.commit_pointer_focus(id); }
            let consumed = modal.consumed;
            let changed = self.apply_dropdown(world, modal);
            if consumed {
                let link_cancel = self.pointers.get_mut(&sample.pointer_id).and_then(|pointer| {
                    pointer.link.hover = None;
                    let reason = if sample.action.cancels_capture() { CanvasLinkCancelReason::Host } else { CanvasLinkCancelReason::ModalOccluded };
                    let cancel = pointer.link.cancel(reason);
                    if sample.action == PointerAction::Release(Left) { pointer.left_down = false; }
                    cancel
                });
                if changed && let Some(view) = view { self.relayout(world, view); }
                let capture = modal_capture.or_else(|| self.standard.dropdown.capture_press(id));
                let pointer = self.pointers.entry(id).or_default();
                pointer.time = sample.time;
                if capture.is_none() { pointer.position = sample.position; }
                let reason = (sample.action == PointerAction::Cancel && capture.is_some()).then_some(CanvasCancelReason::Host);
                return CanvasPointerEvent { sample, capture, receiver: capture, cancel_reason: reason, consumed: true, layout_changed: changed, link_cancel,
                    ..RoutedPointer::default().cancel_event(view_id, sample, None, CanvasCancelReason::Host) };
            }
        }
        let mut pointer = self.pointers.remove(&sample.pointer_id).unwrap_or_default();
        if sample.action.cancels_capture() {
            if sample.action == PointerAction::Cancel && mouse {
                self.nav.submit = None;
                self.nav.toggle_confirmed = None;
            }
            let slider_receiver = pointer.slider.pressed_receiver();
            self.slider_rollbacks.extend(pointer.touch_slider_start.take());
            let mut event = pointer.cancel(view_id, sample, CanvasCancelReason::Host);
            if let Some(receiver) = slider_receiver {
                event.capture = Some(receiver);
                event.receiver = Some(receiver);
                event.cancel_reason = Some(CanvasCancelReason::Host);
            }
            event.layout_changed = self.restore_cancelled_sliders(world);
            if event.layout_changed && let Some(view) = view { self.relayout(world, view); }
            if sample.action != PointerAction::Cancel {
                let hit = sample.position.and_then(|point| self.frame.hit_test_detail(point));
                let confirming_button = self.nav.submit.is_some() && sample.pointer_id == MOUSE_POINTER_ID;
                let right_button = matches!(sample.action, PointerAction::Press(MouseButton::Right) | PointerAction::Release(MouseButton::Right));
                event.consumed = hit.is_some() && !(confirming_button && right_button);
                if matches!(sample.action, PointerAction::Press(_)) && let Some(focused) = self.focused_input()
                    && sample.position.and_then(|position| enabled_input(&self.frame, world, hit, position)).map(|target| target.entity) != Some(focused)
                {
                    self.commit_pointer_focus(id);
                    self.pointer_ended_edit = true;
                    self.set_input_focus(world, None);
                }
            }
            return event;
        }
        let rollback = pointer.touch_slider_start;
        if let Some(cancel) = validate_pointer(&self.frame, world, &mut pointer, view_id, sample) {
            self.cancels.push(cancel);
            self.slider_rollbacks.extend(rollback);
            if self.restore_cancelled_sliders(world) && let Some(view) = view { self.relayout(world, view); }
        }
        if matches!(pointer.scroll, ScrollGesture::Suppressed) {
            if sample.action != PointerAction::Release(Left) { self.pointers.insert(sample.pointer_id, pointer); }
            return RoutedPointer::suppressed_event(view_id, sample);
        }
        let mut hit = sample.position.and_then(|point| if mouse { self.frame.hit_test_detail(point) } else { self.frame.hit_test_detail_touch(world, point) });
        let actual_hit = hit;
        let capture_before = pointer.capture();
        let action = if view.is_some_and(|view| view.viewport.is_valid()) { sample.action } else { PointerAction::Move };
        let press = action == PointerAction::Press(Left) && !pointer.left_down;
        let release = action == PointerAction::Release(Left);
        let initial_bar = pointer.scrollbar.pressed_receiver();
        let threshold_scale = touch_dpi(&self.frame, id);
        let mut bar_result = pointer.scrollbar.route(&self.frame, world, sample, threshold_scale);
        let hit_bar = if self.standard.playing && let Some((leaf, position)) = hit.zip(sample.position) {
            canvas_scrollbar_input::hit_owner(&self.frame, world, leaf.entity, position)
                .filter(|&owner| canvas_scrollbar_input::actionable_status(&self.frame, world, owner).is_some() && self.frame.group_accepts_pointer(owner))
        } else { None };
        if let Some((owner, position)) = hit_bar.zip(sample.position) {
            if let Some(point) = self.frame.window_to_local(owner, position) {
                hit = hit.map(|hit| CanvasHitDetail { entity: owner, button: None, input: None, interactable: true, point, ..hit });
            }
            if press && capture_before.is_none() {
                if let Some(bar) = canvas_scrollbar_input::actionable_status(&self.frame, world, owner)
                    && self.scrollbar_busy(world, Some(id), bar)
                { return self.reject_control_press(pointer, view_id, sample, actual_hit); }
                bar_result = pointer.scrollbar.press(&self.frame, world, owner, position);
            }
        }
        let bar_owns_sample = bar_result.consumed;
        let bar_shields = bar_owns_sample || hit_bar.is_some();
        let link = hit.filter(|_| !bar_shields).and_then(|hit| self.frame.raycast_text_link(hit.entity, hit.point));
        let enabled_link = link.filter(|&target| self.frame.link_enabled(world, target));
        let link_shields = link.is_some() || pointer.link.capture().is_some();
        let standard = hit.filter(|_| self.standard.playing && !link_shields && !bar_shields).and_then(|hit| standard_receiver(&self.frame, world, hit));
        let enabled_standard = standard.filter(|target| hit.is_some_and(|hit| hit.interactable)
            && canvas_standard_controls::interactable(world, target.entity) == Some(true));
        let input = sample.position.and_then(|position| enabled_input(&self.frame, world, hit, position)).filter(|_| standard.is_none() && !link_shields && !bar_shields);
        let button = enabled_button(&self.frame, world, hit).filter(|_| standard.is_none() && !link_shields && !bar_shields);
        if mouse { pointer.link.move_to(enabled_link.filter(|_| !pointer.scroll.consumes_pointer())); }
        if press && let Some(receiver) = enabled_standard {
            let slider_busy = self.slider_writer(receiver.entity).is_some();
            let dropdown_busy = world.get::<UiDropdown>(receiver.entity).is_some() && self.pointers.values().any(|pointer| {
                pointer.standard_press.is_some_and(|(active, _)| active == receiver)
            });
            if slider_busy || dropdown_busy { return self.reject_control_press(pointer, view_id, sample, actual_hit); }
        }
        let control_owned = bar_shields || link_shields || standard.is_some()
            || actual_hit.is_some_and(|hit| hit.button.is_some() || hit.input.is_some()) || capture_before.is_some();
        if press && self.standard.playing && !bar_shields && !link_shields
            && enabled_standard.is_none_or(|receiver| world.get::<UiSlider>(receiver.entity).is_none())
            && let Some(hit) = hit && !self.drag_drop.try_press(&self.frame, world, hit, sample)
        { return self.reject_control_press(pointer, view_id, sample, actual_hit); }
        if press && sample.pointer_id == MOUSE_POINTER_ID { self.capture_trigger_press(world, actual_hit, control_owned); }
        if press {
            if mouse {
                self.nav.submit = None;
                self.nav.toggle_confirmed = None;
            }
            let same_input = focus_allowed && input.is_some_and(|receiver| self.focused_input() == Some(receiver.entity));
            if focus_allowed && !same_input {
                if self.focused_input().is_some() { self.commit_pointer_focus(id); }
                self.pointer_ended_edit |= self.focused_input().is_some();
                self.inputs.blur(world);
                if input.is_none() && button.is_none() && enabled_standard.is_none()
                    && !(mouse && self.trigger_preserves_focus(world))
                { self.commit_pointer_focus(id); self.clear_focus(world); }
                self.inputs.refresh(&self.frame, world);
            }
            pointer.left_down = true;
            pointer.pressed_row = input.or(enabled_standard).or(button).and_then(|receiver| crate::PressedRowIdentity::capture(&self.frame, world, receiver.entity));
            if let Some(target) = enabled_link { pointer.link.press(&self.frame, target); }
            pointer.press_hit = hit.map(|hit| hit.entity);
            pointer.control_press = focus_allowed && (input.is_some() || button.is_some());
            pointer.input_press = input;
            pointer.input_selection = (!self.drag_drop.pending(sample.pointer_id)).then_some(input).flatten().zip(sample.position).and_then(|(receiver, position)| {
                (same_input && self.inputs.is_text_hit(&self.frame, world, receiver.entity, position)).then_some((position, false))
            });
            if let (Some(receiver), Some(position)) = (enabled_standard, sample.position) {
                if focus_allowed { self.commit_pointer_focus(id); self.pointer_focus(world, receiver.entity, false); }
                if world.get::<UiSlider>(receiver.entity).is_none() { pointer.standard_press = Some((receiver, position)); }
            }
            if focus_allowed && bar_owns_sample && let Some(owner) = hit_bar { self.commit_pointer_focus(id); self.pointer_focus(world, owner, false); }
            if !bar_owns_sample && pointer.input_selection.is_none() && enabled_standard.is_none_or(|receiver| world.get::<UiSlider>(receiver.entity).is_none())
                && let (Some(hit), Some(position)) = (hit, sample.position) && (enabled_link.is_some() || !self.frame.hit_shields(hit.entity))
            {
                let targets = canvas_scroll::candidates(&self.frame, world, hit.entity, position);
                if !targets.is_empty() { pointer.scroll = ScrollGesture::Pending { origin: position.into(), targets }; }
            }
        }
        if let Some((gesture, origin)) = bar_result.handoff {
            if let Some(receiver) = initial_bar {
                self.cancels.push(pointer.cancel_event(view_id, sample, Some(receiver), CanvasCancelReason::ScrollCapture));
            }
            pointer.scroll = self.claim_scroll_channel(world, id, gesture);
            pointer.press_hit = None;
            pointer.position = Some(origin);
            if focus_allowed { self.commit_pointer_focus(id); self.clear_focus(world); }
        }
        let mut slider_result = pointer.slider.route(&self.frame, world, sample, threshold_scale);
        if press && let Some(receiver) = enabled_standard.filter(|receiver| world.get::<UiSlider>(receiver.entity).is_some()) {
            slider_result = pointer.slider.press(&self.frame, world, receiver, sample);
            if !mouse && pointer.slider.pressed_receiver().is_some() {
                pointer.touch_slider_start = world.get::<UiSlider>(receiver.entity).map(|slider| (receiver, slider.value));
            }
        }
        if let Some(receiver) = slider_result.cancelled {
            let reason = if slider_result.handoff.is_some() { CanvasCancelReason::ScrollCapture } else { invalidation_reason(&self.frame, receiver) };
            self.cancels.push(pointer.cancel_event(view_id, sample, Some(receiver), reason));
            if let Some(row) = pointer.pressed_row.take() { self.record_virtual_cancel(row.list_owner); }
        }
        if let Some(handoff) = slider_result.handoff {
            pointer.pressed_row = None;
            pointer.touch_slider_start = None;
            pointer.scroll = self.claim_scroll_channel(world, id, handoff.gesture);
            pointer.press_hit = None;
            pointer.position = Some(handoff.origin);
            if focus_allowed { self.commit_pointer_focus(id); self.clear_focus(world); }
        }
        let slider_changed = slider_result.change.is_some();
        if let Some(change) = slider_result.change { self.stage_slider(world, change); }
        if let Some(event) = self.arbitrate_canvas_drag(world, &mut pointer, view_id, sample) {
            self.pointers.insert(sample.pointer_id, pointer);
            return event;
        }
        let pending_drag = self.drag_drop.pending(sample.pointer_id);
        if release && pending_drag {
            self.drag_drop.states.remove(&sample.pointer_id);
            pointer.scroll = ScrollGesture::Idle;
        }
        // A release over the same reordered row can be displaced by layout alone.
        let reordered_release = release && pointer.pressed_row.as_ref().is_some_and(|row| {
            input.or(enabled_standard).or(button).is_some_and(|target| target.entity == row.pressed_entity)
                && world.get::<me_scene::VirtualListRowInstance>(row.row_entity).and_then(|instance| instance.bound_index).is_some_and(|index| index != row.pressed_index)
        });
        let (scroll_target, scrolled, scroll_before) = self.route_drag(world, &mut pointer, view_id, sample, action, reordered_release);
        if !pending_drag && !reordered_release && matches!(pointer.scroll, ScrollGesture::Idle)
            && let Some((_, origin)) = pointer.standard_press && sample.position.is_some_and(|position| {
            let delta = me_base::Vec2::from_array(position) - me_base::Vec2::from_array(origin);
            delta.length_squared() >= 36.0
        }) { pointer.standard_press = None; }
        self.drag_drop.scroll_capture(sample.pointer_id, pointer.scroll.consumes_pointer());
        let consumed_scroll = pointer.scroll.consumes_pointer() || scroll_target.is_some();
        let consumed_input = pointer.input_press.is_some();
        let link_click = if release {
            pointer.link.release(enabled_link.filter(|_| !consumed_scroll)).map(|(target, link_id)| {
                let CanvasReceiver { entity, canvas } = target.receiver;
                let span_index = target.span_index;
                let count = self.link_counts.entry((entity, span_index, link_id.clone())).or_default();
                *count = count.saturating_add(1);
                CanvasLinkClick { entity, canvas, span_index, link_id, count: *count }
            })
        } else { None };
        if focus_allowed && let Some((origin, dragging)) = pointer.input_selection && let Some(position) = sample.position
            && ((action == PointerAction::Move && position != origin) || (release && dragging))
            && let Some(receiver) = pointer.input_press
        {
            self.commit_pointer_focus(id);
            if !dragging {
                self.pointer_ended_edit |= self.input_is_composing();
                self.inputs.focus_at(&self.frame, world, receiver, origin);
            }
            self.inputs.extend_selection_at(&self.frame, world, receiver, position);
            pointer.input_selection = Some((origin, true));
        }
        let mut clicked_input = false;
        let mut activated_standard = None;
        let mut standard_changed = slider_changed;
        if release {
            let selecting = pointer.input_selection.is_some_and(|(_, dragging)| dragging);
            if focus_allowed && !consumed_scroll && !selecting && input == pointer.input_press && let (Some(input), Some(position)) = (input, sample.position) {
                self.commit_pointer_focus(id);
                self.pointer_ended_edit |= self.input_is_composing();
                self.inputs.focus_at(&self.frame, world, input, position);
                self.pointer_focus(world, input.entity, true);
                clicked_input = true;
            }
            if mouse && pointer.control_press && !clicked_input && !selecting {
                self.commit_pointer_focus(id);
                self.clear_focus(world);
                self.inputs.refresh(&self.frame, world);
            }
            if let Some((target, _)) = pointer.standard_press.take()
                && Some(target) == enabled_standard && !consumed_scroll
            {
                self.pointer_clicked |= mouse;
                let activated = if world.get::<UiToggle>(target.entity).is_some() {
                    self.toggle_control(world, target.entity, ToggleActivation::PointerRelease)
                } else if world.get::<UiDropdown>(target.entity).is_some() {
                    let mut result = self.standard.dropdown.open(&self.frame, world, target.entity);
                    if !focus_allowed { result.focus = None; }
                    if result.focus.is_some() { self.commit_pointer_focus(id); }
                    self.apply_dropdown(world, result)
                } else { false };
                if activated { activated_standard = Some(target.entity); }
                standard_changed |= activated;
            }
            pointer.input_press = None;
            pointer.input_selection = None;
            pointer.press_hit = None;
            pointer.control_press = false;
            if let ScrollGesture::Drag { target, .. } = pointer.scroll
                && let Some(velocity) = pointer.scroll_velocity.take()
                && world.get::<me_scene::ScrollRect>(target.receiver.entity).is_some_and(|s| s.enabled && s.inertia)
            {
                self.set_scroll_velocity(target.receiver.entity, velocity);
            } else {
                pointer.scroll_velocity = None;
            }
            pointer.scroll = ScrollGesture::Idle;
            pointer.left_down = false;
            pointer.pressed_row = None;
            pointer.touch_slider_start = None;
        }
        let button_target = if consumed_scroll { None } else { button };
        let clicked = pointer.button.update(button_target, action);
        let button_capture = pointer.button_capture;
        if press && pointer.button.captured().is_some() && capture_before.is_none() { pointer.button_capture = true; }
        if pointer.button.captured().is_none() { pointer.button_capture = false; }
        let capture = scroll_target.map(|target| target.receiver).or_else(|| pointer.capture()).or(capture_before);
        let receiver = capture.or_else(|| pointer.scrollbar.pressed_receiver()).or(initial_bar.filter(|_| bar_owns_sample))
            .or_else(|| hit.map(|hit| CanvasReceiver { entity: standard.map(|receiver| receiver.entity).or(hit.input).or(hit.button).unwrap_or(hit.entity), canvas: hit.canvas }));
        let point_for = |position: Option<[f32; 2]>| {
            if mouse { self.frame.window_to_local(receiver?.entity, position?) } else { self.frame.window_to_touch_local(receiver?.entity, position?) }
        };
        let point = point_for(sample.position);
        let previous_position = pointer.position;
        let previous_point = point_for(previous_position);
        if mouse || sample.position.is_some() { pointer.position = sample.position; }
        pointer.local = point;
        pointer.time = sample.time;
        pointer.capture_scope = capture_scope(&self.frame, world, &pointer);
        self.pointers.insert(sample.pointer_id, pointer);
        let ui_left = (press || release) && (hit.is_some() || capture_before.is_some() || !mouse && crate::canvas_focus::modal_panel(&self.frame, world).is_some());
        let mut event = CanvasPointerEvent {
            view_id, sample, hit: if mouse { hit } else { actual_hit }, capture, receiver, previous_position, point, previous_point, click: None,
            link_click, link_cancel: None, scroll: None, consumed: consumed_scroll || consumed_input || ui_left || slider_result.consumed || bar_owns_sample,
            layout_changed: scrolled || standard_changed, cancel_reason: None,
        };
        if let Some(click) = &event.link_click {
            self.pointer_clicked |= mouse;
            self.record_link_click(world, click);
            self.triggers.built_in(world, click.entity);
            event.layout_changed |= crate::canvas_text_links::dispatch_link_click(world, click);
        }
        if let Some(receiver) = clicked.filter(|_| button_capture && !consumed_scroll && !consumed_input) {
            if focus_allowed { self.commit_pointer_focus(id); self.pointer_focus(world, receiver.entity, false); }
            self.pointer_clicked |= mouse;
            if !mouse || !self.semantic_confirmed_this_tick.contains(&receiver.entity) {
                let (click, layout_changed) = self.dispatch_button_click(world, receiver.entity);
                event.click = Some(click);
                event.layout_changed |= layout_changed;
            }
        }
        if release && sample.pointer_id == MOUSE_POINTER_ID {
            let built_in = event.click.is_some() || event.link_click.is_some() || clicked_input || activated_standard.is_some();
            if clicked_input && let Some(input) = input { self.triggers.built_in(world, input.entity); }
            if let Some(entity) = activated_standard { self.triggers.built_in(world, entity); }
            if consumed_scroll { self.triggers.cancel(CanvasCancelReason::ScrollCapture); }
            self.complete_trigger_click(world, actual_hit, control_owned, built_in);
        }
        if mouse && release && (event.click.is_some() || self.pointer_clicked || clicked_input) { self.tooltip_require_move(); }
        if event.layout_changed && let Some(view) = view { self.relayout(world, view); }
        if let Some((owner, progress, source)) = bar_result.value {
            event.layout_changed |= self.set_scrollbar_progress(world, owner, progress, source);
            event.scroll = self.frame.scrollbar_status(owner).and_then(|status| self.scroll_status(world, status.target?.scroll_rect));
        }
        if let Some(target) = scroll_target { event.scroll = self.store_scroll_position(world, target.receiver.entity); }
        if scrolled {
            if mouse { self.tooltip_require_move(); }
            self.finish_viewport_scrollbar_sample(world, scroll_before, CanvasScrollbarChangeSource::ViewportDrag);
        }
        event
    }

    fn reject_control_press(&mut self, mut pointer: RoutedPointer, view_id: u64, sample: CanvasPointerSample, hit: Option<CanvasHitDetail>) -> CanvasPointerEvent {
        pointer.suppress();
        self.pointers.insert(sample.pointer_id, pointer);
        CanvasPointerEvent { hit, ..RoutedPointer::suppressed_event(view_id, sample) }
    }

    fn route_drag(&mut self, world: &mut World, pointer: &mut RoutedPointer, view_id: u64, sample: CanvasPointerSample, action: PointerAction, reordered_release: bool)
        -> (Option<ScrollTarget>, bool, Option<canvas_scrollbar_input::ViewportSample>)
    {
        if !matches!(action, PointerAction::Move | PointerAction::Release(Left)) { return (None, false, None); }
        let Some(position) = sample.position else { return (None, false, None); };
        let mut from = pointer.position.unwrap_or(position);
        if !reordered_release && !self.drag_drop.pending(sample.pointer_id) && let ScrollGesture::Pending { origin, targets } = &pointer.scroll
            && let Some(upgraded) = canvas_scroll::upgrade_drag(&self.frame, world, *origin, position.into(), targets, touch_dpi(&self.frame, sample.pointer_id))
        {
            from = origin.to_array();
            if sample.pointer_id == MOUSE_POINTER_ID { self.triggers.cancel(CanvasCancelReason::ScrollCapture); }
            if let Some(cancel) = pointer.link.cancel(CanvasLinkCancelReason::ScrollCapture) {
                self.cancels.push(pointer.link_cancel_event(view_id, sample, cancel));
            }
            pointer.link.hover = None;
            if let Some(row) = &pointer.pressed_row { self.record_virtual_cancel(row.list_owner); }
            self.cancels.extend(pointer.cancel_child(view_id, sample, CanvasCancelReason::ScrollCapture));
            if self.pointer_can_focus(sample.pointer_id) {
                self.commit_pointer_focus(sample.pointer_id);
                self.pointer_ended_edit |= self.focused_input().is_some();
                self.clear_focus(world);
                self.inputs.refresh(&self.frame, world);
            }
            pointer.scroll = self.claim_scroll_channel(world, sample.pointer_id, upgraded);
            pointer.press_hit = None;
        }
        let ScrollGesture::Drag { target, axis } = pointer.scroll else { return (None, false, None); };
        let before = self.viewport_scrollbar_sample(world, target.receiver.entity);
        let (changed, ended, applied) = canvas_scroll::pointer_geometry(&self.frame, world, target)
            .map_or((false, true, me_base::Vec2::ZERO), |geometry| geometry.drag_applied(world, &mut self.frame, axis, from, position, sample.pointer_id != MOUSE_POINTER_ID));
        if action == PointerAction::Move && changed {
            let dt_ms = sample.time.saturating_sub(pointer.time);
            if dt_ms > 0 {
                let dt_secs = (dt_ms as f32 * 0.001).max(1.0 / 240.0);
                let instant = [-applied.x / dt_secs, applied.y / dt_secs];
                pointer.scroll_velocity = Some(match pointer.scroll_velocity {
                    Some(prev) => [prev[0] * 0.3 + instant[0] * 0.7, prev[1] * 0.3 + instant[1] * 0.7],
                    None => instant,
                });
            }
        }
        if ended {
            pointer.scroll_velocity = None;
            pointer.scroll = ScrollGesture::Suppressed;
        }
        (Some(target), changed, before)
    }

}

pub(super) fn standard_receiver(frame: &CanvasFrame, world: &World, hit: CanvasHitDetail) -> Option<CanvasReceiver> {
    let mut entity = hit.entity;
    for _ in 0..world.entities().len() {
        if frame.owners.get(&entity) != Some(&hit.canvas) { return None; }
        if canvas_standard_controls::interactable(world, entity).is_some() {
            return Some(CanvasReceiver { entity, canvas: hit.canvas });
        }
        if Some(entity) == hit.input || Some(entity) == hit.button { return None; }
        entity = world.get::<ParentEntity>(entity)?.0;
    }
    None
}

fn capture_scope(frame: &CanvasFrame, world: &World, pointer: &RoutedPointer) -> Option<PointerCaptureScope> {
    let receiver = pointer.active_receiver().or_else(|| pointer.slider.pressed_receiver())?;
    Some(PointerCaptureScope { receiver, visible: frame.effective_group(receiver.entity).effective_alpha > 0.0,
        modal: crate::canvas_focus::modal_panel(frame, world) })
}

pub(super) fn validate_pointer(frame: &CanvasFrame, world: &World, pointer: &mut RoutedPointer, view_id: u64, sample: CanvasPointerSample) -> Option<CanvasPointerEvent> {
    let scope = capture_scope(frame, world, pointer);
    let scope_loss = pointer.capture_scope.zip(scope).filter(|(before, now)| before.receiver == now.receiver).and_then(|(before, now)| {
        if now.modal != before.modal && now.modal.is_some_and(|panel| !crate::canvas_focus::within_panel(world, now.receiver.entity, panel)) {
            Some(CanvasLinkCancelReason::ModalOccluded)
        // An intentional transparent hot zone may start a fresh pointer gesture.
        } else if before.visible && !now.visible { Some(CanvasLinkCancelReason::ClippedOrMovedOut) } else { None }
    });
    pointer.capture_scope = scope;
    let mut invalid = match &pointer.scroll {
        ScrollGesture::Drag { target, axis } => canvas_scroll::pointer_geometry(frame, world, *target)
            .is_none_or(|geometry| !geometry.can_drag(*axis)).then_some(target.receiver),
        _ => None,
    }.or_else(|| pointer.input_press.filter(|&receiver| !input_valid(frame, world, receiver) || !frame.group_accepts_pointer(receiver.entity)))
        .or_else(|| pointer.button.captured().filter(|&receiver| !valid_capture(frame, world, receiver, pointer.button_capture)))
        .or_else(|| pointer.standard_press.map(|press| press.0).filter(|receiver| {
            !frame.group_accepts_pointer(receiver.entity) || !frame.active_in_world(world, receiver.entity, receiver.canvas)
                || frame.clipped_screen_rect(receiver.entity).is_none() || canvas_standard_controls::interactable(world, receiver.entity) != Some(true)
        }))
        .or_else(|| pointer.slider.revalidate(frame, world))
        .or_else(|| pointer.scrollbar.invalid_receiver(frame, world));
    let child = pointer.active_receiver().or_else(|| pointer.slider.pressed_receiver());
    if scope_loss.is_some() || pointer.press_hit.is_some_and(|entity| !frame.group_accepts_pointer(entity)
        || frame.node(entity).is_some_and(|node| node.hit_mask.is_some() && frame.clipped_screen_rect(entity).is_none()))
    { invalid = invalid.or(child); }
    if let ScrollGesture::Pending { targets, .. } = &mut pointer.scroll {
        let valid = |target: &canvas_scroll::ScrollTarget| canvas_scroll::pointer_geometry(frame, world, *target).is_some();
        let removed = targets.iter().find(|target| !valid(target)).copied();
        targets.retain(valid);
        if targets.is_empty() {
            pointer.scroll = ScrollGesture::Idle;
            if child.is_none() { invalid = invalid.or(removed.map(|target| target.receiver)); }
        }
    }
    let receiver = invalid?;
    let mut event = pointer.cancel_event(view_id, sample, Some(receiver), invalidation_reason(frame, receiver));
    event.link_cancel = scope_loss.and_then(|reason| pointer.link.cancel(reason));
    if pointer.left_down { pointer.suppress(); } else { *pointer = RoutedPointer::default(); }
    Some(event)
}

pub(super) fn enabled_input(frame: &CanvasFrame, world: &World, hit: Option<CanvasHitDetail>, position: [f32; 2]) -> Option<CanvasReceiver> {
    let hit = hit?;
    let receiver = CanvasReceiver { entity: hit.input?, canvas: hit.canvas };
    if !hit.interactable || !input_valid(frame, world, receiver) { return None; }
    let point = frame.window_to_local(receiver.entity, position)?;
    (point.in_view && point.in_frustum && point.in_rect && point.in_clip).then_some(receiver)
}

pub(super) fn enabled_button(frame: &CanvasFrame, world: &World, hit: Option<CanvasHitDetail>) -> Option<CanvasReceiver> {
    let hit = hit?;
    if !hit.interactable { return None; }
    let entity = hit.button?;
    let receiver = CanvasReceiver { entity, canvas: hit.canvas };
    valid_capture(frame, world, receiver, true).then_some(receiver)
}

fn valid_capture(frame: &CanvasFrame, world: &World, receiver: CanvasReceiver, button: bool) -> bool {
    frame.group_accepts_pointer(receiver.entity) && frame.active_in_world(world, receiver.entity, receiver.canvas)
        && frame.node(receiver.entity).is_some_and(|node| !node.clipped_out && node.local_from_plane.is_some() && node.local_rect.size().cmpgt(me_base::Vec2::ZERO).all())
        && frame.clipped_screen_rect(receiver.entity).is_some()
        && (!button || world.get::<UiButton>(receiver.entity).is_some_and(|button| button.interactable))
}

pub(crate) fn invalidation_reason(frame: &CanvasFrame, receiver: CanvasReceiver) -> CanvasCancelReason {
    if frame.view().is_none_or(|view| !view.viewport.is_valid()) {
        return CanvasCancelReason::ViewUnavailable;
    }
    frame.diagnostics().iter().find(|diagnostic| {
        !diagnostic.reason.is_image_mask() && diagnostic.canvas == receiver.canvas && (diagnostic.entity == receiver.canvas || diagnostic.entity == receiver.entity)
    }).map_or(CanvasCancelReason::ReceiverInvalid, |diagnostic| CanvasCancelReason::CanvasInvalid(diagnostic.reason))
}
