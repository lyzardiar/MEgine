use super::EditorCompositor;
use crate::controls::EditorInputController;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::state::EditorState;
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{CameraClearFlags, ExtractedScene, MeshRenderer};
use me_ui::{UiPainter, UiTree};
use winit::event::{ElementState, MouseButton};

#[test]
fn scene_grid_toolbar_renders_grid_behind_opaque_foreground() {
    let size = [768, 512];
    let [width, height] = size.map(|side| side as f32);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
    let mut compositor = EditorCompositor::new(gpu.clone(), target.format);

    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.set_camera_preset(Some(crate::scene_camera::SCENE_AXIS_VIEWS[1]), &mut app);
    state.scene_is_iso = true;
    state.cam_target = Vec3::ZERO;
    state.cam_distance = 8.0;
    state.show_grid = false;
    state.show_gizmos = false;
    app.world.spawn((
        MeshRenderer { base_color: [0.9, 0.05, 0.05, 1.0], shading_model: 2, ..Default::default() },
        LocalTransform { translation: [0.0, 2.0, 0.0], scale: [3.0, 1.0, 3.0], ..LocalTransform::IDENTITY },
        WorldTransform::IDENTITY,
    ));
    app.tick_edit_only();

    let mut tree = UiTree::new();
    let pane = crate::viewport_tabs::build_scene_pane(&mut tree, &mut app, &state, width, height);
    tree.set_root(pane);
    tree.compute_layout(width, height);
    let paint = UiPainter::collect(&tree);
    let slot = paint.viewports.iter().find(|slot| slot.view_id == 0).unwrap().rect;
    let [w, h] = [slot.width.round() as u32, slot.height.round() as u32];
    let mut foreground = crate::viewport_scene::build_viewport_scene(&app, &state, true, slot.width / slot.height);
    assert_eq!(foreground.draws.len(), 1);
    foreground.camera.clear_flags = CameraClearFlags::SolidColor;
    foreground.camera.clear_color = [0.025, 0.025, 0.025, 1.0];
    foreground.env.fog_enabled = false;
    foreground.env.bloom_enabled = false;
    foreground.env.ssao_enabled = false;
    foreground.pipeline.render_scale = 1.0;
    let mut empty = foreground.clone();
    empty.draws.clear();

    let mut capture = |app: &me_app::App, state: &EditorState, scene: &ExtractedScene| {
        compositor.render_frame(
            &[(0, scene, w, h)], crate::viewport_scene::overlay_cfg(app, state),
            false, &paint, &target.view, size,
        );
        target.readback_rgba8(&gpu).unwrap()
    };
    let (empty_off, foreground_off) = (capture(&app, &state, &empty), capture(&app, &state, &foreground));
    let button = find_named_rect(&tree, "ToggleGridBtn").unwrap();
    let [x, y] = [button.x + button.width * 0.5, button.y + button.height * 0.5];
    assert_eq!(hover_name(&tree, x, y), "ToggleGridBtn");
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
    for phase in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut state, &mut app, None);
    }
    assert!(state.show_grid);
    let (empty_on, foreground_on) = (capture(&app, &state, &empty), capture(&app, &state, &foreground));

    let [cx, cy] = [(slot.x + slot.width * 0.5) as usize, (slot.y + slot.height * 0.5) as usize];
    let pixel_delta = |a: &[u8], b: &[u8], x: usize, y: usize| {
        let offset = (y * size[0] as usize + x) * 4;
        (offset..offset + 3).map(|i| a[i].abs_diff(b[i])).max().unwrap()
    };
    let count_changes = |a: &[u8], b: &[u8], center_x: usize| {
        (cy - 12..cy + 12).map(|y| {
            (center_x - 24..center_x + 24).filter(|&x| pixel_delta(a, b, x, y) > 4).count()
        }).sum::<usize>()
    };
    assert!(count_changes(&empty_off, &empty_on, cx) > 24, "the grid must be visible without an occluder");
    assert!(pixel_delta(&empty_off, &foreground_off, cx, cy) > 30, "the cube must cover the grid sample");
    assert_eq!(count_changes(&foreground_off, &foreground_on, cx), 0, "the grid must not paint over the cube");
    let outside = cx + w as usize / 4;
    assert!(count_changes(&foreground_off, &foreground_on, outside) > 24, "the grid must stay visible outside the cube");
}
