use crate::{CanvasMaskAssets, CanvasPointerSample, CanvasRuntime, CanvasSprite, CanvasView, CanvasViewport,
    CanvasWheelDelta, CanvasWheelSample, MOUSE_POINTER_ID, PointerAction};
use me_base::{Mat4, Vec3, Vec4};
use me_ecs::{Entity, ParentEntity, SiblingIndex, World, WorldTransform};
use me_gpu::{BindlessTextureTable, GlyphAtlas, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedPrimitive,
    OrderedPrimitivePass, OrderedQuadRenderer, OrderedQuadSpace, QuadFilter, wgpu};
use me_platform::MouseButton::Left;
use me_render::{Camera3D, ExtractedCamera, ExtractedScene, FrameCamera};
use me_scene::{CanvasRenderMode, CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasCameraBinding,
    RuntimeCanvasEntityBinding, ScrollRect, UiButton, UiCanvas, UiImage, UiMask};
use me_ui::TextEngine;
use std::sync::Arc;

mod maskable;

const SIZE: [u32; 2] = [320, 180];
const ASPECT: f32 = SIZE[0] as f32 / SIZE[1] as f32;

fn rect(x: f32, y: f32, width: f32, height: f32) -> RectTransform {
    RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0],
        anchored_position: [x, -y], size_delta: [width, height], ..Default::default() }
}

fn white_button() -> UiButton {
    UiButton { hovered_color: [1.0; 4], pressed_color: [1.0; 4], focused_color: [1.0; 4], ..Default::default() }
}

struct Capture {
    gpu: Arc<GpuDevice>,
    textures: BindlessTextureTable,
    atlas: GlyphAtlas,
    text: TextEngine,
    renderer: OrderedQuadRenderer,
}

impl Capture {
    fn new() -> Self {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
        let textures = BindlessTextureTable::new(&gpu, 8);
        let renderer = OrderedQuadRenderer::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, &textures);
        let atlas = GlyphAtlas::new(&gpu, 256);
        Self { gpu, textures, atlas, text: TextEngine::new(), renderer }
    }

    fn frame(&mut self, runtime: &CanvasRuntime, world: &World, size: [u32; 2]) -> (Vec<OrderedPrimitive>, Vec<u8>) {
        let target = OffscreenCaptureTarget::new(&self.gpu, size[0], size[1]);
        let mut primitives = Vec::new();
        runtime.append_screen_primitives(world, &self.gpu, &mut self.atlas, &mut self.text, |_, _, _| None, &mut primitives, &mut Vec::new());
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.renderer.render_canvas_primitives(&self.gpu, &mut encoder, &mut self.textures, OrderedPrimitivePass {
            target: &target.view, space: OrderedQuadSpace::Screen(size), primitives: &primitives,
            glyph_atlas: Some(&self.atlas), clear: Some(wgpu::Color::BLACK),
        }, None, None);
        self.gpu.queue.submit([encoder.finish()]);
        (primitives, target.readback_rgba8(&self.gpu).unwrap())
    }
}

fn gray(rgba: &[u8], width: u32, [x, y]: [u32; 2], expected: u8) {
    let i = ((y * width + x) * 4) as usize;
    assert!(rgba[i..i + 3].iter().all(|&channel| channel.abs_diff(expected) <= 1), "pixel ({x},{y}) {:?}, expected {expected}", &rgba[i..i + 4]);
    assert_eq!(rgba[i + 3], 255);
}

fn root(world: &mut World, mode: CanvasRenderMode, camera: Option<FrameCamera>, transform: Mat4) -> Entity {
    let camera_binding = camera.and_then(|camera| camera.entity).map_or(RuntimeCanvasCameraBinding::Unassigned, RuntimeCanvasCameraBinding::bind);
    world.spawn((UiCanvas { render_mode: mode, camera_binding, world_pixels_per_unit: 2.0, plane_distance: 80.0, pixel_perfect: false, ..Default::default() },
        CanvasScaler { scale_mode: CanvasScaleMode::ScaleWithScreenSize, reference_resolution: SIZE.map(|v| v as f32), ..Default::default() },
        RectTransform { size_delta: SIZE.map(|v| v as f32), pivot: [0.0, 0.5], ..Default::default() },
        WorldTransform { matrix: transform.to_cols_array() })).id()
}

fn camera(world: &mut World, camera: ExtractedCamera) -> FrameCamera {
    let active_camera = Some(world.spawn(Camera3D::default()).id());
    ExtractedScene { camera, active_camera, ..Default::default() }.frame_camera(SIZE, 4096).unwrap()
}

#[test]
fn rect_mask_softness_four_levels_after_padding_and_image_intersection_in_all_modes() {
    use CanvasRenderMode::*;
    let mut capture = Capture::new();
    for mode in [ScreenSpaceOverlay, ScreenSpaceCamera, WorldSpace] {
        let mut world = World::new();
        let camera = camera(&mut world, ExtractedCamera::from_pose_ortho(Vec3::X * 160.0, Vec3::NEG_Z, Vec3::Y, 90.0, ASPECT));
        let transform = Mat4::from_scale_rotation_translation(Vec3::new(2.0, 2.0, 1.0), me_base::Quat::IDENTITY, Vec3::new(0.0, 0.0, -80.0));
        let root = root(&mut world, mode, Some(camera), transform);
        let outer = world.spawn((ParentEntity(root), rect(40.0, 32.0, 64.0, 48.0),
            RectMask2D { padding: [8.0, 0.0, -8.0, 0.0], ..Default::default() },
            UiImage { clip_children: true, color: [0.0; 4], raycast_target: false, ..Default::default() })).id();
        let mut parent = world.spawn((ParentEntity(outer), rect(8.0, 0.0, 56.0, 48.0),
            UiImage { clip_children: true, color: [0.0; 4], raycast_target: false, ..Default::default() })).id();
        let mut layers = vec![outer];
        for _ in 1..4 {
            parent = world.spawn((ParentEntity(parent), rect(0.0, 0.0, 56.0, 48.0), RectMask2D::default())).id();
            layers.push(parent);
        }
        let button = world.spawn((ParentEntity(parent), rect(-12.0, -12.0, 80.0, 72.0), UiImage::default(), white_button())).id();
        let mut runtime = CanvasRuntime::default();
        let viewport = |size: [u32; 2], dpi| CanvasViewport::from_target(size[0], size[1], dpi);
        let view = CanvasView::new(0, viewport(SIZE, 1.0), Some(camera));
        runtime.layout_frame(&mut world, view);
        let (zero_stream, zero) = capture.frame(&runtime, &world, SIZE);
        assert_eq!(matches!(zero_stream.last(), Some(OrderedPrimitive::Quad(_))), mode == ScreenSpaceOverlay);
        gray(&zero, SIZE[0], [47, 56], 0);
        gray(&zero, SIZE[0], [48, 56], 255);
        gray(&zero, SIZE[0], [104, 56], 0);
        for &layer in &layers { world.get_mut::<RectMask2D>(layer).unwrap().softness = [9, 0]; }
        runtime.layout_frame(&mut world, view);
        let frame = runtime.frame();
        let clips = frame.clips();
        let id = clips.soft_chain_id(frame.node(button).unwrap().clip_chain).unwrap();
        assert_eq!(clips.soft_chain(id).count(), 4);
        assert_eq!(clips.soft_chain(id).last().unwrap().0.min[0].round(), 48.0);
        assert_eq!(clips.soft_chain(id).last().unwrap().0.max[0].round(), 104.0);
        let (soft_stream, soft) = capture.frame(&runtime, &world, SIZE);
        assert!(matches!(soft_stream.last(), Some(OrderedPrimitive::Projected(_))));
        for (point, expected) in [([47, 56], 0), ([52, 56], 71), ([99, 56], 71), ([72, 56], 255), ([104, 56], 0)] {
            gray(&soft, SIZE[0], point, expected);
        }
        for &layer in &layers[1..] { world.get_mut::<RectMask2D>(layer).unwrap().softness = [0, 0]; }
        world.get_mut::<RectMask2D>(outer).unwrap().softness = [9, 9];
        runtime.layout_frame(&mut world, view);
        let (_, corner) = capture.frame(&runtime, &world, SIZE);
        for (point, expected) in [([52, 36], 137), ([72, 36], 188), ([72, 75], 188), ([72, 31], 0)] {
            gray(&corner, SIZE[0], point, expected);
        }
        if mode == ScreenSpaceOverlay {
            runtime.layout_frame(&mut world, viewport([640, 360], 2.0));
            let (_, scaled) = capture.frame(&runtime, &world, [640, 360]);
            gray(&scaled, 640, [104, 112], 183);
        }
        for layer in layers { world.get_mut::<RectMask2D>(layer).unwrap().softness = [0, 0]; }
        runtime.layout_frame(&mut world, view);
        let (_, restored) = capture.frame(&runtime, &world, SIZE);
        assert_eq!(zero.iter().zip(&restored).map(|(a, b)| a.abs_diff(*b)).max(), Some(0), "{mode:?}");
    }
}

#[test]
fn rect_mask_softness_rotated_mask_uses_canvas_aabb() {
    let mut world = World::new();
    let root = root(&mut world, CanvasRenderMode::ScreenSpaceOverlay, None, Mat4::IDENTITY);
    let outer = world.spawn((ParentEntity(root), rect(56.0, 32.0, 64.0, 48.0), RectMask2D { softness: [11, 0], ..Default::default() })).id();
    let inner = world.spawn((ParentEntity(outer), RectTransform { pivot: [0.5; 2], anchored_position: [16.0, -24.0],
        rotation_degrees: 0.6f32.asin().to_degrees(), ..rect(0.0, 0.0, 20.0, 10.0) }, RectMask2D { softness: [1, 0], ..Default::default() })).id();
    let button = world.spawn((ParentEntity(inner), rect(-20.0, -20.0, 60.0, 50.0), UiImage::default(), white_button())).id();
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0));
    let (_, rgba) = Capture::new().frame(&runtime, &world, SIZE);
    for (x, expected, hit) in [(60, 0, None), (61, 137, Some(button)), (72, 255, Some(button))] {
        gray(&rgba, SIZE[0], [x, 56], expected);
        assert_eq!(runtime.frame().hit_test_detail([x as f32 + 0.5, 56.5]).map(|hit| hit.entity), hit);
    }
}

#[test]
fn rect_mask_softness_orthographic_world_keeps_right_edge_half_open() {
    use me_app::{App, CorePlugin};
    use me_render::RenderPlugin;
    use me_scene::restore_scene_snapshot;
    use me_scene_importer::load_scene_ron;
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-rect-mask-softness/assets/scenes/world-x.mscene.ron");
    let ids = restore_scene_snapshot(&mut app.world, &load_scene_ron(&path).unwrap());
    app.tick(0.0);
    let (under, mask, child) = (ids[&3], ids[&4], ids[&5]);
    let viewport = CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0);
    let view = CanvasView::from_extracted(0, viewport, app.world.resource::<ExtractedScene>(), 4096);
    let mut runtime = CanvasRuntime::default();
    let sample = |x, action| CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, position: Some([x, 56.0]), action, time: 1 };
    for softness in [[0, 0], [9, 0]] {
        app.world.get_mut::<RectMask2D>(mask).unwrap().softness = softness;
        runtime.begin_play(&mut app.world);
        runtime.layout_frame(&mut app.world, view);
        for (x, receiver) in [(39.99, under), (40.0, child), (104.0_f32.next_down(), child), (104.0, under), (104.0_f32.next_up(), under), (104.5, under)] {
            assert_eq!(runtime.frame().hit_test_detail([x, 56.0]).unwrap().entity, receiver, "{softness:?} at {x}");
            assert_eq!(runtime.route_pointer(&mut app.world, sample(x, PointerAction::Press(Left))).capture.unwrap().entity, receiver);
            assert_eq!(runtime.route_pointer(&mut app.world, sample(x, PointerAction::Release(Left))).click.unwrap().button, receiver);
        }
        assert_eq!(runtime.click_count(child), 2);
        assert_eq!(runtime.click_count(under), 4);
    }
    let x = 104.0_f32.next_down();
    assert_eq!(runtime.route_pointer(&mut app.world, sample(x, PointerAction::Press(Left))).capture.unwrap().entity, child);
    app.world.get_mut::<RectMask2D>(mask).unwrap().softness = [0, 0];
    runtime.layout_frame(&mut app.world, view);
    assert!(runtime.take_pointer_cancels().is_empty());
    assert_eq!(runtime.route_pointer(&mut app.world, sample(x, PointerAction::Release(Left))).click.unwrap().button, child);
}

#[test]
fn rect_mask_softness_world_perspective_uses_logical_distance_with_canvas_image_gradient() {
    use me_scene::UiImageLinearGradient;
    let mut world = World::new();
    let fov = 2.0 * ASPECT.recip().atan().to_degrees();
    let camera = camera(&mut world, ExtractedCamera::from_pose_perspective(Vec3::ZERO, Vec3::NEG_Z, Vec3::Y, fov, ASPECT, 0.1, 1000.0));
    let transform = Mat4::from_cols(Vec4::new(2.0, 0.0, -1.0, 0.0), 2.0 * Vec4::Y, Vec4::Z, Vec4::new(0.0, 0.0, -80.0, 1.0));
    let root = root(&mut world, CanvasRenderMode::WorldSpace, Some(camera), transform);
    let mask = world.spawn((ParentEntity(root), rect(0.0, 78.0, 40.0, 24.0), RectMask2D { softness: [8, 0], ..Default::default() })).id();
    let button = world.spawn((ParentEntity(mask), rect(-10.0, -8.0, 60.0, 40.0), UiImage::default(), white_button())).id();
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasView::new(0, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0), Some(camera)));
    let mut capture = Capture::new();
    let (_, rgba) = capture.frame(&runtime, &world, SIZE);
    for (x, expected, hit) in [(167, 184, Some(button)), (159, 0, None), (179, 255, Some(button))] {
        gray(&rgba, SIZE[0], [x, 89], expected);
        assert_eq!(runtime.frame().hit_test_detail([x as f32 + 0.5, 89.5]).map(|hit| hit.entity), hit);
    }
    world.get_mut::<UiImage>(button).unwrap().linear_gradient = Some(UiImageLinearGradient {
        start_color: [1.0, 1.0, 1.0, 0.0], end_color: [1.0; 4], ..Default::default()
    });
    let (_, rgba) = capture.frame(&runtime, &world, SIZE);
    for x in [167, 179, 188] {
        let dx = x as f32 + 0.5 - 160.0;
        let local_x = dx * 80.0 / (160.0 - dx * 0.5);
        let soft = (local_x / 8.0).clamp(0.0, 1.0);
        let linear = ((local_x + 10.0) / 60.0) * soft;
        let expected = ((1.055 * linear.powf(1.0 / 2.4) - 0.055) * 255.0).round() as u8;
        gray(&rgba, SIZE[0], [x, 89], expected);
    }
    gray(&rgba, SIZE[0], [159, 89], 0);
}

#[test]
fn rect_mask_softness_keeps_hard_hits_wheel_and_pointer_capture() {
    let mut world = World::new();
    let root = root(&mut world, CanvasRenderMode::ScreenSpaceOverlay, None, Mat4::IDENTITY);
    let scroll = world.spawn((ParentEntity(root), rect(40.0, 32.0, 64.0, 48.0), RectMask2D::default())).id();
    let content = world.spawn((ParentEntity(scroll), rect(0.0, 0.0, 64.0, 96.0))).id();
    let button = world.spawn((ParentEntity(content), rect(-10.0, 0.0, 84.0, 96.0), UiImage::default(), white_button())).id();
    world.entity_mut(scroll).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), ..Default::default() });
    let mut runtime = CanvasRuntime::default();
    let view = CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0);
    let point = [40.0, 56.0];
    let sample = |action| CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, position: Some(point), action, time: 1 };
    let mut baseline_scroll = None;
    for softness in [[0, 0], [9, 13]] {
        world.get_mut::<RectMask2D>(scroll).unwrap().softness = [0, 0];
        world.get_mut::<ScrollRect>(scroll).unwrap().normalized_position = [0.0, 1.0];
        world.entity_mut(content).insert(rect(0.0, 0.0, 64.0, 96.0));
        runtime.begin_play(&mut world);
        runtime.layout_frame(&mut world, view);
        assert_eq!(runtime.route_pointer(&mut world, sample(PointerAction::Press(Left))).capture.unwrap().entity, button);
        world.get_mut::<RectMask2D>(scroll).unwrap().softness = softness;
        runtime.layout_frame(&mut world, view);
        for (p, hit) in [(point, Some(button)), ([39.99, 56.0], None), ([104.0, 56.0], None), ([40.25, 56.0], Some(button))] {
            assert_eq!(runtime.frame().hit_test_detail(p).map(|hit| hit.entity), hit);
        }
        assert!(runtime.take_pointer_cancels().is_empty());
        assert_eq!(runtime.route_pointer(&mut world, sample(PointerAction::Release(Left))).click.unwrap().button, button);
        let before = runtime.frame().project_local(content, [0.0; 2]).unwrap();
        let before_clip = runtime.frame().node(scroll).unwrap().children_clip_chain;
        let wheel = runtime.route_wheel(&mut world, CanvasWheelSample { pointer_id: MOUSE_POINTER_ID, position: [44.5, 56.5],
            delta: CanvasWheelDelta::Lines([0.0, -1.0]), shift: false, time: 2 });
        assert!(wheel.consumed && wheel.layout_changed);
        let status = wheel.scroll.unwrap();
        assert_eq!(status.receiver.entity, scroll);
        assert_eq!(status.normalized_position[1], 0.5);
        let after = runtime.frame().project_local(content, [0.0; 2]).unwrap();
        assert_eq!(after[0], before[0]);
        assert!((after[1] - before[1] + 24.0).abs() < 1e-4);
        if let Some(baseline) = baseline_scroll { assert_eq!([before, after], baseline); } else { baseline_scroll = Some([before, after]); }
        assert_eq!(runtime.frame().node(scroll).unwrap().children_clip_chain, before_clip);
        assert_eq!(runtime.click_count(button), 1);
    }
}

#[test]
fn rect_mask_softness_visible_mask_and_children_keep_stencil_cutoff() {
    let mut capture = Capture::new();
    let mut world = World::new();
    let texture = capture.textures.upload_rgba8(&capture.gpu, 1, 2, &[255, 255, 255, 191, 255, 255, 255, 0], true);
    let sprite = CanvasSprite { texture, rect_px: [0, 0, 1, 2], texture_size: [1, 2], filter: QuadFilter::Nearest, ..Default::default() };
    let mut assets = CanvasMaskAssets::default();
    assets.insert_probe("mask", sprite, &[191, 0]);
    world.insert_resource(assets);
    let root = root(&mut world, CanvasRenderMode::ScreenSpaceOverlay, None, Mat4::IDENTITY);
    let rect_mask = world.spawn((ParentEntity(root), SiblingIndex(0), rect(40.0, 32.0, 64.0, 48.0), RectMask2D { softness: [9, 0], ..Default::default() })).id();
    let mask = world.spawn((ParentEntity(rect_mask), rect(0.0, 22.0, 64.0, 8.0),
        UiMask { alpha_cutoff: 0.5, show_mask_graphic: true, ..Default::default() },
        UiImage { sprite_path: "mask".into(), ..Default::default() })).id();
    let button = world.spawn((ParentEntity(mask), rect(-10.0, 2.0, 84.0, 12.0), UiImage::default(), white_button())).id();
    world.spawn((ParentEntity(root), SiblingIndex(1), rect(40.0, 64.0, 64.0, 8.0), UiImage::default()));
    let mut runtime = CanvasRuntime::default();
    let view = CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0);
    for show_mask_graphic in [true, false] {
        world.get_mut::<UiMask>(mask).unwrap().show_mask_graphic = show_mask_graphic;
        runtime.layout_frame(&mut world, view);
        let (_, rgba) = capture.frame(&runtime, &world, SIZE);
        gray(&rgba, SIZE[0], [44, 55], if show_mask_graphic { 165 } else { 0 });
        gray(&rgba, SIZE[0], [44, 56], if show_mask_graphic { 216 } else { 188 });
        gray(&rgba, SIZE[0], [44, 60], 0);
        gray(&rgba, SIZE[0], [44, 65], 255);
        assert_eq!(runtime.frame().hit_test_detail([44.5, 56.5]).unwrap().entity, button);
        assert!(runtime.frame().hit_test_detail([44.5, 60.5]).is_none());
    }
}
