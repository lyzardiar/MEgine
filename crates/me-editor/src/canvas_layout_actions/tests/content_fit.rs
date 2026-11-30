use super::{Editor, *};
use crate::canvas_layout_actions::content_fit as fit;
use crate::canvas_binding_ui::badge;
use me_scene::{CanvasBindingSlot, CanvasRenderMode, ContentFitMode, ContentSizeFitter, TransactionLog, UiText};
use me_ui_bridge::{CanvasLayoutAxisSource as Source, ContentFitIssueKind as Issue};

fn content(editor: &Editor, owner: Entity) -> Entity { CanvasBindingSlot::ScrollContent.resolve(&editor.app.world, owner).unwrap() }
fn fitter(editor: &Editor, entity: Entity) -> Option<ContentSizeFitter> { editor.app.world.get::<ContentSizeFitter>(entity).copied() }
fn history(editor: &Editor) -> usize { editor.app.world.resource::<TransactionLog>().undo_len() }
fn undo(editor: &mut Editor) { editor.key(KeyCode::KeyZ, ModifiersState::CONTROL); }
fn redo(editor: &mut Editor) { editor.key(KeyCode::KeyY, ModifiersState::CONTROL); }
fn node<'a>(tree: &'a UiTree, id: &str) -> &'a me_ui::UiNode { tree.iter().find(|(_, node)| node.name == id).unwrap_or_else(|| panic!("missing {id}")).1 }

#[test]
fn canvas_content_fit_setup_add_and_create_undo() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let owner = editor.create("Menu_CreateUiScrollView");
    let child = content(&editor, owner);
    let original = editor.rect(child);
    let mut displaced = original;
    displaced.anchored_position = [18.0, 34.0];
    displaced.anchor_min = [0.5; 2];
    editor.app.world.entity_mut(child).insert(displaced);
    let before = history(&editor);
    editor.click(fit::SETUP);
    assert_eq!(history(&editor), before + 1);
    assert_eq!(editor.rect(child), original);
    assert_eq!(editor.group(child), fit::auto_content_group());
    assert_eq!(fitter(&editor, child), Some(fit::AUTO_CONTENT_FITTER));
    assert_eq!(badge(&editor.app.world, child), Some(("VBox·Fit".into(), pk::IC_CANVAS)));
    editor.selection(child);
    editor.click("OpenAddCompBtn");
    editor.click("MenuSub_comp-layout");
    let tree = editor.tree();
    assert!(tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Already added")));
    editor.state.close_menus();
    undo(&mut editor);
    assert_eq!(editor.rect(child), displaced);
    assert!(fitter(&editor, child).is_none() && editor.app.world.get::<UiLayoutGroup>(child).is_none());
    redo(&mut editor);
    assert_eq!(editor.rect(child), original);
    assert_eq!(fitter(&editor, child), Some(fit::AUTO_CONTENT_FITTER));

    editor.state.select_entity(None, &editor.app);
    let before = history(&editor);
    let owner = editor.create(fit::CREATE);
    assert_eq!(history(&editor), before + 1);
    let child = content(&editor, owner);
    assert_eq!(fitter(&editor, child), Some(fit::AUTO_CONTENT_FITTER));
    let tree = editor.tree();
    assert!(matches!(&node(&tree, "Input_ScrollNormY::Value").kind, WidgetKind::Label { text, .. } if text == "1.00 (Top Pinned · Δy = 0)"));
    assert!(matches!(&node(&tree, "Lbl_ScrollMetrics").kind, WidgetKind::Label { text, .. } if text.contains("[Fit]") && text.contains("Offset: (0, 0)")));
    undo(&mut editor);
    assert!(editor.app.world.get_entity(owner).is_err());

    let empty = editor.app.world.spawn((SceneName("Empty".into()), me_ecs::LocalTransform::default())).id();
    editor.selection(empty);
    editor.click("OpenAddCompBtn");
    editor.click("MenuSub_comp-layout");
    editor.click(fit::ADD);
    assert_eq!(fitter(&editor, empty), Some(ContentSizeFitter::default()));
    assert_eq!(editor.rect(empty), RectTransform::default());
    undo(&mut editor);
    assert!(fitter(&editor, empty).is_none() && editor.app.world.get::<RectTransform>(empty).is_none());
}

#[test]
fn canvas_content_fit_mixed_axis_and_text_shortcut() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let parent = editor.create("CreateUiVBoxBtn");
    let mut group = editor.group(parent);
    let LayoutGroupKind::Vertical(linear) = &mut group.kind else { unreachable!() };
    linear.child_control_height = false;
    editor.app.world.entity_mut(parent).insert(group);
    let child = editor.create("CreateUiTextBtn");
    let mut text = editor.app.world.get::<UiText>(child).unwrap().clone();
    text.text = "First line\nSecond line".into();
    text.wrap = true;
    editor.app.world.entity_mut(child).insert(text);
    let author = editor.rect(child);
    editor.click(fit::TEXT);
    assert_eq!(fitter(&editor, child), Some(fit::AUTO_CONTENT_FITTER));
    assert_eq!(editor.frame().layout_axis(child, 0).unwrap().source, Source::ParentGroup);
    let axis = editor.frame().layout_axis(child, 1).unwrap();
    assert_eq!(axis.source, Source::SelfFitter);
    let intrinsic = editor.frame().text_intrinsic(child).unwrap();
    assert_eq!(intrinsic.line_count, 2);
    assert!((axis.final_size - intrinsic.line_count as f32 * intrinsic.line_height).abs() < 0.001);
    assert_eq!(editor.rect(child), author);
    let tree = editor.tree();
    assert_eq!(node(&tree, "CanvasEdit_RectWidth").style.border_color, pk::WARN);
    assert_eq!(node(&tree, "CanvasEdit_RectHeight").style.border_color, pk::IC_CANVAS);
    assert_eq!(node(&tree, "CanvasEdit_RectPosY").style.border_color, pk::WARN);
    assert!(matches!(node(&tree, "CanvasEdit_PivotX").kind, WidgetKind::Button { .. }));
    assert!(matches!(node(&tree, "CanvasEdit_RectRotZ").kind, WidgetKind::Button { .. }));
    assert!(find_rect(&tree, "UiTextIntrinsicSummary").is_some());
    assert!(find_rect(&tree, "FitterResolvedSummary::axis_y").is_some());
    editor.click(fit::PICKERS[0]);
    editor.click("CanvasPick_FitterHorizPickBtn_2");
    assert_eq!(editor.frame().layout_axis(child, 0).unwrap().source, Source::ParentGroup);
    editor.click(fit::MENU);
    editor.click(fit::BAKE);
    let baked = editor.rect(child);
    assert_eq!([baked.size_delta[0], baked.anchored_position[0]], [author.size_delta[0], author.anchored_position[0]]);
    undo(&mut editor);
    assert_eq!(editor.rect(child), author);
}

#[test]
fn canvas_content_fit_conflict_and_200px_diagnostic_hits() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let parent = editor.create("CreateUiVBoxBtn");
    let child = editor.create("CreateUiTextBtn");
    editor.click("OpenAddCompBtn");
    editor.click("MenuSub_comp-layout");
    editor.click(fit::ADD);
    editor.click(fit::PICKERS[1]);
    editor.click("CanvasPick_FitterVertPickBtn_2");
    assert_eq!(editor.frame().layout_axis(child, 1).unwrap().source, Source::ParentGroup);
    assert_eq!(badge(&editor.app.world, child), Some(("⚠ Fit".into(), pk::WARN)));

    let mut tree = UiTree::new();
    let body = tree.spawn("InspectorBody", WidgetKind::Panel, me_ui::UiStyle { width: Some(200.0), ..Default::default() });
    tree.set_root(body);
    crate::inspector_2d::build(&mut tree, &editor.app, &editor.state, body, child);
    tree.compute_layout(200.0, 2000.0);
    let right = find_rect(&tree, "InspectorBody").unwrap().width;
    for id in ["FitterHorizPickBtn", "FitterVertPickBtn", "Btn_FitterSetUnconstrained", "Btn_FitterSelectParent"] {
        let rect = find_rect(&tree, id).unwrap();
        assert!(rect.x + rect.width <= right && rect.width >= 174.0, "{id}: {rect:?}");
        assert_eq!(hover_name(&tree, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), id);
    }
    let caption = find_rect(&tree, "FitterHorizPickBtn::caption").unwrap();
    assert!(caption.y + caption.height <= find_rect(&tree, fit::PICKERS[0]).unwrap().y);
    assert!(find_rect(&tree, "Btn_FitterSetUnconstrained").unwrap().y < find_rect(&tree, "Btn_FitterSelectParent").unwrap().y);
    for prefix in ["FitterResolvedSummary", "UiTextIntrinsicSummary", "FitterDiagBanner", "RectDrivenBanner", "RectAuthoredSummary"] {
        for (_, node) in tree.iter().filter(|(_, node)| node.name == prefix || node.name.starts_with(&format!("{prefix}::line_"))) {
            assert!(node.computed_rect.x + node.computed_rect.width <= right, "{}", node.name);
        }
    }
    assert!(find_rect(&tree, "FitterDiagBanner::line_1").is_some());
    editor.click("Btn_FitterSelectParent");
    assert_eq!(editor.state.selected, Some(parent));
    editor.selection(child);
    editor.click("Btn_FitterSetUnconstrained");
    assert_eq!(fitter(&editor, child), Some(ContentSizeFitter::default()));
    assert!(!editor.frame().content_fit_issues().iter().any(|issue| issue.entity == child));
    undo(&mut editor);
    assert!(editor.frame().content_fit_issues().iter().any(|issue| issue.entity == child && issue.kind == Issue::LayoutAxisConflict));
}

#[test]
fn canvas_content_fit_cycle_bidirectional_fix() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let owner = editor.create(fit::CREATE);
    let parent = content(&editor, owner);
    editor.selection(parent);
    let child = editor.create("CreateUiImageBtn");
    let rect = RectTransform { anchor_min: [0.0, 0.0], anchor_max: [0.0, 1.0], size_delta: [80.0, 30.0], ..Default::default() };
    editor.app.world.entity_mut(child).insert(rect);
    editor.state.sync_after_scene_edit(&mut editor.app);
    assert_eq!(editor.frame().layout_axis(child, 1).unwrap().final_size, 30.0);
    editor.click("Btn_FitterSelectCycleParent");
    assert_eq!(editor.state.selected, Some(parent));
    editor.click("Btn_FitterSelectCycleChild");
    assert_eq!(editor.state.selected, Some(child));
    editor.click("Btn_FitterSelectCycleParent");
    editor.click("Btn_FitterFixChildAnchor");
    let fixed = editor.rect(child);
    assert_eq!([fixed.anchor_min[1], fixed.anchor_max[1], fixed.size_delta[1]], [0.5, 0.5, 30.0]);
    assert!(!editor.frame().content_fit_issues().iter().any(|issue| issue.entity == child));
    undo(&mut editor);
    assert_eq!(editor.rect(child), rect);
}

#[test]
fn canvas_content_fit_screen_root_disable_and_world_fit() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let canvas = editor.create("CreateUiCanvasBtn");
    let values = ContentSizeFitter { horizontal_fit: ContentFitMode::PreferredSize, ..fit::AUTO_CONTENT_FITTER };
    editor.app.world.entity_mut(canvas).insert((values, fit::auto_content_group()));
    editor.state.sync_after_scene_edit(&mut editor.app);
    assert_eq!(editor.frame().layout_axis(canvas, 1).unwrap().source, Source::ScreenCanvasRoot);
    editor.click("Btn_FitterDisable");
    assert!(!fitter(&editor, canvas).unwrap().enabled);
    undo(&mut editor);
    let mut ui_canvas = *editor.app.world.get::<UiCanvas>(canvas).unwrap();
    ui_canvas.render_mode = CanvasRenderMode::WorldSpace;
    editor.app.world.entity_mut(canvas).insert(ui_canvas);
    editor.state.sync_after_scene_edit(&mut editor.app);
    assert!(!editor.frame().content_fit_issues().iter().any(|issue| issue.entity == canvas));
    assert_eq!(editor.frame().layout_axis(canvas, 1).unwrap().source, Source::SelfFitter);
    let grid = UiLayoutGroup {
        kind: LayoutGroupKind::Grid(GridLayout { start_axis: GridStartAxis::Vertical, constraint: GridConstraint::Flexible, ..Default::default() }),
        ..Default::default()
    };
    editor.app.world.entity_mut(canvas).insert(grid);
    editor.state.sync_after_scene_edit(&mut editor.app);
    assert!(find_rect(&editor.tree(), "FitterGridOrderNote").is_some());
}

#[test]
fn canvas_content_fit_stretch_bake_and_restore_while_scrolled() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let owner = editor.create(fit::CREATE);
    let child = content(&editor, owner);
    let original = RectTransform {
        anchor_min: [0.0, 0.15], anchor_max: [1.0, 0.85], anchored_position: [7.0, -20.0],
        size_delta: [-18.0, 45.0], pivot: [0.3, 0.65], rotation_degrees: 12.0,
    };
    editor.app.world.entity_mut(child).insert(original);
    editor.selection(child);
    let row = editor.create("CreateUiImageBtn");
    editor.app.world.entity_mut(row).insert(UiLayoutElement { preferred_height: Some(250.0), ..Default::default() });
    editor.state.sync_after_scene_edit(&mut editor.app);
    editor.selection(owner);
    editor.click("Btn_ScrollJumpBottom");
    assert_eq!(editor.rect(child), original, "changing fitted scroll offset preserves author position");
    let status = editor.app.world.resource::<CanvasRuntime>().scroll_status(&editor.app.world, owner).unwrap();
    assert!(status.fitted && status.offset[1] > 0.0);
    editor.selection(child);
    editor.click(fit::ENABLE);
    assert_eq!(editor.rect(child), original);
    assert!(!fitter(&editor, child).unwrap().enabled);
    undo(&mut editor);
    editor.click(fit::MENU);
    editor.click("FitterMenu_Remove");
    assert!(fitter(&editor, child).is_none());
    assert_eq!(editor.rect(child), original);
    undo(&mut editor);
    editor.selection(owner);
    editor.click("Btn_ScrollJumpTop");
    editor.click("Btn_ScrollJumpBottom");
    editor.selection(child);
    let before = editor.frame().unscrolled_layout_rect(child).unwrap();
    let before_visual = editor.frame().node(child).unwrap().plane_from_local;
    let count = history(&editor);
    editor.click(fit::MENU);
    editor.click(fit::BAKE);
    assert_eq!(history(&editor), count + 1);
    let after = editor.rect(child);
    assert_eq!((after.anchor_min, after.anchor_max, after.pivot, after.rotation_degrees), (original.anchor_min, original.anchor_max, original.pivot, original.rotation_degrees));
    assert_eq!([after.size_delta[0], after.anchored_position[0]], [original.size_delta[0], original.anchored_position[0]]);
    assert_ne!(after.size_delta[1], original.size_delta[1]);
    assert!(!fitter(&editor, child).unwrap().enabled);
    let actual = editor.frame().unscrolled_layout_rect(child).unwrap();
    for (a, b) in actual.min.into_iter().chain(actual.max).zip(before.min.into_iter().chain(before.max)) {
        assert!((a - b).abs() < 0.001, "baked placement changed: {before:?} → {actual:?}");
    }
    let visual = editor.frame().node(child).unwrap().plane_from_local;
    for (a, b) in visual.to_cols_array().into_iter().zip(before_visual.to_cols_array()) {
        assert!((a - b).abs() < 0.001, "baked visual transform changed: {before_visual:?} → {visual:?}");
    }
    undo(&mut editor);
    assert_eq!(editor.rect(child), original);
    assert_eq!(fitter(&editor, child), Some(fit::AUTO_CONTENT_FITTER));
}

#[test]
fn canvas_content_fit_play_controls_are_readonly() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let owner = editor.create(fit::CREATE);
    let child = content(&editor, owner);
    editor.selection(child);
    editor.state.is_playing = true;
    let tree = editor.tree();
    for id in [fit::ENABLE, fit::MENU, fit::PICKERS[0], fit::PICKERS[1]] {
        assert!(matches!(node(&tree, &format!("{id}::readonly")).kind, WidgetKind::Panel));
    }
    let authored = editor.rect(child);
    let count = history(&editor);
    for command in [fit::ENABLE, fit::BAKE, "FitterMenu_Remove", "CanvasPick_FitterVertPickBtn_0"] {
        assert!(crate::inspector_2d_actions::handle_command(command, &mut editor.state, &mut editor.app));
    }
    assert!(editor.state.canvas_control_menu(&mut editor.app, fit::CREATE));
    assert_eq!(fitter(&editor, child), Some(fit::AUTO_CONTENT_FITTER));
    assert_eq!(editor.rect(child), authored);
    assert_eq!(history(&editor), count);
}
