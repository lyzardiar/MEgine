//! Canvas Inspector, Scene RectTool and workspace acceptance through editor events.

use super::*;
use crate::theme_ext::pk;
use me_ecs::ParentEntity;
use me_scene::{GridConstraint, LayoutAlignment, LayoutGroupKind, LayoutPadding, UiCanvas};

pub(super) fn creation(editor: &mut Verification, _: &Path) -> VerifyResult {
    for id in ["Menu_File", "New2DSceneBtn", "Menu_GameObject", "MenuSub_go-ui", "CreateUiVBoxBtn"] { click(editor, id); }
    let entity = editor.state.selected.expect("created Vertical Group selection");
    let parent = editor.app.world.get::<ParentEntity>(entity).unwrap().0;
    assert!(editor.app.world.get::<UiCanvas>(parent).is_some() && editor.state.rect_tool);
    for side in ["Left", "Right", "Top", "Bottom"] { input(editor, &format!("LayoutPad{side}"), "10"); }
    click(editor, "LayoutAlign_4");
    click(editor, "LayoutCtrlWidthToggle");
    click(editor, "LayoutExpandHeightToggle");
    let vertical = group(editor, entity);
    let LayoutGroupKind::Vertical(linear) = vertical.kind else { panic!("expected Vertical Group") };
    assert_eq!(vertical.padding, LayoutPadding { left: 10.0, right: 10.0, top: 10.0, bottom: 10.0 });
    assert_eq!(vertical.child_alignment, LayoutAlignment::MiddleCenter);
    pick(editor, "LayoutKindPickBtn", 0);
    assert_eq!(group(editor, entity), UiLayoutGroup { kind: LayoutGroupKind::Horizontal(linear), ..vertical });
    pick(editor, "LayoutKindPickBtn", 2);
    let grid = group(editor, entity);
    assert!(matches!(grid.kind, LayoutGroupKind::Grid(_)));
    assert_eq!(grid, UiLayoutGroup { kind: grid.kind, ..vertical });
    pick(editor, "LayoutKindPickBtn", 1);
    assert_eq!(group(editor, entity), vertical);
    undo(editor);
    assert_eq!(group(editor, entity), grid);
    redo(editor);
    assert_eq!(group(editor, entity), vertical);
    assert_eq!(editor.tree().iter().filter(|(_, node)| node.name == "Fold_LayoutGroup").count(), 1);
    Ok(())
}

pub(super) fn spacing(editor: &mut Verification, _: &Path) -> VerifyResult {
    sync(editor, WIDE);
    let header = select(editor, "HeaderRow");
    let original = group(editor, header);
    let before = authored(editor);
    expect_rects(editor, &[("HeaderRow", [30., 30., 580., 40.]), ("BtnA", [38., 34., 100., 32.]), ("SpacerFlex", [146., 34., 368., 32.]), ("BtnB", [522., 34., 80., 32.])]);
    let hidden = editor.entity("BtnHidden");
    assert!(frame(editor).node(hidden).is_none());
    let info = frame(editor).layout_group_info(header).unwrap();
    assert_eq!((info.participating, info.inactive), (3, 1));
    input(editor, "LayoutSpacing", "16");
    assert!(matches!(group(editor, header).kind, LayoutGroupKind::Horizontal(linear) if linear.spacing == 16.0));
    expect_rects(editor, &[("SpacerFlex", [154., 34., 352., 32.]), ("BtnB", [522., 34., 80., 32.])]);
    assert_eq!(authored(editor), before);
    undo(editor);
    assert_eq!(group(editor, header), original);
    expect_rect(editor, "SpacerFlex", [146., 34., 368., 32.]);
    assert_eq!(authored(editor), before);
    Ok(())
}

pub(super) fn ignore(editor: &mut Verification, _: &Path) -> VerifyResult {
    sync(editor, WIDE);
    let badge = select(editor, "BadgeIgnore");
    let before = authored(editor);
    expect_rects(editor, &[("RootColumn", [20., 20., 600., 320.]), ("BadgeIgnore", [592., 24., 24., 24.]), ("HeaderRow", [30., 30., 580., 40.]), ("CardGrid", [30., 80., 580., 250.])]);
    assert!(frame(editor).layout_driver(badge).is_none());
    click(editor, "LayoutElemIgnoreToggle");
    assert!(!element(editor, badge).ignore_layout);
    assert_eq!(frame(editor).layout_driver(badge).unwrap().slot_index, 1);
    expect_rects(editor, &[("BadgeIgnore", [30., 80., 580., 24.]), ("CardGrid", [30., 114., 580., 216.])]);
    undo(editor);
    expect_rects(editor, &[("BadgeIgnore", [592., 24., 24., 24.]), ("CardGrid", [30., 80., 580., 250.])]);
    assert_eq!(authored(editor), before);
    Ok(())
}

pub(super) fn grid(editor: &mut Verification, output: &Path) -> VerifyResult {
    sync(editor, WIDE);
    let grid = select(editor, "CardGrid");
    assert_eq!(frame(editor).layout_group_info(grid).unwrap().grid, Some([5, 1]));
    assert!(label(&editor.tree(), "LayoutRuntimeSummary").contains("5 cols × 1 row"));
    expect_rect(editor, "Card_4", [480., 90., 100., 60.]);
    click(editor, "PlayButton");
    replay::game_click(editor, WIDE, [530., 120.], Some("Card_4"));
    replay::game_capture(editor, output, "L4-640x360", WIDE, [530, 120], replay::CYAN)?;
    replay::game_click(editor, REFLOW, [200., 190.], Some("Card_4"));
    expect_rects(editor, &[("RootColumn", [20., 20., 360., 260.]), ("BadgeIgnore", [352., 24., 24., 24.]), ("HeaderRow", [30., 30., 340., 40.]),
        ("BtnA", [38., 34., 100., 32.]), ("SpacerFlex", [146., 34., 128., 32.]), ("BtnB", [282., 34., 80., 32.]), ("CardGrid", [30., 80., 340., 190.]),
        ("Card_0", [40., 90., 100., 60.]), ("Card_1", [150., 90., 100., 60.]), ("Card_2", [260., 90., 100., 60.]), ("Card_3", [40., 160., 100., 60.]), ("Card_4", [150., 160., 100., 60.])]);
    let live_grid = editor.entity("CardGrid");
    assert_eq!(frame(editor).layout_group_info(live_grid).unwrap().grid, Some([3, 2]));
    replay::game_capture(editor, output, "L4-400x300", REFLOW, [200, 190], replay::CYAN)?;
    click(editor, "PlayButton");
    sync(editor, WIDE);
    let grid = select(editor, "CardGrid");
    pick(editor, "LayoutConstraintPickBtn", 1);
    assert!(matches!(group(editor, grid).kind, LayoutGroupKind::Grid(rule) if rule.constraint == GridConstraint::FixedColumnCount(2)));
    assert_eq!(frame(editor).layout_group_info(grid).unwrap().grid, Some([2, 3]));
    assert!(label(&editor.tree(), "LayoutRuntimeSummary").contains("2 cols × 3 rows"));
    undo(editor);
    assert!(matches!(group(editor, grid).kind, LayoutGroupKind::Grid(rule) if rule.constraint == GridConstraint::Flexible));
    let card = select(editor, "Card_0");
    for id in ["OpenAddCompBtn", "MenuSub_comp-layout", "Add2D_LayoutElement", "LayoutElemPrefWToggle"] { click(editor, id); }
    input(editor, "LayoutPrefW", "250");
    assert_eq!(element(editor, card).preferred_width, Some(250.0));
    expect_rect(editor, "Card_0", [40., 90., 100., 60.]);
    assert!(label(&editor.tree(), "LayoutGridIgnoreHint").contains("values preserved"));
    Ok(())
}

fn locked(tree: &UiTree, id: &str) {
    let n = node(tree, id);
    assert!(matches!(n.kind, WidgetKind::Panel) && n.style.border_color == pk::WARN, "{id} must be a WARN read-only field");
}

fn count(tree: &UiTree, name: &str) -> usize { tree.iter().filter(|(_, node)| node.name == name).count() }

pub(super) fn driven_axes(editor: &mut Verification, output: &Path) -> VerifyResult {
    if !editor.state.scene_is_2d { click(editor, "Scene2DBtn"); }
    let spacer = select(editor, "SpacerFlex");
    key(editor, KeyCode::KeyT, ModifiersState::empty());
    sync(editor, WIDE);
    let tree = editor.tree();
    for id in ["RectAnchorPresetBtn", "CanvasEdit_RectPosX", "CanvasEdit_RectPosY", "CanvasEdit_RectWidth", "CanvasEdit_RectHeight"] { locked(&tree, id); }
    for id in ["CanvasEdit_PivotX", "CanvasEdit_PivotY", "CanvasEdit_RectRotZ"] { assert!(matches!(node(&tree, id).kind, WidgetKind::Button { .. }), "{id} should remain editable"); }
    assert!(label(&tree, "CanvasEdit_RectWidth::value").contains("368"));
    assert_eq!(count(&tree, "scene_view::rect_resize"), 0);
    assert_eq!(count(&tree, "scene_view::layout::locked"), 4);
    assert_eq!(count(&tree, "scene_view::rect_pivot"), 1);
    assert_eq!(count(&tree, "scene_view::rect_rotate"), 1);
    let original = rect(editor, spacer);
    let transactions = history(editor).undo_len();
    let area = scene_preview::scene_node_box(editor, "SpacerFlex");
    for start in [[area.x + area.width * 0.7, area.y + area.height * 0.5], [area.x + area.width, area.y + area.height * 0.5]] {
        drag(editor, start, [start[0] + 20., start[1]]);
    }
    assert_eq!(rect(editor, spacer), original);
    assert_eq!(history(editor).undo_len(), transactions);

    let header = select(editor, "HeaderRow");
    click(editor, "LayoutCtrlWidthToggle");
    let button = select(editor, "BtnA");
    let original = rect(editor, button);
    let tree = editor.tree();
    for id in ["RectAnchorPresetBtn", "CanvasEdit_RectPosX", "CanvasEdit_RectPosY", "CanvasEdit_RectHeight"] { locked(&tree, id); }
    assert!(matches!(node(&tree, "CanvasEdit_RectWidth").kind, WidgetKind::Button { .. }));
    assert!(label(&tree, "RectDrivenBanner").contains("Editable: Width"));
    assert_eq!(count(&tree, "scene_view::rect_resize"), 2);
    let initial_spacer_x = geometry(editor, "SpacerFlex")[0];
    input(editor, "RectWidth", "120");
    assert_eq!(rect(editor, button).size_delta, [120., original.size_delta[1]]);
    assert_eq!(geometry(editor, "SpacerFlex")[0], initial_spacer_x + 20.);
    undo(editor);
    assert_eq!(rect(editor, button), original);
    let area = scene_preview::scene_node_box(editor, "BtnA");
    let previous_spacer = scene_preview::scene_node_box(editor, "SpacerFlex");
    let start = [area.x + area.width, area.y + area.height * 0.5];
    let end = [start[0] + area.width * 0.2, start[1]];
    editor.pointer(start, ElementState::Pressed);
    editor.move_cursor(end);
    let preview = scene_preview::scene_node_box(editor, "SpacerFlex");
    assert!((preview.x - previous_spacer.x - (end[0] - start[0])).abs() <= 0.5, "Scene did not reflow by 20 layout pixels during resize");
    editor.pointer(end, ElementState::Released);
    let edited = rect(editor, button);
    assert!((edited.size_delta[0] - 120.0).abs() < 0.01, "Scene width {}", edited.size_delta[0]);
    assert_eq!(edited, RectTransform { size_delta: [edited.size_delta[0], original.size_delta[1]], ..original });
    sync(editor, WIDE);
    assert_eq!(geometry(editor, "SpacerFlex")[0], initial_spacer_x + 20.);
    editor.capture(&output.join("L5-single-axis.png"))?;
    undo(editor);
    assert_eq!(rect(editor, button), original);
    undo(editor);
    assert_eq!(group(editor, header).kind.control_axes(), [true, true]);
    Ok(())
}

pub(super) fn values(editor: &mut Verification, _: &Path) -> VerifyResult {
    sync(editor, WIDE);
    let button = select(editor, "BtnA");
    click(editor, "LayoutElemPrefWToggle");
    assert_eq!(element(editor, button).preferred_width, None);
    assert_eq!(label(&editor.tree(), "CanvasEdit_LayoutPrefW::value"), "Rect (100)");
    click(editor, "LayoutElemPrefWToggle");
    let before = history(editor).undo_len();
    input(editor, "LayoutPrefW", "abc");
    assert_eq!(node(&editor.tree(), "CanvasEdit_LayoutPrefW").style.border_color, pk::ERR);
    assert_eq!(element(editor, button).preferred_width, Some(100.));
    assert_eq!(history(editor).undo_len(), before);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    input(editor, "LayoutPrefW", "-20");
    assert_eq!(element(editor, button).preferred_width, Some(0.));
    assert_eq!(count(&editor.tree(), "LayoutClampHint"), 1);
    let header = select(editor, "HeaderRow");
    input(editor, "LayoutPadLeft", "-5");
    assert_eq!(group(editor, header).padding.left, 0.);
    assert_eq!(count(&editor.tree(), "LayoutClampHint"), 1);
    Ok(())
}

pub(super) fn restore(editor: &mut Verification, _: &Path) -> VerifyResult {
    let header = select(editor, "HeaderRow");
    let before = authored(editor);
    let original = group(editor, header);
    let initial_count = history(editor).undo_len();
    for size in [WIDE, REFLOW, CLIP, WIDE] {
        sync(editor, size);
        assert_eq!(authored(editor), before);
        assert!(!editor.state.scene_dirty);
        assert_eq!(history(editor).undo_len(), initial_count);
    }
    let fallback = |editor: &mut Verification| {
        assert_eq!(authored(editor), before);
        expect_rects(editor, &[("BtnA", [38., 34., 100., 32.]), ("SpacerFlex", [254., 34., 40., 32.]), ("BtnB", [302., 34., 80., 32.])]);
        let spacer = editor.entity("SpacerFlex");
        assert!(frame(editor).layout_driver(spacer).is_none());
    };
    let arranged = |editor: &mut Verification| {
        assert_eq!(group(editor, header), original);
        expect_rects(editor, &[("BtnA", [38., 34., 100., 32.]), ("SpacerFlex", [146., 34., 368., 32.]), ("BtnB", [522., 34., 80., 32.])]);
    };
    click(editor, "LayoutGroupEnableToggle");
    assert!(!group(editor, header).enabled);
    fallback(editor);
    undo(editor);
    arranged(editor);
    redo(editor);
    fallback(editor);
    undo(editor);
    click(editor, MENU);
    click(editor, "LayoutMenu_Remove");
    assert!(editor.app.world.get::<UiLayoutGroup>(header).is_none());
    fallback(editor);
    undo(editor);
    arranged(editor);
    click(editor, MENU);
    click(editor, "LayoutMenu_BakeToRects");
    assert_eq!(group(editor, header), UiLayoutGroup { enabled: false, ..original });
    assert_eq!(history(editor).undo_len(), initial_count + 1);
    expect_rects(editor, &[("BtnA", [38., 34., 100., 32.]), ("SpacerFlex", [146., 34., 368., 32.]), ("BtnB", [522., 34., 80., 32.])]);
    for (name, value) in authored(editor) {
        match name.as_str() {
            "SpacerFlex" | "BtnB" => assert_ne!(value, before[&name], "Bake should change {name}"),
            _ => assert_eq!(value, before[&name], "Bake changed unrelated {name}"),
        }
    }
    undo(editor);
    arranged(editor);
    assert_eq!(authored(editor), before);
    Ok(())
}

pub(super) fn narrow(editor: &mut Verification, output: &Path) -> VerifyResult {
    let mut widths = Vec::new();
    sync(editor, CLIP);
    select(editor, "Card_0");
    for id in ["OpenAddCompBtn", "MenuSub_comp-layout", "Add2D_LayoutElement"] { click(editor, id); }
    for size in [[1600, 900], [1024, 720], [880, 640]] {
        editor.dimensions = size;
        editor.state.apply_layout(if size[0] == 1600 { EditorLayout::TwoByThree } else { EditorLayout::Default });
        select(editor, "HeaderRow");
        let body = node(&editor.tree(), "InspectorBody").computed_rect;
        if size[0] == 880 {
            let (path, split_width) = editor.state.dock_split_rects.borrow().iter()
                .filter(|(_, axis, rect)| *axis == me_ui::dock::SplitAxis::Horizontal && rect.x < body.x && rect.x + rect.width >= body.x + body.width - 1.0)
                .min_by(|a, b| a.2.width.total_cmp(&b.2.width)).map(|(path, _, rect)| (path.clone(), rect.width)).expect("Inspector horizontal split");
            let ratio = editor.state.dock.get_split_ratio(&path).unwrap();
            editor.state.dock.set_split_ratio(&path, ratio + (body.width - 200.) / split_width);
        }

        let [w, h] = size;
        let target = me_gpu::OffscreenCaptureTarget::new(&editor.gpu, w, h);
        for (name, view) in [("HeaderRow", WIDE), ("CardGrid", CLIP), ("SpacerFlex", WIDE), ("Card_0", CLIP)] {
            sync(editor, view);
            select(editor, name);
            let tree = editor.tree();
            let body = node(&tree, "InspectorBody").computed_rect;
            if w == 880 { assert!((body.width - 200.).abs() <= 1.0, "880×640 inspector body {:.1}px", body.width); }
            if name == "HeaderRow" { widths.push(format!("{w}x{h}={:.1}px", body.width)); }
            verify_inspector_bounds(&tree, body, name, w == 880);
            editor.capture_tree(&tree, Some((&target, size)), &output.join(format!("L12-{w}x{h}-{name}.png")))?;
        }
    }
    println!("Canvas auto layout Editor L12 Inspector {}", widths.join(", "));
    Ok(())
}

fn verify_inspector_bounds(tree: &UiTree, body: UiRect, name: &str, extreme: bool) {
    let body_id = tree.iter().find(|(_, n)| n.name == "InspectorBody").unwrap().0;
    let mut controls = Vec::new();
    for (key, n) in tree.iter() {
        if !is_descendant(tree, key, body_id) { continue; }
        let id = n.name.as_str();
        if ["Layout", "CanvasEdit_Layout", "CanvasEdit_Rect", "CanvasEdit_Pivot", "Rect", "CompMenu_Layout", "Fold_Layout"].iter().all(|prefix| !id.starts_with(prefix)) { continue; }
        let r = n.computed_rect;
        assert!(r.width > 0. && r.height > 0. && r.x >= body.x - 0.1 && r.x + r.width <= body.x + body.width + 0.1, "{name} {id} {r:?} exceeds Inspector {body:?}");
        if !id.contains("::") && matches!(n.kind, WidgetKind::Button { .. }) { controls.push((key, id, r)); }
    }
    assert!(controls.len() >= 8, "{name}: tested only {} controls", controls.len());
    for (i, &(key, id, r)) in controls.iter().enumerate() {
        for &(other_key, other, s) in &controls[i + 1..] {
            // The header is a fold target and contains its own action buttons.
            if is_descendant(tree, key, other_key) || is_descendant(tree, other_key, key) { continue; }
            let intersection_w = (r.x + r.width).min(s.x + s.width) - r.x.max(s.x);
            let intersection_h = (r.y + r.height).min(s.y + s.height) - r.y.max(s.y);
            assert!(intersection_w <= 0.1 || intersection_h <= 0.1, "{name} {id} overlaps {other} by {intersection_w:.1}×{intersection_h:.1}px");
        }
    }
    let hints: &[(&str, &str)] = match name {
        "HeaderRow" => &[("LayoutReverseHint", "draw & hit order follow Hierarchy"), ("LayoutRuntimeSummary", "active children")],
        "CardGrid" => &[("LayoutOverflowHint", "clipped by UI Image"), ("LayoutRuntimeSummary", "3 cols × 2 rows")],
        "SpacerFlex" => &[("RectDrivenBanner", "Pos X/Y, Width, Height"), ("RectAuthoredSummary", "Authored Rect preserved")],
        _ => &[("RectDrivenBanner", "Pos X/Y, Width, Height"), ("LayoutGridIgnoreHint", "values preserved")],
    };
    for &(id, expected) in hints {
        let text = label(tree, id);
        assert!(text.contains(expected) && !text.contains('…') && !text.contains("..."), "{name} {id} missing full text: {text}");
        if extreme { node(tree, &format!("{id}::line_1")); }
        let line_prefix = format!("{id}::line_");
        for (_, line) in tree.iter().filter(|(_, line)| line.name == id || line.name.starts_with(&line_prefix)) {
            let WidgetKind::Label { text, font_size } = &line.kind else { panic!("{} is not a label", line.name) };
            let [left, _, right, _] = line.style.padding_sides();
            let available = line.computed_rect.width - left - right;
            assert!(crate::kit::measure(text, *font_size, line.style.font) <= available + 0.1, "{name} {} truncates {text}", line.name);
        }
    }
    if extreme && matches!(name, "HeaderRow" | "CardGrid") {
        for id in ["LayoutPadLeft", "LayoutPadRight", "LayoutPadTop", "LayoutPadBottom"] {
            assert!(node(tree, &format!("CanvasEdit_{id}")).computed_rect.width >= 78.0, "{name} {id} width under 78px");
        }
        for i in 0..9 { assert_eq!(node(tree, &format!("LayoutAlign_{i}")).computed_rect.width, 20.); }
    }
}

fn is_descendant(tree: &UiTree, mut node: me_ui::UiNodeId, ancestor: me_ui::UiNodeId) -> bool {
    while let Some(parent) = tree.get(node).and_then(|n| n.parent) {
        if parent == ancestor { return true; }
        node = parent;
    }
    false
}
