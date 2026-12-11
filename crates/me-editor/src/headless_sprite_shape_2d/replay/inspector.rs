use super::*;
use me_base::spline_shape_2d::SplineShapeError;
use me_render::SpriteShape2D;

const ADD: &str = "Add2D_SpriteShape2D";

pub(super) fn creation(editor: &mut Editor) -> Result<Value> {
    open(editor, 0)?;
    for id in ["Menu_GameObject", "MenuSub_go-2d", "CreateSpriteShapeBtn"] { editor.click(id)?; }
    let entity = editor.entity("Sprite Shape")?;
    let created = shape(editor, "Sprite Shape")?;
    require(created == SpriteShape2D::default() && editor.state.selected == Some(entity) && editor.state.scene_is_2d
        && editor.state.show_gizmos && editor.history() == (1, 0), "create did not select one default 2×2 SpriteShape in one transaction")?;
    require(has_label(&editor.tree(), "Pt #0/4"), "create did not select spline point zero")?;
    shortcut(editor, KeyCode::KeyZ);
    require(editor.entity("Sprite Shape").is_err() && editor.history() == (0, 1), "Undo did not remove the created Sprite Shape")?;
    shortcut(editor, KeyCode::KeyY);
    require(shape(editor, "Sprite Shape")? == created && editor.history() == (1, 0), "Redo did not restore the created Sprite Shape")?;
    editor.select("Sprite Shape")?;
    blocked_add(editor, "Already added")?;

    editor.select("MainCamera2D")?;
    for id in ["Menu_Component", "MenuSub_comp-render-2d", ADD] { editor.click(id)?; }
    require(shape(editor, "MainCamera2D")? == SpriteShape2D::default() && editor.history() == (2, 0), "Add Component did not attach the default shape in one transaction")?;
    for id in ["Menu_GameObject", "MenuSub_go-ui", "CreateUiImageBtn"] { editor.click(id)?; }
    blocked_add(editor, "UI RectTransform uses Canvas")?;
    Ok(json!({"create_undo_redo": true, "add_transactions": 1, "blocked": ["Already added", "UI RectTransform uses Canvas"]}))
}

fn blocked_add(editor: &mut Editor, reason: &str) -> Result {
    let snapshot = editor.snapshot();
    let history = editor.history();
    for id in ["Menu_Component", "MenuSub_comp-render-2d"] { editor.click(id)?; }
    let tree = editor.tree();
    let (id, action) = tree.iter().find_map(|(_, label)| {
        let id = label.parent?;
        let row = tree.get(id)?;
        (row.name.contains("_Disabled_") && matches!(&label.kind, me_ui::WidgetKind::Label { text, .. } if text == "Sprite Shape 2D")).then_some((id, row))
    })
        .ok_or_else(|| format!("missing disabled {ADD} row"))?;
    let hint = action.accessible_label.as_deref().is_some_and(|text| text.contains(reason)) || tree.iter().any(|(_, node)| {
        node.parent == Some(id) && matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text.contains(reason))
    });
    require(hint || tree.iter().any(|(_, node)| matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text.contains(reason))),
        format!("disabled {ADD} did not expose {reason:?}"))?;
    editor.click_at(center(action.computed_rect));
    require(editor.history() == history && editor.snapshot() == snapshot, format!("{ADD} ignored guard {reason:?}"))?;
    editor.state.close_menus();
    Ok(())
}

pub(super) fn layout(editor: &mut Editor, output: &Path) -> Result<Value> {
    edit(editor, 0, ISLAND)?;
    let point = shape(editor, ISLAND)?.control_points[6].position;
    let at = project(editor, ISLAND, point)?;
    editor.click_at(at);
    let mut evidence = Vec::new();
    let mut errors = Vec::new();
    for (size, width, file) in [([1600, 900], 360.0, "inspector_normal.png"), ([880, 640], 200.0, "inspector_200px.png")] {
        editor.layout(size, width);
        editor.state.insp_scroll = 0.0;
        let tree = editor.tree();
        editor.render(&tree, size)?.save(output.join(file))?;
        match layout_boxes(&tree, width) {
            Ok(details) => evidence.push(details),
            Err(error) => errors.push(error.to_string()),
        }
    }
    editor.layout([1600, 900], 360.0);
    require(errors.is_empty(), errors.join("; "))?;
    Ok(json!(evidence))
}

fn layout_boxes(tree: &UiTree, width: f32) -> Result<Value> {
    let body = rect(tree, "InspectorBody")?;
    require((body.width - width).abs() < 1.1, format!("Inspector width {} differs from {width}", body.width))?;
    for section in ["ShapeSplineSection", "ShapeFillSection", "ShapeEdgeSection", "ShapeSortingSection"] { rect(tree, section)?; }
    let pairs = [("Input_ShapePtPosX", "Input_ShapePtPosY"), ("Input_ShapeLeftTanX", "Input_ShapeLeftTanY"), ("Input_ShapeRightTanX", "Input_ShapeRightTanY")];
    let mut boxes = Vec::new();
    for (first, second) in pairs {
        let (a, b) = (rect(tree, first)?, rect(tree, second)?);
        if width < 230.0 {
            require(b.y >= a.y + a.height - 0.1, format!("{first}/{second} are not stacked at {width} px"))?;
        } else {
            require((b.y - a.y).abs() < 1.0 && b.x >= a.x + a.width - 0.1, format!("{first}/{second} are not aligned at {width} px"))?;
        }
        boxes.extend([(first, a), (second, b)]);
    }
    let modes = ["Seg_ShapeMode_Linear", "Seg_ShapeMode_Cont", "Seg_ShapeMode_Broken"];
    for id in modes { boxes.push((id, rect(tree, id)?)); }
    let mode_width = boxes.last().unwrap().1.x + boxes.last().unwrap().1.width - boxes[6].1.x;
    require(width >= 230.0 || (mode_width - 174.0).abs() < 1.0, format!("narrow mode group width was {mode_width}, expected 174 px"))?;
    for (_, node) in tree.iter().filter(|(_, node)| {
        matches!(node.kind, me_ui::WidgetKind::Button { .. }) && !node.name.contains("::")
            && ["Input_Shape", "Slider_Shape", "Btn_Shape", "Pick_Shape", "Shape", "OpenColor_Shape", "Chk_Shape"]
                .iter().any(|prefix| node.name.starts_with(prefix))
    }) {
        if !boxes.iter().any(|(name, _)| *name == node.name) && node.computed_rect.width > 0.0 { boxes.push((&node.name, node.computed_rect)); }
    }
    for (index, (id, a)) in boxes.iter().enumerate() {
        require(a.x >= body.x - 0.1 && a.x + a.width <= body.x + body.width + 0.1 && a.width > 0.0 && a.height > 0.0,
            format!("{id} overflows the {width} px Inspector"))?;
        for (other, b) in &boxes[index + 1..] {
            require(!overlap(*a, *b), format!("{id} overlaps {other} at {width} px"))?;
        }
    }
    Ok(json!({"inspector_width": body.width, "mode_width": mode_width, "controls": boxes.len(), "overflow_x": 0, "overlaps": 0}))
}

fn overlap(a: UiRect, b: UiRect) -> bool {
    (a.x + a.width).min(b.x + b.width) - a.x.max(b.x) > 0.1 && (a.y + a.height).min(b.y + b.height) - a.y.max(b.y) > 0.1
}

pub(super) fn crossing(editor: &mut Editor, output: &Path) -> Result<Value> {
    let mut normal = crossing_layout(editor, output, [1600, 900], 360.0, "")?;
    let narrow = crossing_layout(editor, output, [880, 640], 200.0, "_200px")?;
    let layouts = json!([normal.clone(), narrow]);
    for state in ["before", "untangled", "undo"] {
        normal["inspector"][state] = json!([layouts[0]["inspector"][state].clone(), layouts[1]["inspector"][state].clone()]);
    }
    normal["layouts"] = layouts;
    Ok(normal)
}

fn crossing_layout(editor: &mut Editor, output: &Path, size: [u32; 2], width: f32, suffix: &str) -> Result<Value> {
    edit(editor, 1, CROSSING)?;
    editor.layout(size, width);
    let before = shape(editor, CROSSING)?;
    let entity = editor.entity(CROSSING)?;
    let warning_start = editor.compositor.scene_renderer.sprite_shape_geometry_warning_count();
    let bad = capture::game(editor)?;
    let diagnostic = editor.compositor.scene_renderer.sprite_shape_geometry_error(entity);
    require(matches!(diagnostic, Some(SplineShapeError::SelfIntersecting { first_segment: 0, second_segment: 2 })) && capture::crossing_skipped(&bad),
        format!("wrong self-intersection diagnostic or Game masking: {diagnostic:?}"))?;
    require(capture::game(editor)? == bad && editor.compositor.scene_renderer.sprite_shape_geometry_warning_count() == warning_start + 1,
        "unchanged crossing emitted more than one geometry warning")?;
    let (tree, inspector_before) = contour_labels(editor, width, true)?;
    let frame = editor.render(&tree, size)?;
    frame.save(output.join(format!("scene_conflict{suffix}.png")))?;
    let center_at = project(editor, CROSSING, [0.0, 0.0])?;
    let red_before = conflict_pixels(&frame, center_at);
    let marker = rect(&tree, "scene_view::sprite_shape_crossing")?;
    let marker_center = center(marker);
    let dashes = tree.iter().filter(|(_, node)| node.name.starts_with("scene_view::sprite_shape_stroke::crossing")
        && node.style.fill_color == crate::theme_ext::pk::ERR).count();
    require(dashes > 2 && red_before > 0 && (marker_center[0] - center_at[0]).abs() < 1.0 && (marker_center[1] - center_at[1]).abs() < 1.0
        && has_label(&tree, "Seg #0 × #2") && has_label(&tree, "!Shape"), "Scene conflict strokes, intersection marker or Hierarchy warning is missing")?;
    editor.click("Btn_ShapeUntangle")?;
    let legal = capture::game(editor)?;
    require(editor.history() == (1, 0) && editor.compositor.scene_renderer.sprite_shape_geometry_error(entity).is_none()
        && capture::crossing_skipped(&bad) && legal.get_pixel(520, 180) != bad.get_pixel(520, 180)
        && legal.enumerate_pixels().filter(|(x, _, _)| *x < 400).all(|(x, y, pixel)| pixel == bad.get_pixel(x, y)),
        "Untangle did not restore only the crossing entity in one transaction")?;
    let (tree, inspector_untangled) = contour_labels(editor, width, false)?;
    require(find_named_rect(&tree, "scene_view::sprite_shape_crossing").is_none()
        && !tree.iter().any(|(_, node)| node.name.starts_with("scene_view::sprite_shape_stroke::crossing")), "Scene conflict marker survived Untangle")?;
    editor.render(&tree, size)?.save(output.join(format!("scene_untangled{suffix}.png")))?;
    shortcut(editor, KeyCode::KeyZ);
    require(shape(editor, CROSSING)? == before && capture::game(editor)? == bad && editor.history() == (0, 1), "Undo Untangle failed to restore the crossing state")?;
    let (tree, inspector_undo) = contour_labels(editor, width, true)?;
    require(find_named_rect(&tree, "scene_view::sprite_shape_crossing").is_some(), "Undo Untangle did not restore the Scene intersection marker")?;
    editor.render(&tree, size)?.save(output.join(format!("scene_conflict_undo{suffix}.png")))?;
    Ok(json!({"inspector_width": width, "first_segment": 0, "second_segment": 2, "endpoints": [[0, 1], [2, 3]], "new_warnings": 1,
        "scene_marker_pixels": red_before, "scene_dash_nodes": dashes, "untangle_transactions": 1, "undo_restored": true,
        "inspector": {"before": inspector_before, "untangled": inspector_untangled, "undo": inspector_undo}}))
}

fn contour_labels(editor: &mut Editor, width: f32, crossing: bool) -> Result<(UiTree, Value)> {
    let tree = editor.reveal_control("ShapeContour")?;
    let body = rect(&tree, "InspectorBody")?;
    require((body.width - width).abs() < 1.1, format!("expected {width} px crossing Inspector, got {} px", body.width))?;
    let expected_labels = if crossing {
        &[("ShapeContour", "4/64 pts · Self-Intersecting"), ("ShapeContourDiagnostics::title", "Self-Intersecting Spline Contour"),
            ("ShapeContourDiagnostics::seg_0", "Seg #0 · Points #0 → #1"), ("ShapeContourDiagnostics::seg_2", "Seg #2 · Points #2 → #3")][..]
    } else {
        require(find_named_rect(&tree, "ShapeContourDiagnostics").is_none(), format!("conflict card remained at {width} px"))?;
        &[("ShapeContour", "4/64 pts · CCW · 4/512 verts")][..]
    };
    let mut labels = Vec::new();
    for &(id, expected) in expected_labels {
        let (_, node) = tree.iter().find(|(_, node)| node.name == id).ok_or_else(|| format!("{width} px: missing {id}"))?;
        let label = node.computed_rect;
        let text_fits = matches!(&node.kind, me_ui::WidgetKind::Label { text, font_size }
            if text == expected && crate::kit::measure(text, *font_size, node.style.font) <= label.width + 0.1);
        require(text_fits && label.x >= body.x - 0.1 && label.x + label.width <= body.x + body.width + 0.1
            && label.y >= body.y - 0.1 && label.y + label.height <= body.y + body.height + 0.1, format!("{width} px: missing or clipped {expected:?}"))?;
        labels.push(expected);
    }
    Ok((tree, json!({"inspector_width": body.width, "labels": labels, "overflow_x": 0})))
}

pub(super) fn has_label(tree: &UiTree, fragment: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text.contains(fragment)))
}

fn conflict_pixels(frame: &image::RgbaImage, [x, y]: [f32; 2]) -> usize {
    frame.enumerate_pixels().filter(|(px, py, color)| (*px as f32 - x).abs() < 8.0 && (*py as f32 - y).abs() < 8.0
        && color.0[..3].iter().zip([240_u8, 77, 88]).all(|(a, b)| a.abs_diff(b) <= 2)).count()
}
