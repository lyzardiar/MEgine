//! UI Text Overflow picker and its author transaction.

use crate::canvas_binding_ui::{property_row, wrapped_label};
use crate::canvas_ops::edit_components;
use crate::insp_widgets::{compact_inspector_section, field_box, inspector_available_width, picker_field};
use crate::menu_engine::{MenuEntry, item_ex};
use crate::state::{EditorState, FocusPanel, FocusedInput, OpenMenu};
use crate::{kit, theme_ext::pk};
use me_app::App;
use me_ecs::{Entity, World};
use me_scene::{CanvasBindingSlot as Slot, CanvasComponentEdit, InputLineType, InputTextBinding, SceneName, UiInputField, UiText, UiTextOverflow as Mode};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};
use winit::keyboard::KeyCode;

pub(crate) const PICK: &str = "UiTextOverflowPickBtn";
pub(crate) const WRAP: &str = "UiTextWrapToggle";
pub(crate) const RAYCAST: &str = "UiTextRaycastToggle";
pub(crate) const ROW: &str = "UiTextOverflowRow";
pub(crate) const READ_ONLY: &str = "UiTextOverflow::read_only";
pub(crate) const READ_ONLY_MESSAGE: &str = "Read-only while playing";
const OPTION: &str = "UiTextOverflowOption_";
const MODES: [(Mode, &str); 3] = [(Mode::Legacy, "Legacy"), (Mode::Clip, "Clip"), (Mode::Ellipsis, "Ellipsis")];

pub(crate) fn option(index: usize) -> String { format!("{OPTION}{index}") }
fn index(id: &str) -> Option<usize> { id.strip_prefix(OPTION)?.parse::<usize>().ok().filter(|i| *i < MODES.len()) }
fn selected(world: &World, entity: Entity) -> usize {
    let mode = world.get::<Mode>(entity).copied().unwrap_or(Mode::Legacy);
    MODES.iter().position(|(value, _)| *value == mode).unwrap()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InputRole {
    Body(InputLineType),
    Placeholder,
    Mirror,
}

// Match the input overrides in me-ui-bridge's canvas_font. A text node can also
// be the field itself. Resolve bindings so stale or cross-canvas links don't lock it.
pub(crate) fn input_role(world: &World, entity: Entity) -> Option<InputRole> {
    let mut current = Some(entity);
    let mut placeholder = false;
    for _ in 0..world.entities().len() {
        let Some(owner) = current else { break };
        if let Some(field) = world.get::<UiInputField>(owner) {
            if Slot::InputText.resolve(world, owner).ok() == Some(entity) {
                return Some(InputRole::Body(field.line_type));
            }
            placeholder |= Slot::InputPlaceholder.resolve(world, owner).ok() == Some(entity);
        }
        current = world.get::<me_ecs::ParentEntity>(owner).map(|parent| parent.0);
    }
    if placeholder { return Some(InputRole::Placeholder); }
    let name = &world.get::<SceneName>(entity)?.0;
    let mut fields = world.try_query::<&UiInputField>()?;
    let mirror = fields.iter(world).any(|field| [&field.on_value_changed, &field.on_submit, &field.on_end_edit].into_iter().any(|event| {
        matches!(event, InputTextBinding::SyncText { target_name, .. } if target_name == name)
    }));
    mirror.then_some(InputRole::Mirror)
}

fn shared(state: &EditorState, world: &World) -> Option<usize> {
    let index = selected(world, state.active_inspected_entity()?);
    state.inspected_entities().iter().all(|&e| selected(world, e) == index).then_some(index)
}

fn editable(state: &EditorState, world: &World, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && !crate::inspector_2d_actions::object_locked(state, world, entity)
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, world: &World, body: UiNodeId, _entity: Entity, role: Option<InputRole>) {
    let value = shared(state, world).map_or("—", |i| MODES[i].1);
    if let Some(role) = role {
        let source = match role {
            InputRole::Body(_) => "Input Field text",
            InputRole::Placeholder => "Input Field placeholder",
            InputRole::Mirror => "Input Field sync target",
        };
        let width = crate::sprite_authoring_ui::inner_width(tree, body);
        wrapped_label(tree, body, "UiTextInputOverflow",
            &format!("{source} uses plain text. Overflow is inactive. Unbinding restores {value}."), pk::MUTED, width);
        return;
    }
    let row = if state.is_playing || state.is_paused { read_only_row(tree, body) } else { property_row(tree, body, ROW, "Overflow") };
    let field = if state.inspected_entities().iter().all(|&e| editable(state, world, e)) { picker_field(tree, state, PICK, None, value, picked(state)) } else {
        let field = field_box(tree, PICK, false);
        tree.get_mut(field).unwrap().kind = WidgetKind::Panel;
        let style = tree.get(field).unwrap().style;
        tree.set_style(field, UiStyle { hit_test_transparent: true, ..style });
        let label = kit::text_grow(tree, format!("{PICK}::lbl"), value, 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(field, label);
        field
    };
    tree.add_child(row, field);
}

fn read_only_row(tree: &mut UiTree, body: UiNodeId) -> UiNodeId {
    let width = inspector_available_width(tree, body);
    compact_inspector_section(tree, body, width);
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    let inner_width = (width - left - right).max(1.0);
    if width >= 260.0 {
        wrapped_label(tree, body, READ_ONLY, READ_ONLY_MESSAGE, pk::MUTED, inner_width - 2.0);
        return property_row(tree, body, ROW, "Overflow");
    }

    let group = tree.spawn(format!("{ROW}Group"), WidgetKind::Panel, UiStyle { gap: 2.0, flex_shrink: 0.0, ..Default::default() });
    let heading = tree.spawn(format!("{ROW}::heading"), WidgetKind::Panel, UiStyle { direction: FlexDir::Row, align_items: Some(Align::Center), gap: 6.0, ..Default::default() });
    let title = kit::text(tree, format!("{ROW}::lbl"), "Overflow", 11.0, pk::TEXT, FontKind::Sans, None);
    let notice = tree.spawn(format!("{ROW}::notice"), WidgetKind::Panel, UiStyle::default());
    let title_width = tree.get(title).unwrap().style.width.unwrap();
    let notice_width = inner_width - title_width - 6.0;
    let inline = notice_width >= kit::measure("Read-only", 11.0, FontKind::Sans) + 2.0;
    tree.add_child(heading, title);
    tree.add_child(group, heading);
    tree.add_child(if inline { heading } else { group }, notice);
    wrapped_label(tree, notice, READ_ONLY, READ_ONLY_MESSAGE, pk::MUTED, (if inline { notice_width } else { inner_width }) - 2.0);
    let row = kit::row(tree, ROW, 24.0, 4.0, [0.0; 2]);
    tree.add_child(group, row);
    tree.add_child(body, group);
    row
}

pub(crate) fn tab_control(id: &str) -> bool {
    super::text_style::control(id) || matches!(id, PICK | WRAP | RAYCAST | "UiTextAutoSizeToggle" | "UiTextRichToggle" | "Fold_RectAnchors" | "Fold_UiTextExtra" | "Fold_UiTextConfigured")
        || id.starts_with("CanvasPick_UiAlign") && !id.contains("::")
        || matches!(id, "Fold_ImageRaycastPadding" | "Fold_TextRaycastPadding"
            | super::canvas_form::TEXT_LAYOUT_FOLD | super::canvas_form::IMAGE_LAYOUT_FOLD)
}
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
    if state.active_inspected_entity() != state.text_overflow_picker_owner
        || !state.inspected_entities().iter().all(|&e| editable(state, world, e) && world.get::<UiText>(e).is_some() && input_role(world, e).is_none()) {
        return Vec::new();
    }
    let current = shared(state, world);
    MODES.iter().enumerate().map(|(i, (_, text))| item_ex(option(i), None, *text, "", true, Some(i) == current)).collect()
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if id != PICK && !id.starts_with(OPTION) { return false; }
    let can_edit = state.inspected_entities().iter().all(|&e| editable(state, &app.world, e) && app.world.get::<UiText>(e).is_some() && input_role(&app.world, e).is_none()) && in_view(state);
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
            if let Some(i) = index(id) && Some(i) != shared(state, &app.world) {
                let mode = (MODES[i].0 != Mode::Legacy).then_some(MODES[i].0);
                if state.inspected_entities().len() > 1 {
                    let ops = state.inspected_entities().iter().copied().filter(|&e| selected(&app.world, e) != i)
                        .map(|e| crate::canvas_ops::edit_op(e, CanvasComponentEdit::TextOverflow(mode))).collect();
                    state.commit_tx(app, me_scene::TransactionBatch { label: "Change UI Text Overflow".into(), ops });
                } else { edit_components(state, app, entity, "Change UI Text Overflow", [CanvasComponentEdit::TextOverflow(mode)]); }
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
                if let (Some(i), Some(entity)) = (current, state.active_inspected_entity()) { command(&option(i), state, app, entity); }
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
        Some(PICK) => state.active_inspected_entity().filter(|e| editable(state, &app.world, *e)).is_some_and(|entity| command(PICK, state, app, entity)),
        Some(WRAP) => crate::inspector_2d_actions::handle_command(WRAP, state, app),
        Some(RAYCAST) => crate::inspector_2d_actions::handle_command(RAYCAST, state, app),
        Some(id) if tab_control(id) => crate::inspector_2d_actions::handle_command(&id.to_owned(), state, app),
        _ => false,
    }
}
