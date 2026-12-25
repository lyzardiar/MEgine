use super::*;
use crate::canvas_focus;
use crate::canvas_virtual_list::{virtual_list_count, virtual_list_index};
use crate::{CanvasVirtualListAlign, CanvasVirtualListScroll, CanvasVirtualRowIdentity};
use me_platform::NavDirection;
use me_scene::{InputContentType, NavigationMode, UiInputField, UiNavigation, UiVirtualList, VirtualListRuntimeData, VirtualListRowInstance, VirtualRowKey};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PressedRowIdentity {
    pub pressed_entity: Entity,
    pub row_entity: Entity,
    pub list_owner: Entity,
    pub pressed_row_key: VirtualRowKey,
    pub pressed_generation: u64,
    pub(crate) pressed_index: usize,
}

impl PressedRowIdentity {
    pub(crate) fn capture(frame: &CanvasFrame, world: &World, pressed_entity: Entity) -> Option<Self> {
        let row = frame.virtual_row_identity(world, pressed_entity)?;
        Some(Self { pressed_entity, row_entity: row.row_entity, list_owner: row.list_entity, pressed_row_key: row.key, pressed_generation: row.generation, pressed_index: row.index })
    }

    fn stale(&self, world: &World) -> bool {
        let Some(config) = world.get::<UiVirtualList>(self.list_owner).filter(|config| config.enabled) else { return true; };
        let Some(row) = world.get::<VirtualListRowInstance>(self.row_entity) else { return true; };
        row.list_owner != self.list_owner || row.bound_key.as_ref() != Some(&self.pressed_row_key) || row.generation != self.pressed_generation
            || crate::canvas_virtual_list::ancestors(world, self.row_entity).any(|entity| world.get::<me_scene::SceneActive>(entity).is_some_and(|active| !active.0))
            || !key_exists(world, self.list_owner, &self.pressed_row_key, config.item_count as usize)
    }

    fn invalid(&self, frame: &CanvasFrame, world: &World) -> Option<CanvasCancelReason> {
        if self.stale(world) { return Some(CanvasCancelReason::RowIdentityStale); }
        if frame.row_owners.get(&self.pressed_entity) != Some(&self.row_entity)
            || frame.node(self.pressed_entity).is_none_or(|node| !frame.active_in_world(world, self.pressed_entity, node.canvas))
            || !frame.group_interactable(self.pressed_entity) || !frame.control_interactable(world, self.pressed_entity)
            || frame.clipped_screen_rect(self.pressed_entity).is_none()
        { return Some(CanvasCancelReason::ReceiverInvalid); }
        None
    }
}

fn key_exists(world: &World, owner: Entity, key: &VirtualRowKey, static_count: usize) -> bool {
    if let Some(data) = world.get::<VirtualListRuntimeData>(owner) { return data.key_to_index.contains_key(key); }
    key.0.strip_prefix("row_").and_then(|digits| digits.parse::<usize>().ok())
        .is_some_and(|index| index < static_count && VirtualRowKey::for_index(index) == *key)
}

impl CanvasRuntime {
    fn cancel_virtual_inputs(&mut self, reason: impl Fn(&PressedRowIdentity) -> Option<CanvasCancelReason>) {
        let view_id = self.frame.view().map_or(0, |view| view.id);
        let mut cancelled = Vec::new();
        for (&id, pointer) in &mut self.pointers {
            let Some(identity) = &pointer.pressed_row else { continue; };
            let Some(reason) = reason(identity) else { continue; };
            let sample = CanvasPointerSample { pointer_id: id, action: PointerAction::Cancel, position: pointer.position, time: pointer.time };
            let capture = Some(CanvasReceiver { entity: identity.pressed_entity, canvas: self.frame.owners.get(&identity.pressed_entity).copied().unwrap_or(identity.list_owner) });
            self.cancels.push(pointer.cancel_event(view_id, sample, capture, reason));
            cancelled.push(identity.list_owner);
            self.slider_rollbacks.extend(pointer.touch_slider_start.take());
            if pointer.left_down { pointer.suppress(); } else { *pointer = RoutedPointer::default(); }
        }
        if self.nav.submit.is_none() { self.virtual_submit = None; }
        if let Some(latch) = &self.virtual_submit && let Some(reason) = reason(latch) {
            let capture = CanvasReceiver { entity: latch.pressed_entity, canvas: self.frame.owners.get(&latch.pressed_entity).copied().unwrap_or(latch.list_owner) };
            let sample = CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action: PointerAction::Cancel, position: None, time: 0 };
            self.cancels.push(RoutedPointer::default().cancel_event(view_id, sample, Some(capture), reason));
            cancelled.push(latch.list_owner);
            self.virtual_submit = None;
            self.nav.submit = None;
        }
        for owner in cancelled { self.record_virtual_cancel(owner); }
    }

    pub(crate) fn cancel_virtual_list_presses(&mut self, owner: Entity, reason: CanvasCancelReason) {
        self.cancel_virtual_inputs(|identity| (identity.list_owner == owner).then_some(reason));
    }

    pub(crate) fn release_virtual_row(&mut self, world: &mut World, row: Entity) {
        self.cancel_virtual_inputs(|identity| (identity.row_entity == row).then_some(CanvasCancelReason::RowIdentityStale));
        let owns = |entity| self.frame.row_owners.get(&entity) == Some(&row);
        let clear = self.focused_input().is_some_and(owns) || self.focused_entity().is_some_and(owns);
        let close = self.open_dropdown().is_some_and(|popup| owns(popup.host.entity));
        if close {
            let result = self.standard.dropdown.close(false, Default::default());
            self.apply_dropdown(world, result);
        }
        if clear { self.blur_virtual_focus(world); }
    }

    fn blur_virtual_focus(&mut self, world: &mut World) {
        self.pointer_ended_edit |= self.focused_input().is_some();
        self.inputs.cancel_preedit();
        self.clear_focus(world);
    }

    pub(crate) fn refresh_virtual_input(&mut self, world: &mut World) {
        // Precompute invalidity so cancellation can clear all captures without borrowing the frame.
        let reasons: HashMap<_, _> = self.pointers.values().filter_map(|pointer| pointer.pressed_row.as_ref())
            .chain(self.virtual_submit.iter()).filter_map(|row| Some((row.pressed_entity, row.invalid(&self.frame, world)?))).collect();
        self.cancel_virtual_inputs(|row| reasons.get(&row.pressed_entity).copied());
        let clipped = |entity| self.frame.row_owners.contains_key(&entity) && self.frame.clipped_screen_rect(entity).is_none();
        let close = self.open_dropdown().is_some_and(|popup| clipped(popup.host.entity));
        let clear = self.focused_input().is_some_and(clipped) || self.focused_entity().is_some_and(clipped);
        if close {
            let result = self.standard.dropdown.close(false, Default::default());
            self.apply_dropdown(world, result);
        }
        if clear { self.blur_virtual_focus(world); }
    }

    pub(crate) fn forget_virtual_control(&mut self, entity: Entity) {
        self.history.remove(&entity);
        self.standard.forget_virtual_control(entity);
        self.inputs.forget_virtual_control(entity);
        self.confirmed_this_tick.remove(&entity);
        self.semantic_confirmed_this_tick.remove(&entity);
        self.link_counts.retain(|(target, _, _), _| *target != entity);
    }

    pub(crate) fn move_virtual_focus(&mut self, world: &mut World, direction: NavDirection) -> bool {
        if !matches!(direction, NavDirection::Up | NavDirection::Down) || self.input_is_composing() { return false; }
        let Some(control) = self.focused_entity() else { return false; };
        let editing = self.focused_input() == Some(control);
        let Some(row) = self.frame.virtual_row_identity(world, control) else { return false; };
        let Some(view) = self.frame.view() else { return false; };
        if let Some(target) = self.direction_target_in_row(world, control, direction, row.row_entity)
            && self.frame.row_owners.get(&target) == Some(&row.row_entity)
        {
            self.select_focus(world, target, editing && world.get::<UiInputField>(target).is_some());
            return true;
        }
        let navigation = world.get::<UiNavigation>(control).copied().unwrap_or_default();
        if !matches!(navigation.mode, NavigationMode::Automatic | NavigationMode::Vertical) { return false; }
        let Some(slot) = self.virtual_slot(&row, control) else { return false; };
        let owner = row.list_entity;
        let Some(offset) = self.virtual_list_state(owner).map(|state| state.scroll_offset_y) else { return false; };
        let count = virtual_list_count(world, owner);
        let data = world.get::<VirtualListRuntimeData>(owner);
        let wrap = navigation.mode == NavigationMode::Vertical && navigation.wrap_around;
        let eligible = |&index: &usize| {
            data.is_none_or(|data| data.items[index].interactable)
                && self.virtual_control_at(world, owner, index, slot).is_none_or(|target| canvas_focus::focusable_after_scroll(&self.frame, world, target))
        };
        let mut before = 0..row.index.min(count);
        let mut after = row.index.saturating_add(1).min(count)..count;
        let index = if direction == NavDirection::Down {
            after.find(eligible).or_else(|| if wrap { before.find(eligible) } else { None })
        } else {
            before.rfind(eligible).or_else(|| if wrap { after.rfind(eligible) } else { None })
        };
        let Some(index) = index else { return wrap; };
        let key = data.map_or_else(|| VirtualRowKey::for_index(index), |data| data.items[index].key.clone());
        self.request_virtual_list_scroll(owner, CanvasVirtualListScroll::Key(key.clone(), CanvasVirtualListAlign::Nearest));
        self.relayout(world, view);
        if !self.select_virtual_row_focus(world, owner, &key, slot, editing) {
            self.request_virtual_list_scroll(owner, CanvasVirtualListScroll::Offset(offset));
            self.relayout(world, view);
            self.select_virtual_row_focus(world, owner, &row.key, slot, editing);
        }
        true
    }

    fn select_virtual_row_focus(&mut self, world: &mut World, owner: Entity, key: &VirtualRowKey, slot: usize, editing: bool) -> bool {
        let Some(target) = virtual_list_index(world, owner, key).and_then(|index| self.virtual_control_at(world, owner, index, slot)) else { return false; };
        if self.frame.virtual_row_identity(world, target).is_none_or(|row| row.list_entity != owner || row.key != *key)
            || !canvas_focus::focusable(&self.frame, world, target)
        { return false; }
        self.select_focus(world, target, editing);
        self.focused_entity() == Some(target)
    }

    pub(crate) fn virtual_focus_replacement(&self, world: &World, owner: Entity, count: usize, slots: &HashMap<Entity, Vec<Entity>>) -> Option<(usize, usize)> {
        let control = self.focused_entity()?;
        let row: CanvasVirtualRowIdentity = self.frame.virtual_row_identity(world, control)?;
        if row.list_entity != owner || key_exists(world, owner, &row.key, count) || count == 0 { return None; }
        Some((row.index.min(count - 1), slots.get(&row.row_entity)?.iter().position(|&entity| entity == control)?))
    }

    pub(crate) fn record_virtual_text_result(&mut self, world: &mut World, result: &CanvasTextResult) {
        if !result.value_changed { return; }
        let Some(entity) = result.focused.or_else(|| self.focused_input()) else { return; };
        let Some(field) = world.get::<UiInputField>(entity) else { return; };
        let value = if field.content_type == InputContentType::Password {
            me_ui::text_edit::TextEdit::default().display(&field.text, me_ui::text_edit::InputContentType::Password, true).text
        } else { field.text.clone() };
        self.record_virtual_value(world, entity, crate::CanvasVirtualRowControlValue::InputText(value));
    }
}
