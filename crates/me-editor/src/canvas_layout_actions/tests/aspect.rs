use super::*;
use crate::canvas_layout_actions::aspect as fitter;
use me_ecs::LocalTransform;
use me_scene::{AspectRatioFitMode as Mode, AspectRatioFitter, TransactionLog};
use me_ui::{DockNode, DockTab, SplitAxis};
use me_ui_bridge::{CanvasAspectFitIssue, CanvasLayoutAxisSource as Source};

fn narrow_editor() -> Editor {
    let mut editor = Editor::new([880.0, 640.0]);
    let tabs = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
    let bar = crate::dock_host::DOCK_SPLIT_PX;
    let left = 176.0;
    let rest = 880.0 - left - bar * 2.0;
    editor.state.show_activity_bar = false;
    editor.state.game_maximize_on_play = false;
    editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (left + 0.25) / (880.0 - bar), first: tabs("hierarchy", "Hierarchy"),
        second: Box::new(DockNode::Split { axis: SplitAxis::Horizontal, ratio: (rest - 200.0 + 0.25) / rest, first: tabs("game_view", "Game"), second: tabs("inspector", "Inspector") }) };
    editor.state.dock.maximized = None;
    editor
}

fn add(editor: &mut Editor) {
    editor.click("OpenAddCompBtn");
    editor.click("MenuSub_comp-layout");
    editor.click(fitter::ADD);
}

fn current(editor: &Editor, entity: Entity) -> AspectRatioFitter { *editor.app.world.get::<AspectRatioFitter>(entity).unwrap() }
fn depth(editor: &Editor) -> (usize, usize) {
    let log = editor.app.world.resource::<TransactionLog>();
    (log.undo_len(), log.redo_len())
}

fn key(editor: &mut Editor, code: KeyCode) { editor.key(code, ModifiersState::empty()); }

fn mode(editor: &mut Editor, option: usize) {
    reveal_mode(editor);
    editor.click(fitter::PICK);
    editor.click(&format!("AspectModeOption_{option}"));
}

fn reveal_mode(editor: &mut Editor) {
    let tree = editor.tree();
    let view = find_rect(&tree, "InspectorBody").unwrap();
    let button = find_rect(&tree, fitter::PICK).unwrap();
    let offset = if button.y < view.y { button.y - view.y - 2.0 } else { (button.y + button.height - view.y - view.height + 2.0).max(0.0) };
    editor.state.insp_scroll = (editor.state.insp_scroll + offset).max(0.0);
}

fn text(tree: &UiTree, prefix: &str) -> String {
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with(prefix) => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

fn click_point(editor: &mut Editor, tree: &UiTree, [x, y]: [f32; 2]) {
    editor.controls.handle_cursor_moved(x, y, Some(tree), &mut editor.state, &mut editor.app);
    for action in [ElementState::Pressed, ElementState::Released] {
        editor.controls.handle_mouse_button(MouseButton::Left, action, tree, &mut editor.state, &mut editor.app, None);
    }
}

#[test]
fn aspect_authoring_narrow_inputs_and_atomic_transactions() {
    let mut editor = narrow_editor();
    let entity = editor.app.world.spawn((LocalTransform::IDENTITY, SceneName("Aspect Test".into()))).id();
    editor.selection(entity);
    let before = depth(&editor).0;
    add(&mut editor);
    assert_eq!(current(&editor, entity), AspectRatioFitter::default());
    assert!(editor.app.world.get::<RectTransform>(entity).is_some());
    assert_eq!(depth(&editor), (before + 1, 0));
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(editor.app.world.get::<RectTransform>(entity).is_none());
    assert!(editor.app.world.get::<AspectRatioFitter>(entity).is_none());
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);

    reveal_mode(&mut editor);
    editor.click(fitter::PICK);
    let tree = editor.tree();
    let body = find_rect(&tree, "InspectorBody").unwrap();
    assert_eq!(body.width, 200.0);
    for id in [fitter::PICK, fitter::FIELD] {
        let r = find_rect(&tree, id).unwrap();
        assert!((r.x - body.x - 8.0).abs() < 0.01 && (r.width - 184.0).abs() < 0.01 && r.height >= 24.0, "{id} {r:?} in {body:?}");
    }
    for index in 0..5 { assert!(find_rect(&tree, &format!("AspectModeOption_{index}")).is_some()); }
    {
        let order = &editor.state.canvas_tab_order.borrow().1;
        let index = order.iter().position(|(name, _)| name == fitter::PICK).unwrap();
        assert_eq!(order[index + 1].0, fitter::RATIO);
        assert!(!order.iter().any(|(name, _)| name.starts_with("AspectFitter::")));
    }

    key(&mut editor, KeyCode::ArrowDown);
    assert_eq!(current(&editor, entity).mode, Mode::None);
    key(&mut editor, KeyCode::Escape);
    assert_eq!(editor.state.canvas_controls.focus.as_deref(), Some(fitter::PICK));
    key(&mut editor, KeyCode::Enter);
    key(&mut editor, KeyCode::ArrowDown);
    key(&mut editor, KeyCode::Enter);
    assert_eq!(current(&editor, entity).mode, Mode::WidthControlsHeight);
    assert_eq!(depth(&editor).0, before + 2);
    reveal_mode(&mut editor);
    let tree = editor.tree();
    let button = find_rect(&tree, fitter::PICK).unwrap();
    let arrow = find_rect(&tree, "CanvasPick_AspectMode::chev").unwrap();
    let outside = [button.x - 0.25, button.y + button.height * 0.5];
    assert_ne!(hover_name(&tree, outside[0], outside[1]), fitter::PICK);
    click_point(&mut editor, &tree, outside);
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    let arrow = [arrow.x + arrow.width * 0.5, arrow.y + arrow.height * 0.5];
    assert_eq!(hover_name(&tree, arrow[0], arrow[1]), fitter::PICK);
    click_point(&mut editor, &tree, arrow);
    assert!(fitter::picked(&editor.state));
    key(&mut editor, KeyCode::Escape);
    key(&mut editor, KeyCode::Tab);
    assert_eq!(editor.state.numeric_field.as_deref(), Some(fitter::RATIO));
    key(&mut editor, KeyCode::Escape);
    for (index, expected) in [Mode::None, Mode::WidthControlsHeight, Mode::HeightControlsWidth, Mode::FitInParent, Mode::EnvelopeParent].into_iter().enumerate() {
        let count = depth(&editor).0;
        mode(&mut editor, index);
        assert_eq!(current(&editor, entity).mode, expected);
        assert_eq!(depth(&editor).0, count + 1);
    }
    for (index, expected) in [Mode::None, Mode::WidthControlsHeight, Mode::HeightControlsWidth, Mode::FitInParent, Mode::EnvelopeParent].into_iter().enumerate() {
        reveal_mode(&mut editor);
        editor.tree();
        let count = depth(&editor).0;
        key(&mut editor, KeyCode::Enter);
        key(&mut editor, KeyCode::Home);
        for _ in 0..index { key(&mut editor, KeyCode::ArrowDown); }
        key(&mut editor, KeyCode::Enter);
        assert_eq!(current(&editor, entity).mode, expected);
        assert_eq!(depth(&editor).0, count + 1);
    }

    let prior = depth(&editor);
    let stored = current(&editor, entity);
    for invalid in ["0", "-2", "NaN", "Inf", "1e80"] {
        editor.input(fitter::RATIO, invalid);
        assert_eq!(editor.state.numeric_draft, invalid);
        assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
        assert_eq!(current(&editor, entity), stored);
        assert_eq!(depth(&editor), prior);
        let tree = editor.tree();
        assert_eq!(text(&tree, "AspectFitter::RatioError"), fitter::RATIO_ERROR);
        key(&mut editor, KeyCode::Escape);
    }
    editor.click(fitter::FIELD);
    editor.controls.handle_ime_commit("3", &mut editor.state);
    editor.controls.handle_window_focus_lost(&mut editor.state, &mut editor.app);
    assert_eq!(current(&editor, entity), stored);
    assert_eq!(depth(&editor), prior);
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    editor.input(fitter::RATIO, "1.7777778");
    assert_eq!(current(&editor, entity).aspect_ratio, 1.7777778);
    assert_eq!(depth(&editor).0, prior.0 + 1);
    editor.click(fitter::MENU);
    editor.click("AspectFitterMenu_Remove");
    assert!(editor.app.world.get::<AspectRatioFitter>(entity).is_none());
    assert!(editor.app.world.get::<RectTransform>(entity).is_some());
    assert_eq!(depth(&editor).0, prior.0 + 2);
}

#[test]
fn aspect_authoring_uses_frame_and_restores_play_authoring() {
    let mut editor = narrow_editor();
    let parent = editor.create("CreateUiImageBtn");
    editor.app.world.entity_mut(parent).insert(RectTransform { size_delta: [400.0, 300.0], ..Default::default() });
    let authored = RectTransform { anchored_position: [160.0, 150.0], size_delta: [320.0, 90.0], pivot: [0.25, 0.75], ..Default::default() };
    let child = editor.app.world.spawn((LocalTransform::IDENTITY, SceneName("Aspect Driven".into()), ParentEntity(parent), authored,
        AspectRatioFitter { mode: Mode::FitInParent, aspect_ratio: 16.0 / 9.0 })).id();
    editor.selection(child);
    editor.state.sync_after_scene_edit(&mut editor.app);
    let tree = editor.tree();
    let slot = find_rect(&tree, "game_view").unwrap();
    editor.state.sync_game_slot(&mut editor.app, slot);
    let tree = editor.tree();
    let frame = editor.frame().aspect_fit_status(child).unwrap();
    assert_eq!(frame.position_sources, [Source::AspectRatioFitter; 2]);
    assert!((frame.unscrolled_rect.size().x - 400.0).abs() < 0.001 && (frame.unscrolled_rect.size().y - 225.0).abs() < 0.001);
    for field in ["RectPosX", "RectPosY", "RectWidth", "RectHeight"] {
        assert!(!allows_rect_field(&editor.app, child, field));
        assert!(matches!(style(&tree, &format!("CanvasEdit_{field}")).0, WidgetKind::Panel));
    }
    assert!(text(&tree, "AspectFitter::Source_").contains("Width, height and position driven by Aspect Ratio Fitter"));

    editor.app.world.get_mut::<AspectRatioFitter>(child).unwrap().aspect_ratio = f32::NAN;
    editor.state.sync_after_scene_edit(&mut editor.app);
    let tree = editor.tree();
    assert_eq!(text(&tree, "CanvasEdit_AspectRatio::value"), "NaN");
    assert_eq!(editor.frame().aspect_fit_status(child).unwrap().issue, Some(CanvasAspectFitIssue::InvalidAspectRatio));
    assert!(text(&tree, "AspectFitter::Issue_").contains("Aspect inactive · Ratio must be finite and greater than 0."));
    assert!(allows_rect_field(&editor.app, child, "RectHeight"));
    mode(&mut editor, 1);
    assert_eq!(current(&editor, child).mode, Mode::WidthControlsHeight);
    assert!(current(&editor, child).aspect_ratio.is_nan());
    editor.input(fitter::RATIO, "1.7777778");
    let before = current(&editor, child);
    let history = depth(&editor);
    assert_eq!(editor.frame().aspect_fit_status(child).unwrap().size_sources, [Source::AuthoredRect, Source::AspectRatioFitter]);

    editor.click("PlayButton");
    assert!(editor.state.is_playing);
    let active = editor.state.selected.unwrap();
    mode(&mut editor, 2);
    editor.input(fitter::RATIO, "2");
    assert_eq!(current(&editor, active), AspectRatioFitter { mode: Mode::HeightControlsWidth, aspect_ratio: 2.0 });
    assert_eq!(depth(&editor).0, 2);
    editor.click("PlayButton");
    assert!(!editor.state.is_playing);
    let restored = editor.state.selected.unwrap();
    assert_eq!(current(&editor, restored), before);
    assert_eq!(editor.rect(restored), authored);
    assert_eq!(depth(&editor), history);
}
