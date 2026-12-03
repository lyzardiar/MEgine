//! RigidBody2D's authored display mode using the Physics Inspector picker and undo stack.

use crate::canvas_ops::edit_components;
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, FocusPanel, OpenMenu};
use me_app::App;
use me_ecs::{Entity, World};
use me_physics::{BodyKind, RigidBody2D, RigidBodyInterpolation2D as Mode};
use me_scene::CanvasComponentEdit;
use winit::keyboard::KeyCode;

pub(crate) const PICK: &str = "P2Interpolation";
pub(crate) const NONE: &str = "P2InterpolationNone";
pub(crate) const INTERPOLATE: &str = "P2InterpolationInterpolate";
const OPTIONS: [(Mode, &str); 2] = [(Mode::None, NONE), (Mode::Interpolate, INTERPOLATE)];

pub(super) fn label(mode: Mode) -> &'static str {
    match mode { Mode::None => "None", Mode::Interpolate => "Interpolate" }
}

pub(super) fn editable(state: &EditorState, entity: Entity, body: &RigidBody2D) -> bool {
    !state.is_playing && !state.is_paused && body.enabled && body.kind != BodyKind::Fixed && !state.locked_entities.contains(&entity.to_bits())
}

pub(crate) fn is_open(state: &EditorState) -> bool { state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(PICK) }

pub(crate) fn close_picker(state: &mut EditorState) {
    if is_open(state) { state.canvas_picker = None; }
    state.physics_ui.interpolation_owner = None;
}

fn in_view(state: &EditorState) -> bool {
    let order = state.physics_ui.keyboard_order.borrow();
    let (view, fields) = &*order;
    fields.iter().find(|(id, _)| id == PICK).is_some_and(|(_, r)| r.width > 0.0 && r.height > 0.0 && r.x + 0.01 >= view.x && r.y + 0.01 >= view.y
        && r.x + r.width <= view.x + view.width + 0.01 && r.y + r.height <= view.y + view.height + 0.01)
}

fn target(state: &EditorState, world: &World) -> Option<(Entity, RigidBody2D)> {
    let entity = state.inspected_entity()?;
    let body = *world.get::<RigidBody2D>(entity)?;
    (editable(state, entity, &body) && in_view(state)).then_some((entity, body))
}

pub(crate) fn entries(state: &EditorState, world: &World) -> Vec<MenuEntry> {
    let Some((_, body)) = target(state, world).filter(|(entity, _)| state.physics_ui.interpolation_owner == Some(*entity)) else { return Vec::new(); };
    OPTIONS.into_iter().map(|(mode, id)| item_ex(id, None, label(mode), "", true, body.interpolation == mode)).collect()
}

pub(super) fn press(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if id == PICK {
        let was_open = is_open(state);
        state.close_menus();
        if !was_open && let Some((entity, body)) = target(state, &app.world) {
            state.focus_panel = FocusPanel::Inspector;
            state.physics_ui.keyboard_target = Some(PICK.into());
            state.physics_ui.interpolation_owner = Some(entity);
            state.canvas_picker = Some(PICK.into());
            state.open_menu = OpenMenu::CanvasPicker;
            state.hovered = if body.interpolation == Mode::None { NONE } else { INTERPOLATE }.into();
        }
        return true;
    }
    let Some((mode, _)) = OPTIONS.into_iter().find(|&(_, option)| option == id) else { return false; };
    if is_open(state) {
        let owner = state.physics_ui.interpolation_owner;
        state.close_menus();
        if let Some((entity, mut body)) = target(state, &app.world).filter(|(entity, _)| Some(*entity) == owner) {
            state.focus_panel = FocusPanel::Inspector;
            state.physics_ui.keyboard_target = Some(PICK.into());
            if body.interpolation != mode {
                body.interpolation = mode;
                edit_components(state, app, entity, "Change Rigidbody 2D Interpolation", [CanvasComponentEdit::RigidBody2D(Some(body))]);
            }
        }
    }
    true
}

pub(super) fn key(code: KeyCode, state: &mut EditorState, app: &mut App) -> bool {
    if !is_open(state) { return false; }
    if target(state, &app.world).is_none_or(|(entity, _)| state.physics_ui.interpolation_owner != Some(entity)) {
        state.close_menus();
        return false;
    }
    let current = state.hovered.as_str();
    let next = match code {
        KeyCode::Escape | KeyCode::Tab => { state.close_menus(); return code == KeyCode::Escape; }
        KeyCode::ArrowDown => if current == NONE { INTERPOLATE } else { NONE },
        KeyCode::ArrowUp => if current == INTERPOLATE { NONE } else { INTERPOLATE },
        KeyCode::Home => NONE,
        KeyCode::End => INTERPOLATE,
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
            if matches!(current, NONE | INTERPOLATE) { return press(&current.to_owned(), state, app); }
            state.close_menus();
            return true;
        }
        _ => return false,
    };
    state.hovered = next.into();
    true
}
