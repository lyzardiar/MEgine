use super::*;
use crate::{
    controls::EditorInputController,
    controls_ctx::{find_named_rect, hover_name},
    keyboard::EditorKeyInput,
};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

fn layout(state: &EditorState, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let body = build_project_body(&mut tree, state, width, 370.0);
    tree.set_root(body);
    tree.compute_layout(width, 370.0);
    tree
}

fn divider_x(tree: &UiTree) -> f32 {
    let r = find_named_rect(tree, ID).unwrap();
    let x = r.x + r.width * 0.5;
    assert_eq!(hover_name(tree, x, 185.0), ID);
    assert_eq!(hover_name(tree, r.x + 0.5, 30.0), ID);
    assert_eq!(hover_name(tree, r.x + r.width - 0.5, 340.0), ID);
    x
}

fn project() -> (me_project::StagingDir, EditorState) {
    let scratch = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-audit");
    fs::create_dir_all(&scratch).unwrap();
    let dir = me_project::StagingDir::new(&scratch).unwrap();
    let root = dir.path().to_path_buf();
    let assets = root.join("assets");
    fs::create_dir_all(&assets).unwrap();
    for n in 0..12 {
        fs::create_dir_all(assets.join(format!("Folder{n}"))).unwrap();
    }
    (dir, EditorState::for_project(root, assets))
}

#[test]
fn project_single_grid_slider_wheel_and_list_persist_on_release() {
    use winit::{event::MouseScrollDelta, keyboard::ModifiersState};
    let (dir, mut state) = project();
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    assert!(crate::control_actions::handle_unity_command("ProjColumnsToggle", &mut state, &mut app, None));
    let grid = layout(&state, 520.0);
    assert!(find_named_rect(&grid, "ProjectFolders").is_none());
    assert!(find_named_rect(&grid, "ProjectGrid::row_0").is_some());
    let rect = find_named_rect(&grid, "Slider_ProjZoom").unwrap();
    input.cursor_px = [rect.x + 4.0, rect.y + rect.height * 0.5];
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &grid, &mut state, &mut app, None);
    input.handle_cursor_moved(rect.x + rect.width, rect.y + 2.0, Some(&grid), &mut state, &mut app);
    assert_eq!(state.project_zoom, ZOOM_MAX);
    assert_eq!(load_view(dir.path()), (false, 72.0));
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &grid, &mut state, &mut app, None);
    assert_eq!(load_view(dir.path()), (false, ZOOM_MAX));
    let tree = layout(&state, 520.0);
    input.cursor_px = [200.0, 175.0];
    input.modifiers = ModifiersState::CONTROL;
    input.handle_wheel(MouseScrollDelta::LineDelta(0.0, -1.0), Some(&tree), &mut state, &mut app);
    assert_eq!(state.project_zoom, ZOOM_MAX - 8.0);
    assert_eq!(state.project_scroll, 0.0);
    assert_eq!(load_view(dir.path()), (false, ZOOM_MAX));
    input.modifiers = ModifiersState::empty();
    input.route_key(EditorKeyInput { code: Some(KeyCode::ControlLeft), pressed: false, repeat: false, text: None }, &mut state, &mut app, None);
    assert_eq!(load_view(dir.path()), (false, ZOOM_MAX - 8.0));
    crate::control_actions::route_dynamic_click("ProjZoomList", false, &mut state, &mut app, None);
    assert_eq!(load_view(dir.path()), (false, ZOOM_MIN));
    let mut restored = EditorState::for_project(dir.path().to_owned(), dir.path().join("assets"));
    assert!(!restored.project_two_column);
    assert_eq!(restored.project_zoom, ZOOM_MIN);
    assert!(find_named_rect(&layout(&restored, 520.0), "ProjZoomGrid").is_some());
    crate::control_actions::route_dynamic_click("ProjZoomGrid", false, &mut restored, &mut app, None);
    assert!(find_named_rect(&layout(&restored, 180.0), "Slider_ProjZoom").is_none());
    assert!(find_named_rect(&layout(&restored, 520.0), "ProjectGrid::row_0").is_some());
    assert_eq!(load_view(dir.path()), (false, 96.0));
    fs::write(dir.path().join(VIEW), "2 NaN").unwrap();
    assert_eq!(load_view(dir.path()), (true, 72.0));
}

#[test]
fn project_layout_replaces_only_its_own_file_and_rejects_invalid_entries() {
    let (dir, _state) = project();
    let root = dir.path();
    save_preference(root, PREF, "324").unwrap();
    let other = root.join("original");
    fs::hard_link(root.join(PREF), &other).unwrap();
    save_preference(root, PREF, "232").unwrap();
    assert_eq!(fs::read_to_string(&other).unwrap(), "324");
    assert_eq!(ColumnSplit::load(root).preferred, 232.0);
    fs::write(root.join(PREF), format!("330{}", " ".repeat(80))).unwrap();
    assert_eq!(ColumnSplit::load(root).preferred, DEFAULT_WIDTH);
    fs::create_dir(root.join(VIEW)).unwrap();
    assert!(save_preference(root, VIEW, "1 96").is_err());
    assert!(root.join(VIEW).is_dir());
    assert_eq!(load_view(root), (true, 72.0));
}

#[cfg(windows)]
#[test]
fn project_layout_failed_replacement_keeps_the_previous_complete_value() {
    use std::os::windows::fs::OpenOptionsExt;
    let (dir, _state) = project();
    let root = dir.path();
    save_preference(root, VIEW, "1 96").unwrap();
    let _file = fs::OpenOptions::new().read(true).share_mode(1).open(root.join(VIEW)).unwrap();
    assert!(save_preference(root, VIEW, "2 64").is_err());
    assert_eq!(load_view(root), (false, 96.0));
}

fn layout_with_scene(state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("TestWorkspace", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, width: Some(1100.0), height: Some(370.0), ..Default::default()
    });
    let project = build_project_body(&mut tree, state, 840.0, 370.0);
    let scene = tree.spawn("scene_view", WidgetKind::Panel, UiStyle {
        width: Some(260.0), height: Some(370.0), flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(root, project);
    tree.add_child(root, scene);
    tree.set_root(root);
    tree.compute_layout(1100.0, 370.0);
    assert_eq!(hover_name(&tree, 940.0, 185.0), "scene_view");
    tree
}

#[test]
fn a_scene_pan_keeps_its_own_release_after_a_rejected_divider_press() {
    use crate::controls::ActiveDrag;

    for first in [Some(MouseButton::Left), Some(MouseButton::Middle), None] {
        let (dir, mut state) = project();
        let mut app = crate::build_editor_app(true);
        let mut input = EditorInputController::default();
        let tree = layout_with_scene(&state);
        let x = divider_x(&tree);
        input.handle_cursor_moved(940.0, 185.0, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Middle, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert!(matches!(input.active_drag, Some(ActiveDrag::Pan { .. })));
        input.handle_cursor_moved(x, 185.0, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert!(!state.project_split.dragging());
        if let Some(first) = first {
            let second = if first == MouseButton::Middle { MouseButton::Left } else { MouseButton::Middle };
            input.handle_mouse_button(first, ElementState::Released, &tree, &mut state, &mut app, None);
            assert_eq!(input.active_drag.is_none(), first == MouseButton::Middle);
            input.handle_cursor_moved(x + 14.0, 185.0, Some(&tree), &mut state, &mut app);
            input.handle_mouse_button(second, ElementState::Released, &tree, &mut state, &mut app, None);
        } else {
            input.handle_window_focus_lost(&mut state, &mut app);
        }
        assert!(input.active_drag.is_none());
        assert!(!dir.path().join(PREF).exists());
        let camera = state.cam_target;
        input.handle_cursor_moved(x + 48.0, 185.0, Some(&tree), &mut state, &mut app);
        assert_eq!(state.cam_target, camera);
    }
}

#[test]
fn a_divider_drag_owns_the_pointer_until_release_escape_or_focus_loss() {
    use crate::controls::ActiveDrag;

    for end in ["release", "escape", "blur", "right"] {
        let (dir, mut state) = project();
        let original = DEFAULT_WIDTH + 34.0;
        save_preference(dir.path(), PREF, &original.to_string()).unwrap();
        state.project_split = ColumnSplit::load(dir.path());
        let mut app = crate::build_editor_app(true);
        let mut input = EditorInputController::default();
        let tree = layout_with_scene(&state);
        let x = divider_x(&tree);
        let camera = state.cam_target;
        input.handle_cursor_moved(x, 185.0, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert!(state.project_split.dragging());
        input.handle_cursor_moved(940.0, 185.0, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Middle, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert!(input.active_drag.is_none() && state.project_split.dragging());
        input.handle_cursor_moved(x + 49.0, 185.0, Some(&tree), &mut state, &mut app);
        assert_eq!(state.cam_target, camera);
        match end {
            "escape" => input.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None },
                &mut state, &mut app, None),
            "blur" => input.handle_window_focus_lost(&mut state, &mut app),
            "right" => {
                input.handle_mouse_button(MouseButton::Right, ElementState::Pressed, &tree, &mut state, &mut app, None);
                input.handle_mouse_button(MouseButton::Right, ElementState::Released, &tree, &mut state, &mut app, None);
            }
            _ => {}
        }
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
        input.handle_mouse_button(MouseButton::Middle, ElementState::Released, &tree, &mut state, &mut app, None);
        assert!(!state.project_split.dragging() && input.active_drag.is_none());
        let width = if end == "release" { original + 49.0 } else { original };
        assert_eq!(state.project_split.width(840.0), width);
        assert_eq!(ColumnSplit::load(dir.path()).width(840.0), width);
        assert!(state.last_click.is_none());
        assert_eq!(state.cam_target, camera);

        input.handle_cursor_moved(940.0, 185.0, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Middle, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert!(matches!(input.active_drag, Some(ActiveDrag::Pan { .. })));
        input.handle_mouse_button(MouseButton::Middle, ElementState::Released, &tree, &mut state, &mut app, None);
        assert!(input.active_drag.is_none());
    }
}

#[test]
fn drag_capture_cancel_persist_and_reset() {
    let (dir, mut state) = project();
    let mut input = EditorInputController::default();
    let mut app = crate::build_editor_app(true);
    let mut tree = layout(&state, 840.0);
    let x = divider_x(&tree);
    let press = |input: &mut EditorInputController, tree: &UiTree, state: &mut EditorState, app: &mut me_app::App| {
        input.cursor_px = [divider_x(tree), 185.0];
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, state, app, None);
        assert!(state.project_split.dragging());
    };
    press(&mut input, &tree, &mut state, &mut app);
    input.handle_cursor_moved(x + 142.0, -50.0, Some(&tree), &mut state, &mut app);
    let during = layout(&state, 840.0);
    assert_eq!(divider_x(&during), x + 142.0);
    assert!(during.iter().any(|(_, n)| n.name == "ProjectFoot::resize" &&
        matches!(&n.kind, WidgetKind::Label { text, .. } if text == "Folders 338 px   ·   Assets 495 px      Esc to cancel")));
    assert!(find_named_rect(&during, "Slider_ProjZoom").is_none());
    assert!(!dir.path().join(PREF).exists());
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(ColumnSplit::load(dir.path()).width(840.0), DEFAULT_WIDTH + 142.0);
    assert!(!state.project_split.dragging() && !state.scene_dirty);
    tree = layout(&state, 840.0);
    assert!(find_named_rect(&tree, "ProjectFoot::resize").is_none());
    assert!(find_named_rect(&tree, "Slider_ProjZoom").is_some());
    for blur in [false, true] {
        press(&mut input, &tree, &mut state, &mut app);
        input.handle_cursor_moved(-150.0, 30.0, Some(&tree), &mut state, &mut app);
        assert_eq!(state.project_split.width(840.0), MIN_TREE);
        if blur {
            input.handle_window_focus_lost(&mut state, &mut app);
        } else {
            input.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None },
                &mut state, &mut app, None);
        }
        assert!(!state.project_split.dragging());
        assert_eq!(divider_x(&layout(&state, 840.0)), x + 142.0);
    }
    state.last_click = None;
    for _ in 0..2 {
        press(&mut input, &tree, &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    }
    assert_eq!(divider_x(&layout(&state, 840.0)), x);
    assert_eq!(ColumnSplit::load(dir.path()).width(840.0), DEFAULT_WIDTH);
}

#[test]
fn compact_dock_preserves_grid_and_preferred_tree_width() {
    let (_dir, mut state) = project();
    state.project_split.preferred = 340.0;
    for width in [1000.0, 540.0, MIN_WIDTH, 391.0, 1000.0] {
        let tree = layout(&state, width);
        let folder = find_named_rect(&tree, "ProjectFolders").unwrap();
        let preview = find_named_rect(&tree, "ProjectMain").unwrap();
        assert!(folder.width >= MIN_TREE && preview.width >= MIN_ASSETS);
        assert_eq!(folder.width + GRIP, preview.x);
        assert_eq!(preview.x + preview.width, width);
        if width == 1000.0 { assert_eq!(folder.width, 340.0); }
        assert!(find_named_rect(&tree, "ProjectGrid::row_0").is_some());
        let search = find_named_rect(&tree, "ProjectSearchInput").unwrap();
        assert!(search.width >= 96.0 && search.x >= preview.x && search.x + search.width <= width);
        let zoom = find_named_rect(&tree, "Slider_ProjZoom").unwrap();
        assert!(zoom.x >= preview.x && zoom.x + zoom.width <= width);
    }
    assert!(find_named_rect(&layout(&state, MIN_WIDTH - 1.0), ID).is_none());
    state.project_two_column = false;
    assert!(find_named_rect(&layout(&state, 1000.0), ID).is_none());
}
