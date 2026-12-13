use super::*;
use crate::control_actions::handle_unity_command;
use me_render::{DebugViewMode, ExtractedScene, GizmoMode};
use me_scene::TransactionLog;

fn click_toolbar(
    id: &str, state: &mut EditorState, app: &mut App, input: &mut EditorInputController,
) {
    let mut pane = UiTree::new();
    let root = crate::viewport_tabs::build_scene_pane(&mut pane, app, state, 1100.0, 700.0);
    pane.set_root(root);
    pane.compute_layout(1100.0, 700.0);
    let rect = find_rect(&pane, id).unwrap_or_else(|| panic!("missing {id}"));
    input.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(crate::controls_ctx::hover_name(&pane, input.cursor_px[0], input.cursor_px[1]), id);
    for phase in [ElementState::Pressed, ElementState::Released] {
        button(input, state, app, &pane, MouseButton::Left, phase);
    }
}

#[test]
fn scene_roundtrip_gizmo_keys_and_toolbar_both_leave_edit_joint() {
    let (_stage, mut state, mut app, mut input) = editor();
    let owner = app.world.spawn((LocalTransform::IDENTITY, me_physics::FixedJoint3D::default())).id();
    state.select_entity(Some(owner), &app);
    state.focus_panel = FocusPanel::Scene;
    let before = app.world.resource::<TransactionLog>().undo_len();
    for (id, code, mode) in [
        ("GizmoViewBtn", KeyCode::KeyQ, GizmoMode::View),
        ("GizmoMoveBtn", KeyCode::KeyW, GizmoMode::Translate),
        ("GizmoRotBtn", KeyCode::KeyE, GizmoMode::Rotate),
        ("GizmoScaleBtn", KeyCode::KeyR, GizmoMode::Scale),
    ] {
        for pointer in [true, false] {
            assert!(handle_unity_command("Btn_Fj3dEditTool", &mut state, &mut app, None));
            assert!(crate::inspector_components::physics_3d::joint_tool::tool_active(&state));
            if pointer {
                click_toolbar(id, &mut state, &mut app, &mut input);
            } else {
                for pressed in [true, false] { key(&mut input, &mut state, &mut app, code, pressed); }
            }
            assert_eq!(state.gizmo_mode, mode);
            assert!(!crate::inspector_components::physics_3d::joint_tool::tool_active(&state));
        }
    }
    assert_eq!(before, app.world.resource::<TransactionLog>().undo_len());
    assert_eq!(state.selected, Some(owner));
}

#[test]
fn scene_roundtrip_2d_button_and_camera_presets_release_tile_palette() {
    use me_ecs::{WorldTransform, tilemap::{Grid2D, Tilemap}};
    use crate::tile_palette::{self, TileTool};
    let (_stage, mut state, mut app, mut input) = editor();
    state.scene_is_2d = false;
    state.scene_is_iso = true;
    let grid = app.world.spawn((Grid2D::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let layer = app.world.spawn((Tilemap::default(), LocalTransform::IDENTITY, ParentEntity(grid))).id();
    app.tick_edit_only();
    tile_palette::open(&mut state);
    state.select_entity(Some(layer), &app);
    let before = app.world.resource::<TransactionLog>().undo_len();
    for exit in ["Scene2DBtn", "CamPreset_Iso", "CamPreset_X"] {
        let orbit = state.scene_camera_pose();
        let distance = state.cam_distance;
        let target = state.cam_target;
        click_toolbar("Scene2DBtn", &mut state, &mut app, &mut input);
        assert!(state.scene_is_2d);
        assert!(tile_palette::activate_tool(&mut state, &app, TileTool::Erase));
        assert!(state.tile_palette.active_tool().is_some());
        match exit {
            "Scene2DBtn" => click_toolbar(exit, &mut state, &mut app, &mut input),
            "CamPreset_Iso" => assert!(handle_unity_command(exit, &mut state, &mut app, None)),
            _ => state.set_camera_preset(Some(SCENE_AXIS_VIEWS[0]), &mut app),
        }
        assert!(!state.scene_is_2d && !state.rect_tool);
        assert!(state.tile_palette.active_tool().is_none() && state.tile_brush.mode().is_none());
        assert_eq!((state.cam_target, state.cam_distance), (target, distance));
        if exit != "CamPreset_X" { assert_eq!(state.scene_camera_pose(), orbit); }
        assert!(state.scene_is_iso);
    }
    assert_eq!(state.selected, Some(layer));
    assert_eq!(before, app.world.resource::<TransactionLog>().undo_len());
}

#[test]
fn scene_roundtrip_rmb_owns_six_directions_shift_and_key_repeat_through_release() {
    let (_stage, mut state, mut app, mut input) = editor();
    state.scene_is_2d = false;
    state.gizmo_mode = GizmoMode::Scale;
    state.cam_yaw = 0.74;
    state.cam_pitch = 1.46;
    let scene = tree("scene_view", 420.0);
    input.cursor_px = [160.0, 100.0];
    let (_, orientation) = state.scene_camera_pose();
    for (code, direction) in [
        (KeyCode::KeyW, orientation * Vec3::NEG_Z), (KeyCode::KeyS, orientation * Vec3::Z),
        (KeyCode::KeyA, orientation * Vec3::NEG_X), (KeyCode::KeyD, orientation * Vec3::X),
        (KeyCode::KeyE, Vec3::Y), (KeyCode::KeyQ, Vec3::NEG_Y),
    ] {
        button(&mut input, &mut state, &mut app, &scene, MouseButton::Right, ElementState::Pressed);
        key(&mut input, &mut state, &mut app, code, true);
        for phase in [ElementState::Pressed, ElementState::Released] {
            button(&mut input, &mut state, &mut app, &scene, MouseButton::Left, phase);
        }
        let dt = 0.0625;
        for (modifiers, factor) in [(ModifiersState::empty(), 1.0), (ModifiersState::SHIFT, 3.0)] {
            input.modifiers = modifiers;
            let at = state.cam_target;
            input.apply_camera_fly(&mut state, &mut app, dt);
            let expected = direction * (input.fly_speed * dt * factor);
            assert!((state.cam_target - at).abs_diff_eq(expected, 1e-5), "{code:?} {modifiers:?}");
        }
        input.modifiers = ModifiersState::empty();
        button(&mut input, &mut state, &mut app, &scene, MouseButton::Right, ElementState::Released);
        input.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: true, text: None }, &mut state, &mut app, None);
        assert_eq!(state.open_menu, OpenMenu::None);
        assert_eq!(state.gizmo_mode, GizmoMode::Scale);
        key(&mut input, &mut state, &mut app, code, false);
        assert!(input.fly_keys.is_empty() && input.active_drag.is_none());
    }
    key(&mut input, &mut state, &mut app, KeyCode::KeyW, true);
    assert_eq!(state.gizmo_mode, GizmoMode::Translate);
}

#[test]
fn scene_roundtrip_shading_shortcuts_require_scene_focus_and_plain_digit() {
    let (_stage, mut state, mut app, mut input) = editor();
    for (code, mode) in [
        (KeyCode::Digit2, DebugViewMode::Normal), (KeyCode::Digit3, DebugViewMode::Albedo),
        (KeyCode::Digit1, DebugViewMode::Lit),
    ] {
        let original = app.world.resource::<ExtractedScene>().debug_mode;
        assert_ne!(original, mode);
        for (panel, mods) in [
            (FocusPanel::Inspector, ModifiersState::empty()),
            (FocusPanel::Hierarchy, ModifiersState::empty()),
            (FocusPanel::Scene, ModifiersState::SHIFT),
            (FocusPanel::Scene, ModifiersState::ALT),
        ] {
            state.focus_panel = panel;
            input.modifiers = mods;
            for pressed in [true, false] { key(&mut input, &mut state, &mut app, code, pressed); }
            assert_eq!(app.world.resource::<ExtractedScene>().debug_mode, original);
        }
        state.focus_panel = FocusPanel::Scene;
        input.modifiers = ModifiersState::empty();
        for pressed in [true, false] { key(&mut input, &mut state, &mut app, code, pressed); }
        assert_eq!(app.world.resource::<ExtractedScene>().debug_mode, mode);
    }
}

#[test]
fn scene_roundtrip_xy_grid_tracks_pan_zoom_and_toolbar_visibility() {
    use me_ui::UiRect;
    let (_stage, mut state, mut app, mut input) = editor();
    state.scene_is_2d = true;
    state.show_grid = false;
    click_toolbar("ToggleGridBtn", &mut state, &mut app, &mut input);
    for (width, height) in [(1200_u32, 150_u32), (96, 720)] {
        let (w, h) = (width as f32, height as f32);
        let rect = UiRect { x: 13.0, y: 27.0, width: w, height: h };
        state.cam_target = Vec3::ZERO;
        state.cam_distance = 8.0;
        state.pan_scene([12.0, -15.0], h);
        state.zoom_scene(-0.2);
        let mut prim = Vec::new();
        crate::rect_tool::append_scene_grid(&app, &state, rect, [width, height], &mut prim);
        let scene = crate::build_viewport_scene(&app, &state, true, w / h);
        let camera = scene.frame_camera([width, height], 4096).unwrap();
        let clip = camera.view_proj * Vec3::ZERO.extend(1.0);
        let x = ((1.0 + clip.x / clip.w) * w * 0.5).round();
        let y = ((1.0 - clip.y / clip.w) * h * 0.5).round();
        let boxes: Vec<_> = prim.iter().filter_map(|p| match p {
            me_gpu::OrderedPrimitive::Quad(quad) => quad.canvas_coverage_bounds(),
            _ => None,
        }).collect();
        assert!(boxes.contains(&[x, 0.0, x + 1.0, h]));
        assert!(boxes.contains(&[0.0, y, w, y + 1.0]));
    }
    click_toolbar("ToggleGridBtn", &mut state, &mut app, &mut input);
    let mut prim = Vec::new();
    crate::rect_tool::append_scene_grid(&app, &state, UiRect { x: 0.0, y: 0.0, width: 800.0, height: 600.0 }, [800, 600], &mut prim);
    assert!(prim.is_empty());
}

#[test]
fn scene_roundtrip_shading_keys_render_distinct_surface_pixels() {
    use me_ecs::WorldTransform;
    use me_gpu::{GpuDevice, GpuDeviceConfig};
    use me_render::{CameraClearFlags, MeshRenderer, SceneRenderer};

    let (_stage, mut state, _, mut input) = editor();
    let mut app = crate::build_editor_shell_app(true);
    state.scene_is_2d = false;
    state.scene_is_iso = false;
    state.cam_yaw = 0.0;
    state.cam_pitch = 0.0;
    state.cam_distance = 3.0;
    state.cam_target = Vec3::ZERO;
    state.focus_panel = FocusPanel::Scene;
    let mesh = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, MeshRenderer {
        base_color: [0.8, 0.03, 0.02, 1.0], emissive: [0.0, 4.0, 0.0],
        metallic: 0.0, ..Default::default()
    })).id();
    app.tick_edit_only();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("offscreen adapter");
    let mut renderer = SceneRenderer::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut render = |code, expected| {
        for pressed in [true, false] { key(&mut input, &mut state, &mut app, code, pressed); }
        let mut scene = crate::build_viewport_scene(&app, &state, true, 1.0);
        assert_eq!(scene.debug_mode, expected);
        assert!(scene.draws.iter().any(|d| d.entity == mesh));
        scene.camera.clear_flags = CameraClearFlags::SolidColor;
        scene.camera.clear_color = [0.0, 0.0, 0.0, 1.0];
        scene.env.fog_enabled = false;
        scene.env.bloom_enabled = false;
        scene.env.ssao_enabled = false;
        scene.pipeline.render_scale = 1.0;
        let (pixels, _) = renderer.render_headless_capture(&scene, 64, 64).unwrap();
        let center = (32 * 64 + 32) * 4;
        [pixels[center], pixels[center + 1], pixels[center + 2]]
    };
    let albedo = render(KeyCode::Digit3, DebugViewMode::Albedo);
    let normal = render(KeyCode::Digit2, DebugViewMode::Normal);
    let shaded = render(KeyCode::Digit1, DebugViewMode::Lit);
    assert!(albedo[0] > albedo[1] && albedo[0] > albedo[2], "{albedo:?}");
    assert!(normal[2] > normal[0] && normal[2] > normal[1], "{normal:?}");
    assert!(shaded[1] > shaded[0] && shaded[1] > shaded[2], "{shaded:?}");
    assert_eq!(render(KeyCode::Digit3, DebugViewMode::Albedo), albedo);
}
