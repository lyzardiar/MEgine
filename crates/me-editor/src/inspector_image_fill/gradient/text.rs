//! Text-specific authoring rules for the shared two-stop gradient picker.

use super::*;

pub(crate) const KEY: &str = "ui_text.linear_gradient";
pub(crate) const TAGS_KEY: &str = "ui_text.override_color_tags";
pub(crate) const ENABLE: &str = "UiTextGradientEnabled";
pub(crate) const TAGS: &str = "UiTextOverrideColorTags";
pub(crate) const DIRECTION: &str = "UiTextGradientDirection";
pub(super) const REVERSE: &str = "UiTextGradientReverse";
pub(super) const START: &str = "UiTextGradientStart";
pub(super) const END: &str = "UiTextGradientEnd";
pub(super) const HORIZONTAL: &str = "UiTextGradientHorizontal";
pub(super) const VERTICAL: &str = "UiTextGradientVertical";
const STRIP: &str = "UiTextGradientPreview";

pub(super) fn control(id: &str) -> bool {
    matches!(id, ENABLE | DIRECTION | REVERSE | START | END | TAGS)
}

pub(crate) fn editable(state: &EditorState, world: &World, owner: Entity) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && !crate::inspector_2d_actions::object_locked(state, world, owner)
        && world.get::<me_scene::TransientSceneEntity>(owner).is_none()
        && crate::inspector_2d::text_overflow::input_role(world, owner).is_none()
}

pub(crate) fn field_editable(key: &str, state: &EditorState, world: &World, owner: Entity) -> bool {
    !matches!(key, KEY | TAGS_KEY) || editable(state, world, owner)
}

fn marker(owner: Entity) -> String { format!("UiTextGradientOwner::{}", owner.to_bits()) }

pub(super) fn current_tree(tree: &UiTree, state: &EditorState) -> bool {
    state.inspected_entity().is_some_and(|owner| {
        let marker = marker(owner);
        tree.iter().any(|(_, node)| node.name == marker)
    })
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, world: &World, body: UiNodeId, owner: Entity, text: &me_scene::UiText) {
    if crate::inspector_2d::text_overflow::input_role(world, owner).is_some() {
        let width = crate::sprite_authoring_ui::inner_width(tree, body);
        crate::canvas_binding_ui::wrapped_label(tree, body, "UiTextGradientInput",
            "Input Field text uses a single vertex color.", pk::MUTED, width);
        return;
    }
    let enabled = editable(state, world, owner);
    let button = ui::field(tree, body, state, ENABLE, "Color Gradient",
        if text.linear_gradient.is_some() { "On" } else { "Off" }, enabled);
    ui::marker(tree, button, marker(owner));
    let value = state.image_gradient_draft.as_ref()
        .filter(|draft| draft.endpoint.text() && draft.owner == owner && current(state, world, draft))
        .map(|draft| &draft.value).or(text.linear_gradient.as_ref());
    if let Some(value) = value {
        ui::details(tree, state, body, value, text.color, enabled, DIRECTION, REVERSE,
            [Endpoint::TextStart, Endpoint::TextEnd], STRIP, "Gradient × Vertex Color");
        if !value.is_valid() {
            let width = crate::sprite_authoring_ui::inner_width(tree, body);
            crate::canvas_binding_ui::wrapped_label(tree, body, "UiTextGradientError",
                "Invalid gradient. Switch Color Gradient off and on to reset it.", pk::ERR, width);
        }
    }
    ui::field(tree, body, state, TAGS, "Override Color Tags",
        if text.override_color_tags { "On" } else { "Off" }, enabled);
}

pub(super) fn direction_entries(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    let owner = crate::inspector_actions::components::current_owner(state, app);
    let value = owner.and_then(|owner| app.world.get::<me_scene::UiText>(owner)?.linear_gradient);
    let enabled = owner.is_some_and(|owner| editable(state, &app.world, owner))
        && value.is_some_and(|value| value.is_valid());
    vec![
        item_ex(HORIZONTAL, None, "Horizontal", "", enabled, value.is_some_and(|value| value.direction == Direction::Horizontal)),
        item_ex(VERTICAL, None, "Vertical", "", enabled, value.is_some_and(|value| value.direction == Direction::Vertical)),
    ]
}

pub(super) fn write_gradient(state: &mut EditorState, app: &mut App, owner: Entity, gradient: Option<Gradient>, label: &str) {
    if !editable(state, &app.world, owner) { return; }
    let Some(mut text) = app.world.get::<me_scene::UiText>(owner).cloned() else { return; };
    let gradient = match gradient {
        Some(value) => {
            let Some(value) = value.normalized_for_authoring() else { return; };
            Some(value)
        }
        None => None,
    };
    if text.linear_gradient != gradient {
        text.linear_gradient = gradient;
        crate::canvas_ops::edit_components(state, app, owner, label, [CanvasComponentEdit::Text(Some(text))]);
    }
}

pub(super) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !control(id) && !matches!(id, HORIZONTAL | VERTICAL) { return false; }
    let Some(owner) = state.inspected_entity() else { return true; };
    if matches!(id, HORIZONTAL | VERTICAL)
        && (state.canvas_picker.as_deref() != Some(DIRECTION)
            || crate::inspector_actions::components::current_owner(state, app) != Some(owner)) { return true; }
    if !editable(state, &app.world, owner) { return true; }
    if control(id) { focus_control(state, app, owner, id); }
    if state.inspected_entity() != Some(owner) { return true; }
    let Some(text) = app.world.get::<me_scene::UiText>(owner) else { return true; };
    let value = text.linear_gradient;
    match id {
        ENABLE => write_gradient(state, app, owner, value.is_none().then(Gradient::default), "Toggle Text Color Gradient"),
        TAGS => {
            let mut text = text.clone();
            text.override_color_tags = !text.override_color_tags;
            crate::canvas_ops::edit_components(state, app, owner, "Override Text Color Tags", [CanvasComponentEdit::Text(Some(text))]);
        }
        DIRECTION => {
            let Some(value) = value.filter(|value| value.is_valid()) else { return true; };
            let same = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(DIRECTION);
            state.close_menus();
            if !same {
                crate::inspector_actions::components::bind_named_menu(state, OpenMenu::CanvasPicker, DIRECTION);
                state.canvas_picker_page = usize::from(value.direction == Direction::Vertical);
            }
        }
        HORIZONTAL | VERTICAL | REVERSE => {
            if id != REVERSE { state.close_menus(); }
            let Some(mut value) = value.filter(|value| value.is_valid()) else { return true; };
            if id == REVERSE { value.reverse = !value.reverse; }
            else { value.direction = if id == HORIZONTAL { Direction::Horizontal } else { Direction::Vertical }; }
            write_gradient(state, app, owner, Some(value), "Edit Text Color Gradient");
        }
        START | END => {
            if let Some(value) = value.filter(|value| value.is_valid()) {
                open_endpoint(state, owner, if id == START { Endpoint::TextStart } else { Endpoint::TextEnd }, value);
            }
        }
        _ => {}
    }
    true
}
