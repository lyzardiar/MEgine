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

pub(super) use crate::insp_widgets::section_fold as fold;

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
    if vertical_only { return; }
    // 3x3 alignment matrix: one click sets both h_align and v_align in a single Undo entry.
    let grid_row = crate::insp_widgets::property_rows(tree, body, "UiAlignGridRow", "Grid Align", 64.0, 4.0).1;
    let matrix = tree.spawn("UiAlignGrid", WidgetKind::Panel, UiStyle {
        gap: 2.0, width: Some(64.0), height: Some(64.0), flex_shrink: 0.0, ..Default::default()
    });
    for v_idx in 0..3 {
        let line = kit::row(tree, format!("UiAlignGrid::row_{v_idx}"), 20.0, 2.0, [0.0; 2]);
        for h_idx in 0..3 {
            let id = format!("UiAlignGrid_{h_idx}_{v_idx}");
            let active = text.h_align as usize == h_idx && text.v_align as usize == v_idx;
            let cell = tree.spawn(&id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
                width: Some(20.0), height: Some(20.0), flex_shrink: 0.0, corner_radius: 2.0,
                border_width: 1.0,
                border_color: if active { pk::IC_CANVAS } else { pk::INPUT_BORDER },
                fill_color: if active { crate::theme_ext::hex(0x395E82) } else if state.hovered == id { pk::HOVER } else { pk::INPUT },
                align_items: Some(Align::Center), justify: Some(Align::Center),
                ..Default::default()
            });
            let dot = tree.spawn(format!("{id}::dot"), WidgetKind::Panel, UiStyle {
                width: Some(4.0), height: Some(4.0), corner_radius: 2.0,
                fill_color: if active { pk::WHITE } else { pk::DIM },
                hit_test_transparent: true, ..Default::default()
            });
            tree.add_child(cell, dot);
            tree.add_child(line, cell);
        }
        tree.add_child(matrix, line);
    }
    tree.add_child(grid_row, matrix);
}

pub(crate) fn alignment_command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let Some(rest) = name.strip_prefix("UiAlignGrid_") else { return false; };
    let Some((h_s, v_s)) = rest.split_once('_') else { return true; };
    let (Ok(h @ 0..=2), Ok(v @ 0..=2)) = (h_s.parse::<usize>(), v_s.parse::<usize>()) else { return true; };
    let Some(entity) = state.active_inspected_entity() else { return true; };
    if state.is_playing || state.is_paused || crate::inspector_2d_actions::object_locked(state, &app.world, entity) { return true; }
    let h_align = [me_scene::UiTextAlignH::Left, me_scene::UiTextAlignH::Center, me_scene::UiTextAlignH::Right][h];
    let v_align = [me_scene::UiTextAlignV::Top, me_scene::UiTextAlignV::Middle, me_scene::UiTextAlignV::Bottom][v];
    if state.inspected_entities().len() > 1 {
        let mut ops = Vec::new();
        for &e in state.inspected_entities() {
            if matches!(text_overflow::input_role(&app.world, e), Some(text_overflow::InputRole::Body(_))) { continue; }
            if crate::inspector_2d_actions::object_locked(state, &app.world, e) { continue; }
            let Some(mut text) = app.world.get::<UiText>(e).cloned() else { continue; };
            if text.h_align == h_align && text.v_align == v_align { continue; }
            text.h_align = h_align;
            text.v_align = v_align;
            ops.push(crate::canvas_ops::edit_op(e, me_scene::CanvasComponentEdit::Text(Some(text))));
        }
        if !ops.is_empty() {
            state.commit_tx(app, me_scene::TransactionBatch { label: "Edit Text Alignment".into(), ops });
        }
        return true;
    }
    if matches!(text_overflow::input_role(&app.world, entity), Some(text_overflow::InputRole::Body(_))) { return true; }
    let Some(mut text) = app.world.get::<UiText>(entity).cloned() else { return true; };
    if text.h_align == h_align && text.v_align == v_align { return true; }
    text.h_align = h_align;
    text.v_align = v_align;
    crate::canvas_ops::edit_components(state, app, entity, "Edit Text Alignment", [me_scene::CanvasComponentEdit::Text(Some(text))]);
    true
}
