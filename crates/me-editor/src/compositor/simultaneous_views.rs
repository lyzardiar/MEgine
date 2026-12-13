use super::EditorCompositor;
use crate::controls::EditorInputController;
use crate::state::{EditorLayout, EditorState, GameAspect, PreviewMode};
use crate::viewport_scene::{collect_active_views, overlay_cfg};
use me_app::App;
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, MeshRenderer, RenderPipelineAsset};
use me_ui::{PaintOutput, UiRect, UiTree};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};

fn fixture() -> (App, EditorState) {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    state.apply_layout(EditorLayout::TwoByThree);
    state.game_aspect = GameAspect::Free;
    state.game_show_gizmos = false;
    state.game_show_stats = false;
    state.show_grid = false;
    state.show_gizmos = false;
    state.cam_target = Vec3::ZERO;
    state.cam_distance = 4.0;
    state.tools.bloom_enabled = false;
    state.tools.fog_enabled = false;
    state.tools.ssao_enabled = false;
    app.world.insert_resource(RenderPipelineAsset { render_scale: 1.25, ..Default::default() });
    app.world.spawn((
        Camera3D {
            active: true,
            projection: CameraProjection::Perspective,
            clear_flags: CameraClearFlags::SolidColor,
            clear_color: [0.01, 0.02, 0.15, 1.0],
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(0.0, 0.0, 3.0)),
        WorldTransform::IDENTITY,
    ));
    let model = app.world.spawn((
        MeshRenderer { mesh_id: 0, base_color: [0.95, 0.01, 0.01, 1.0], shading_model: 2, ..Default::default() },
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    )).id();
    app.tick_edit_only();
    state.select_entity(Some(model), &app);
    state.show_material_preview = true;
    state.preview_mode = PreviewMode::Mesh;
    (app, state)
}

#[test]
fn shallow_preview_projects_to_visible_drawer_not_minimum_texture_height() {
    let (mut app, state) = fixture();
    let mut paint = PaintOutput::default();
    paint.viewports.push(me_ui::paint::ViewportSlotRect {
        view_id: 1, rect: UiRect { width: 192.2, height: 31.8, ..Default::default() },
    });
    let (preview, w, h) = collect_active_views(&mut app, &state, &paint).1.unwrap();
    assert_eq!([w, h], [192, 64]);
    assert_eq!(preview.draws.len(), 1);
    let projection = preview.camera.proj;
    assert!((projection.y_axis.y / projection.x_axis.x - 6.0).abs() < 1e-4);
}

struct Frame {
    tree: UiTree,
    slots: [UiRect; 3],
    pixels: [Vec<u8>; 3],
}

fn capture(compositor: &mut EditorCompositor, app: &mut App, state: &mut EditorState, target: &OffscreenCaptureTarget) -> Frame {
    let size = [target.width, target.height];
    let tree = crate::workspace::layout_published_workspace(app, state, size[0] as f32, size[1] as f32);
    let paint = compositor.collect_ui_paint(&tree);
    let slots = [0, 1, 2].map(|id| {
        let mut matches = paint.viewports.iter().filter(|v| v.view_id == id);
        let r = matches.next().unwrap_or_else(|| panic!("missing view {id} at {size:?}")).rect;
        assert!(matches.next().is_none());
        assert!(r.width > 16.0 && r.height > 16.0 && r.x >= 0.0 && r.y >= 0.0, "{id}: {r:?}");
        assert!((r.x + r.width).round() <= size[0] as f32 && (r.y + r.height).round() <= size[1] as f32);
        r
    });
    let [scene, preview, game] = slots;
    assert!(scene.y + scene.height <= game.y + 0.5);
    assert!(preview.x >= (scene.x + scene.width).max(game.x + game.width) - 0.5);
    let (s, p, g) = compositor.prepare_views(app, state, &paint);
    let views = [s.unwrap(), p.unwrap(), g.unwrap()];
    assert!(views[2].0.active_camera.is_some());
    let packets = [0, 1, 2].map(|i| {
        let (view, w, h) = &views[i];
        assert_eq!(view.draws.len(), 1, "view {i}");
        let dims = [slots[i].width, slots[i].height].map(|side| {
            if i == 1 { side.round().max(64.0) as u32 }
            else { (side.round().max(64.0) * 1.25).round() as u32 }
        });
        assert_eq!([*w, *h], dims, "packet {i} at {size:?}");
        (i as u32, view, *w, *h)
    });
    compositor.render_frame(&packets, overlay_cfg(app, state), false, &paint, &target.view, size)
        .expect("Game must submit in the same frame");
    for (id, _, w, h) in packets {
        let rt = compositor.viewports.iter().find(|rt| rt.view_id == id).unwrap();
        assert_eq!([rt.width, rt.height], [w, h], "target {id} at {size:?}");
    }
    let rgba = target.readback_rgba8(&compositor.gpu).unwrap();
    let pixels = slots.map(|r| {
        let [x, y, w, h] = [r.x, r.y, r.width, r.height].map(|v| v.round() as usize);
        let mut crop = Vec::with_capacity(w * h * 4);
        for row in y..y + h {
            let offset = (row * size[0] as usize + x) * 4;
            crop.extend_from_slice(&rgba[offset..offset + w * 4]);
        }
        crop
    });
    Frame { tree, slots, pixels }
}

#[test]
fn two_by_three_gpu_scene_pan_and_preview_zoom_leave_game_pixels_unchanged() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut compositor = EditorCompositor::new(gpu.clone(), me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    let (mut app, mut state) = fixture();
    let mut input = EditorInputController::default();
    let center = |r: UiRect| [r.x + r.width * 0.5, r.y + r.height * 0.5];
    for [width, height] in [[1440, 900], [880, 640]] {
        state.cam_target = Vec3::ZERO;
        state.preview_zoom = 1.0;
        let target = OffscreenCaptureTarget::new(&gpu, width, height);
        let before = capture(&mut compositor, &mut app, &mut state, &target);
        let game = &before.pixels[2];
        let red = game.chunks_exact(4).filter(|p| p[0] > p[2].saturating_add(32)).count();
        assert!(red > 64 && red < game.len() / 8, "Game must show both cube and background: {red}");
        let [x, y] = center(before.slots[0]);
        input.handle_cursor_moved(x, y, Some(&before.tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Middle, ElementState::Pressed, &before.tree, &mut state, &mut app, None);
        input.handle_cursor_moved(x + 32.0, y + 12.0, Some(&before.tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Middle, ElementState::Released, &before.tree, &mut state, &mut app, None);
        assert_ne!(state.cam_target, Vec3::ZERO);
        let panned = capture(&mut compositor, &mut app, &mut state, &target);
        assert!(before.pixels[0] != panned.pixels[0]);
        assert!(before.pixels[1] == panned.pixels[1]);
        assert!(game == &panned.pixels[2], "Scene pan changed Game at {width}");
        let [x, y] = center(panned.slots[1]);
        input.handle_cursor_moved(x, y, Some(&panned.tree), &mut state, &mut app);
        input.handle_wheel(MouseScrollDelta::LineDelta(0.0, 2.0), Some(&panned.tree), &mut state, &mut app);
        assert!((state.preview_zoom - 0.8).abs() < 1e-5);
        let zoomed = capture(&mut compositor, &mut app, &mut state, &target);
        assert!(panned.pixels[1] != zoomed.pixels[1]);
        assert!(game == &zoomed.pixels[2], "Preview zoom changed Game at {width}");
    }
}
