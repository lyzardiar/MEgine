use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, workspace::find_rect};
use me_app::App;
use winit::event::{ElementState, MouseButton};

fn project() -> me_project::StagingDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/snapstep/tests");
    std::fs::create_dir_all(&base).unwrap();
    me_project::StagingDir::new(&base.canonicalize().unwrap()).unwrap()
}

fn editor(root: &Path) -> EditorState {
    EditorState::for_project(root.to_owned(), root.join("assets"))
}

fn tree(state: &EditorState, app: &mut App, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::viewport_tabs::build_scene_pane(&mut tree, app, state, width, 500.0);
    tree.set_root(root);
    tree.compute_layout(width, 500.0);
    tree
}

fn click(id: &str, input: &mut EditorInputController, state: &mut EditorState, app: &mut App) {
    let tree = tree(state, app, 280.0);
    let rect = find_rect(&tree, id).unwrap();
    input.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), id);
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, &tree, state, app, None);
    }
}

fn tap(code: KeyCode, input: &mut EditorInputController, state: &mut EditorState, app: &mut App) {
    for pressed in [true, false] {
        input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, state, app, None);
    }
}

#[test]
fn snap_step_toolbar_and_settings_persist_only_the_project_step() {
    let first = project();
    let other = project();
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let mut state = editor(first.path());
    click(EDIT, &mut input, &mut state, &mut app);
    assert!(state.snap_draft.is_some());
    input.handle_ime_commit("0.375", &mut state);
    click(APPLY, &mut input, &mut state, &mut app);
    assert!(state.snap_enabled && state.snap_draft.is_none());
    assert_eq!(state.snap_increment, 0.375);
    assert_eq!(state.snap_val(-0.55, false), -0.375);
    assert!((state.snap_angle_rad(13_f32.to_radians(), false).to_degrees() - 15.0).abs() < 0.001);
    assert!(!state.scene_dirty);

    let mut reopened = editor(first.path());
    assert_eq!(reopened.snap_increment, 0.375);
    assert!(!reopened.snap_enabled);
    assert_eq!(reopened.snap_val(0.2, false), 0.2);
    assert_eq!(reopened.snap_val(0.2, true), 0.375);
    assert_eq!(editor(other.path()).snap_increment, 0.5);
    for next in [0.25, 0.5, 1.0, 0.25] {
        click("SnapStepBtn", &mut input, &mut reopened, &mut app);
        assert_eq!(reopened.snap_increment, next);
        assert_eq!(load(first.path()).move_step, next);
        assert!(!reopened.snap_enabled);
    }
    assert!(crate::tool_actions::handle_tool_command("SnapPreset_10", &mut reopened, &mut app));
    assert!(reopened.snap_enabled);
    assert_eq!(load(first.path()).move_step, 1.0);
    assert_eq!(load(other.path()).move_step, 0.5);
}

#[test]
fn snap_step_invalid_text_escape_focus_loss_and_outside_press_keep_last_value() {
    let project = project();
    let mut state = editor(project.path());
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    click(EDIT, &mut input, &mut state, &mut app);
    for value in ["0", "-1", "0.049", "1000.001", "0.1234", "NaN", "inf", "1e2", "0.1.2", "0000000000000001"] {
        input.handle_ime_commit(value, &mut state);
        tap(KeyCode::Enter, &mut input, &mut state, &mut app);
        assert!(state.snap_draft.is_some(), "{value}");
        assert_eq!(state.snap_increment, 0.5);
        assert!(!state.snap_enabled);
    }
    input.handle_ime_commit("0.125", &mut state);
    tap(KeyCode::Escape, &mut input, &mut state, &mut app);
    assert!(state.snap_draft.is_none());
    for mode in 0..3 {
        click(EDIT, &mut input, &mut state, &mut app);
        input.handle_ime_commit("0.625", &mut state);
        match mode {
            0 => click(CANCEL, &mut input, &mut state, &mut app),
            1 => input.handle_window_focus_lost(&mut state, &mut app),
            _ => click("ToggleGridBtn", &mut input, &mut state, &mut app),
        }
        assert!(state.snap_draft.is_none());
        assert_eq!(state.snap_increment, 0.5);
        assert!(!project.path().join(FILE).exists());
    }
    click(EDIT, &mut input, &mut state, &mut app);
    for c in ["0", ".", "0", "5"] {
        input.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(c) }, &mut state, &mut app, None);
    }
    tap(KeyCode::Enter, &mut input, &mut state, &mut app);
    assert_eq!(load(project.path()).move_step, 0.05);
    layout_file::write(project.path(), FILE, "(move_step:0.001)").unwrap();
    assert_eq!(load(project.path()).move_step, 0.5);
    layout_file::write(project.path(), FILE, "(move_step:inf)").unwrap();
    assert_eq!(load(project.path()).move_step, 0.5);
}

#[test]
fn snap_step_long_value_and_editor_fit_narrow_2d_and_3d_toolbars() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.snap_increment = 999.999;
    for two_d in [false, true] {
        state.scene_is_2d = two_d;
        for width in [260.0, 280.0, 320.0, 420.0, 489.0, 490.0, 640.0, 850.0, 1440.0] {
            for editing in [false, true] {
                if editing { begin(&mut state); } else { cancel(&mut state); }
                let tree = tree(&state, &mut app, width);
                let left = find_rect(&tree, "SceneToolsOverlay").unwrap();
                let right = find_rect(&tree, "SceneViewOverlay").unwrap();
                assert!(left.x + left.width <= width + 0.1);
                assert!(left.x + left.width <= right.x || left.y + left.height <= right.y);
                let controls = if editing { [FIELD, APPLY, CANCEL] } else { ["SnapToggleBtn", "SnapStepBtn", EDIT] };
                let mut edge = left.x;
                for id in controls {
                    let rect = find_rect(&tree, id).unwrap();
                    assert!(rect.x >= edge - 0.1 && rect.width > 0.0, "{two_d} {width} {id}");
                    edge = rect.x + rect.width;
                    assert!(edge <= left.x + left.width + 0.1, "{two_d} {width} {id}");
                    assert_eq!(hover_name(&tree, rect.x + 0.5 * rect.width, rect.y + 0.5 * rect.height), id);
                }
            }
        }
    }
}


#[test]
fn scene_2d_gizmo_snap_settings_load_old_projects_and_persist_rotation_and_vertices() {
    let project = project();
    layout_file::write(project.path(), FILE, "(move_step:0.375)").unwrap();
    let mut state = editor(project.path());
    assert_eq!(state.snap_increment, 0.375);
    assert_eq!(state.snap_rotation_degrees, 15.0);
    assert!(!state.snap_vertices);
    let mut input = EditorInputController::default();
    let mut app = crate::build_editor_app(true);
    state.active_modal = ActiveModal::ProjectSettings;
    state.settings_category = SettingsCategory::Editor;
    begin_rotation(&mut state);
    input.handle_ime_commit("22.5", &mut state);
    tap(KeyCode::Enter, &mut input, &mut state, &mut app);
    toggle_vertices(&mut state);

    let reopened = editor(project.path());
    assert_eq!(reopened.snap_increment, 0.375);
    assert_eq!(reopened.snap_rotation_degrees, 22.5);
    assert!(reopened.snap_vertices);
    assert!((reopened.snap_angle_rad(27_f32.to_radians(), true).to_degrees() - 22.5).abs() < 0.001);
    assert!(!state.scene_dirty);
}
