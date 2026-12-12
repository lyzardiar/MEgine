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
    assert_eq!(divider_x(&layout(&state, 840.0)), x + 142.0);
    assert!(!dir.path().join(PREF).exists());
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(ColumnSplit::load(dir.path()).width(840.0), DEFAULT_WIDTH + 142.0);
    assert!(!state.project_split.dragging() && !state.scene_dirty);
    tree = layout(&state, 840.0);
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
        let zoom = find_named_rect(&tree, "Slider_ProjZoom").unwrap();
        assert!(zoom.x >= preview.x && zoom.x + zoom.width <= width);
    }
    assert!(find_named_rect(&layout(&state, MIN_WIDTH - 1.0), ID).is_none());
    state.project_two_column = false;
    assert!(find_named_rect(&layout(&state, 1000.0), ID).is_none());
}
