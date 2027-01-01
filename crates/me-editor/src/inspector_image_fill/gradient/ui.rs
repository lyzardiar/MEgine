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

fn srgb_to_linear(v: f32) -> f32 {
    let c = v.clamp(0.0, 1.0);
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(v: f32) -> f32 {
    let c = v.clamp(0.0, 1.0);
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

fn mul_srgb_channel(c: f32, t: f32) -> f32 {
    if t >= 1.0 { c.clamp(0.0, 1.0) }
    else if t <= 0.0 { 0.0 }
    else { linear_to_srgb(srgb_to_linear(c) * srgb_to_linear(t)) }
}

fn tint_srgb(c: [f32; 4], tint: [f32; 4]) -> [f32; 4] {
    [
        mul_srgb_channel(c[0], tint[0]),
        mul_srgb_channel(c[1], tint[1]),
        mul_srgb_channel(c[2], tint[2]),
        (c[3] * tint[3]).clamp(0.0, 1.0),
    ]
}

fn strip(tree: &mut UiTree, body: UiNodeId, id: &str, value: &Gradient, tint: [f32; 4]) {
    let [width, height] = STRIP_SIZE;
    let strip = tree.spawn(id, WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(height), flex_shrink: 0.0, hit_test_transparent: true, corner_radius: 0.0, ..Default::default()
    });
    tree.add_child(body, strip);
    let gpu_style = if value.is_valid() {
        let (start, end) = if value.reverse {
            (tint_srgb(value.end_color, tint), tint_srgb(value.start_color, tint))
        } else {
            (tint_srgb(value.start_color, tint), tint_srgb(value.end_color, tint))
        };
        let gradient_direction = if value.direction == Direction::Vertical { [0.0, 1.0] } else { [1.0, 0.0] };
        UiStyle {
            width: Some(width),
            height: Some(height),
            corner_radius: 0.0,
            fill_color: start,
            gradient_end_color: Some(end),
            gradient_direction,
            gradient_checker_px: 8.0,
            hit_test_transparent: true,
            ..Default::default()
        }
    } else {
        UiStyle {
            width: Some(width),
            height: Some(height),
            corner_radius: 0.0,
            fill_color: pk::INPUT,
            gradient_end_color: Some(pk::INPUT),
            gradient_direction: [1.0, 0.0],
            gradient_checker_px: 8.0,
            border_width: 1.0,
            border_color: pk::ERR,
            hit_test_transparent: true,
            ..Default::default()
        }
    };
    let node = tree.spawn(format!("{id}::GpuGradient"), WidgetKind::Panel, gpu_style);
    tree.add_child(strip, node);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_strip_uses_single_gpu_node_with_checkerboard() {
        let mut tree = UiTree::new();
        let body = tree.spawn("Body", WidgetKind::Panel, UiStyle::default());
        let g = Gradient {
            start_color: [1.0, 0.5, 0.25, 0.5],
            end_color: [0.0, 0.4, 0.8, 1.0],
            direction: Direction::Horizontal,
            reverse: false,
        };
        strip(&mut tree, body, "UiImageGradientPreview", &g, [0.5, 1.0, 1.0, 1.0]);
        let strip_id = tree.get(body).unwrap().children[0];
        let children = &tree.get(strip_id).unwrap().children;
        assert_eq!(children.len(), 1);
        let gpu = tree.get(children[0]).unwrap();
        assert_eq!(gpu.name, "UiImageGradientPreview::GpuGradient");
        assert_eq!((gpu.style.width, gpu.style.height), (Some(STRIP_SIZE[0]), Some(STRIP_SIZE[1])));
        let expected_start = tint_srgb(g.start_color, [0.5, 1.0, 1.0, 1.0]);
        let expected_end = tint_srgb(g.end_color, [0.5, 1.0, 1.0, 1.0]);
        for (a, b) in gpu.style.fill_color.into_iter().zip(expected_start) { assert!((a - b).abs() < 1e-5, "{a} != {b}"); }
        for (a, b) in gpu.style.gradient_end_color.unwrap().into_iter().zip(expected_end) { assert!((a - b).abs() < 1e-5, "{a} != {b}"); }
        // Midtone multiply in IEC 61966-2-1 linear space differs from naive sRGB multiply (0.25) due to the linear toe (~0.2370).
        let mid = tint_srgb([0.5, 0.5, 0.5, 0.8], [0.5, 0.5, 0.5, 0.5]);
        assert!((mid[0] - 0.23696682).abs() < 1e-4, "unexpected linear multiply result: {}", mid[0]);
        assert!((mid[3] - 0.4).abs() < 1e-6);
        assert_eq!(gpu.style.gradient_direction, [1.0, 0.0]);
        assert_eq!(gpu.style.gradient_checker_px, 8.0);

        // Reverse + vertical swaps endpoints and sets vertical direction.
        let mut rev = g;
        rev.reverse = true;
        rev.direction = Direction::Vertical;
        strip(&mut tree, body, "UiTextGradientPreview", &rev, [1.0; 4]);
        let strip2 = tree.get(body).unwrap().children[1];
        assert_eq!(tree.get(strip2).unwrap().children.len(), 1);
        let gpu2 = tree.get(tree.get(strip2).unwrap().children[0]).unwrap();
        assert_eq!(gpu2.style.fill_color, rev.end_color);
        assert_eq!(gpu2.style.gradient_end_color, Some(rev.start_color));
        assert_eq!(gpu2.style.gradient_direction, [0.0, 1.0]);
        assert_eq!(gpu2.style.gradient_checker_px, 8.0);

        // Invalid gradient falls back to single warning checkerboard block.
        let mut invalid = g;
        invalid.direction = Direction::Unknown;
        strip(&mut tree, body, "InvalidStrip", &invalid, [1.0; 4]);
        let strip3 = tree.get(body).unwrap().children[2];
        assert_eq!(tree.get(strip3).unwrap().children.len(), 1);
        let gpu3 = tree.get(tree.get(strip3).unwrap().children[0]).unwrap();
        assert_eq!(gpu3.style.border_color, pk::ERR);
        assert_eq!(gpu3.style.gradient_checker_px, 8.0);
    }
}
