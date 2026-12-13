//! Fill Center and Pixels Per Unit Multiplier rows.

use super::*;
use crate::insp_widgets::{checkbox_control, property_rows};
use actions::slicing::{self, CENTER, FIELD, NUMBER};

const TITLE: &str = "Pixels Per Unit Multiplier";
const ERROR: &str = "UiImgPixelsPerUnitMultiplierError";

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, entity: Entity, image: &UiImage, width: f32) {
    if !slicing::visible(image) { return; }
    let enabled = slicing::editable(state, app, entity).is_some();
    let (_, row) = property_rows(tree, body, "UiImgFillCenterToggleRow", "Fill Center", 44.0, 4.0);
    let toggle = checkbox_control(tree, CENTER, image.fill_center, enabled);
    tree.get_mut(toggle).unwrap().accessible_label = Some("Fill Center".into());
    tree.add_child(row, toggle);

    let inner = inner_width(tree, body, width);
    let control_width = inner.min(80.0);
    // Reserve room for a prefab revert button while keeping the full caption.
    let label_width = kit::measure(TITLE, 12.0, FontKind::SansSemibold) + 5.0;
    let row = if width >= 260.0 && label_width + control_width + 34.0 <= inner {
        let row = kit::row(tree, "UiImgPixelsPerUnitMultiplierRow", 24.0, 8.0, [0.0; 2]);
        let label = kit::text(tree, "UiImgPixelsPerUnitMultiplierRow::lbl", TITLE, 12.0, pk::TEXT, FontKind::Sans, Some(label_width));
        tree.add_child(row, label);
        tree.add_child(body, row);
        row
    } else {
        property_rows(tree, body, "UiImgPixelsPerUnitMultiplierRow", TITLE, control_width, 4.0).1
    };

    let active = enabled && slicing::draft_is_current(state, app);
    let invalid = active && slicing::parse(&state.numeric_draft).is_none();
    let focused = enabled && (active || state.canvas_controls.focus.as_deref() == Some(FIELD));
    let input = field_box(tree, NUMBER, enabled && state.hovered == NUMBER);
    let node = tree.get_mut(input).unwrap();
    if !enabled { node.kind = WidgetKind::Panel; }
    node.accessible_label = Some(TITLE.into());
    node.style = UiStyle {
        width: Some(control_width), flex_grow: 0.0, flex_shrink: 0.0, clip_children: true, hit_test_transparent: !enabled,
        border_color: if invalid { pk::ERR } else if focused { pk::PINK } else { node.style.border_color },
        ..node.style
    };
    number_content(tree, state, input, NUMBER, &image.pixels_per_unit_multiplier.to_string(), active, control_width);
    tree.add_child(row, input);
    if invalid && state.canvas_controls.image_fill.show_error {
        canvas_binding_ui::wrapped_label(tree, body, ERROR, "Enter a number from 0.01 to 100.", pk::ERR, inner);
    }
}
