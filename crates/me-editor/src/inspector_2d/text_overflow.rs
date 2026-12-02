//! UI Text Overflow picker and its author transaction.

use crate::canvas_binding_ui::{property_row, wrapped_label};
use crate::canvas_ops::edit_components;
use crate::insp_widgets::{field_box, inspector_available_width, picker_field};
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::{kit, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{CanvasComponentEdit, UiText, UiTextOverflow as Mode};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

pub(crate) const PICK: &str = "UiTextOverflowPickBtn";
pub(crate) const WRAP: &str = "UiTextWrapToggle";
pub(crate) const RAYCAST: &str = "UiTextRaycastToggle";
pub(crate) const ROW: &str = "UiTextOverflowRow";
pub(crate) const READ_ONLY: &str = "UiTextOverflow::read_only";
const OPTION: &str = "UiTextOverflowOption_";
const MODES: [(Mode, &str); 3] = [(Mode::Legacy, "Legacy"), (Mode::Clip, "Clip"), (Mode::Ellipsis, "Ellipsis")];

pub(crate) fn option(index: usize) -> String { format!("{OPTION}{index}") }
fn index(id: &str) -> Option<usize> { id.strip_prefix(OPTION)?.parse::<usize>().ok().filter(|i| *i < MODES.len()) }
fn selected(world: &World, entity: Entity) -> usize {
    let mode = world.get::<Mode>(entity).copied().unwrap_or(Mode::Legacy);
    MODES.iter().position(|(value, _)| *value == mode).unwrap()
}

fn editable(state: &EditorState, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && !state.locked_entities.contains(&entity.to_bits())
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, world: &World, body: UiNodeId, entity: Entity) {
    let row = property_row(tree, body, ROW, "Overflow");
    let value = MODES[selected(world, entity)].1;
    let field = if editable(state, entity) { picker_field(tree, state, PICK, None, value, picked(state)) } else {
        let field = field_box(tree, PICK, false);
        tree.get_mut(field).unwrap().kind = WidgetKind::Panel;
        let style = tree.get(field).unwrap().style;
        tree.set_style(field, UiStyle { hit_test_transparent: true, ..style });
        let label = kit::text_grow(tree, format!("{PICK}::lbl"), value, 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(field, label);
        field
    };
    tree.add_child(row, field);
    if state.is_playing || state.is_paused {
        let width = (inspector_available_width(tree, body) - 16.0).max(1.0);
        wrapped_label(tree, body, READ_ONLY, "Read-only while playing", pk::MUTED, width);
    }
}

pub(crate) fn tab_control(id: &str) -> bool { matches!(id, PICK | WRAP | RAYCAST) }
pub(crate) fn picked(state: &EditorState) -> bool { state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(PICK) }
pub(crate) fn keep_picker(state: &EditorState, id: &str) -> bool { picked(state) && (id == PICK || id.starts_with(OPTION)) }

pub(crate) fn close_picker(state: &mut EditorState) {
    if picked(state) { state.canvas_picker = None; }
    state.text_overflow_picker_owner = None;
}

pub(crate) fn in_view(state: &EditorState) -> bool {
    let order = state.canvas_tab_order.borrow();
    let (view, fields) = &*order;
    fields.iter().find(|(name, _)| name == PICK).is_some_and(|(_, r)| {
        r.width > 0.0 && r.height > 0.0 && r.x + 0.01 >= view.x && r.y + 0.01 >= view.y
            && r.x + r.width <= view.x + view.width + 0.01 && r.y + r.height <= view.y + view.height + 0.01
    })
}

pub(crate) fn entries(state: &EditorState, world: &World) -> Vec<MenuEntry> {
    let Some(entity) = state.inspected_entity().filter(|e| Some(*e) == state.text_overflow_picker_owner && editable(state, *e) && world.get::<UiText>(*e).is_some()) else { return Vec::new() };
    let current = selected(world, entity);
    MODES.iter().enumerate().map(|(i, (_, text))| item_ex(option(i), None, *text, "", true, i == current)).collect()
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if id != PICK && !id.starts_with(OPTION) { return false; }
    let can_edit = editable(state, entity) && app.world.get::<UiText>(entity).is_some() && in_view(state);
    if id == PICK {
        if picked(state) { state.close_menus(); }
        else if can_edit {
            state.focus_panel = FocusPanel::Inspector;
            state.canvas_controls.focus = Some(PICK.into());
            state.canvas_picker = Some(PICK.into());
            state.text_overflow_picker_owner = Some(entity);
            state.open_menu = OpenMenu::CanvasPicker;
            state.hovered = option(selected(&app.world, entity));
        }
    } else if picked(state) {
        let same_owner = state.text_overflow_picker_owner == Some(entity);
        state.close_menus();
        if can_edit && same_owner {
            state.focus_panel = FocusPanel::Inspector;
            state.canvas_controls.focus = Some(PICK.into());
            if let Some(i) = index(id) && i != selected(&app.world, entity) {
                let mode = MODES[i].0;
                edit_components(state, app, entity, "Change UI Text Overflow", [CanvasComponentEdit::TextOverflow((mode != Mode::Legacy).then_some(mode))]);
            }
        }
    }
    true
}

pub(crate) fn key(key: KeyCode, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    if picked(state) {
        let current = index(&state.hovered);
        let count = MODES.len();
        let next = match key {
            KeyCode::Escape => { state.close_menus(); return true; }
            KeyCode::Tab => { state.close_menus(); return false; }
            KeyCode::ArrowDown => current.map_or(0, |i| (i + 1) % count),
            KeyCode::ArrowUp => current.map_or(count - 1, |i| (i + count - 1) % count),
            KeyCode::Home => 0,
            KeyCode::End => count - 1,
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
                if let (Some(i), Some(entity)) = (current, state.inspected_entity()) { command(&option(i), state, app, entity); }
                else { state.close_menus(); }
                return true;
            }
            _ => return false,
        };
        state.hovered = option(next);
        return true;
    }
    if state.open_menu != OpenMenu::None || state.focus_panel != FocusPanel::Inspector || state.focused_input != FocusedInput::None || shift
        || !matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) { return false; }
    match state.canvas_controls.focus.as_deref() {
        Some(PICK) => state.inspected_entity().filter(|e| editable(state, *e)).is_some_and(|entity| command(PICK, state, app, entity)),
        Some(WRAP) => crate::inspector_2d_actions::handle_command(WRAP, state, app),
        Some(RAYCAST) => crate::inspector_2d_actions::handle_command(RAYCAST, state, app),
        _ => false,
    }
}
