//! Inspector keyboard and pointer ownership for camera follow authoring.

use super::{actions, picker, polygon, PICK};
use crate::{state::{EditorState, FocusPanel, FocusedInput, OpenMenu}, workspace::find_rect};
use me_app::App;
use me_ecs::Entity;
use me_render::CameraFollow2D;
use me_ui::{UiStyle, UiTree};
use winit::keyboard::KeyCode;

pub(super) struct NumberDrag {
    entity: Entity,
    id: &'static str,
    before: CameraFollow2D,
    after: CameraFollow2D,
    start: f32,
    moved: bool,
}

pub(crate) fn same_field(state: &EditorState, name: &str) -> bool {
    (actions::FIELDS.contains(&name) || polygon::field(name).is_some()) && state.numeric_field.as_deref() == Some(name)
}

pub(crate) fn press(state: &mut EditorState, app: &mut App, tree: &UiTree, id: &str, cursor: [f32; 2]) -> bool {
    if matches!(id, actions::CREATE | actions::ADD) { return actions::command(id, state, app); }
    if let Some(field) = actions::FIELDS.into_iter().find(|&field| field == id)
        && let Some(axis) = find_rect(tree, &format!("{field}::axis"))
        && me_ui::rect_layout::contains_pixel(axis, cursor)
        && let Some(entity) = state.inspected_entity().filter(|e| !state.locked_entities.contains(&e.to_bits()))
        && let Some(before) = app.world.get::<CameraFollow2D>(entity).cloned()
    {
        state.camera_follow.focus = Some(field.into());
        state.focus_panel = FocusPanel::Inspector;
        state.camera_follow.number_drag = Some(NumberDrag { entity, id: field, after: before.clone(), before, start: cursor[0], moved: false });
        return true;
    }
    let focus = state.camera_follow.order.borrow().iter().find(|entry| entry.as_str() == id).cloned();
    if focus.is_some() { state.focus_panel = FocusPanel::Inspector; }
    state.camera_follow.focus = focus;
    if id.starts_with("CamFollow") || id.starts_with("Fold_CamFollow") || id == super::FOLD {
        if !matches!(id, PICK | "CamFollow2DRebindBtn") && picker::is_open(state) { state.close_menus(); }
        actions::command(id, state, app);
        return true;
    }
    false
}

pub(crate) fn move_number(state: &mut EditorState, x: f32, shift: bool) -> bool {
    let Some(drag) = state.camera_follow.number_drag.as_mut() else { return false; };
    let delta = x - drag.start;
    drag.moved |= delta.abs() >= 3.0;
    if drag.moved {
        let scale = if shift { 0.1 } else { 0.01 };
        let initial = actions::number(&drag.before, drag.id).filter(|v| v.is_finite()).unwrap_or(0.0);
        if let Some(next) = actions::edit_number(drag.before.clone(), drag.id, initial + delta * scale) { drag.after = next; }
    }
    true
}

pub(crate) fn dragging_number(state: &EditorState) -> bool { state.camera_follow.number_drag.is_some() }

pub(crate) fn finish_number(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    let Some(drag) = state.camera_follow.number_drag.take() else { return false; };
    if commit && state.inspected_entity() == Some(drag.entity) {
        if drag.moved { actions::write(state, app, drag.entity, drag.after, "Edit Camera Follow 2D"); }
        else { actions::command(drag.id, state, app); }
    }
    true
}

pub(crate) fn preview(state: &EditorState, camera: Entity) -> Option<CameraFollow2D> {
    state.camera_follow.number_drag.as_ref().filter(|drag| drag.entity == camera).map(|drag| drag.after.clone())
}

pub(crate) fn key(state: &mut EditorState, app: &mut App, code: Option<KeyCode>, text: Option<&str>, ctrl: bool, shift: bool, alt: bool) -> bool {
    if picker::key(state, app, code, text, ctrl, alt) { return true; }
    if polygon::key(state, app, code, ctrl) { return true; }
    let editing = state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref().is_some_and(|id| actions::FIELDS.contains(&id) || polygon::field(id).is_some());
    if editing && code == Some(KeyCode::Escape) {
        state.focused_input = FocusedInput::None;
        state.numeric_field = None;
        state.canvas_replace_draft = false;
        state.camera_follow.invalid_draft = false;
        state.ime_preedit.clear();
        return true;
    }
    if editing && (matches!(code, Some(KeyCode::Backspace | KeyCode::KeyA)) || text.is_some()) {
        state.camera_follow.invalid_draft = false;
    }
    if state.open_menu != OpenMenu::None || state.focus_panel != FocusPanel::Inspector || ctrl || alt { return false; }
    if code == Some(KeyCode::Enter) && !editing && let Some(id) = state.camera_follow.focus.clone() { return actions::command(&id, state, app); }
    if code != Some(KeyCode::Tab) || !editing && state.focused_input != FocusedInput::None { return false; }
    let order = state.camera_follow.order.borrow().clone();
    if order.is_empty() { return false; }
    if editing && actions::finish_field(state, app) == Some(false) { return true; }
    let next = match state.camera_follow.focus.as_ref().and_then(|current| order.iter().position(|id| id == current)) {
        Some(index) if shift => (index + order.len() - 1) % order.len(),
        Some(index) => (index + 1) % order.len(),
        None if shift => order.len() - 1,
        None => 0,
    };
    let field = &order[next];
    state.camera_follow.focus = Some(field.clone());
    state.camera_follow.reveal.set(Some(field.clone()));
    if actions::FIELDS.contains(&field.as_str()) || polygon::field(field).is_some() { actions::command(field, state, app); }
    true
}

pub(crate) fn reveal(tree: &mut UiTree, state: &EditorState) -> bool {
    let Some(id) = state.camera_follow.reveal.take() else { return false; };
    let Some((field, body)) = find_rect(tree, &id).zip(find_rect(tree, "InspectorBody")) else { return false; };
    let delta = if field.y < body.y { field.y - body.y } else if field.y + field.height > body.y + body.height { field.y + field.height - body.y - body.height } else { return false; };
    let Some((content, node)) = tree.iter().find(|(_, node)| node.name == "InspectorContent") else { return false; };
    let style = node.style;
    let offset = (state.script_ui.reveal_scroll.get().unwrap_or(state.insp_scroll) + delta).max(0.0);
    state.script_ui.reveal_scroll.set(Some(offset));
    tree.set_style(content, UiStyle { absolute_pos: Some([0.0, -offset]), ..style });
    true
}

pub(crate) fn drop_target(state: &mut EditorState, app: &mut App, name: &str, target: Entity) -> bool {
    state.camera_follow.drop_hover = false;
    if name != PICK { return false; }
    if let Some(camera) = state.inspected_entity() {
        if me_scene::is_camera_follow_target_allowed(&app.world, camera, target) { actions::bind(state, app, camera, Some(target)); }
        else { state.log("WARN", "Self / Child of Camera"); }
    }
    true
}
