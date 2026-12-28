use crate::{CanvasCancelReason, CanvasIssue, CanvasPointerEvent, CanvasPointerSample, CanvasPrimitive, CanvasRuntime, CanvasView, CanvasViewport, PointerAction, layout_frame};
use bevy_ecs::prelude::*;
use me_app::{App, CorePlugin};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, WorldTransform};
use me_gpu::{GlyphAtlas, GpuDevice, GpuDeviceConfig, OrderedPrimitive, wgpu};
use me_platform::MouseButton::Left;
use me_render::{Camera3D, CameraProjection, CanvasDraw, ExtractedScene, PixelPerfectCamera2D, RenderPlugin, SceneRenderer};
use me_render::{FrameDebugCaptureInput, FrameDebugTarget};
use me_scene::{CanvasRenderMode, CanvasScaleMode, CanvasScaler, RectTransform, RuntimeCanvasCameraBinding, UiButton, UiCanvas, UiImage, UiText, restore_scene_snapshot};
use me_scene_importer::load_scene_ron;
use me_ui::{TextEngine, UiRect};
use std::{collections::HashMap, path::Path};

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const YELLOW: [u8; 3] = [255, 255, 0];
const CYAN: [u8; 3] = [0, 255, 255];
const MAGENTA: [u8; 3] = [255, 0, 255];

fn fixture() -> (App, HashMap<u64, Entity>) {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/canvas-render-modes/scenes/Main.mscene.ron");
    let scene = load_scene_ron(&path).unwrap();
    let entities = restore_scene_snapshot(&mut app.world, &scene);
    app.tick(0.0);
    (app, entities)
}

fn view(app: &App, width: u32, height: u32) -> CanvasView {
    CanvasView::from_extracted(2, CanvasViewport::from_target(width, height, 1.0), app.world.resource::<ExtractedScene>(), 4096)
}

#[test]
fn runtime_display_aligns_sprites_camera_and_canvas_with_authoritative_fallback() {
    use me_base::{Quat, Vec2, Vec3};
    use me_ecs::transform::{RuntimeDisplayBody2D, RuntimeDisplayTransforms};
    use me_render::{AuthoritativeScene, CameraClearFlags, CameraFollow2D, CameraStack2D, CameraStackTarget2D, SpriteRenderer};

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin).insert_resource(AuthoritativeScene::default());
    let actor = app.world.spawn((LocalTransform::from_trs(Vec3::new(2.0, 1.0, 0.0), Quat::from_rotation_z(-170_f32.to_radians()), Vec3::ONE), WorldTransform::IDENTITY)).id();
    let child = app.world.spawn((SpriteRenderer::default(), ParentEntity(actor), LocalTransform::from_translation(Vec3::new(1.0, 0.0, 3.0)))).id();
    let independent = app.world.spawn((SpriteRenderer::default(), ParentEntity(actor), LocalTransform::from_translation(Vec3::Y))).id();
    let camera = app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 5.0, clear_flags: CameraClearFlags::SolidColor, ..Default::default() },
        LocalTransform::from_translation(Vec3::new(5.0, -1.0, 10.0)), WorldTransform::IDENTITY)).id();
    let roots = [CanvasRenderMode::WorldSpace, CanvasRenderMode::ScreenSpaceCamera, CanvasRenderMode::ScreenSpaceOverlay].map(|render_mode| {
        app.world.spawn((UiCanvas { render_mode, camera_binding: RuntimeCanvasCameraBinding::bind(camera), ..Default::default() }, RectTransform::default(),
            ParentEntity(actor), LocalTransform::from_translation(Vec3::X), WorldTransform::IDENTITY)).id()
    });
    app.tick_edit_only();
    let [world, camera_canvas, overlay] = roots;
    let previous = view(&app, 800, 600);
    let previous_layout = layout_frame(&mut app.world, previous);
    let bodies = HashMap::from([
        (actor, RuntimeDisplayBody2D { position: Vec2::new(1.0, 0.5), angle_delta: -10_f32.to_radians(), interpolating: true }),
        (independent, RuntimeDisplayBody2D { position: Vec2::new(2.0, 5.0), angle_delta: 170_f32.to_radians(), interpolating: true }),
    ]);
    let centers = HashMap::from([(camera, Vec2::new(4.0, -1.5))]);
    let display = RuntimeDisplayTransforms::sample(&mut app.world, 0.5, &bodies, &centers);
    app.insert_resource(display);
    let late = app.world.spawn((SpriteRenderer::default(), LocalTransform::from_translation(Vec3::new(-2.0, 1.0, 0.0)))).id();
    app.tick_edit_only();

    let displayed = app.world.resource::<ExtractedScene>();
    let authority = AuthoritativeScene::get(&app.world);
    let position = |scene: &ExtractedScene, entity| scene.sprites.iter().find(|sprite| sprite.entity == entity).unwrap().model.w_axis.truncate();
    assert!(position(displayed, child).abs_diff_eq(Vec3::new(0.0, 0.5, 3.0), 1e-4));
    assert!(position(displayed, independent).abs_diff_eq(Vec3::new(2.0, 5.0, 0.0), 1e-4));
    assert_eq!(position(displayed, late), Vec3::new(-2.0, 1.0, 0.0));
    assert_eq!(position(authority, child), app.world.get::<WorldTransform>(child).unwrap().translation());
    assert_eq!(authority.camera.position, Vec3::new(5.0, -1.0, 10.0));
    let current = view(&app, 800, 600);
    assert_eq!(current.camera.unwrap().position, Vec3::new(4.0, -1.5, 10.0));
    let layout = layout_frame(&mut app.world, current);
    let origin = |layout: &crate::CanvasFrame, canvas| Vec2::from_array(layout.project_plane(canvas, [0.0, 0.0]).unwrap());
    assert!(origin(&layout, world).abs_diff_eq(Vec2::new(160.0, 180.0), 1e-3));
    assert_eq!(origin(&layout, overlay), origin(&previous_layout, overlay));
    assert!(origin(&layout, camera_canvas).abs_diff_eq(origin(&previous_layout, camera_canvas), 1e-3));

    app.world.entity_mut(camera).insert(CameraStack2D::default());
    let displayed = app.world.resource::<ExtractedScene>().clone();
    let stack = crate::CanvasScreenPresentation::build(&mut app.world, &displayed, CameraStackTarget2D { size: [800, 600], has_depth: true, max_texture_side: 4096 }).unwrap();
    let mut runtime = CanvasRuntime::default();
    let stacked = runtime.layout_screen(&mut app.world, 2, current.viewport, stack.canvas_plan());
    assert_eq!(stacked.view().unwrap().camera.unwrap().position, current.camera.unwrap().position);
    assert!(origin(stacked, world).abs_diff_eq(origin(&layout, world), 1e-3));

    app.world.entity_mut(camera).remove::<CameraStack2D>().insert(CameraFollow2D {
        enabled: true, bounds_enabled: true, bounds_min: [0.0, -10.0], bounds_max: [5.8, 10.0], ..Default::default()
    });
    app.world.get_mut::<Camera3D>(camera).unwrap().pixel_perfect_2d = Some(PixelPerfectCamera2D { reference_resolution: [8, 4], assets_pixels_per_unit: 2 });
    app.tick_edit_only();
    assert_eq!(app.world.resource::<ExtractedScene>().camera.position, Vec3::new(4.0, -1.5, 10.0));
    assert_eq!(view(&app, 800, 600).camera.unwrap().position, Vec3::new(3.5, -1.5, 10.0));
    assert_eq!(app.world.get::<WorldTransform>(camera).unwrap().translation(), Vec3::new(5.0, -1.0, 10.0));

    app.world.remove_resource::<RuntimeDisplayTransforms>();
    app.tick_edit_only();
    let stopped = app.world.resource::<ExtractedScene>();
    assert!(!stopped.uses_runtime_display);
    assert_eq!(position(stopped, child), app.world.get::<WorldTransform>(child).unwrap().translation());
}

fn event(runtime: &mut CanvasRuntime, world: &mut World, point: [f32; 2], action: PointerAction) -> CanvasPointerEvent {
    runtime.route_pointer(world, CanvasPointerSample { pointer_id: 0, position: Some(point), action, time: 7 })
}

fn picked(runtime: &CanvasRuntime, [x, y]: [u32; 2]) -> Option<Entity> {
    runtime.frame().hit_test_detail([x as f32, y as f32]).map(|hit| hit.entity)
}

#[test]
fn fixture_gpu_pixels_hit_and_click_share_one_paint_order() {
    let (mut app, ids) = fixture();
    let selected = [Some(ids[&51]), Some(ids[&41]), Some(ids[&11]), None, Some(ids[&23]), Some(ids[&31]), Some(ids[&31])];
    let colors = [MAGENTA, CYAN, YELLOW, RED, GREEN, BLUE, BLUE];
    let markers = [Some(ids[&64]), Some(ids[&63]), Some(ids[&60]), None, Some(ids[&62]), Some(ids[&61]), Some(ids[&61])];
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut atlas = GlyphAtlas::new(&gpu, 256);
    let mut text = TextEngine::new();
    let mut runtime = CanvasRuntime::default();
    for (size, points) in [
        ([1280, 720], [[640, 360], [680, 360], [720, 360], [800, 360], [340, 360], [370, 320], [340, 330]]),
        ([1024, 768], [[512, 384], [552, 384], [592, 384], [672, 384], [192, 384], [224, 341], [192, 352]]),
    ] {
        let current = view(&app, size[0], size[1]);
        runtime.layout_frame(&mut app.world, current);
        let mut stream = Vec::new();
        runtime.append_primitives(&app.world, &gpu, &mut atlas, &mut text, |_, _, _| None, &mut stream);
        assert!(matches!(stream.first(), Some(OrderedPrimitive::Projected(_))));
        assert!(matches!(stream.last(), Some(OrderedPrimitive::Quad(_))));
        let [w, h] = size;
        let (rgba, _) = renderer.render_headless_capture_with_draws(app.world.resource::<ExtractedScene>(), w, h,
            CanvasDraw { primitives: &stream, glyph_atlas: Some(&atlas) }).unwrap();
        if size == [1280, 720] {
            let capture = renderer.capture_frame_debug(FrameDebugCaptureInput { target: FrameDebugTarget::GameView, size,
                format: wgpu::TextureFormat::Rgba8UnormSrgb, scene: app.world.resource::<ExtractedScene>(),
                canvas: CanvasDraw { primitives: &stream, glyph_atlas: Some(&atlas) }, overlay: None }, None).unwrap();
            let mut modes = Vec::new();
            for source in capture.report().events.iter().filter(|draw| draw.stage_tag == "canvas_quad_batch").flat_map(|draw| &draw.quad_sources) {
                let entity = Entity::from_bits(source.entity_bits);
                let node = runtime.frame().node(entity).expect("reported source is a real Canvas node");
                let mode = runtime.frame().root(node.canvas).unwrap().mode;
                if modes.last() != Some(&mode) { modes.push(mode); }
            }
            assert_eq!(modes, [CanvasRenderMode::WorldSpace, CanvasRenderMode::ScreenSpaceCamera, CanvasRenderMode::ScreenSpaceOverlay]);
            let replay = capture.preview().read_rgba8(&gpu).unwrap();
            assert_eq!(replay.len(), rgba.len());
            assert_eq!(replay.iter().zip(&rgba).map(|(a, b)| a.abs_diff(*b)).max(), Some(0));
        }
        for (i, ([x, y], expected)) in points.into_iter().zip(selected).enumerate() {
            let offset = ((y * w + x) * 4) as usize;
            assert_eq!(&rgba[offset..offset + 3], &colors[i], "{size:?} at {x},{y}");
            assert_eq!(picked(&runtime, [x, y]), expected, "{size:?} at {x},{y}");
            let point = [x as f32, y as f32];
            let before = markers[i].map(|entity| app.world.get::<SceneActive>(entity).unwrap().0);
            event(&mut runtime, &mut app.world, point, PointerAction::Press(Left));
            let release = event(&mut runtime, &mut app.world, point, PointerAction::Release(Left));
            assert_eq!(release.click.map(|click| click.button), expected);
            assert_eq!(release.layout_changed, expected.is_some());
            if let Some(marker) = markers[i] { assert_ne!(Some(app.world.get::<SceneActive>(marker).unwrap().0), before); }
        }
        eprintln!("{} {:?}: {size:?}, 7 GPU pixels and matching hits/click results", gpu.caps.adapter_name, gpu.caps.backend);
    }
}

#[test]
fn stable_root_order_clips_disabled_blockers_and_keeps_nested_roots_independent() {
    let (mut app, ids) = fixture();
    let current = view(&app, 1280, 720);
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut app.world, current);
    let roots = || [ids[&10], ids[&30], ids[&20], ids[&40], ids[&50]];
    assert_eq!(runtime.frame().roots.iter().map(|root| root.entity).collect::<Vec<_>>(), roots());
    let near = ids[&23];
    let frame = runtime.frame();
    assert_eq!(frame.clips().chain(frame.node(near).unwrap().clip_chain).count(), 2);
    let outside_outer = frame.window_to_local(near, [370.0, 320.0]).unwrap();
    assert!(outside_outer.in_rect && !outside_outer.in_clip);
    let inside_outer_not_inner = frame.window_to_local(near, [340.0, 330.0]).unwrap();
    assert!(inside_outer_not_inner.in_rect && !inside_outer_not_inner.in_clip);
    let at = frame.project_local(near, outside_outer.local).unwrap();
    assert!((at[0] - 370.0).abs() < 0.01 && (at[1] - 320.0).abs() < 0.01);

    app.world.get_mut::<UiCanvas>(ids[&30]).unwrap().sorting_order = 1;
    runtime.layout_frame(&mut app.world, current);
    assert_eq!(picked(&runtime, [340, 360]), Some(ids[&31]));
    app.world.get_mut::<UiCanvas>(ids[&30]).unwrap().sorting_order = 0;
    let near_transform = *app.world.get::<WorldTransform>(ids[&20]).unwrap();
    app.world.entity_mut(ids[&30]).insert(near_transform);
    runtime.layout_frame(&mut app.world, current);
    assert_eq!(picked(&runtime, [340, 360]), Some(ids[&31]), "equal depth and order preserve scene preorder");

    app.world.get_mut::<UiButton>(ids[&51]).unwrap().interactable = false;
    runtime.layout_frame(&mut app.world, current);
    let center = [640.0, 360.0];
    let press = event(&mut runtime, &mut app.world, center, PointerAction::Press(Left));
    assert_eq!(press.hit.unwrap().entity, ids[&51]);
    assert!(press.capture.is_none());
    assert!(event(&mut runtime, &mut app.world, center, PointerAction::Release(Left)).click.is_none());
    app.world.get_mut::<UiImage>(ids[&51]).unwrap().raycast_target = false;
    runtime.layout_frame(&mut app.world, current);
    assert_eq!(picked(&runtime, [640, 360]), Some(ids[&41]));

    // A nested Canvas starts afresh on its own plane and receives no inherited Clip.
    app.world.entity_mut(ids[&50]).insert(ParentEntity(ids[&21]));
    app.world.get_mut::<RectTransform>(ids[&21]).unwrap().rotation_degrees = f32::NAN;
    let frame = layout_frame(&mut app.world, current);
    assert!(frame.node(ids[&22]).is_none());
    assert!(frame.node(ids[&51]).unwrap().clip_chain.is_none());
    assert!(frame.diagnostics().iter().any(|d| d.entity == ids[&21] && d.reason == CanvasIssue::InvalidCanvasTransform));
}

#[test]
fn camera_faults_are_deduplicated_until_recovery_and_cancel_once() {
    let (mut app, ids) = fixture();
    let current = view(&app, 1280, 720);
    let mut runtime = CanvasRuntime::default();
    let root = ids[&40];
    let button = ids[&41];
    let point = [680.0, 360.0];
    runtime.layout_frame(&mut app.world, current);
    assert_eq!(event(&mut runtime, &mut app.world, point, PointerAction::Press(Left)).capture.unwrap().entity, button);
    app.world.get_mut::<UiCanvas>(root).unwrap().camera_binding = RuntimeCanvasCameraBinding::Missing(999);
    runtime.layout_frame(&mut app.world, current);
    let diagnostics = runtime.take_diagnostics();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!((diagnostics[0].canvas, diagnostics[0].binding_id(), diagnostics[0].reason), (root, Some(999), CanvasIssue::CameraMissing));
    assert_eq!(diagnostics[0].name, "CameraCanvas");
    assert_eq!(picked(&runtime, [680, 360]), Some(ids[&11]));
    runtime.layout_frame(&mut app.world, current);
    assert!(runtime.take_diagnostics().is_empty());
    let cancel = runtime.take_pointer_cancels();
    assert_eq!(cancel.len(), 1);
    assert_eq!(cancel[0].sample.action, PointerAction::Cancel);
    assert_eq!(cancel[0].cancel_reason, Some(CanvasCancelReason::CanvasInvalid(CanvasIssue::CameraMissing)));
    assert_eq!(cancel[0].receiver.unwrap().entity, button);
    assert!(runtime.take_pointer_cancels().is_empty());
    assert!(event(&mut runtime, &mut app.world, point, PointerAction::Release(Left)).click.is_none());

    let camera = ids[&1];
    let other_camera = app.world.spawn(Camera3D::default()).id();
    let no_component = app.world.spawn_empty().id();
    let invalid_handle = app.world.spawn_empty().id();
    app.world.despawn(invalid_handle);
    for (binding, expected) in [
        (RuntimeCanvasCameraBinding::Unassigned, CanvasIssue::CameraRequired),
        (RuntimeCanvasCameraBinding::bind(no_component), CanvasIssue::CameraComponentMissing),
        (RuntimeCanvasCameraBinding::bind(invalid_handle), CanvasIssue::CameraMissing),
        (RuntimeCanvasCameraBinding::bind(other_camera), CanvasIssue::CameraNotPresented),
        (RuntimeCanvasCameraBinding::Missing(999), CanvasIssue::CameraMissing),
    ] {
        app.world.get_mut::<UiCanvas>(root).unwrap().camera_binding = binding;
        runtime.layout_frame(&mut app.world, current);
        assert_eq!(runtime.take_diagnostics()[0].reason, expected);
        assert_eq!(picked(&runtime, [640, 360]), Some(ids[&51]));
    }
    app.world.get_mut::<UiCanvas>(root).unwrap().camera_binding = RuntimeCanvasCameraBinding::bind(camera);
    runtime.layout_frame(&mut app.world, current);
    assert!(runtime.take_diagnostics().is_empty());
    assert_eq!(picked(&runtime, [680, 360]), Some(button));
    app.world.get_mut::<UiCanvas>(root).unwrap().plane_distance = current.camera.unwrap().near;
    let frame = layout_frame(&mut app.world, current);
    assert_eq!(frame.diagnostics()[0].reason, CanvasIssue::InvalidPlaneDistance);
    let frame = layout_frame(&mut app.world, CanvasView { camera: None, ..current });
    assert!(frame.diagnostics().iter().any(|d| d.canvas == root && d.reason == CanvasIssue::InvalidProjection));
    let frame = layout_frame(&mut app.world, CanvasView::new(current.id, current.viewport, None));
    assert!(frame.diagnostics().iter().any(|d| d.canvas == ids[&10] && d.reason == CanvasIssue::NoPresentedSceneCamera));
    let inactive = app.world.spawn(SceneActive(false)).id();
    app.world.entity_mut(camera).insert(ParentEntity(inactive));
    let frame = layout_frame(&mut app.world, current);
    assert!(frame.diagnostics().iter().any(|d| d.canvas == root && d.reason == CanvasIssue::CameraInactive));
}

#[test]
fn capture_crosses_nonzero_resize_and_cancels_when_zero_or_reparented() {
    let (mut app, ids) = fixture();
    let before = view(&app, 1280, 720);
    let after = view(&app, 1024, 768);
    let zero = view(&app, 0, 768);
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut app.world, before);
    let point = [680.0, 360.0];
    event(&mut runtime, &mut app.world, point, PointerAction::Press(Left));
    let outside = event(&mut runtime, &mut app.world, [-20.0, 350.0], PointerAction::Move);
    assert!(outside.hit.is_none() && !outside.point.unwrap().in_view);
    assert!(outside.previous_point.unwrap().in_rect);
    let resized = runtime.route_pointer_in_view(&mut app.world, after, CanvasPointerSample {
        pointer_id: 0, position: Some([552.0, 384.0]), action: PointerAction::Release(Left), time: 8,
    });
    assert_eq!(resized.click.unwrap().button, ids[&41]);
    assert!(runtime.take_pointer_cancels().is_empty());

    runtime.layout_frame(&mut app.world, before);
    event(&mut runtime, &mut app.world, point, PointerAction::Press(Left));
    runtime.layout_frame(&mut app.world, zero);
    assert!(runtime.frame().nodes.is_empty());
    runtime.layout_frame(&mut app.world, before);
    let cancels = runtime.take_pointer_cancels();
    assert_eq!(cancels.len(), 1);
    assert_eq!(cancels[0].cancel_reason, Some(CanvasCancelReason::ViewUnavailable));
    assert!(event(&mut runtime, &mut app.world, point, PointerAction::Release(Left)).click.is_none());

    event(&mut runtime, &mut app.world, point, PointerAction::Press(Left));
    let button = ids[&41];
    app.world.entity_mut(button).insert(ParentEntity(ids[&50]));
    runtime.layout_frame(&mut app.world, before);
    assert_eq!(runtime.take_pointer_cancels()[0].receiver.unwrap().canvas, ids[&40]);
    assert!(event(&mut runtime, &mut app.world, point, PointerAction::Release(Left)).click.is_none());
    app.world.entity_mut(button).insert(ParentEntity(ids[&40]));

    let viewport = CanvasViewport { window_slot: UiRect { x: 120.0, y: 70.0, width: 1024.0, height: 768.0 }, target_size: [1280, 960], dpi_scale: 2.0 };
    let scaled = CanvasView::from_extracted(2, viewport, app.world.resource::<ExtractedScene>(), 4096);
    let frame = runtime.layout_frame(&mut app.world, scaled);
    let hit = frame.hit_test_detail([672.0, 454.0]).unwrap();
    assert_eq!((hit.entity, hit.point.target), (button, [690.0, 480.0]));
    assert!((hit.point.local[0] - 20.0).abs() < 0.01);
    assert!(frame.hit_test([119.0, 455.0]).is_none());

    event(&mut runtime, &mut app.world, [672.0, 454.0], PointerAction::Press(Left));
    app.world.despawn(button);
    let replacement = app.world.spawn((ParentEntity(ids[&40]), UiButton::default(), UiImage::default())).id();
    assert_ne!(replacement, button);
    runtime.layout_frame(&mut app.world, scaled);
    assert_eq!(runtime.take_pointer_cancels()[0].receiver.unwrap().entity, button);
    assert!(event(&mut runtime, &mut app.world, [672.0, 454.0], PointerAction::Release(Left)).click.is_none());
}

#[test]
fn perspective_near_far_and_pixel_camera_visibility_match_view_contract() {
    let (mut app, ids) = fixture();
    let camera = ids[&1];
    let mut runtime = CanvasRuntime::default();
    {
        let mut authored = app.world.get_mut::<Camera3D>(camera).unwrap();
        authored.projection = CameraProjection::Perspective;
        authored.fov_y_degrees = (2.0 * 0.36f32.atan()).to_degrees();
    }
    app.tick(0.0);
    let perspective = view(&app, 1280, 720);
    runtime.layout_frame(&mut app.world, perspective);
    assert_eq!(picked(&runtime, [265, 360]), Some(ids[&23]));
    assert_eq!(picked(&runtime, [680, 360]), Some(ids[&41]));

    app.world.get_mut::<Camera3D>(camera).unwrap().near = 1.0;
    app.world.get_mut::<UiCanvas>(ids[&40]).unwrap().plane_distance = 2.0;
    for id in [10, 20, 40, 50] { app.world.entity_mut(ids[&id]).insert(SceneActive(false)); }
    app.world.get_mut::<LocalTransform>(ids[&30]).unwrap().translation = [0.0, 0.0, 9.0];
    app.tick(0.0);
    let near_cut = view(&app, 1280, 720);
    runtime.layout_frame(&mut app.world, near_cut);
    assert_eq!(picked(&runtime, [700, 360]), Some(ids[&31]));
    assert!(picked(&runtime, [580, 360]).is_none());
    assert!(runtime.frame().clipped_screen_rect(ids[&31]).is_some());
    app.world.get_mut::<LocalTransform>(ids[&30]).unwrap().translation[2] = -101.0;
    app.tick(0.0);
    let far_cut = view(&app, 1280, 720);
    runtime.layout_frame(&mut app.world, far_cut);
    assert!(picked(&runtime, [640, 360]).is_none());
    assert!(runtime.frame().clipped_screen_rect(ids[&31]).is_none());

    let mut authored = app.world.get_mut::<Camera3D>(camera).unwrap();
    authored.projection = CameraProjection::Orthographic;
    authored.pixel_perfect_2d = Some(PixelPerfectCamera2D::default());
    for id in [10, 40, 50] { app.world.entity_mut(ids[&id]).insert(SceneActive(true)); }
    app.world.entity_mut(ids[&51]).insert(RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta: [16.0; 2], ..Default::default() });
    app.tick(0.0);
    let letterbox = view(&app, 1024, 768);
    runtime.layout_frame(&mut app.world, letterbox);
    assert_eq!(letterbox.camera.unwrap().visible_rect, [32, 114, 960, 540]);
    assert_eq!(picked(&runtime, [8, 8]), Some(ids[&51]));
    assert!(picked(&runtime, [18, 18]).is_none());
    let crop = view(&app, 240, 135);
    runtime.layout_frame(&mut app.world, crop);
    assert_eq!(crop.camera.unwrap().projection_rect, [-40, -23, 320, 180]);
    let at = runtime.frame().project_local(ids[&11], [0.0; 2]).unwrap();
    assert!((at[0] - 120.0).abs() < 0.01 && (at[1] - 67.0).abs() < 0.01);
    assert_eq!(picked(&runtime, [120, 67]), Some(ids[&41]));
    let clip = runtime.frame().window_to_local(ids[&41], [8.0, 8.0]).unwrap();
    assert!(clip.in_view && !clip.in_rect);
}

#[test]
fn rotated_overlay_shapes_text_locally_and_collapsed_parent_still_lays_out_children() {
    let mut world = World::new();
    let canvas = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let parent = world.spawn((
        ParentEntity(canvas),
        RectTransform { anchored_position: [0.4, -0.4], size_delta: [80.0, 60.0], rotation_degrees: 45.0, ..Default::default() },
        UiImage { raycast_target: false, clip_children: true, ..Default::default() },
    )).id();
    let label = world.spawn((
        ParentEntity(parent),
        RectTransform { size_delta: [71.0, 51.0], rotation_degrees: -45.0, ..Default::default() },
        UiImage::default(),
        UiText { text: "Text wraps in the unrotated local rectangle".into(), wrap: true, ..Default::default() },
    )).id();
    let mut runtime = CanvasRuntime::default();
    let viewport = CanvasViewport::from_target(200, 200, 1.0);
    let frame = runtime.layout_frame(&mut world, viewport);
    let corner = frame.node(label).unwrap().local_rect.min;
    let pixel = frame.project_local(label, corner).unwrap();
    assert!(pixel.into_iter().all(|v| (v - v.round()).abs() < 0.001), "axis-aligned accumulated rotation snaps target edges");
    assert_eq!(picked(&runtime, [100, 100]), Some(label));
    let draws = runtime.draw_commands(&world, |_, _, _| None);
    let label_draws: Vec<_> = draws.iter().filter(|draw| draw.entity == label).collect();
    assert_eq!(label_draws.len(), 2);
    assert!(label_draws.iter().all(|draw| draw.projected && draw.rect.width == 71.0 && draw.rect.height == 51.0));
    assert!(matches!(label_draws[0].primitive, CanvasPrimitive::Solid { .. }));
    assert!(matches!(label_draws[1].primitive, CanvasPrimitive::Text { layout, .. } if layout.wrap));

    world.get_mut::<RectTransform>(parent).unwrap().size_delta[0] = 0.0;
    runtime.layout_frame(&mut world, viewport);
    let child = runtime.frame().window_to_local(label, [100.0, 100.0]).unwrap();
    assert!(child.in_rect && !child.in_clip);
    assert!(picked(&runtime, [100, 100]).is_none());
}

#[test]
fn canvas_controls_mask_gpu_pixels_match_reverse_hits_in_all_three_modes() {
    use me_ecs::SiblingIndex;
    use me_scene::RectMask2D;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut atlas = GlyphAtlas::new(&gpu, 256);
    let mut text = TextEngine::new();
    let [width, height] = [800, 600];
    for (mode, root_id, existing_child) in [
        (me_scene::CanvasRenderMode::WorldSpace, 20, 21),
        (me_scene::CanvasRenderMode::ScreenSpaceCamera, 40, 41),
        (me_scene::CanvasRenderMode::ScreenSpaceOverlay, 50, 51),
    ] {
        let (mut app, ids) = fixture();
        for root in [10, 20, 30, 40, 50] {
            if root != root_id { app.world.entity_mut(ids[&root]).insert(SceneActive(false)); }
        }
        app.world.entity_mut(ids[&existing_child]).insert(SceneActive(false));
        let canvas = ids[&root_id];
        let base = app.world.spawn((ParentEntity(canvas), SiblingIndex(0),
            RectTransform { size_delta: [220.0, 120.0], ..Default::default() },
            UiImage { color: [1.0, 0.0, 1.0, 1.0], ..Default::default() }, UiButton { hovered_color: [1.0; 4], focused_color: [1.0; 4], pressed_color: [1.0; 4], ..Default::default() })).id();
        let outer = app.world.spawn((ParentEntity(canvas), SiblingIndex(1),
            RectTransform { size_delta: [120.0, 80.0], ..Default::default() },
            UiImage { color: [0.0; 4], clip_children: true, raycast_target: false, ..Default::default() },
            RectMask2D { padding: [30.0, 0.0, -15.0, 0.0], ..Default::default() })).id();
        let inner = app.world.spawn((ParentEntity(outer),
            RectTransform { size_delta: [180.0, 72.0], rotation_degrees: 30.0, ..Default::default() },
            RectMask2D::default())).id();
        let top = app.world.spawn((ParentEntity(inner), RectTransform { size_delta: [220.0, 160.0], ..Default::default() },
            UiImage { color: [0.0, 1.0, 0.0, 1.0], ..Default::default() }, UiButton { hovered_color: [1.0; 4], focused_color: [1.0; 4], pressed_color: [1.0; 4], ..Default::default() })).id();
        app.tick(0.0);
        let view = view(&app, width, height);
        let mut runtime = CanvasRuntime::default();
        for empty in [false, true] {
            if empty { app.world.get_mut::<RectMask2D>(inner).unwrap().padding = [90.0, 0.0, 90.0, 0.0]; }
            runtime.layout_frame(&mut app.world, view);
            // The fourth point is outside the oriented inner rectangle and inside its Canvas AABB.
            let coords = [[-45.0, 0.0], [0.0, 0.0], [65.0, 0.0], [-20.0, 37.0]].map(|local| {
                runtime.frame().project_local(outer, local).unwrap().map(|p| p.round() as u32)
            });
            let (visible, color) = if empty { (base, MAGENTA) } else { (top, GREEN) };
            let expected = [base, visible, base, visible];
            let colors = [MAGENTA, color, MAGENTA, color];
            let mut stream = Vec::new();
            runtime.append_primitives(&app.world, &gpu, &mut atlas, &mut text, |_, _, _| None, &mut stream);
            let commands = runtime.draw_commands(&app.world, |_, _, _| None);
            assert!(!commands.iter().any(|command| command.entity == inner));
            assert_eq!(runtime.frame().clipped_screen_rect(top).is_none(), empty);
            assert!(runtime.frame().clipped_screen_rect(base).is_some());
            if empty {
                assert!(!commands.iter().any(|command| command.entity == top));
                assert!(runtime.frame().control_diagnostics().iter().any(|diagnostic| diagnostic.entity == inner && diagnostic.issue == crate::CanvasControlIssue::EmptyMask));
            }
            let (rgba, _) = renderer.render_headless_capture_with_draws(app.world.resource::<ExtractedScene>(), width, height,
                CanvasDraw { primitives: &stream, glyph_atlas: Some(&atlas) }).unwrap();
            for (([x, y], entity), color) in coords.into_iter().zip(expected).zip(colors) {
                let offset = ((y * width + x) * 4) as usize;
                assert_eq!(&rgba[offset..offset + 3], &color, "{mode:?} mask empty={empty} at {x},{y}");
                let point = [x as f32 + 0.5, y as f32 + 0.5];
                assert_eq!(runtime.frame().hit_test_detail(point).unwrap().entity, entity, "{mode:?} at {x},{y}");
                event(&mut runtime, &mut app.world, point, PointerAction::Press(Left));
                assert_eq!(event(&mut runtime, &mut app.world, point, PointerAction::Release(Left)).click.unwrap().button, entity);
            }
        }
    }
    eprintln!("{} {:?}: 24 pixel, hit and click samples across all three Canvas modes", gpu.caps.adapter_name, gpu.caps.backend);
}

#[test]
fn scene_preview_projects_world_with_its_own_camera_even_without_game_camera() {
    let (mut app, ids) = fixture();
    let game = view(&app, 1280, 720);
    let fallback_view = CanvasView::new(2, game.viewport, None);
    let frame = layout_frame(&mut app.world, fallback_view);
    assert!(frame.root(ids[&10]).is_none());
    let preview_camera = ExtractedScene::default().frame_camera(game.viewport.target_size, 4096).unwrap();
    let preview = CanvasView { id: 0, world_preview: Some(preview_camera), ..fallback_view };
    let frame = layout_frame(&mut app.world, preview);
    assert!(frame.root(ids[&10]).is_some() && frame.root(ids[&20]).is_some());
    assert!(frame.root(ids[&40]).is_none());
    assert!(frame.project_local(ids[&11], [0.0; 2]).is_some());
}
