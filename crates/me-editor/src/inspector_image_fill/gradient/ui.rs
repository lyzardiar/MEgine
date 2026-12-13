//! Inspector rows and the gradient color picker's numeric controls.

use super::*;
use crate::canvas_binding_ui::wrapped_label;

fn button(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, text: &str, width: Option<f32>, enabled: bool, focus: bool) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Button { label: text.into(), hovered: false, pressed: false }, UiStyle {
        width, height: Some(24.0), flex_grow: if width.is_none() { 1.0 } else { 0.0 }, flex_shrink: 0.0,
        fill_color: if enabled && state.hovered == id { pk::HOVER } else { pk::INPUT },
        text_color: if enabled { pk::TEXT } else { pk::MUTED }, border_width: 1.0,
        border_color: if focus { pk::PINK } else { pk::INPUT_BORDER },
        hit_test_transparent: !enabled, corner_radius: 3.0, ..Default::default()
    });
    tree.add_child(parent, node);
    node
}

pub(super) fn field(tree: &mut UiTree, body: UiNodeId, state: &EditorState, id: &str, label: &str, value: &str, editable: bool) -> UiNodeId {
    let row = crate::insp_widgets::property_rows(tree, body, &format!("{id}Row"), label, 72.0, 4.0).1;
    let focus = state.focus_panel == FocusPanel::Inspector && state.prefab_ui.keyboard.as_ref().or(state.canvas_controls.focus.as_ref()).is_some_and(|focus| focus == id);
    button(tree, row, state, id, value, None, editable, focus)
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, body: UiNodeId, image: &UiImage, tint: [f32; 4]) {
    let Some(owner) = state.inspected_entity() else { return; };
    let width = crate::insp_widgets::inspector_available_width(tree, body);
    let editable = editable(state, owner);
    let saved = image.linear_gradient.as_ref();
    field(tree, body, state, ENABLE, "Linear Gradient", if saved.is_some() { "On" } else { "Off" }, editable);
    let Some(value) = preview(state, owner).or(saved) else { return; };
    details(tree, state, body, value, tint, editable, DIRECTION, REVERSE, [Endpoint::Start, Endpoint::End], STRIP, "Gradient × Tint");
    if !value.is_valid() {
        wrapped_label(tree, body, "UiImageGradientError", "Invalid gradient. Reset Linear Gradient in the Image menu.", pk::ERR, width - 36.0);
    }
    if !editable {
        let reason = if state.is_playing { "Read-only in Play" } else { "GameObject is locked" };
        wrapped_label(tree, body, "UiImageGradientReadOnly", reason, pk::MUTED, width - 36.0);
    }
}

pub(super) fn details(tree: &mut UiTree, state: &EditorState, body: UiNodeId, value: &Gradient, tint: [f32; 4],
    editable: bool, direction_id: &str, reverse_id: &str, endpoints: [Endpoint; 2], strip_id: &str, caption: &str) {
    let valid = value.is_valid();
    let direction = match value.direction { Direction::Horizontal => "Horizontal", Direction::Vertical => "Vertical", Direction::Unknown => "Unknown" };
    field(tree, body, state, direction_id, "Direction", direction, editable && valid);
    field(tree, body, state, reverse_id, "Reverse", if value.reverse { "On" } else { "Off" }, editable && valid);
    for endpoint in endpoints {
        let color = endpoint.get(value);
        let block = field(tree, body, state, endpoint.id(), endpoint.title(), "", editable && valid);
        let style = tree.get(block).unwrap().style;
        let fill_color = if valid { color } else { pk::INPUT };
        tree.set_style(block, UiStyle { fill_color, ..style });
        let hex = if valid { crate::inspector_graphic_effects::hex(color) } else { "Invalid".into() };
        let text = kit::text_grow(tree, format!("{}::Value", endpoint.id()), &hex, 11.0, pk::WHITE, FontKind::Mono);
        let style = tree.get(text).unwrap().style;
        tree.set_style(text, UiStyle { fill_color: pk::TITLE_BOX, hit_test_transparent: true, ..style });
        tree.add_child(block, text);
    }
    let title = kit::text(tree, format!("{strip_id}Title"), caption, 11.0, pk::MUTED, FontKind::Sans, None);
    tree.add_child(body, title);
    strip(tree, body, strip_id, value, tint);
}

pub(super) fn marker(tree: &mut UiTree, parent: UiNodeId, name: String) {
    let marker = tree.spawn(name, WidgetKind::Panel, UiStyle {
        absolute_pos: Some([0.0; 2]), width: Some(0.0), height: Some(0.0), hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(parent, marker);
}

const STRIP_SIZE: [f32; 2] = [120.0, 32.0];

fn strip(tree: &mut UiTree, body: UiNodeId, id: &str, value: &Gradient, tint: [f32; 4]) {
    let [width, height] = STRIP_SIZE;
    let strip = tree.spawn(id, WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(height), flex_shrink: 0.0, hit_test_transparent: true, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(body, strip);
    let vertical = value.direction == Direction::Vertical;
    let [columns, rows] = if vertical { [15, 16] } else { [60, 4] };
    let tile = [width / columns as f32, height / rows as f32];
    for y in 0..rows {
        for x in 0..columns {
            let pos = [x as f32 * tile[0], y as f32 * tile[1]];
            let checker = if ((pos[0] / 8.0) as u32 + (pos[1] / 8.0) as u32) % 2 == 0 { pk::INPUT_BORDER } else { pk::INPUT };
            let sample = [(pos[0] + tile[0] * 0.5) / width, (pos[1] + tile[1] * 0.5) / height];
            let fill_color = me_ui_bridge::evaluate_image_gradient(value, tint, sample).map_or(checker, |rgba| {
                let linear = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
                let srgb = |v: f32| if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
                std::array::from_fn(|i| if i == 3 { 1.0 } else { srgb(rgba[i] * rgba[3] + linear(checker[i]) * (1.0 - rgba[3])) })
            });
            let cell = tree.spawn(format!("{id}::Cell"), WidgetKind::Panel, UiStyle {
                width: Some(tile[0]), height: Some(tile[1]), absolute_pos: Some(pos), fill_color, corner_radius: 0.0, hit_test_transparent: true, ..Default::default()
            });
            tree.add_child(strip, cell);
        }
    }
}

pub(crate) fn picker_channel(tree: &mut UiTree, row: UiNodeId, state: &EditorState, channel: usize, value: f32) {
    let id = CHANNELS[channel];
    let draft = state.image_gradient_draft.as_ref();
    let selected = draft.is_some_and(|draft| draft.focus == channel);
    let text = draft.and_then(|draft| selected.then_some(draft.text[channel].as_ref()).flatten());
    let saved = format!("{value:.3}");
    let input = button(tree, row, state, id, text.map_or(saved.as_str(), |text| &text.value), Some(72.0), true, selected);
    if selected && text.is_some_and(|text| parse_channel(&text.value).is_none()) {
        let style = tree.get(input).unwrap().style;
        tree.set_style(input, UiStyle { border_color: pk::ERR, ..style });
    }
}

pub(crate) fn picker_footer(tree: &mut UiTree, pop: UiNodeId, state: &EditorState, width: f32) {
    let Some(draft) = state.image_gradient_draft.as_ref() else { return; };
    marker(tree, pop, draft.marker());
    if draft.invalid() { wrapped_label(tree, pop, "UiImageGradientPickerError", "Enter a finite RGBA value from 0 to 1.", pk::ERR, width - 24.0); }
    let row = kit::row(tree, "UiImageGradientPickerActions", 24.0, 6.0, [0.0; 2]);
    tree.add_child(pop, row);
    button(tree, row, state, CONFIRM, "Confirm", Some(76.0), !draft.invalid(), draft.focus == 4);
    button(tree, row, state, CANCEL, "Cancel", Some(76.0), true, draft.focus == 5);
}
