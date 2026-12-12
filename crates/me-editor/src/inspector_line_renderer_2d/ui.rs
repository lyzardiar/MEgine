use super::*;
use crate::{canvas_binding_ui::wrapped_label, insp_widgets::{checkbox_row, color_swatch_btn, compact_inspector_section, component_header_checkable, field_box, picker_field, section_body}, kit, theme_ext::pk};
use me_ui::{Align, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let Some(value) = app.world.get::<LineRenderer2D>(entity) else { return; };
    let tool = &state.line_renderer_2d;
    let current = tool.owner == Some(entity);
    let edit = owner(state, app) == Some(entity);
    let open = tool.collapsed_for != Some(entity);
    component_header_checkable(tree, state, parent, FOLD, ENABLE, value.enabled, None, TITLE, open, MENU);
    if !open { return; }
    let body = section_body(tree, "Line2DInspectorBody");
    tree.add_child(parent, body);
    compact_inspector_section(tree, body, width);
    checkbox_row(tree, body, CLOSED, "Closed", value.closed);
    let width_box = number(tree, state, entity, "Line2DWidth", Field::Width, value.width.to_string());
    labeled(tree, body, "Width · world units", width_box);
    hint(tree, body, state, current, Field::Width, width);
    let color = color_swatch_btn(tree, state, COLOR, display_color(value.color));
    labeled(tree, body, "Color", color);
    let layer = picker_field(tree, state, LAYER, None, &value.sorting_layer, state.canvas_picker.as_deref() == Some(LAYER));
    labeled(tree, body, "Sorting Layer", layer);
    if !crate::canvas_ops::SORTING_LAYERS.contains(&value.sorting_layer.as_str()) {
        wrapped_label(tree, body, "Line2DUnknownLayer", "Unknown sorting layer", pk::WARN, (width - 30.0).max(80.0));
    }
    let order = number(tree, state, entity, "Line2DOrder", Field::Order, value.order_in_layer.to_string());
    labeled(tree, body, "Order in Layer", order);
    hint(tree, body, state, current, Field::Order, width);

    let heading = kit::row(tree, "Line2DPoints", 25.0, 6.0, [0.0; 2]);
    let count = kit::text_grow(tree, "Line2DCount", &format!("Points ({})", value.points.len()), 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(heading, count);
    let editing = current && tool.edit_points && edit && scene::editable(state, app, entity);
    let toggle = button(tree, state, EDIT, "Edit Points", Some(86.0), edit && scene::editable(state, app, entity), editing);
    tree.add_child(heading, toggle);
    tree.add_child(body, heading);
    text(tree, body, "Line2DWorldXY", "World XY", pk::MUTED);
    let selected = selection(state, entity, value.points.len());
    if value.points.is_empty() { text(tree, body, "Line2DNoPoints", "No points", pk::MUTED); }
    else {
        let labels = kit::row(tree, "Line2DColumns", 19.0, 4.0, [0.0; 2]);
        let index = kit::text(tree, "Line2DIndexColumn", "#", 11.0, pk::MUTED, FontKind::Mono, Some(31.0));
        tree.add_child(labels, index);
        for name in ["X", "Y"] {
            let label = kit::text_grow(tree, format!("Line2DColumn{name}"), name, 11.0, pk::MUTED, FontKind::Mono);
            tree.add_child(labels, label);
        }
        tree.add_child(body, labels);
    }
    for (i, &point) in value.points.iter().enumerate() {
        let row = kit::row(tree, format!("Line2DRow{i}"), 25.0, 4.0, [0.0; 2]);
        let active = selected == Some(i);
        if active { tree.set_style(row, UiStyle { fill_color: [0.24, 0.12, 0.17, 1.0], ..tree.get(row).unwrap().style }); }
        let label = button(tree, state, &format!("{ROW_PREFIX}{i}"), &i.to_string(), Some(31.0), edit, active);
        tree.add_child(row, label);
        let preview = scene::preview_point(state, app, entity, i).unwrap_or(point);
        for (axis, token) in ["X", "Y"].into_iter().enumerate() {
            let control = number(tree, state, entity, &format!("{ROW_PREFIX}{i}_{token}"), Field::Point(i, axis), preview[axis].to_string());
            tree.add_child(row, control);
        }
        tree.add_child(body, row);
        if preview != point { text(tree, body, "Line2DMoving", "Moving · Esc to cancel", pk::PINK); }
        for axis in 0..2 { hint(tree, body, state, current, Field::Point(i, axis), width); }
    }
    let actions = if width < 245.0 { body } else {
        let row = kit::row(tree, "Line2DPointActions", 25.0, 6.0, [0.0; 2]);
        tree.add_child(body, row);
        row
    };
    let insert = button(tree, state, INSERT, if value.points.is_empty() { "Add Point" } else { "Insert After" }, None, edit && value.points.len() < MAX_POINTS, false);
    let delete = button(tree, state, DELETE, "Delete Point", None, edit && selected.is_some(), false);
    tree.add_child(actions, insert);
    tree.add_child(actions, delete);
    if value.points.len() == MAX_POINTS { text(tree, body, "Line2DMaxPoints", "Maximum 1024 points", pk::WARN); }
    if current && tool.point_error {
        wrapped_label(tree, body, "Line2DPointError", Field::Point(0, 0).hint(), pk::ERR, (width - 30.0).max(80.0));
    }
}

fn text(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4]) {
    let node = kit::text(tree, id, value, 11.0, color, FontKind::Sans, None);
    tree.add_child(parent, node);
}

fn labeled(tree: &mut UiTree, parent: UiNodeId, name: &str, control: UiNodeId) {
    let row = kit::row(tree, format!("Line2D{name}Row"), 25.0, 6.0, [0.0; 2]);
    let label = kit::text(tree, format!("Line2D{name}Label"), name, 11.0, pk::TEXT, FontKind::Sans, Some(100.0));
    tree.add_child(row, label);
    tree.add_child(row, control);
    tree.add_child(parent, row);
}

fn number(tree: &mut UiTree, state: &EditorState, entity: Entity, id: &str, field: Field, committed: String) -> UiNodeId {
    let tool = &state.line_renderer_2d;
    let current = tool.owner == Some(entity);
    let draft = tool.draft.as_ref().filter(|draft| current && draft.field == field);
    let node = field_box(tree, id, state.hovered == id || draft.is_some());
    let style = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { border_color: if current && tool.error == Some(field) { pk::ERR } else if draft.is_some() { pk::PINK } else { style.border_color }, ..style });
    let value = kit::text_grow(tree, format!("{id}::Value"), draft.map_or(committed.as_str(), |draft| &draft.text.value), 11.0, pk::TEXT, FontKind::Mono);
    tree.add_child(node, value);
    node
}

fn hint(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, current: bool, field: Field, width: f32) {
    if !current || state.line_renderer_2d.error != Some(field) { return; }
    let axis = match field { Field::Point(_, 0) => "X · ", Field::Point(..) => "Y · ", _ => "" };
    wrapped_label(tree, parent, "Line2DFieldError", &format!("{axis}{}", field.hint()), pk::ERR, (width - 30.0).max(80.0));
}

fn button(tree: &mut UiTree, state: &EditorState, id: &str, label: &str, width: Option<f32>, enabled: bool, active: bool) -> UiNodeId {
    let name = if enabled { id.to_owned() } else { format!("{id}::Disabled") };
    let node = tree.spawn(name, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        width, height: Some(23.0), flex_grow: if width.is_some() { 0.0 } else { 1.0 }, flex_shrink: 0.0,
        align_items: Some(Align::Center), justify: Some(Align::Center), corner_radius: 3.0,
        border_width: 1.0, border_color: if active { pk::PINK } else { pk::INPUT_BORDER },
        fill_color: if enabled && state.hovered == id { pk::INPUT_BORDER } else { pk::CANVAS },
        ..Default::default()
    });
    text(tree, node, &format!("{id}::Label"), label, if active { pk::PINK } else if enabled { pk::TEXT } else { pk::MUTED });
    node
}

pub(crate) fn color_footer(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let row = kit::row(tree, "Line2DColorActions", 24.0, 6.0, [0.0; 2]);
    for (id, label) in [(CANCEL_COLOR, "Cancel"), (APPLY_COLOR, "Apply")] {
        let action = button(tree, state, id, label, None, true, id == APPLY_COLOR);
        tree.add_child(row, action);
    }
    tree.add_child(parent, row);
}
