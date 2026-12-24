use super::*;
use crate::{canvas_binding_ui::wrapped_label, insp_widgets::{component_header_checkable, field_box, picker_field, section_body}, kit, theme_ext::pk};
use me_ui::{FontKind, UiNodeId, UiStyle, WidgetKind, icons::lucide as ic};

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let Some(value) = app.world.get::<TrailRenderer2D>(entity) else { return; };
    let open = !state.trail_inspector.collapsed;
    component_header_checkable(tree, state, parent, FOLD, ENABLE, value.enabled, None, TITLE, open, MENU);
    for id in [FOLD, ENABLE, MENU] {
        let node = tree.iter().find(|(_, node)| node.name == id).map(|(id, node)| (id, node.style));
        if let Some((node, style)) = node && state.canvas_controls.focus.as_deref() == Some(id) {
            tree.set_style(node, UiStyle { border_width: 1.0, border_color: pk::PINK, ..style });
        }
    }
    if !open { return; }
    let body = section_body(tree, "Trail2DInspectorBody");
    tree.add_child(parent, body);
    crate::insp_widgets::compact_inspector_section(tree, body, width);
    let wrap = (width - 30.0).max(80.0);
    let current = state.trail_inspector.owner == Some((entity, state.is_playing));
    let draft = state.trail_inspector.edit.as_ref().filter(|edit| edit_current(edit, state));
    for (title, fields) in [("Sampling", &FIELDS[..4]), ("Appearance", &FIELDS[4..8]), ("Sorting", &FIELDS[8..])] {
        let heading = kit::text(tree, format!("Trail2D::{title}"), title, 12.0, pk::HI, FontKind::SansSemibold, None);
        tree.add_child(body, heading);
        if title == "Appearance" {
            style_preview(tree, body, value);
        }
        for &field in fields {
            let id = field.id();
            let unit = match field {
                Field::Lifetime => "秒",
                Field::Distance | Field::Teleport | Field::HeadWidth | Field::TailWidth => "世界单位",
                _ => "",
            };
            let caption = if unit.is_empty() { field.label().into() } else { format!("{} · {unit}", field.label()) };
            let error = state.trail_inspector.errors.get(&field).filter(|_| current);
            let row = if width < 300.0 {
                wrapped_label(tree, body, &format!("{id}::Label"), &caption, pk::TEXT, wrap);
                let row = kit::row(tree, format!("{id}Row"), 24.0, 0.0, [0.0, 0.0]);
                tree.add_child(body, row);
                row
            } else {
                let row = kit::row(tree, format!("{id}Row"), 24.0, 8.0, [0.0, 0.0]);
                let label = kit::text(tree, format!("{id}::Label"), &caption, 11.5, pk::TEXT, FontKind::Sans, Some(164.0));
                tree.add_child(row, label);
                tree.add_child(body, row);
                row
            };
            let control = match field {
                Field::Layer => picker_field(tree, state, id, None, &value.sorting_layer, state.canvas_picker.as_deref() == Some(id)),
                Field::HeadColor | Field::TailColor => {
                    let rgba = color(state, app, field);
                    let control = field_box(tree, id, state.hovered == id || state.color_target == Some(ColorTarget::Trail(field)));
                    let tile = kit::row(tree, format!("{id}::Swatch"), 14.0, 0.0, [0.0, 0.0]);
                    for (index, gray) in [0.32, 0.62, 0.32, 0.62].into_iter().enumerate() {
                        let fill_color = std::array::from_fn(|channel| if channel == 3 { 1.0 } else { rgba[channel] * rgba[3] + gray * (1.0 - rgba[3]) });
                        let cell = tree.spawn(format!("{id}::Cell{index}"), WidgetKind::Panel,
                            UiStyle { width: Some(5.0), height: Some(14.0), corner_radius: 0.0, fill_color, flex_shrink: 0.0, ..Default::default() });
                        tree.add_child(tile, cell);
                    }
                    tree.add_child(control, tile);
                    let alpha = kit::text_grow(tree, format!("{id}::Alpha"), &format!("A {:.3}", rgba[3]), 11.0, pk::HI, FontKind::Mono);
                    tree.add_child(control, alpha);
                    let chevron = kit::icon(tree, format!("{id}::Arrow"), ic::CHEVRON_DOWN, 11.5, pk::MUTED);
                    tree.add_child(control, chevron);
                    control
                }
                _ => {
                    let control = field_box(tree, id, state.hovered == id);
                    let text = draft.filter(|edit| edit.field == field).and_then(|edit| match &edit.draft {
                        Draft::Number { text, .. } => Some(text.value.clone()),
                        _ => None,
                    }).unwrap_or_else(|| match field {
                        Field::Samples => value.max_samples.to_string(),
                        Field::Order => value.order_in_layer.to_string(),
                        _ => field.float(value).unwrap().to_string(),
                    });
                    let label = kit::text_grow(tree, format!("{id}::Value"), &text, 11.5, pk::TEXT, FontKind::Mono);
                    tree.add_child(control, label);
                    control
                }
            };
            let style = tree.get(control).unwrap().style;
            let border_color = if error.is_some() { pk::ERR } else if state.canvas_controls.focus.as_deref() == Some(id) { pk::PINK } else { style.border_color };
            tree.set_style(control, UiStyle { border_color, ..style });
            tree.add_child(row, control);
            if let Some(error) = error { wrapped_label(tree, body, &format!("{id}Error"), error, pk::ERR, wrap); }
            if field == Field::Teleport {
                let hint = if value.teleport_distance == 0.0 { "设为 0 时关闭瞬移检测（自动断段）。自动断段已关闭。" } else { "设为 0 时关闭瞬移检测（自动断段）。" };
                wrapped_label(tree, body, "Trail2DTeleportHint", hint, pk::MUTED, wrap);
            }
        }
    }
}

// A straight strip isolates the two appearance ramps from movement and sampling.
fn style_preview(tree: &mut UiTree, body: UiNodeId, value: &TrailRenderer2D) {
    const SAMPLES: usize = 24;
    let label = kit::text(tree, "Trail2DStyleLabel", "Tail → Head · Relative width", 11.0, pk::MUTED, FontKind::Sans, None);
    tree.add_child(body, label);
    let preview = tree.spawn("Trail2DStylePreview", WidgetKind::Panel, UiStyle {
        direction: me_ui::FlexDir::Row, align_items: Some(me_ui::Align::Center), height: Some(24.0),
        gap: 0.0, fill_color: pk::INPUT, flex_shrink: 0.0, clip_children: true, ..Default::default()
    });
    tree.add_child(body, preview);
    let largest = value.tail_width.max(value.head_width);
    if largest <= 0.0 || value.validate().is_err() { return; }
    for i in 0..SAMPLES {
        let (width, fill_color) = value.style_at(i as f32 / (SAMPLES - 1) as f32);
        let cell = tree.spawn(format!("Trail2DStylePreview::sample{i}"), WidgetKind::Panel, UiStyle {
            width: Some(0.0), height: Some((width / largest) * 20.0), flex_grow: 1.0, fill_color,
            corner_radius: 0.0, ..Default::default()
        });
        tree.add_child(preview, cell);
    }
}

pub(crate) fn color_channel(tree: &mut UiTree, row: UiNodeId, state: &EditorState, index: usize, value: f32) {
    let id = channel_id(index);
    let text = state.trail_inspector.edit.as_ref().and_then(|edit| match &edit.draft {
        Draft::Color { channel: Some((current, text)), .. } if *current == index => Some(&text.value),
        _ => None,
    });
    let label = text.cloned().unwrap_or_else(|| format!("{value:.3}"));
    let button = tree.spawn(id, WidgetKind::Button { label, hovered: false, pressed: false }, UiStyle {
        width: Some(58.0), height: Some(22.0), fill_color: pk::INPUT, border_width: 1.0,
        border_color: if text.is_some() { pk::PINK } else { pk::INPUT_BORDER },
        text_color: pk::TEXT, font: FontKind::Mono, ..Default::default()
    });
    tree.add_child(row, button);
}

pub(crate) fn color_footer(tree: &mut UiTree, pop: UiNodeId, state: &EditorState) {
    let row = kit::row(tree, "Trail2DColorFooter", 24.0, 6.0, [0.0, 0.0]);
    for (id, label) in [(CANCEL_COLOR, "Cancel"), (APPLY_COLOR, "Apply")] {
        let button = field_box(tree, id, state.hovered == id);
        let label = kit::text(tree, format!("{id}::Label"), label, 12.0, pk::HI, FontKind::Sans, None);
        tree.add_child(button, label);
        tree.add_child(row, button);
    }
    tree.add_child(pop, row);
}
