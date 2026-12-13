use super::{build_viewport_scene, overlay_cfg};
use crate::compositor::EditorCompositor;
use crate::controls::EditorInputController;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::state::EditorState;
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{
    Camera3D, CameraClearFlags, CameraProjection, DirectionalLight, GizmoMode, PointLight,
    SpotLight,
};
use me_ui::{PaintOutput, UiRect, UiTree, paint::ViewportSlotRect};
use std::f32::consts::FRAC_PI_2;
use winit::event::{ElementState, MouseButton};

const SIDE: u32 = 320;
const SIZE: [u32; 2] = [SIDE * 2, SIDE];
const BACKGROUND: [f32; 4] = [0.025, 0.025, 0.025, 1.0];

fn toggle_game_gizmos(app: &mut App, state: &mut EditorState) {
    let mut tree = UiTree::new();
    let root = crate::viewport_tabs::build_game_pane(&mut tree, app, state, 800.0, 400.0);
    tree.set_root(root);
    tree.compute_layout(800.0, 400.0);
    let button = find_named_rect(&tree, "GameGizmosBtn").unwrap();
    let [x, y] = [
        button.x + button.width / 2.0,
        button.y + button.height / 2.0,
    ];
    assert_eq!(hover_name(&tree, x, y), "GameGizmosBtn");
    let before = state.game_show_gizmos;
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(x, y, Some(&tree), state, app);
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, &tree, state, app, None);
    }
    assert_ne!(state.game_show_gizmos, before);
}

fn rotate(app: &mut App, entity: Entity) {
    app.world
        .get_mut::<LocalTransform>(entity)
        .unwrap()
        .rotation = Quat::from_rotation_x(-FRAC_PI_2).to_array();
    app.tick_edit_only();
}

// The slot index is 0 for Scene and 1 for Game. Inset to exclude blit corners.
fn changed(frame: &[u8], baseline: &[u8], slot: u32, rows: std::ops::Range<u32>) -> usize {
    let mut count = 0;
    for y in rows {
        for x in 4..SIDE - 4 {
            let i = ((y * SIZE[0] + slot * SIDE + x) * 4) as usize;
            count += usize::from(frame[i..i + 3] != baseline[i..i + 3]);
        }
    }
    count
}

fn viewport_changes(frame: &[u8], baseline: &[u8], slot: u32) -> usize {
    changed(frame, baseline, slot, 4..SIDE - 4)
}

fn points_along_y(frame: &[u8], neutral: &[u8], slot: u32, upward: bool) {
    let upper = changed(frame, neutral, slot, 4..SIDE / 2 - 12);
    let lower = changed(frame, neutral, slot, SIDE / 2 + 12..SIDE - 4);
    let (forward, backward) = if upward {
        (upper, lower)
    } else {
        (lower, upper)
    };
    assert!(
        forward > 16,
        "light guide did not reach its expected half (slot {slot}, up {upward}, upper {upper}, lower {lower})"
    );
    assert_eq!(
        backward, 0,
        "old light guide remained in the opposite half (slot {slot}, up {upward})"
    );
}

#[test]
fn light_guides_scene_and_game_pixels_follow_selection_rotation_and_visibility() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = false;
    state.scene_is_iso = true;
    state.cam_yaw = 0.0;
    state.cam_pitch = 0.0;
    state.cam_target = Vec3::ZERO;
    state.cam_distance = 10.0;
    state.set_rect_tool(false);
    state.show_gizmos = true;
    state.show_grid = false;
    state.game_show_gizmos = false;
    state.gizmo_mode = GizmoMode::View;
    state.tools.fog_enabled = false;
    state.tools.bloom_enabled = false;
    state.tools.ssao_enabled = false;

    let camera = app
        .world
        .spawn((
            LocalTransform::from_translation(Vec3::new(0.0, 0.0, 10.0)),
            WorldTransform::IDENTITY,
            Camera3D {
                projection: CameraProjection::Orthographic,
                orthographic_size: 4.5,
                clear_flags: CameraClearFlags::SolidColor,
                clear_color: BACKGROUND,
                ..Default::default()
            },
        ))
        .id();
    let transform = |x| {
        LocalTransform::from_trs(
            Vec3::new(x, 0.0, 0.0),
            Quat::from_rotation_x(FRAC_PI_2),
            Vec3::ONE,
        )
    };
    let point = app
        .world
        .spawn((
            transform(-2.5),
            WorldTransform::IDENTITY,
            PointLight {
                range: 0.9,
                ..Default::default()
            },
        ))
        .id();
    let directional = app
        .world
        .spawn((
            transform(0.0),
            WorldTransform::IDENTITY,
            DirectionalLight {
                cast_shadows: false,
                ..Default::default()
            },
        ))
        .id();
    let spot = app
        .world
        .spawn((
            transform(2.5),
            WorldTransform::IDENTITY,
            SpotLight {
                range: 1.8,
                cast_shadows: false,
                ..Default::default()
            },
        ))
        .id();
    app.tick_edit_only();

    let gpu = GpuDevice::new_headless(GpuDeviceConfig {
        enable_validation: true,
        ..Default::default()
    })
    .unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let mut compositor = EditorCompositor::new(gpu.clone(), target.format);
    let paint = PaintOutput {
        viewports: [(0, 0.0), (2, SIDE as f32)]
            .map(|(view_id, x)| ViewportSlotRect {
                view_id,
                rect: UiRect {
                    x,
                    y: 0.0,
                    width: SIDE as f32,
                    height: SIDE as f32,
                },
            })
            .to_vec(),
        ..Default::default()
    };
    // Use the real compositor for both views. The Game export capture omits editor overlays.
    let mut capture = |app: &App, state: &mut EditorState| {
        let mut scene = build_viewport_scene(app, state, true, 1.0);
        scene.camera.clear_flags = CameraClearFlags::SolidColor;
        scene.camera.clear_color = BACKGROUND;
        let game = build_viewport_scene(app, state, false, 1.0);
        assert_eq!(game.active_camera, Some(camera));
        compositor.render_frame_with_debugger(
            &[(0, &scene, SIDE, SIDE), (2, &game, SIDE, SIDE)],
            overlay_cfg(app, state),
            state,
            &paint,
            &target.view,
            SIZE,
        );
        target.readback_rgba8(&gpu).unwrap()
    };

    let neutral = capture(&app, &mut state);
    state.select_entity(Some(point), &app);
    let point_off = capture(&app, &mut state);
    assert!(viewport_changes(&point_off, &neutral, 0) > 60);
    assert_eq!(viewport_changes(&point_off, &neutral, 1), 0);
    toggle_game_gizmos(&mut app, &mut state);
    let point_on = capture(&app, &mut state);
    assert_eq!(viewport_changes(&point_on, &point_off, 0), 0);
    assert!(viewport_changes(&point_on, &neutral, 1) > 60);
    rotate(&mut app, point);
    let point_rotated = capture(&app, &mut state);
    assert_eq!(viewport_changes(&point_rotated, &point_on, 0), 0);
    assert_eq!(viewport_changes(&point_rotated, &point_on, 1), 0);

    state.select_entity(Some(directional), &app);
    let rays_up = capture(&app, &mut state);
    for slot in [0, 1] {
        points_along_y(&rays_up, &neutral, slot, true);
    }
    rotate(&mut app, directional);
    let rays_down = capture(&app, &mut state);
    for slot in [0, 1] {
        points_along_y(&rays_down, &neutral, slot, false);
    }
    toggle_game_gizmos(&mut app, &mut state);
    let rays_off = capture(&app, &mut state);
    assert_eq!(viewport_changes(&rays_off, &rays_down, 0), 0);
    assert_eq!(viewport_changes(&rays_off, &neutral, 1), 0);

    state.select_entity(Some(spot), &app);
    let cone_up = capture(&app, &mut state);
    points_along_y(&cone_up, &neutral, 0, true);
    assert_eq!(viewport_changes(&cone_up, &neutral, 1), 0);
    toggle_game_gizmos(&mut app, &mut state);
    rotate(&mut app, spot);
    let cone_down = capture(&app, &mut state);
    points_along_y(&cone_down, &neutral, 0, false);
    assert_eq!(viewport_changes(&cone_down, &neutral, 1), 0);

    // The Scene color target is rendered again before the next extraction.
    // Disabling the component must immediately withdraw the selected outline.
    app.world.get_mut::<SpotLight>(spot).unwrap().enabled = false;
    let disabled = capture(&app, &mut state);
    assert_eq!(viewport_changes(&disabled, &neutral, 0), 0);
    assert_eq!(viewport_changes(&disabled, &neutral, 1), 0);

    state.select_entity(Some(point), &app);
    let reselected = capture(&app, &mut state);
    assert_eq!(viewport_changes(&reselected, &point_on, 0), 0);
    assert_eq!(viewport_changes(&reselected, &point_on, 1), 0);
    state.select_entity(None, &app);
    let cleared = capture(&app, &mut state);
    for slot in [0, 1] {
        assert_eq!(viewport_changes(&cleared, &neutral, slot), 0);
    }
}
