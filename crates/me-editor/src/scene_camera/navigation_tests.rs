use super::*;
use crate::{
    controls::{ActiveDrag, EditorInputController},
    keyboard::EditorKeyInput,
    state::{FocusPanel, OpenMenu},
    workspace::find_rect,
};
use me_ui::{UiStyle, UiTree, WidgetKind};
use std::{fs, path::Path};
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta},
    keyboard::{KeyCode, ModifiersState},
};

fn editor() -> (
    me_project::StagingDir,
    EditorState,
    App,
    EditorInputController,
) {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/docs-artifacts/editor-wave2/scenenav-checks");
    fs::create_dir_all(&base).unwrap();
    let stage = me_project::StagingDir::new(&base).unwrap();
    let assets = stage.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let state = EditorState::for_project(stage.path().to_owned(), assets);
    (
        stage,
        state,
        crate::build_editor_app(true),
        EditorInputController::default(),
    )
}

fn tree(name: &str, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle {
            width: Some(500.0),
            height: Some(height),
            ..Default::default()
        },
    );
    tree.set_root(root);
    tree.compute_layout(500.0, height);
    tree
}

fn button(
    input: &mut EditorInputController,
    state: &mut EditorState,
    app: &mut App,
    tree: &UiTree,
    button: MouseButton,
    event: ElementState,
) {
    input.handle_mouse_button(button, event, tree, state, app, None);
}

fn key(
    input: &mut EditorInputController,
    state: &mut EditorState,
    app: &mut App,
    code: KeyCode,
    pressed: bool,
) {
    input.route_key(
        EditorKeyInput {
            code: Some(code),
            pressed,
            repeat: false,
            text: None,
        },
        state,
        app,
        None,
    );
}

#[test]
fn scene_navigation_toolbar_owns_shift_space_after_project_focus() {
    let (_stage, mut state, mut app, mut input) = editor();
    for width in [440.0, 1100.0] {
        state.focus_panel = FocusPanel::Project;
        let mut pane = UiTree::new();
        let root =
            crate::viewport_tabs::build_scene_pane(&mut pane, &mut app, &state, width, 300.0);
        pane.set_root(root);
        pane.compute_layout(width, 300.0);
        let gizmo = find_rect(&pane, "GizmoMoveBtn").unwrap();
        input.cursor_px = [gizmo.x + gizmo.width * 0.5, gizmo.y + gizmo.height * 0.5];
        button(
            &mut input,
            &mut state,
            &mut app,
            &pane,
            MouseButton::Left,
            ElementState::Pressed,
        );
        button(
            &mut input,
            &mut state,
            &mut app,
            &pane,
            MouseButton::Left,
            ElementState::Released,
        );
        assert_eq!(state.focus_panel, FocusPanel::Scene);
        input.modifiers = ModifiersState::SHIFT;
        key(&mut input, &mut state, &mut app, KeyCode::Space, true);
        key(&mut input, &mut state, &mut app, KeyCode::Space, false);
        assert_eq!(
            state.dock.maximized.as_ref().map(|tab| tab.id.as_str()),
            Some("scene_view")
        );
        key(&mut input, &mut state, &mut app, KeyCode::Space, true);
        key(&mut input, &mut state, &mut app, KeyCode::Space, false);
        assert!(state.dock.maximized.is_none());
        input.modifiers = ModifiersState::empty();
    }
}

#[test]
fn scene_navigation_2d_pan_tracks_current_viewport_scale() {
    let (_stage, mut state, mut app, mut input) = editor();
    state.scene_is_2d = true;
    state.set_rect_tool(false);
    state.cam_distance = 20.0;
    for height in [360.0, 1080.0] {
        let pane = tree("scene_view", height);
        for (mouse, modifiers, space) in [
            (MouseButton::Middle, ModifiersState::empty(), false),
            (MouseButton::Middle, ModifiersState::ALT, false),
            (MouseButton::Left, ModifiersState::empty(), true),
            (MouseButton::Right, ModifiersState::empty(), false),
        ] {
            state.cam_target = Vec3::ZERO;
            state.focus_panel = FocusPanel::Scene;
            input.modifiers = modifiers;
            if space {
                key(&mut input, &mut state, &mut app, KeyCode::Space, true);
            }
            input.cursor_px = [100.0, 100.0];
            button(
                &mut input,
                &mut state,
                &mut app,
                &pane,
                mouse,
                ElementState::Pressed,
            );
            input.handle_cursor_moved(200.0, 125.0, Some(&pane), &mut state, &mut app);
            button(
                &mut input,
                &mut state,
                &mut app,
                &pane,
                mouse,
                ElementState::Released,
            );
            if space {
                key(&mut input, &mut state, &mut app, KeyCode::Space, false);
            }
            let expected = Vec3::new(-100.0, 25.0, 0.0) * (18.0 / height);
            assert!(
                state.cam_target.abs_diff_eq(expected, 0.001),
                "{:?} != {expected:?}",
                state.cam_target
            );
        }
    }
}

#[test]
fn scene_navigation_dolly_paths_share_limits_but_do_not_snap_framed_views() {
    let (_stage, mut state, mut app, mut input) = editor();
    let pane = tree("scene_view", 360.0);
    state.scene_is_2d = false;
    state.focus_panel = FocusPanel::Scene;
    for (iso, near) in [(false, 0.5), (true, 0.5 / 0.45)] {
        state.scene_is_iso = iso;
        for (sign, limit) in [(1.0, near), (-1.0, 300.0)] {
            state.cam_distance = 12.0;
            input.cursor_px = [100.0, 100.0];
            input.handle_wheel(
                MouseScrollDelta::LineDelta(0.0, 1000.0 * sign),
                Some(&pane),
                &mut state,
                &mut app,
            );
            assert_eq!(state.cam_distance, limit);
            state.cam_distance = 12.0;
            input.modifiers = ModifiersState::ALT;
            button(
                &mut input,
                &mut state,
                &mut app,
                &pane,
                MouseButton::Right,
                ElementState::Pressed,
            );
            input.handle_cursor_moved(
                100.0 + 5000.0 * sign,
                100.0,
                Some(&pane),
                &mut state,
                &mut app,
            );
            button(
                &mut input,
                &mut state,
                &mut app,
                &pane,
                MouseButton::Right,
                ElementState::Released,
            );
            assert_eq!(state.cam_distance, limit);
            input.modifiers = ModifiersState::empty();
        }
    }

    // A large framed object can place the camera beyond the usual manual range.
    state.cam_distance = 900.0;
    input.cursor_px = [100.0, 100.0];
    input.handle_wheel(
        MouseScrollDelta::LineDelta(0.0, 1.0),
        Some(&pane),
        &mut state,
        &mut app,
    );
    assert!((300.0..900.0).contains(&state.cam_distance));
    let previous = state.cam_distance;
    input.modifiers = ModifiersState::ALT;
    button(
        &mut input,
        &mut state,
        &mut app,
        &pane,
        MouseButton::Right,
        ElementState::Pressed,
    );
    input.handle_cursor_moved(110.0, 100.0, Some(&pane), &mut state, &mut app);
    button(
        &mut input,
        &mut state,
        &mut app,
        &pane,
        MouseButton::Right,
        ElementState::Released,
    );
    assert!((300.0..previous).contains(&state.cam_distance));
}

#[test]
fn scene_navigation_rmb_wheel_stays_with_fly_and_suppresses_context() {
    let (_stage, mut state, mut app, mut input) = editor();
    state.scene_is_2d = false;
    let scene = tree("scene_view", 360.0);
    let other_dock = tree("TilePalette", 360.0);
    input.cursor_px = [100.0, 100.0];
    button(
        &mut input,
        &mut state,
        &mut app,
        &scene,
        MouseButton::Right,
        ElementState::Pressed,
    );
    let speed = input.fly_speed;
    input.handle_wheel(
        MouseScrollDelta::LineDelta(0.0, 1.0),
        Some(&other_dock),
        &mut state,
        &mut app,
    );
    assert!(input.fly_speed > speed);
    assert!(matches!(
        input.active_drag,
        Some(ActiveDrag::SceneRmbFly { moved: true, .. })
    ));
    button(
        &mut input,
        &mut state,
        &mut app,
        &scene,
        MouseButton::Right,
        ElementState::Released,
    );
    assert_eq!(state.open_menu, OpenMenu::None);

    // A horizontal-only event does not use the gesture or disable a normal right-click.
    button(
        &mut input,
        &mut state,
        &mut app,
        &scene,
        MouseButton::Right,
        ElementState::Pressed,
    );
    input.handle_wheel(
        MouseScrollDelta::LineDelta(1.0, 0.0),
        Some(&scene),
        &mut state,
        &mut app,
    );
    button(
        &mut input,
        &mut state,
        &mut app,
        &scene,
        MouseButton::Right,
        ElementState::Released,
    );
    assert_eq!(state.open_menu, OpenMenu::SceneContext);
}
