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

#[test]
fn scene_axis_views_build_exact_finite_signed_matrices() {
    let (_stage, mut state, mut app, _input) = editor();
    state.scene_is_2d = false;
    state.cam_distance = 32.0;
    // At this distance from the origin, adding a unit forward to the eye loses precision.
    state.cam_target = Vec3::new(32_000_000.0, -32_000_000.0, 32_000_000.0);
    for (axis, (back, up)) in SCENE_AXIS_VIEWS.into_iter().zip([
        (Vec3::X, Vec3::Y), (Vec3::Y, Vec3::NEG_Z), (Vec3::Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Y), (Vec3::NEG_Y, Vec3::Z), (Vec3::NEG_Z, Vec3::Y),
    ]) {
        state.set_camera_preset(Some(axis), &mut app);
        for iso in [false, true] {
            state.scene_is_iso = iso;
            let camera = state.build_scene_camera(0.6);
            assert_eq!(camera.position, state.cam_target + back * state.cam_distance, "{}", axis.label);
            assert!(camera.view.is_finite() && camera.proj.is_finite());
            assert_eq!(camera.view.transform_vector3(back), Vec3::Z);
            assert_eq!(camera.view.transform_vector3(up), Vec3::Y);
            assert_eq!(camera.view.transform_vector3(up.cross(back)), Vec3::X);
            assert_eq!(camera.view.transform_point3(state.cam_target), Vec3::new(0.0, 0.0, -32.0));
            let rotation = state.scene_camera_pose().1;
            assert!((rotation * Vec3::Z).abs_diff_eq(back, 1e-6));
            assert!((rotation * Vec3::Y).abs_diff_eq(up, 1e-6));
        }
    }
}

#[test]
fn scene_axis_views_hit_all_six_buttons_from_opposing_directions() {
    let (_stage, mut state, mut app, mut input) = editor();
    state.scene_is_2d = false;
    let old_target = state.cam_target;
    let old_distance = state.cam_distance;
    let old_selection = state.selected;
    for (width, height, iso) in [(900.0, 360.0, false), (320.0, 188.0, true)] {
        state.scene_is_iso = iso;
        for index in [0, 3, 1, 4, 2, 5] {
            let axis = SCENE_AXIS_VIEWS[index];
            let mut pane = UiTree::new();
            let root = crate::viewport_tabs::build_scene_pane(&mut pane, &mut app, &state, width, height);
            pane.set_root(root);
            pane.compute_layout(width, height);
            let rect = find_rect(&pane, axis.button).unwrap();
            input.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
            button(&mut input, &mut state, &mut app, &pane, MouseButton::Left, ElementState::Pressed);
            button(&mut input, &mut state, &mut app, &pane, MouseButton::Left, ElementState::Released);
            assert_eq!(state.scene_axis_view().unwrap().button, axis.button);
            assert_eq!(state.focus_panel, FocusPanel::Scene);
            assert_eq!(state.scene_is_iso, iso);
            assert_eq!((state.cam_target, state.cam_distance, state.selected), (old_target, old_distance, old_selection));
        }
        let mut pane = UiTree::new();
        let root = crate::viewport_tabs::build_scene_pane(&mut pane, &mut app, &state, width, height);
        pane.set_root(root);
        pane.compute_layout(width, height);
        let rect = find_rect(&pane, "CamPreset_Iso").unwrap();
        input.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        button(&mut input, &mut state, &mut app, &pane, MouseButton::Left, ElementState::Pressed);
        button(&mut input, &mut state, &mut app, &pane, MouseButton::Left, ElementState::Released);
        assert_eq!(state.scene_axis_view().unwrap().back, Vec3::NEG_Z);
        assert_eq!(state.scene_is_iso, !iso);
    }
}

#[test]
fn scene_axis_views_polar_drags_resume_orbit_and_fly() {
    let (_stage, mut state, mut app, mut input) = editor();
    state.scene_is_2d = false;
    let scene = tree("scene_view", 360.0);
    for axis in [SCENE_AXIS_VIEWS[1], SCENE_AXIS_VIEWS[4]] {
        state.set_camera_preset(Some(axis), &mut app);
        state.pan_scene([5.0, 10.0], 360.0);
        state.zoom_scene(0.04);
        assert_eq!(state.scene_axis_view().unwrap().button, axis.button);
        let pivot = state.cam_target;
        let distance = state.cam_distance;
        input.modifiers = ModifiersState::ALT;
        input.cursor_px = [100.0, 100.0];
        button(&mut input, &mut state, &mut app, &scene, MouseButton::Left, ElementState::Pressed);
        assert!(matches!(input.active_drag, Some(ActiveDrag::SceneAltOrbit)));
        input.handle_cursor_moved(100.0, 100.0, Some(&scene), &mut state, &mut app);
        assert_eq!(state.scene_axis_view().unwrap().button, axis.button);
        let dy = axis.back.y * -5.0;
        input.handle_cursor_moved(120.0, 100.0 + dy, Some(&scene), &mut state, &mut app);
        assert!(state.scene_axis_view().is_none());
        assert_eq!((state.cam_target, state.cam_distance), (pivot, distance));
        assert!((state.scene_camera_pose().0 - pivot).normalize().dot(axis.back) > 0.99);
        button(&mut input, &mut state, &mut app, &scene, MouseButton::Left, ElementState::Released);
        assert!(input.active_drag.is_none());

        state.set_camera_preset(Some(axis), &mut app);
        let eye = state.scene_camera_pose().0;
        input.modifiers = ModifiersState::empty();
        input.cursor_px = [100.0, 100.0];
        button(&mut input, &mut state, &mut app, &scene, MouseButton::Right, ElementState::Pressed);
        input.handle_cursor_moved(120.0, 100.0 + dy, Some(&scene), &mut state, &mut app);
        assert!(state.scene_axis_view().is_none());
        assert!(state.scene_camera_pose().0.abs_diff_eq(eye, 1e-5));
        assert!(state.build_scene_camera(0.6).view.is_finite());
        button(&mut input, &mut state, &mut app, &scene, MouseButton::Right, ElementState::Released);
        assert_eq!(state.open_menu, OpenMenu::None);
    }
}

#[test]
fn scene_navigation_rmb_three_pixels_starts_pan_or_fly_and_keeps_scene_focus() {
    let (_stage, mut state, mut app, mut input) = editor();
    let scene = tree("scene_view", 360.0);
    for two_d in [false, true] {
        state.scene_is_2d = two_d;
        for (dx, dy, drag) in [(2.0, 0.0, false), (2.0, 2.0, false), (3.0, 0.0, true), (0.0, -4.0, true)] {
            state.close_menus();
            state.focus_panel = FocusPanel::Project;
            let (eye, rotation) = state.scene_camera_pose();
            let start = state.cam_target;
            input.cursor_px = [100.0, 100.0];
            button(&mut input, &mut state, &mut app, &scene, MouseButton::Right, ElementState::Pressed);
            // Split motion so the threshold is crossed relative to the press, not the last event.
            for scale in [0.5, 1.0] {
                input.handle_cursor_moved(100.0 + scale * dx, 100.0 + scale * dy, Some(&scene), &mut state, &mut app);
            }
            if drag {
                if two_d {
                    assert_ne!(state.cam_target, start);
                    assert_eq!(state.scene_camera_pose().1, rotation);
                } else {
                    assert!(state.scene_camera_pose().0.abs_diff_eq(eye, 1e-5));
                    assert_ne!(state.scene_camera_pose().1, rotation);
                }
                // Returning to the press location must not resurrect the menu.
                input.handle_cursor_moved(100.0, 100.0, Some(&scene), &mut state, &mut app);
            } else {
                assert_eq!(state.scene_camera_pose(), (eye, rotation));
            }
            button(&mut input, &mut state, &mut app, &scene, MouseButton::Right, ElementState::Released);
            assert_eq!(state.open_menu, if drag { OpenMenu::None } else { OpenMenu::SceneContext });
            assert_eq!(state.focus_panel, if drag { FocusPanel::Scene } else { FocusPanel::Project });
        }
    }
}

#[test]
fn scene_navigation_rmb_reset_restores_perspective_and_respects_editor_fov() {
    let (_stage, mut state, mut app, mut input) = editor();
    let scene = tree("scene_view", 360.0);
    for two_d in [false, true] {
        if two_d {
            crate::control_actions::apply_slider_value("Slider_SceneFov", 0.5, &mut state, &mut app);
        }
        let expected_fov = if two_d { 65.0 } else { 55.0 };
        assert_eq!(state.scene_cam_fov, expected_fov);
        let camera = state.build_scene_camera(1.5);
        let pivot = state.cam_target;
        state.set_camera_preset(Some(SCENE_AXIS_VIEWS[1]), &mut app);
        state.cam_target = Vec3::splat(25.0);
        state.cam_distance = 180.0;
        state.scene_cam_fov = 92.0; // ORCA import temporarily aligns to the loaded camera.
        state.scene_is_iso = true;
        state.set_rect_tool(two_d);
        state.show_grid = false;
        state.snap_increment = 1.0;
        state.scene_dirty = true;
        state.focus_panel = FocusPanel::Project;
        input.cursor_px = [100.0, 100.0];
        for event in [ElementState::Pressed, ElementState::Released] {
            button(&mut input, &mut state, &mut app, &scene, MouseButton::Right, event);
        }
        assert_eq!(state.focus_panel, FocusPanel::Project);
        let popup = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut app, &state, 1600.0, 1000.0);
        let item = find_rect(&popup, "SceneCtx_ResetCam").unwrap();
        input.cursor_px = [item.x + item.width * 0.5, item.y + item.height * 0.5];
        for event in [ElementState::Pressed, ElementState::Released] {
            button(&mut input, &mut state, &mut app, &popup, MouseButton::Left, event);
        }
        assert_eq!(state.focus_panel, FocusPanel::Scene);
        assert_eq!(state.open_menu, OpenMenu::None);
        assert!(!state.scene_is_2d && !state.scene_is_iso && !state.rect_tool);
        assert_eq!(state.scene_cam_fov, expected_fov);
        assert_eq!(state.cam_target, pivot);
        let restored = state.build_scene_camera(1.5);
        assert_eq!(restored.view, camera.view);
        assert_eq!(restored.proj, camera.proj);
        assert!(state.scene_dirty && !state.show_grid);
        assert_eq!(state.snap_increment, 1.0);
    }
}


#[path = "navigation_tests/scene_tool_roundtrips.rs"]
mod scene_tool_roundtrips;
