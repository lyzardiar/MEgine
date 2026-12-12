//! Compact authored Canvas properties. Layout-owned axes keep their driven controls.
use super::*;

pub(crate) fn heading(tree: &mut UiTree, body: UiNodeId, id: &str, title: &str) {
    let bar = kit::row(tree, id, 21.0, 4.0, [7.0; 2]);
    tree.set_style(bar, UiStyle { fill_color: pk::PRESSED, corner_radius: 1.0, ..tree.get(bar).unwrap().style });
    let label = kit::text_grow(tree, format!("{id}::title"), title, 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(bar, label);
    tree.add_child(body, bar);
}

pub(crate) const TEXT_LAYOUT_FOLD: &str = "Fold_TextLayoutProperties";
pub(crate) const IMAGE_LAYOUT_FOLD: &str = "Fold_ImageLayoutProperties";

pub(super) fn layout_properties(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    parent: UiNodeId,
    entity: Entity,
    text: Option<&UiText>,
) {
    let (id, prefix) = if text.is_some() {
        (TEXT_LAYOUT_FOLD, "TextLayout")
    } else {
        (IMAGE_LAYOUT_FOLD, "ImageLayout")
    };
    let open = !state.canvas_fields_folded.contains(id);
    if !fold(tree, state, parent, id, "Layout Properties", open) { return; }
    let section = section_body(tree, &format!("{prefix}Body"));
    tree.add_child(parent, section);
    let width = crate::insp_widgets::inspector_available_width(tree, parent);
    crate::insp_widgets::compact_inspector_section(tree, section, width);
    tree.set_style(section, UiStyle { gap: 1.0, ..tree.get(section).unwrap().style });

    let inner_width = crate::sprite_authoring_ui::inner_width(tree, section);
    let axes = crate::canvas_layout_actions::frame(&app.world)
        .and_then(|frame| frame.layout_axis(entity, 0).zip(frame.layout_axis(entity, 1)));
    if let Some((width, height)) = axes {
        let flex = |value: Option<f32>| value.map_or_else(|| "—".into(), fmt_num);
        for (i, values) in [
            ["Property".into(), "Width".into(), "Height".into()],
            ["Minimum".into(), fmt_num(width.min_size), fmt_num(height.min_size)],
            ["Preferred".into(), fmt_num(width.preferred_size), fmt_num(height.preferred_size)],
            ["Flexible".into(), flex(width.flexible_weight), flex(height.flexible_weight)],
            ["Actual".into(), fmt_num(width.final_size), fmt_num(height.final_size)],
        ].into_iter().enumerate() {
            let row = kit::row(tree, format!("{prefix}Row{i}"), 18.0, 4.0, [0.0; 2]);
            for (j, value) in values.iter().enumerate() {
                let font = if i == 0 { FontKind::SansSemibold } else { FontKind::Sans };
                let cell = kit::text_grow(tree, format!("{prefix}Row{i}::cell{j}"), value, 11.0, pk::TEXT, font);
                if j == 0 {
                    let style = tree.get(cell).unwrap().style;
                    tree.set_style(cell, UiStyle { width: Some(55.0), flex_grow: 0.0, ..style });
                }
                tree.add_child(row, cell);
            }
            tree.add_child(section, row);
        }
        for (axis, source) in [("Width", width.source), ("Height", height.source)] {
            let label = format!("{axis} source · {}", layout_size_source(source));
            crate::canvas_binding_ui::wrapped_label(tree, section, &format!("{prefix}{axis}Source"), &label, pk::MUTED, inner_width);
        }
    } else {
        crate::canvas_binding_ui::wrapped_label(tree, section, &format!("{prefix}Unavailable"), "Canvas layout unavailable", pk::MUTED, inner_width);
    }
    if let Some(text) = text {
        crate::canvas_layout_ui::content_fit::text_intrinsic(tree, app, state, section, entity, text);
    }
}

fn layout_size_source(source: me_ui_bridge::CanvasLayoutAxisSource) -> &'static str {
    use me_ui_bridge::CanvasLayoutAxisSource::*;
    match source {
        ScreenCanvasRoot => "Canvas viewport",
        ParentGroup => "Parent Layout Group",
        SelfFitter => "Content Size Fitter",
        AuthoredRect => "Rect Transform",
        AspectRatioFitter => "Aspect Ratio Fitter",
    }
}

pub(super) fn fold(tree: &mut UiTree, state: &EditorState, body: UiNodeId, id: &str, title: &str, open: bool) -> bool {
    let bar = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, height: Some(22.0), flex_shrink: 0.0, pad: Some([7.0, 0.0, 6.0, 0.0]),
        align_items: Some(Align::Center), corner_radius: 1.0,
        fill_color: if state.hovered == id { pk::INPUT_BORDER } else { pk::PRESSED }, ..Default::default()
    });
    let text = kit::text_grow(tree, format!("{id}::label"), title, 12.0, pk::HI, FontKind::SansSemibold);
    let arrow = kit::icon(tree, format!("{id}::chevron"), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 12.0, pk::TEXT);
    tree.add_child(bar, text);
    tree.add_child(bar, arrow);
    tree.add_child(body, bar);
    open
}

pub(super) fn rect(tree: &mut UiTree, state: &EditorState, body: UiNodeId, rect: &RectTransform) {
    let width = crate::insp_widgets::inspector_available_width(tree, body);
    crate::insp_widgets::compact_inspector_section(tree, body, width);
    let narrow = width < 252.0;
    let top = kit::row(tree, "RectGeometry", 80.0, 8.0, [0.0; 2]);
    tree.add_child(body, top);
    let id = "RectAnchorPresetBtn";
    let active = state.hovered == id || state.open_menu == OpenMenu::AnchorPreset;
    let preset = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        width: Some(if narrow { 42.0 } else { 78.0 }), height: Some(74.0), flex_shrink: 0.0, gap: 3.0,
        align_items: Some(Align::Center), justify: Some(Align::Center), corner_radius: 2.0,
        fill_color: if active { pk::HOVER } else { pk::CANVAS }, border_width: 1.0,
        border_color: if active { pk::IC_CANVAS } else { pk::INPUT_BORDER }, ..Default::default()
    });
    tree.get_mut(preset).unwrap().accessible_label = Some(crate::inspector_2d_actions::anchor_name(rect).into());
    let size = if narrow { 34.0 } else { 42.0 };
    let preview = anchor_preview(tree, id, rect.anchor_min, rect.anchor_max, Some(rect.pivot), [size; 2]);
    tree.add_child(preset, preview);
    let label = match crate::inspector_2d_actions::anchor_name(rect) {
        "Stretch All" => "Stretch", "Middle Center" => "Center", s => crate::inspector_2d_actions::anchor_caption(s),
    };
    let text = kit::text(tree, format!("{id}::label"), if narrow { "Anchor" } else { label }, 10.5, pk::TEXT, FontKind::Sans, None);
    tree.add_child(preset, text);
    tree.add_child(top, preset);
    for axis in 0..2 {
        let column = tree.spawn(["RectHorizontalFields", "RectVerticalFields"][axis], WidgetKind::Panel, UiStyle {
            width: Some(0.0), flex_grow: 1.0, gap: 0.0, ..Default::default()
        });
        tree.add_child(top, column);
        let position = rect.anchored_position[axis];
        let size = rect.size_delta[axis];
        let pivot = rect.pivot[axis];
        let entries = match (axis, rect.anchor_max[axis] > rect.anchor_min[axis]) {
            (0, false) => [("RectPosX", "Pos X", position), ("RectWidth", "Width", size)],
            (1, false) => [("RectPosY", "Pos Y", position), ("RectHeight", "Height", size)],
            (0, true) => [("RectLeft", "Left", position - pivot * size), ("RectRight", "Right", -position - (1.0 - pivot) * size)],
            _ => [("RectTop", "Top", -position - (1.0 - pivot) * size), ("RectBottom", "Bottom", position - pivot * size)],
        };
        for (field, title, value) in entries {
            let label = kit::text(tree, format!("{field}Row::lbl"), title, 11.5, pk::TEXT, FontKind::Sans, None);
            tree.set_style(label, UiStyle { height: Some(17.0), ..tree.get(label).unwrap().style });
            tree.add_child(column, label);
            let row = kit::row(tree, format!("{field}Row"), 23.0, 2.0, [0.0; 2]);
            tree.add_child(column, row);
            field_in_row(tree, state, row, field, &fmt_num(value), 23.0);
        }
    }
    let fold = "Fold_RectAnchors";
    let open = !state.canvas_fields_folded.contains(fold);
    let header = tree.spawn(fold, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, height: Some(20.0), align_items: Some(Align::Center), gap: 3.0,
        fill_color: if state.hovered == fold { pk::HOVER } else { pk::CLEAR }, ..Default::default()
    });
    let chevron = kit::icon(tree, "RectAnchors::chevron", if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 11.0, pk::TEXT);
    let label = kit::text_grow(tree, "RectAnchors::label", "Anchors", 12.0, pk::TEXT, FontKind::Sans);
    tree.add_child(header, chevron);
    tree.add_child(header, label);
    tree.add_child(body, header);
    for (ids, title, pair) in [
        (["AnchorMinX", "AnchorMinY"], "Min", rect.anchor_min),
        (["AnchorMaxX", "AnchorMaxY"], "Max", rect.anchor_max),
        (["PivotX", "PivotY"], "Pivot", rect.pivot),
    ] {
        if !open && title != "Pivot" { continue; }
        let row = crate::insp_widgets::property_rows(tree, body, &format!("{}Row", ids[0]), title, 134.0, 4.0).1;
        for (axis, field) in ids.into_iter().enumerate() {
            field_in_row_with_prefix(tree, state, row, field, &fmt_num(pair[axis]), 24.0, Some(["X", "Y"][axis]));
            let button = *tree.get(row).unwrap().children.last().unwrap();
            tree.set_style(button, UiStyle { width: Some(0.0), ..tree.get(button).unwrap().style });
        }
    }
}

pub(super) fn alignment(tree: &mut UiTree, state: &EditorState, body: UiNodeId, text: &UiText, vertical_only: bool) {
    let row = crate::insp_widgets::property_rows(tree, body, "UiTextAlignmentRow", "Alignment", 153.0, 6.0).1;
    for (vertical, name, current, labels) in [
        (false, "UiAlignHPickBtn", text.h_align as usize, ["Left", "Center", "Right"]),
        (true, "UiAlignVPickBtn", text.v_align as usize, ["Top", "Middle", "Bottom"]),
    ] {
        if vertical_only && !vertical { continue; }
        let group = kit::row(tree, name, 24.0, 1.0, [0.0; 2]);
        tree.set_style(group, UiStyle { width: Some(0.0), flex_grow: 1.0, ..tree.get(group).unwrap().style });
        tree.add_child(row, group);
        for (i, label) in labels.into_iter().enumerate() {
            let id = format!("CanvasPick_{name}_{i}");
            let color = if current == i { crate::theme_ext::hex(0x395E82) } else if state.hovered == id { pk::INPUT_BORDER } else { pk::INPUT };
            let button = tree.spawn(&id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
                width: Some(0.0), flex_grow: 1.0, height: Some(23.0), corner_radius: 1.0, fill_color: color,
                align_items: Some([Align::Start, Align::Center, Align::End][if vertical { 1 } else { i }]),
                justify: Some([Align::Start, Align::Center, Align::End][if vertical { i } else { 1 }]),
                gap: 2.0, padding: 5.0, ..Default::default()
            });
            tree.get_mut(button).unwrap().accessible_label = Some(format!("Align {label}"));
            for j in 0..if vertical { 3 } else { 4 } {
                let line = tree.spawn(format!("{id}::line{j}"), WidgetKind::Panel, UiStyle {
                    width: Some(if j % 2 == 0 { 12.0 } else { 8.0 }), height: Some(1.0), corner_radius: 0.0,
                    fill_color: if current == i { pk::WHITE } else { pk::TEXT }, hit_test_transparent: true, ..Default::default()
                });
                tree.add_child(button, line);
            }
            tree.add_child(group, button);
        }
    }
}
