use super::*;
use crate::game_input::{GameViewportMetrics, sync_game_view};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_scene::{CanvasScaleMode, CanvasScaler, UiCanvas};
use me_ui::UiRect;

fn setup() -> (App, EditorState) {
    let project =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/particles-3d");
    let mut app = crate::build_editor_shell_app(true);
    app.world.insert_resource(GameViewportMetrics {
        texture_limit: 2048,
        dpi_scale: 1.5,
    });
    let state = EditorState::for_project(project.clone(), project.join("assets"));
    (app, state)
}

fn run(id: &str, state: &mut EditorState, app: &mut App) {
    assert!(crate::control_actions::handle_unity_command(
        id, state, app, None
    ));
}

#[test]
fn game_fixed_resolution_custom_apply_cancel_and_device_limits() {
    let (mut app, mut state) = setup();
    let mut controller = crate::controls::EditorInputController::default();
    let mut press = |code, text, state: &mut EditorState, app: &mut App| {
        controller.route_key(
            EditorKeyInput {
                code,
                text,
                repeat: false,
                pressed: true,
            },
            state,
            app,
            None,
        );
    };
    run("GameSizePortrait", &mut state, &mut app);
    assert_eq!(state.game_aspect, GameAspect::Fixed([1080, 1920]));
    run("GameSizeCustom", &mut state, &mut app);
    let mut tree = UiTree::new();
    let root = tree.spawn("Window", WidgetKind::Panel, UiStyle::default());
    tree.set_root(root);
    crate::modal_windows::attach_active_modal(&mut tree, root, &app, &state, 800.0, 600.0);
    tree.compute_layout(800.0, 600.0);
    for id in ["GameSizeWidth", "GameSizeHeight"] {
        let line = crate::workspace::find_rect(&tree, &format!("{id}::input")).unwrap();
        assert!(line.width > 40.0 && line.height >= 20.0);
        assert_eq!(
            crate::controls_ctx::hover_name(&tree, line.x + 10.0, line.y + 6.0),
            id
        );
    }
    press(None, Some("2049"), &mut state, &mut app);
    press(Some(KeyCode::Enter), None, &mut state, &mut app);
    assert_eq!(state.active_modal, ActiveModal::GameResolution);
    assert!(state.game_resolution.error.unwrap().contains("GPU"));
    assert_eq!(fixed(&app.world), Some([1080, 1920]));
    press(Some(KeyCode::Escape), None, &mut state, &mut app);
    run("GameSizeCustom", &mut state, &mut app);
    press(None, Some("801"), &mut state, &mut app);
    press(Some(KeyCode::Tab), None, &mut state, &mut app);
    press(None, Some("451"), &mut state, &mut app);
    run("GameSizeApply", &mut state, &mut app);
    assert_eq!(state.active_modal, ActiveModal::None);
    assert_eq!(fixed(&app.world), Some([801, 451]));
    run("Aspect_16x9", &mut state, &mut app);
    assert_eq!(state.game_aspect, GameAspect::Ratio16x9);
    run("GameSizeCustom", &mut state, &mut app);
    assert_eq!(state.game_resolution.size(), Ok([801, 451]));
    run("GameSizeCancel", &mut state, &mut app);
    assert_eq!(fixed(&app.world), None);
    for size in [[0, 64], [63, 4096], [u32::MAX, u32::MAX], [4096, 4096]] {
        assert!(validate(size, u32::MAX).is_err());
    }
    assert!(validate([3840, 2160], 4096).is_ok());
    assert_eq!(parse_size("801x451", 4096), Ok([801, 451]));
    for bad in ["", "foo", "801x", "4096x4096", "64x64x64", "4294967296x64"] {
        assert!(parse_size(bad, 4096).is_err());
    }
}

#[test]
fn game_fixed_resolution_letterbox_canvas_and_pointer_share_target() {
    let (mut app, mut state) = setup();
    state.game_aspect = GameAspect::Fixed([640, 360]);
    app.world
        .resource_mut::<me_render::RenderPipelineAsset>()
        .render_scale = 2.0;
    let root = app
        .world
        .spawn((
            UiCanvas::default(),
            CanvasScaler {
                scale_mode: CanvasScaleMode::ConstantPixelSize,
                ..Default::default()
            },
        ))
        .id();
    for (width, height) in [(320.0, 360.0), (640.0, 600.0)] {
        let mut tree = UiTree::new();
        let pane =
            crate::viewport_tabs::build_game_pane(&mut tree, &mut app, &state, width, height);
        tree.set_root(pane);
        tree.compute_layout(width, height);
        let slot = crate::workspace::find_rect(&tree, "game_view").unwrap();
        assert_eq!([slot.width, slot.height], [width, width * 9.0 / 16.0]);
        let slot = crate::game_input::physical_game_slot(slot).unwrap();
        let (scene, view) = sync_game_view(&mut app, &state, slot);
        let (scene, w, h) = scene.unwrap();
        assert_eq!([w, h], [640, 360]);
        assert_eq!(scene.aspect, 640.0 / 360.0);
        assert_eq!(view.viewport.window_slot, slot);
        assert_eq!(view.viewport.dpi_scale, 1.0);
        assert_eq!(
            view.viewport
                .window_to_target([slot.x + slot.width * 0.5, slot.y + slot.height * 0.5]),
            Some([320.0, 180.0])
        );
        let bar = [slot.x + slot.width * 0.5, slot.y - 5.0];
        assert_eq!(view.viewport.window_to_target(bar), None);
        assert!(!crate::game_input::game_view_hit(&tree, bar));
        let frame = me_ui_bridge::layout_frame(&mut app.world, view);
        assert_eq!(frame.layout(root).unwrap().logical_size, [640.0, 360.0]);
    }
    state.game_aspect = GameAspect::Free;
    let slot = UiRect {
        width: 160.0,
        height: 90.0,
        ..Default::default()
    };
    let (_, view) = sync_game_view(&mut app, &state, slot);
    assert_eq!(view.viewport.target_size, [320, 180]);
    assert_eq!(view.viewport.dpi_scale, 1.5);
    assert!(!view.layout_in_target_pixels);
    state.game_aspect = GameAspect::Fixed([3000, 100]);
    assert!(sync_game_view(&mut app, &state, slot).0.is_none());
}

#[test]
fn game_fixed_resolution_captured_mouse_position_and_delta_use_output_pixels() {
    use me_ui::pointer::PointerAction;
    let (mut app, mut state) = setup();
    state.open_dock_panel("game_view", "Game", &["scene_view"]);
    state.game_aspect = GameAspect::Fixed([640, 360]);
    state.is_playing = true;
    let slot = UiRect {
        x: 40.0,
        y: 70.0,
        width: 320.0,
        height: 180.0,
    };
    let left = me_platform::MouseButton::Left;
    // Multiple native moves may still be queued when the first click acquires Game.
    for hover in [[45.0, 75.0], [60.0, 90.0]] {
        assert!(!state.queue_game_pointer(Some(slot), true, hover, PointerAction::Move));
    }
    assert!(state.queue_game_pointer(
        Some(slot),
        true,
        [200.0, 160.0],
        PointerAction::Press(left)
    ));
    state.flush_game_pointer(&mut app);
    assert_eq!(
        state.game_input.platform.cursor_position.to_array(),
        [320.0, 180.0]
    );
    assert_eq!(state.game_input.platform.cursor_delta.to_array(), [0.0, 0.0]);
    assert!(state.game_input.platform.is_mouse_down(left));
    assert!(state.queue_game_pointer(Some(slot), true, [205.0, 164.0], PointerAction::Move));
    state.flush_game_pointer(&mut app);
    assert_eq!(
        state.game_input.platform.cursor_delta.to_array(),
        [10.0, 8.0]
    );
    state.game_window_focus(&mut app, false);
    assert!(!state.game_capture_owned());
    assert!(!state.game_input.platform.is_mouse_down(left));
    state.game_window_focus(&mut app, true);
    assert!(state.queue_game_pointer(Some(slot), true, [80.0, 100.0], PointerAction::Press(left)));
    state.flush_game_pointer(&mut app);
    assert_eq!(state.game_input.platform.cursor_position.to_array(), [80.0, 60.0]);
    assert_eq!(state.game_input.platform.cursor_delta.to_array(), [0.0, 0.0]);
    assert!(state.game_input.platform.is_mouse_just_pressed(left));
    assert!(state.queue_game_pointer(Some(slot), true, [83.0, 106.0], PointerAction::Move));
    assert!(state.queue_game_pointer(Some(slot), true, [83.0, 106.0], PointerAction::Release(left)));
    state.flush_game_pointer(&mut app);
    assert_eq!(state.game_input.platform.cursor_delta.to_array(), [6.0, 12.0]);
    assert!(state.game_input.platform.is_mouse_just_released(left));
    run("Aspect_Free", &mut state, &mut app);
    assert!(!state.game_capture_owned());
}

#[test]
fn game_fixed_resolution_camera_stack_capture_reads_requested_pixels() {
    let (mut app, mut state) = setup();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 80, 64);
    let mut compositor = crate::compositor::EditorCompositor::new(gpu, target.format);
    let camera = me_render::Camera3D {
        projection: me_render::CameraProjection::Orthographic,
        ..Default::default()
    };
    app.world.spawn((
        camera,
        me_render::CameraStack2D::default(),
        me_ecs::SceneRecordId(1),
        me_ecs::LocalTransform::IDENTITY,
        me_ecs::WorldTransform::IDENTITY,
    ));
    state.game_aspect = GameAspect::Fixed([193, 127]);
    let slot = UiRect {
        x: 21.0,
        y: 10.0,
        width: 96.0,
        height: 63.0,
    };
    let image = compositor.capture_game(&mut app, &mut state, slot).unwrap();
    assert_eq!(image.dimensions(), (193, 127));
    assert!(
        compositor
            .capture_game(&mut app, &mut state, UiRect::default())
            .is_err()
    );
}

#[test]
fn game_fixed_resolution_stats_show_the_last_rendered_target() {
    let (mut app, mut state) = setup();
    state.game_show_stats = true;
    state.game_aspect = GameAspect::Fixed([801, 451]);
    for (size, expected) in [(None, "Unavailable"), (Some([640, 360]), "640×360 px")] {
        let stats = size.map(|_| me_render::Frame2dStats::default());
        app.world
            .insert_resource(crate::compositor::GameFrameStats(stats, size));
        let mut tree = UiTree::new();
        crate::viewport_tabs::build_game_pane(&mut tree, &mut app, &state, 800.0, 600.0);
        let node = tree
            .iter()
            .find(|(_, node)| node.name == "GameStats::target::value")
            .unwrap()
            .1;
        assert!(matches!(&node.kind, WidgetKind::Label { text, .. } if text == expected));
    }
}
