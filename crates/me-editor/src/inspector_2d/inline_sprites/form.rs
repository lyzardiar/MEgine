//! Vertical binding rows in the UI Text Inspector.

use super::{CLEAR, Field, INSERT, LOCATE, REBIND, TOGGLE, assets, can_insert, editable, source_read_only};
use crate::insp_widgets::inspector_available_width;
use crate::inspector_2d::field_in_row;
use crate::inspector_canvas_controls::{AMBER, wrap_caption};
use crate::kit;
use crate::state::{EditorState, FocusedInput, OpenMenu};
use crate::theme_ext::pk;
use me_app::App;
use me_ecs::Entity;
use me_scene::{InlineSpriteRef, MAX_INLINE_SPRITE_BINDINGS, UiText};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity, text: &UiText) {
    let width = inspector_available_width(tree, parent);
    let [left, _, right, _] = tree.get(parent).unwrap().style.padding_sides();
    let width = if width.is_finite() { width } else { 200.0 };
    let inner = (width - left - right - 4.0).max(24.0);
    let authoring = editable(state, owner) && !crate::inspector_2d_actions::object_locked(state, &app.world, owner);
    let form = tree.spawn("InlineSpriteBindings", WidgetKind::Panel, UiStyle { gap: 4.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, form);

    let toggle = kit::text_btn(tree, state, TOGGLE, Some(if text.inline_sprites_enabled { ic::CHECK } else { ic::SQUARE }), "Inline Sprites", false, 24.0, true, text.inline_sprites_enabled, pk::TEXT);
    attach_control(tree, form, toggle, authoring);
    action(tree, state, form, INSERT, "Insert Marker…", true, authoring && can_insert(text));
    if text.inline_sprite_bindings.len() >= MAX_INLINE_SPRITE_BINDINGS {
        caption(tree, form, "InlineSpriteLimit", &format!("{MAX_INLINE_SPRITE_BINDINGS} binding limit reached"), inner, AMBER);
    }
    if let Some((entity, message)) = state.inline_sprite_inspector.notice.as_ref().filter(|(entity, _)| *entity == owner && authoring) {
        caption(tree, form, &format!("InlineSpriteNotice_{}", entity.to_bits()), message, inner, AMBER);
    }

    for (index, binding) in text.inline_sprite_bindings.iter().enumerate() {
        let row = tree.spawn(format!("InlineSpriteBinding_{index}"), WidgetKind::Panel, UiStyle { gap: 3.0, pad: Some([0.0, 6.0, 0.0, 4.0]), flex_shrink: 0.0, ..Default::default() });
        tree.add_child(form, row);
        caption(tree, row, &format!("InlineSpriteKey_{index}"), &format!("<sprite={}>", binding.key), inner, pk::IC_CANVAS);
        let assigned = binding.sprite != InlineSpriteRef::default();
        if assigned {
            let info = assets::feedback(app, state, &binding.sprite);
            let color = if matches!(info.status, assets::SpriteStatus::Missing | assets::SpriteStatus::SourceFallback) { AMBER } else { pk::MUTED };
            caption(tree, row, &format!("InlineSpriteName_{index}"), &info.name, inner, pk::TEXT);
            caption(tree, row, &format!("InlineSpriteStatus_{index}"), info.status.label(), inner, color);
            if let Some(detail) = info.detail {
                caption(tree, row, &format!("InlineSpriteDiagnostic_{index}"), &detail, inner, color);
            }
        } else {
            caption(tree, row, &format!("InlineSpriteStatus_{index}"), "Unassigned Sprite", inner, pk::MUTED);
        }

        for (field, label) in Field::ALL.into_iter().zip(["Width (em)", "Height (em)", "Alt Text"]) {
            let id = format!("{}{index}", field.prefix());
            caption(tree, row, &format!("{id}Label"), label, inner, pk::MUTED);
            let slot = kit::row(tree, format!("{id}Row"), 24.0, 0.0, [0.0; 2]);
            tree.add_child(row, slot);
            field_in_row(tree, state, slot, &id, &field.value(binding), 24.0);
            let control = tree.get(slot).unwrap().children[0];
            if !authoring { read_only(tree, control); }
            let active = authoring && state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(&id);
            if active && field.edit(text, index, &state.numeric_draft).is_err() {
                tree.set_style(control, UiStyle { border_color: pk::ERR, ..tree.get(control).unwrap().style });
            }
        }

        for (prefix, label, enabled) in [(LOCATE, "Locate", assigned), (REBIND, "Rebind…", true), (CLEAR, "Clear", assigned)] {
            action(tree, state, row, &format!("{prefix}{index}"), label, prefix == REBIND, authoring && enabled);
        }
    }
}

fn action(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, picker: bool, enabled: bool) {
    let open = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(id);
    let button = kit::text_btn(tree, state, id, None, label, picker, 24.0, true, open, if enabled { pk::TEXT } else { pk::MUTED });
    attach_control(tree, parent, button, enabled);
}

fn attach_control(tree: &mut UiTree, parent: UiNodeId, control: UiNodeId, enabled: bool) {
    tree.set_style(control, UiStyle { width: None, ..tree.get(control).unwrap().style });
    if !enabled { read_only(tree, control); }
    tree.add_child(parent, control);
}

fn read_only(tree: &mut UiTree, control: UiNodeId) {
    let node = tree.get_mut(control).unwrap();
    node.kind = WidgetKind::Panel;
    node.style.hit_test_transparent = true;
}

pub(crate) fn apply_source_read_only(tree: &mut UiTree, state: &EditorState, text: &UiText, row: UiNodeId) {
    if source_read_only(state, text) && let Some(&field) = tree.get(row).unwrap().children.last() { read_only(tree, field); }
}

fn caption(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: f32, color: [f32; 4]) {
    let mut lines = Vec::new();
    for line in wrap_caption(text, width).split('\n') {
        if kit::measure(line, 11.0, FontKind::Sans) <= width { lines.push(line.to_owned()); continue; }
        let mut part = String::new();
        for character in line.chars() {
            part.push(character);
            if part.len() > character.len_utf8() && kit::measure(&part, 11.0, FontKind::Sans) > width {
                part.pop();
                lines.push(std::mem::take(&mut part));
                part.push(character);
            }
        }
        lines.push(part);
    }
    let label = kit::text(tree, id, &lines.join("\n"), 11.0, color, FontKind::Sans, Some(width));
    tree.set_style(label, UiStyle { height: Some(lines.len() as f32 * 16.0), ellipsis: false, ..tree.get(label).unwrap().style });
    tree.add_child(parent, label);
}

pub(super) fn picker_label(name: &str) -> String {
    const MAX_WIDTH: f32 = 260.0;
    if kit::measure(name, 12.0, FontKind::Sans) <= MAX_WIDTH { return name.into(); }
    let mut tail = String::new();
    for character in name.chars().rev() {
        tail.insert(0, character);
        if kit::measure(&tail, 12.0, FontKind::Sans) > MAX_WIDTH - 16.0 { tail.remove(0); break; }
    }
    format!("…{tail}")
}
