use super::*;
use crate::canvas_ops::scrollbar::scrollbar_template_rects;
use me_scene::{CanvasBindingError as Error, RectTransform, SceneName, ScrollbarAxis, UiCanvas, UiImage};
use winit::keyboard::KeyCode;

pub(super) const AXIS: &str = "Drop_ScrollbarAxis";
pub(super) const AXES: [ScrollbarAxis; 2] = [ScrollbarAxis::Horizontal, ScrollbarAxis::Vertical];
pub(super) const AXIS_LABELS: [&str; 2] = ["Horizontal", "Vertical"];

pub(super) fn is_field(id: &str) -> bool { matches!(id, "Input_ScrollbarValue" | "Input_ScrollbarSize") }

pub(super) fn slot_index(slot: Slot) -> Option<usize> {
    match slot { Slot::ScrollbarHandle => Some(0), Slot::ScrollbarScrollRect => Some(1), _ => None }
}

pub(crate) fn is_picker(id: &str) -> bool {
    matches!(id, AXIS | "Menu_UiScrollbar" | "Slot_ScrollbarHandle" | "Slot_ScrollbarScrollRect")
}

pub(crate) fn is_control(id: &str) -> bool {
    is_picker(id) || matches!(id, "Fold_UiScrollbar" | "Chk_ScrollbarHeaderInteractable" | "Btn_ScrollbarHandlePing"
        | "Btn_ScrollbarHandleClear" | "Btn_ScrollbarScrollRectPing" | "Btn_ScrollbarScrollRectClear")
}

pub(crate) fn order_header<T>(order: &mut [T], name: impl Fn(&T) -> &str) {
    let fold = order.iter().position(|entry| name(entry) == "Fold_UiScrollbar");
    let check = order.iter().position(|entry| name(entry) == "Chk_ScrollbarHeaderInteractable");
    if let (Some(fold), Some(check)) = (fold, check) && fold < check { order[fold..=check].rotate_right(1); }
}

pub(super) fn editable(state: &EditorState, owner: Entity) -> bool {
    !state.is_playing && !state.is_paused && !state.locked_entities.contains(&owner.to_bits())
}

pub(super) fn allows_command(state: &EditorState, world: &World, owner: Entity, id: &str) -> bool {
    Kind::Scrollbar.present(world, owner) && (editable(state, owner) || matches!(id, "Fold_UiScrollbar" | "Btn_ScrollbarHandlePing" | "Btn_ScrollbarScrollRectPing"))
}

pub(super) fn focus(state: &mut EditorState, id: &str) {
    state.canvas_controls.focus = Some(id.into());
    state.focus_panel = FocusPanel::Inspector;
    let in_prefab_order = state.prefab_ui.tab_order.borrow().iter().any(|control| control == id);
    if in_prefab_order { crate::inspector_panel::prefab::focus(state, id.into()); }
}

fn active_picker(state: &EditorState) -> Option<&str> {
    if state.open_menu != OpenMenu::CanvasPicker { return None; }
    state.canvas_picker.as_deref().filter(|id| is_picker(id))
}

pub(super) fn picker_is_open(state: &EditorState, id: &str) -> bool { active_picker(state) == Some(id) }

pub(crate) fn close_picker(state: &mut EditorState) {
    if let Some(id) = active_picker(state).map(str::to_owned) {
        state.canvas_picker = None;
        if state.focus_panel == FocusPanel::Inspector { focus(state, &id); }
    }
}

pub(crate) fn keep_picker(state: &EditorState, name: &str) -> bool {
    active_picker(state).is_some_and(|id| name == id || matches!(name, "CanvasPickerNext" | "CanvasPickerPrevious")
        || name.strip_prefix("StandardCanvasPick_").and_then(|entry| entry.rsplit_once('_')).is_some_and(|(picker, _)| picker == id))
}

pub(crate) fn picker_key(key: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
    let Some(id) = active_picker(state) else { return false; };
    if matches!(key, KeyCode::Escape | KeyCode::Tab) {
        state.close_menus();
        return true;
    }
    if !matches!(key, KeyCode::ArrowDown | KeyCode::ArrowUp | KeyCode::Home | KeyCode::End | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) { return false; }
    let entries = picker_entries(state, app, id).unwrap_or_default();
    let items: Vec<_> = entries.iter().filter_map(|entry| match entry { MenuEntry::Item { id, enabled: true, .. } => Some(id), _ => None }).collect();
    let len = items.len();
    if len == 0 { return true; }
    let current = items.iter().position(|id| id.as_str() == state.hovered);
    let next = match key {
        KeyCode::ArrowDown => current.map_or(0, |i| (i + 1) % len),
        KeyCode::ArrowUp => current.map_or(len - 1, |i| (i + len - 1) % len),
        KeyCode::Home => 0,
        KeyCode::End => len - 1,
        _ => {
            if let Some(index) = current { crate::inspector_2d_actions::handle_command(items[index], state, app); }
            return true;
        }
    };
    state.hovered.clone_from(items[next]);
    true
}

pub(super) fn axis_ops(world: &World, owner: Entity, value: UiScrollbar) -> Vec<SceneOp> {
    let Some(current) = world.get::<UiScrollbar>(owner) else { return Vec::new(); };
    if current == &value { return Vec::new(); }
    let mut ops = vec![edit_op(owner, Edit::Scrollbar(Some(value)))];
    if current.axis == value.axis { return ops; }
    let (old_track, old_handle) = scrollbar_template_rects(current.axis);
    let (new_track, new_handle) = scrollbar_template_rects(value.axis);
    if let Some(track) = world.get::<RectTransform>(owner).copied()
        && track.size_delta == old_track.size_delta && track.anchor_min == old_track.anchor_min && track.anchor_max == old_track.anchor_max {
        ops.push(edit_op(owner, Edit::Rect(Some(RectTransform { size_delta: new_track.size_delta, ..track }))));
    }
    if let Some(handle) = current.handle_rect.resolve(world)
        && world.get::<ParentEntity>(handle).is_some_and(|parent| parent.0 == owner)
        && world.get::<UiCanvas>(handle).is_none() && world.get::<UiImage>(handle).is_some()
        && world.get::<RectTransform>(handle) == Some(&old_handle) {
        ops.push(edit_op(handle, Edit::Rect(Some(new_handle))));
    }
    ops
}

pub(crate) fn scrollbar_binding_issue(world: &World, owner: Entity, slot: Slot) -> Option<String> {
    slot_index(slot)?;
    let error = slot.resolve(world, owner).err()?;
    if error == Error::Unassigned && slot == Slot::ScrollbarScrollRect { return None; }
    Some(diagnostic(world, slot, error))
}

pub(crate) fn scrollbar_rejected_pick(state: &EditorState, owner: Entity, slot: Slot) -> Option<&str> {
    let (entity, reason) = state.canvas_controls.scrollbar_binding_feedback[slot_index(slot)?].as_ref()?;
    (*entity == owner).then_some(reason.as_str())
}

pub(super) fn clear_feedback(state: &mut EditorState, slot: Slot) {
    if let Some(index) = slot_index(slot) { state.canvas_controls.scrollbar_binding_feedback[index] = None; }
}

pub(super) fn binding_feedback(state: &mut EditorState, owner: Entity, slot: Slot, reason: String) {
    if let Some(index) = slot_index(slot) {
        state.status_message.clone_from(&reason);
        state.canvas_controls.scrollbar_binding_feedback[index] = Some((owner, reason));
    }
}

pub(super) fn diagnostic(world: &World, slot: Slot, error: Error) -> String {
    let handle = slot == Slot::ScrollbarHandle;
    match error {
        Error::Missing(id) if handle => format!("Handle deleted (#{id}). Assign a child with RectTransform and Image."),
        Error::Missing(id) => format!("Target deleted (#{id}). Pick a target or Clear."),
        Error::Unassigned if handle => "No handle. Assign a child with RectTransform and Image.".into(),
        Error::CanvasMissing => "Scrollbar has no Canvas. Move it under a Canvas.".into(),
        Error::DifferentCanvas if handle => "Handle is outside this Canvas. Assign a child with RectTransform and Image.".into(),
        Error::DifferentCanvas => "Target is outside this Canvas. Pick a ScrollRect in this Canvas.".into(),
        Error::InactiveHierarchy(entity) => {
            let name = world.get::<SceneName>(entity).map_or("Object", |name| name.0.as_str());
            format!("{name} is inactive. Enable it or pick another target.")
        }
        Error::RectTransformMissing if handle => "Handle requires a RectTransform. Assign a child with RectTransform and Image.".into(),
        Error::RectTransformMissing => "Target requires a RectTransform. Add it or pick another target.".into(),
        Error::ImageMissing => "Handle requires an Image. Assign a child with RectTransform and Image.".into(),
        Error::ScrollbarHandleNotDescendant => "Handle must be a child of this Scrollbar. Assign a child with RectTransform and Image.".into(),
        Error::ScrollRectDisabled => "Target ScrollRect is disabled. Enable it or pick another target.".into(),
        Error::ScrollRectAxisDisabled(ScrollbarAxis::Horizontal) => "Horizontal axis is off. Enable it or pick another target.".into(),
        Error::ScrollRectAxisDisabled(ScrollbarAxis::Vertical) => "Vertical axis is off. Enable it or pick another target.".into(),
        Error::ScrollRectUnrestricted => "Target uses Unrestricted. Set Clamped or pick another target.".into(),
        Error::ScrollRectViewportInvalid => "Target Viewport is invalid. Repair the ScrollRect Viewport or pick another target.".into(),
        Error::ScrollRectContentInvalid => "Target Content is invalid. Repair the ScrollRect Content or pick another target.".into(),
        Error::ScrollbarInsideContent => "Scrollbar is inside the target Content. Move it outside Content or pick another target.".into(),
        _ if handle => "Invalid handle. Assign a child with RectTransform and Image.".into(),
        _ => "Target requires a ScrollRect. Add it or pick another target.".into(),
    }
}
