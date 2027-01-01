//! Whole-text typography. Decorations are authored independently of markup and captions.
use super::*;
use crate::canvas_ops::edit_components;
use crate::tool_state::FocusPanel;
use me_scene::{BoolValueBinding, CanvasBindingSlot, CanvasComponentEdit, FloatValueBinding, IntValueBinding, SceneName, UiDropdown, UiSlider, UiToggle};

mod markup;
use markup::{SpacingKind, Style};

const BOLD: &str = "UiWholeTextBold_";
const ITALIC: &str = "UiWholeTextItalic_";
const UNDERLINE: &str = "UiWholeTextUnderline_";
const STRIKE: &str = "UiWholeTextStrikethrough_";
const RENDER_BITMAP: &str = "UiTextRenderBitmap_";
const RENDER_SDF: &str = "UiTextRenderSdf_";
const SDF_DILATION: &str = "UiTextSdfDilation_";
const SDF_SOFTNESS: &str = "UiTextSdfSoftness_";
const SPACING_FIELDS: [(SpacingKind, &str, &str, &str); 3] = [
    (SpacingKind::Character, "UiCharSpacing_", "UiWholeSpacingRow", "Character Spacing (px)"),
    (SpacingKind::Word, "UiWordSpacing_", "UiWordSpacingRow", "Word Spacing (px)"),
    (SpacingKind::Paragraph, "UiParagraphSpacing_", "UiParagraphSpacingRow", "Paragraph Spacing (px)"),
];

pub(crate) fn line_control(key: &str, entity: Entity) -> Option<String> {
    let prefix = match key { "ui_text.underline" => UNDERLINE, "ui_text.strikethrough" => STRIKE, _ => return None };
    Some(format!("{prefix}{}", entity.to_bits()))
}

fn line_owner(id: &str) -> Option<u64> {
    owner_id(id, UNDERLINE).or_else(|| owner_id(id, STRIKE))
}

fn can_decorate(state: &EditorState, world: &World, entity: Entity) -> bool {
    !state.is_playing && !state.is_paused && state.code.debugger.paused.is_none()
        && !crate::inspector_2d_actions::object_locked(state, world, entity) && world.get::<me_scene::TransientSceneEntity>(entity).is_none()
}

fn owner_id(id: &str, prefix: &str) -> Option<u64> { id.strip_prefix(prefix)?.parse().ok() }

fn spacing_owner(field: &str) -> Option<(SpacingKind, u64)> {
    SPACING_FIELDS.iter().find_map(|&(kind, prefix, _, _)| owner_id(field, prefix).map(|owner| (kind, owner)))
}

pub(crate) fn spacing_field(field: &str) -> bool {
    spacing_owner(field).is_some() || sdf_field(field)
}

pub(crate) fn sdf_field(field: &str) -> bool {
    owner_id(field, SDF_DILATION).is_some() || owner_id(field, SDF_SOFTNESS).is_some()
}

pub(crate) fn sdf_valid(field: &str, draft: &str) -> bool {
    let Some(v) = draft.trim().parse::<f32>().ok().filter(|v| v.is_finite()) else { return false; };
    if owner_id(field, SDF_DILATION).is_some() {
        UiText::SDF_DILATION_RANGE.contains(&v)
    } else {
        UiText::SDF_SOFTNESS_RANGE.contains(&v)
    }
}

pub(crate) fn control(id: &str) -> bool {
    line_owner(id).is_some()
        || owner_id(id, BOLD).is_some()
        || owner_id(id, ITALIC).is_some()
        || owner_id(id, RENDER_BITMAP).is_some()
        || owner_id(id, RENDER_SDF).is_some()
        || id.strip_prefix("CanvasEdit_").is_some_and(spacing_field)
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

fn line_buttons(tree: &mut UiTree, state: &EditorState, entity: Entity, text: &UiText, row: UiNodeId) {
    for (prefix, label, name, active, top) in [
        (UNDERLINE, "U", "Underline", text.underline, 17.0),
        (STRIKE, "S", "Strikethrough", text.strikethrough, 11.0),
    ] {
        let id = format!("{prefix}{}", entity.to_bits());
        let button = kit::text_btn(tree, state, &id, None, label, false, 22.0, true, active, pk::TEXT);
        tree.get_mut(button).unwrap().accessible_label = Some(format!("Whole text {name}: {}", if active { "on" } else { "off" }));
        let rule = tree.spawn(format!("{id}::rule"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([7.0, top]), width: Some(10.0), height: Some(1.0), fill_color: pk::TEXT,
            corner_radius: 0.0, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(button, rule);
        tree.add_child(row, button);
    }
}

fn unavailable(state: &EditorState, world: &World, entity: Entity) -> Option<&'static str> {
    if !can_decorate(state, world, entity) {
        Some("Whole-text style is read-only.")
    } else if world.get::<me_scene::LocalizedTextBinding>(entity).is_some_and(|binding| binding.enabled) {
        Some("Style the localized text in its translation.")
    } else if super::text_overflow::input_role(world, entity).is_some() {
        Some("Input Field displays plain text.")
    } else if driven(world, entity) {
        Some("A control supplies the displayed text.")
    } else { None }
}

fn build_render_mode(tree: &mut UiTree, state: &EditorState, world: &World, body: UiNodeId, entity: Entity, text: &UiText) {
    if !can_decorate(state, world, entity) { return; }
    let bits = entity.to_bits();
    let is_sdf = text.render_mode == me_scene::UiTextRenderMode::Sdf;
    let row = crate::insp_widgets::property_rows(tree, body, "UiTextRenderModeRow", "Render Mode", 136.0, 3.0).1;
    let bmp = kit::text_btn(tree, state, &format!("{RENDER_BITMAP}{bits}"), None, "Bitmap", false, 22.0, true, !is_sdf, pk::TEXT);
    let sdf = kit::text_btn(tree, state, &format!("{RENDER_SDF}{bits}"), None, "SDF", false, 22.0, true, is_sdf, pk::TEXT);
    tree.add_child(row, bmp);
    tree.add_child(row, sdf);
    if is_sdf {
        let dil_field = format!("{SDF_DILATION}{bits}");
        let row = crate::insp_widgets::property_rows(tree, body, "UiTextSdfDilationRow", "SDF Dilation", 66.0, 4.0).1;
        super::field_in_row(tree, state, row, &dil_field, &format!("{:.3}", text.sdf_dilation), 24.0);
        let soft_field = format!("{SDF_SOFTNESS}{bits}");
        let row = crate::insp_widgets::property_rows(tree, body, "UiTextSdfSoftnessRow", "SDF Softness", 66.0, 4.0).1;
        super::field_in_row(tree, state, row, &soft_field, &format!("{:.3}", text.sdf_softness), 24.0);
    }
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, world: &World, body: UiNodeId, entity: Entity, text: &UiText) {
    build_render_mode(tree, state, world, body, entity, text);
    if let Some(message) = unavailable(state, world, entity) {
        if can_decorate(state, world, entity) {
            let row = crate::insp_widgets::property_rows(tree, body, "UiWholeStyleRow", "Font Style", 70.0, 3.0).1;
            line_buttons(tree, state, entity, text, row);
        }
        let width = crate::sprite_authoring_ui::inner_width(tree, body);
        crate::canvas_binding_ui::wrapped_label(tree, body, "UiWholeStyleSource", message, pk::MUTED, width);
        return;
    }
    let layers = markup::layers(text);
    let row = crate::insp_widgets::property_rows(tree, body, "UiWholeStyleRow", "Font Style", 136.0, 3.0).1;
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
    line_buttons(tree, state, entity, text, row);
    if text.rich_text {
        crate::insp_widgets::property_message(tree, body, "UiRichDecorationTags", "In the text source, use <u>underline</u> or <s>strikethrough</s>.", pk::MUTED);
    }
    for (kind, prefix, row_id, label) in SPACING_FIELDS {
        let field = format!("{prefix}{}", entity.to_bits());
        let row = crate::insp_widgets::property_rows(tree, body, row_id, label, 66.0, 4.0).1;
        super::field_in_row(tree, state, row, &field, &markup::current_spacing(&layers, kind).to_string(), 24.0);
    }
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
    if let Some(owner) = line_owner(id) {
        if owner != entity.to_bits() || !can_decorate(state, &app.world, entity) { return true; }
        let Some(mut text) = app.world.get::<UiText>(entity).cloned() else { return true };
        let label = if id.starts_with(UNDERLINE) {
            text.underline = !text.underline;
            "Toggle Text Underline"
        } else {
            text.strikethrough = !text.strikethrough;
            "Toggle Text Strikethrough"
        };
        edit_components(state, app, entity, label, [CanvasComponentEdit::Text(Some(text))]);
        return true;
    }
    if let Some(owner) = owner_id(id, RENDER_BITMAP).or_else(|| owner_id(id, RENDER_SDF)) {
        if owner != entity.to_bits() || !can_decorate(state, &app.world, entity) { return true; }
        let Some(mut text) = app.world.get::<UiText>(entity).cloned() else { return true; };
        let next = if id.starts_with(RENDER_SDF) { me_scene::UiTextRenderMode::Sdf } else { me_scene::UiTextRenderMode::Bitmap };
        if text.render_mode != next {
            text.render_mode = next;
            edit_components(state, app, entity, "Set Text Render Mode", [CanvasComponentEdit::Text(Some(text))]);
        }
        return true;
    }
    let field = id.strip_prefix("CanvasEdit_").unwrap_or(id);
    if let Some(owner) = owner_id(field, SDF_DILATION).or_else(|| owner_id(field, SDF_SOFTNESS)) {
        if owner != entity.to_bits() || !can_decorate(state, &app.world, entity) { return true; }
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field) { return true; }
        let Some(text) = app.world.get::<UiText>(entity) else { return true; };
        let value = if field.starts_with(SDF_DILATION) { text.sdf_dilation } else { text.sdf_softness };
        state.numeric_draft = value.to_string();
        state.canvas_replace_draft = true;
        state.numeric_field = Some(field.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = FocusPanel::Inspector;
        return true;
    }
    let spacing = spacing_owner(field);
    let bits = spacing.map(|(_, owner)| owner).or_else(|| owner_id(field, BOLD)).or_else(|| owner_id(field, ITALIC));
    if bits != Some(entity.to_bits()) || unavailable(state, &app.world, entity).is_some() { return true; }
    if let Some((kind, _)) = spacing {
        if state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field) { return true; }
        let Some(text) = app.world.get::<UiText>(entity) else { return true; };
        state.numeric_draft = markup::current_spacing(&markup::layers(text), kind).to_string();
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
    if let Some(owner) = owner_id(field, SDF_DILATION).or_else(|| owner_id(field, SDF_SOFTNESS)) {
        let Some(entity) = state.inspected_entity().filter(|entity| entity.to_bits() == owner) else { return true; };
        if !can_decorate(state, &app.world, entity) { return true; }
        let is_dilation = field.starts_with(SDF_DILATION);
        let parsed = state.numeric_draft.trim().parse::<f32>().ok().filter(|v| v.is_finite());
        let Some(value) = parsed else {
            state.log("WARN", if is_dilation { "Enter SDF Dilation from -0.5 to 0.5." } else { "Enter SDF Softness from 0.0 to 0.5." });
            return true;
        };
        let Some(mut text) = app.world.get::<UiText>(entity).cloned() else { return true; };
        if is_dilation {
            text.sdf_dilation = value.clamp(*UiText::SDF_DILATION_RANGE.start(), *UiText::SDF_DILATION_RANGE.end());
            edit_components(state, app, entity, "Edit Text SDF Dilation", [CanvasComponentEdit::Text(Some(text))]);
        } else {
            text.sdf_softness = value.clamp(*UiText::SDF_SOFTNESS_RANGE.start(), *UiText::SDF_SOFTNESS_RANGE.end());
            edit_components(state, app, entity, "Edit Text SDF Softness", [CanvasComponentEdit::Text(Some(text))]);
        }
        return true;
    }
    let Some((kind, bits)) = spacing_owner(field) else { return false; };
    let Some(entity) = state.inspected_entity().filter(|entity| entity.to_bits() == bits) else { return true; };
    if unavailable(state, &app.world, entity).is_some() { return true; }
    if let Some(px) = spacing(&state.numeric_draft) {
        apply(state, app, entity, Style::Spacing(kind, px));
    } else {
        state.log("WARN", "Enter spacing from 0 to 128 px.");
    }
    true
}
