//! Whole-text Inspector styles use the same markup as Canvas layout and authoring.
use super::*;
use crate::canvas_ops::edit_components;
use crate::tool_state::FocusPanel;
use me_scene::{BoolValueBinding, CanvasBindingSlot, CanvasComponentEdit, FloatValueBinding, IntValueBinding, SceneName, UiDropdown, UiSlider, UiToggle};

mod markup;
use markup::Style;

const BOLD: &str = "UiWholeTextBold_";
const ITALIC: &str = "UiWholeTextItalic_";
const SPACING: &str = "UiCharSpacing_";

fn owner_id(id: &str, prefix: &str) -> Option<u64> { id.strip_prefix(prefix)?.parse().ok() }

pub(crate) fn spacing_field(field: &str) -> bool { owner_id(field, SPACING).is_some() }

pub(crate) fn control(id: &str) -> bool {
    owner_id(id, BOLD).is_some() || owner_id(id, ITALIC).is_some() || id.strip_prefix("CanvasEdit_").is_some_and(spacing_field)
}

pub(crate) fn spacing(draft: &str) -> Option<f32> {
    draft.trim().parse::<f32>().ok().filter(|px| (0.0..=128.0).contains(px))
}

fn driven(world: &World, entity: Entity) -> bool {
    if world.get::<me_scene::TransientSceneEntity>(entity).is_some() { return true; }
    let name = world.get::<SceneName>(entity).map(|name| name.0.as_str());
    if world.try_query::<(Entity, &UiDropdown)>().is_some_and(|mut query| query.iter(world).any(|(owner, control)| {
        control.caption_text.target() == Some(entity) && CanvasBindingSlot::DropdownCaptionText.resolve(world, owner).ok() == Some(entity)
            || matches!(&control.on_value_changed, IntValueBinding::SyncText { target_name, .. } if Some(target_name.as_str()) == name)
    })) { return true; }
    if world.try_query::<(Entity, &me_scene::UiDragSource)>().is_some_and(|mut query| query.iter(world).any(|(owner, source)| {
        matches!(&source.on_drag_event, me_scene::DragSourceBinding::SetText { target, .. } if target.target() == Some(entity))
            && CanvasBindingSlot::DragSourceEventTarget.resolve(world, owner).ok() == Some(entity)
    })) || world.try_query::<(Entity, &me_scene::UiDropZone)>().is_some_and(|mut query| query.iter(world).any(|(owner, zone)| {
        matches!(&zone.on_drop_event, me_scene::DropZoneBinding::SyncPayloadText { target, .. } if target.target() == Some(entity))
            && CanvasBindingSlot::DropZoneEventTarget.resolve(world, owner).ok() == Some(entity)
    })) { return true; }
    let Some(name) = name else { return false; };
    if world.try_query::<&UiButton>().is_some_and(|mut query| query.iter(world).any(|button| matches!(&button.on_click,
        ButtonClickBinding::SetText { target_name, .. } | ButtonClickBinding::DemoCounterAndSwapSpriteOrder { counter_text_name: target_name, .. } if target_name == name)))
        || world.try_query::<&me_scene::UiTextLinks>().is_some_and(|mut query| query.iter(world).any(|links| matches!(&links.on_link_click,
            me_scene::TextLinkClickBinding::SetText { target_name, .. } if target_name == name)))
        || world.try_query::<&UiSlider>().is_some_and(|mut query| query.iter(world).any(|slider| matches!(&slider.on_value_changed,
            FloatValueBinding::SyncText { target_name, .. } if target_name == name)))
        || world.try_query::<&UiToggle>().is_some_and(|mut query| query.iter(world).any(|toggle| matches!(&toggle.on_value_changed,
            BoolValueBinding::SyncText { target_name, .. } if target_name == name))) { return true; }
    world.try_query::<&me_scene::UiVirtualList>().is_some_and(|mut query| query.iter(world).any(|list| {
        let me_scene::VirtualListRowBinding::FormatChildText { child_name, .. } = &list.on_bind_row else { return false; };
        if !list.enabled || child_name != name { return false; }
        let Some(template) = list.row_template.target() else { return false; };
        let mut at = Some(entity);
        for _ in 0..world.entities().len() {
            let Some(node) = at else { break; };
            if node == template { return true; }
            at = world.get::<ParentEntity>(node).map(|parent| parent.0);
        }
        false
    }))
}

fn unavailable(state: &EditorState, world: &World, entity: Entity) -> Option<&'static str> {
    if state.is_playing || state.is_paused || state.locked_entities.contains(&entity.to_bits()) {
        Some("Whole-text style is read-only.")
    } else if world.get::<me_scene::LocalizedTextBinding>(entity).is_some_and(|binding| binding.enabled) {
        Some("Style the localized text in its translation.")
    } else if super::text_overflow::input_role(world, entity).is_some() {
        Some("Input Field displays plain text.")
    } else if driven(world, entity) {
        Some("A control supplies the displayed text.")
    } else { None }
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, world: &World, body: UiNodeId, entity: Entity, text: &UiText) {
    if let Some(message) = unavailable(state, world, entity) {
        let width = crate::sprite_authoring_ui::inner_width(tree, body);
        crate::canvas_binding_ui::wrapped_label(tree, body, "UiWholeStyleSource", message, pk::MUTED, width);
        return;
    }
    let layers = markup::layers(text);
    let row = crate::insp_widgets::property_rows(tree, body, "UiWholeStyleRow", "Font Style", 58.0, 3.0).1;
    for (prefix, label, name, style) in [(BOLD, "B", "Bold", Style::Bold), (ITALIC, "I", "Italic", Style::Italic)] {
        let id = format!("{prefix}{}", entity.to_bits());
        let active = markup::enabled(&layers, style);
        let button = kit::text_btn(tree, state, &id, None, label, false, 22.0, true, active, pk::TEXT);
        if let Some(&caption) = tree.get(button).and_then(|node| node.children.first()) {
            tree.get_mut(caption).unwrap().style.font = if style == Style::Bold { FontKind::SansSemibold } else { FontKind::SansItalic };
        }
        tree.get_mut(button).unwrap().accessible_label = Some(format!("Whole text {name}: {}", if active { "on" } else { "off" }));
        tree.add_child(row, button);
    }
    let field = format!("{SPACING}{}", entity.to_bits());
    let row = crate::insp_widgets::property_rows(tree, body, "UiWholeSpacingRow", "Character Spacing (px)", 66.0, 4.0).1;
    super::field_in_row(tree, state, row, &field, &markup::current_spacing(&layers).to_string(), 24.0);
}

fn apply(state: &mut EditorState, app: &mut App, entity: Entity, style: Style) {
    let Some(text) = app.world.get::<UiText>(entity) else { return; };
    match markup::change(text, style) {
        Ok(Some(next)) => edit_components(state, app, entity, "Edit Whole Text Style", [CanvasComponentEdit::Text(Some(next))]),
        Ok(None) => {}
        Err(reason) => state.log("WARN", reason),
    }
}

pub(crate) fn command(id: &str, state: &mut EditorState, app: &mut App) -> bool {
    if !control(id) { return false; }
    let Some(entity) = state.inspected_entity() else { return true; };
    let field = id.strip_prefix("CanvasEdit_").unwrap_or(id);
    let bits = owner_id(field, SPACING).or_else(|| owner_id(field, BOLD)).or_else(|| owner_id(field, ITALIC));
    if bits != Some(entity.to_bits()) || unavailable(state, &app.world, entity).is_some() { return true; }
    if spacing_field(field) {
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field) { return true; }
        let Some(text) = app.world.get::<UiText>(entity) else { return true; };
        state.numeric_draft = markup::current_spacing(&markup::layers(text)).to_string();
        state.canvas_replace_draft = true;
        state.numeric_field = Some(field.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = FocusPanel::Inspector;
    } else {
        apply(state, app, entity, if id.starts_with(BOLD) { Style::Bold } else { Style::Italic });
    }
    true
}

pub(crate) fn commit(state: &mut EditorState, app: &mut App, field: &str) -> bool {
    let Some(bits) = owner_id(field, SPACING) else { return false; };
    let Some(entity) = state.inspected_entity().filter(|entity| entity.to_bits() == bits) else { return true; };
    if unavailable(state, &app.world, entity).is_some() { return true; }
    if let Some(px) = spacing(&state.numeric_draft) {
        apply(state, app, entity, Style::Spacing(px));
    } else {
        state.log("WARN", "Enter character spacing from 0 to 128 px.");
    }
    true
}
