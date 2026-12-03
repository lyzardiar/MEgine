use crate::{CanvasCancelReason, CanvasIssue, CanvasNavInput, CanvasOwner, CanvasPointerEvent, CanvasPointerSample, CanvasRuntime, CanvasScreenPresentation,
    CanvasViewport, PointerAction, ScreenCameraTargets2D};
use bevy_ecs::prelude::*;
use me_base::{Mat4, Vec3};
use me_ecs::{LocalTransform, ParentEntity, WorldTransform};
use me_platform::{KeyCode, MouseButton::Left};
use me_render::{Camera3D, CameraProjection, CameraStack2D, CameraStackOverlay2D, CameraStackTarget2D, ExtractedScene, RuntimeEntityBinding, ScreenCameraTarget2D};
use me_scene::{CanvasRenderMode::{self, *}, CanvasScaleMode, CanvasScaler, RectTransform, RuntimeCanvasCameraBinding, SceneLayer, UiButton, UiCanvas, UiImage,
    UiInputField, capture_scene_document, scene_record_id};

struct Fixture { world: World, cameras: [Entity; 3], roots: [Entity; 4], buttons: [Entity; 4], runtime: CanvasRuntime }

impl Fixture {
    fn new() -> Self {
        let mut world = World::new();
        let cameras = [0, 1, 2].map(|_| world.spawn((Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 4.5, ..Default::default() },
            LocalTransform::from_translation(Vec3::Z * 10.0), WorldTransform { matrix: Mat4::from_translation(Vec3::Z * 10.0).to_cols_array() })).id());
        capture_scene_document(&mut world, "Camera stack probe");
        let overlays = cameras[1..].iter().enumerate().map(|(index, &entity)| CameraStackOverlay2D {
            camera: RuntimeEntityBinding::Entity { entity, stable_id: scene_record_id(&world, entity).unwrap() }, layer_mask: 1 << (index + 1),
        }).collect();
        world.entity_mut(cameras[0]).insert(CameraStack2D { overlays, base_layer_mask: 1, ..Default::default() });
        let roots = [Some(cameras[0]), Some(cameras[1]), Some(cameras[2]), None].map(|camera| {
            root(&mut world, if camera.is_some() { ScreenSpaceCamera } else { ScreenSpaceOverlay }, camera)
        });
        let buttons = std::array::from_fn(|index| world.spawn((ParentEntity(roots[index]), RectTransform {
            anchored_position: [-80.0, 0.0], size_delta: [[64.0, 48.0, 36.0, 24.0][index], 40.0], ..Default::default()
        }, UiImage::default(), UiButton::default())).id());
        Self { world, cameras, roots, buttons, runtime: CanvasRuntime::default() }
    }

    fn layout(&mut self, size: [u32; 2]) {
        let scene = ExtractedScene { active_camera: Some(self.cameras[0]), ..Default::default() };
        let target = CameraStackTarget2D { size, has_depth: false, max_texture_side: 4096 };
        let screen = CanvasScreenPresentation::build(&mut self.world, &scene, target).unwrap();
        self.runtime.layout_screen(&mut self.world, 1, CanvasViewport::from_target(size[0], size[1], 1.0), screen.canvas_plan());
    }

    fn pointer(&mut self, action: PointerAction, x: f32, y: f32) -> CanvasPointerEvent {
        self.runtime.route_pointer(&mut self.world, CanvasPointerSample { pointer_id: 0, action, position: Some([x, y]), time: 0 })
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Entity> {
        self.pointer(PointerAction::Press(Left), x, y);
        self.pointer(PointerAction::Release(Left), x, y).click.map(|click| click.button)
    }

    fn assert_cancel(&mut self, reason: CanvasCancelReason) {
        let events = self.runtime.take_pointer_cancels();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].cancel_reason, Some(reason));
    }
}

fn root(world: &mut World, mode: CanvasRenderMode, camera: Option<Entity>) -> Entity {
    world.spawn((UiCanvas { render_mode: mode, camera_binding: camera.map(RuntimeCanvasCameraBinding::bind).unwrap_or_default(), ..Default::default() },
        CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id()
}

#[test]
fn camera_stack_canvas_routes_one_sample_and_keeps_capture_through_reorder_and_resize() {
    let mut f = Fixture::new();
    f.layout([320, 180]);
    assert_eq!(f.runtime.frame().roots.iter().map(|root| root.entity).collect::<Vec<_>>(), f.roots);
    for (x, index) in [(80.0, 3), (95.0, 2), (101.0, 1), (108.0, 0)] {
        assert_eq!(f.click(x, 90.0), Some(f.buttons[index]));
    }
    assert_eq!(f.buttons.map(|entity| f.runtime.click_count(entity)), [1; 4]);
    let [base, a, b, global] = f.buttons;
    f.world.entity_mut(global).remove::<UiButton>();
    f.layout([320, 180]);
    let blocked = f.pointer(PointerAction::Press(Left), 80.0, 90.0);
    assert!(blocked.consumed);
    assert_eq!(blocked.hit.unwrap().entity, global);
    assert!(f.pointer(PointerAction::Release(Left), 80.0, 90.0).click.is_none());
    f.world.get_mut::<UiImage>(global).unwrap().raycast_target = false;
    f.layout([320, 180]);
    assert_eq!(f.click(80.0, 90.0), Some(b));

    f.pointer(PointerAction::Press(Left), 95.0, 90.0);
    f.world.get_mut::<CameraStack2D>(f.cameras[0]).unwrap().overlays.reverse();
    f.layout([320, 180]);
    let release = f.pointer(PointerAction::Release(Left), 95.0, 90.0);
    assert_eq!(release.hit.unwrap().entity, a);
    assert!(release.click.is_none());
    assert!(f.runtime.take_pointer_cancels().is_empty());
    f.pointer(PointerAction::Press(Left), 95.0, 90.0);
    f.layout([400, 240]);
    assert_eq!(f.pointer(PointerAction::Release(Left), 135.0, 120.0).click.unwrap().button, a);

    f.pointer(PointerAction::Press(Left), 135.0, 120.0);
    f.layout([0, 240]);
    f.layout([0, 240]);
    f.assert_cancel(CanvasCancelReason::ViewUnavailable);
    f.layout([400, 240]);
    assert!(f.pointer(PointerAction::Release(Left), 135.0, 120.0).click.is_none());
    assert_eq!([base, a, b].map(|entity| f.runtime.click_count(entity)), [1, 2, 2]);
    f.pointer(PointerAction::Press(Left), 135.0, 120.0);
    f.world.get_mut::<UiCanvas>(f.roots[1]).unwrap().camera_binding = RuntimeCanvasCameraBinding::bind(f.cameras[2]);
    f.layout([400, 240]);
    f.layout([400, 240]);
    f.assert_cancel(CanvasCancelReason::CameraOwnerChanged);
    assert!(f.pointer(PointerAction::Release(Left), 135.0, 120.0).click.is_none());
}

#[test]
fn camera_stack_canvas_keeps_world_ownership_and_single_keyboard_focus_with_auxiliary_isolation() {
    let mut f = Fixture::new();
    let [base, a, b] = f.cameras;
    f.world.get_mut::<UiCanvas>(f.roots[3]).unwrap().camera_binding = RuntimeCanvasCameraBinding::bind(a);
    let world_a = root(&mut f.world, WorldSpace, Some(a));
    let world_b = root(&mut f.world, WorldSpace, Some(b));
    let world_base = root(&mut f.world, WorldSpace, None);
    f.world.entity_mut(world_a).insert(SceneLayer(1));
    f.world.entity_mut(world_b).insert(SceneLayer(5));
    f.world.get_mut::<UiCanvas>(f.roots[0]).unwrap().sorting_order = 99;
    f.world.spawn((ParentEntity(f.roots[0]), RectTransform::default(), UiImage::default(), UiButton::default()));
    let world_button = f.world.spawn((ParentEntity(world_a), RectTransform::default(), UiImage::default(), UiButton::default())).id();
    let fields: [Entity; 3] = std::array::from_fn(|index| f.world.spawn((ParentEntity(f.roots[index]), RectTransform {
        anchored_position: [60.0 * index as f32, 50.0], size_delta: [40.0, 20.0], ..Default::default()
    }, UiImage::default(), UiInputField { text: "xy".into(), ..Default::default() })).id());
    f.layout([320, 180]);
    let frame = f.runtime.frame();
    assert_eq!(frame.owner(world_base), Some(CanvasOwner::Camera(base)));
    assert_eq!(frame.owner(world_a), Some(CanvasOwner::Camera(a)));
    assert_eq!(frame.owner(world_b), None);
    assert_eq!(frame.owner(f.roots[2]), Some(CanvasOwner::Camera(b)));
    assert_eq!(frame.hit_test_detail([160.0, 90.0]).unwrap().entity, world_button);
    assert!(frame.roots.iter().position(|root| root.entity == world_a) < frame.roots.iter().position(|root| root.entity == f.roots[1]));
    let camera_button = f.world.spawn((ParentEntity(f.roots[1]), RectTransform { size_delta: [10.0; 2], ..Default::default() }, UiImage::default(), UiButton::default())).id();
    f.layout([320, 180]);
    assert_eq!(f.runtime.frame().hit_test_detail([160.0, 90.0]).unwrap().entity, camera_button);

    f.click(230.0, 40.0);
    assert_eq!(f.runtime.focused_input(), Some(fields[1]));
    f.world.get_mut::<CameraStack2D>(base).unwrap().overlays.reverse();
    f.layout([320, 180]);
    f.runtime.route_nav_input(&mut f.world, &CanvasNavInput { keys_just_pressed: vec![KeyCode::Backspace], ..Default::default() });
    assert_eq!(fields.map(|field| f.world.get::<UiInputField>(field).unwrap().text.clone()), ["xy", "x", "xy"]);
    assert_eq!(fields.map(|field| f.runtime.input_history(&f.world, field).value_changed), [0, 1, 0]);

    let held = f.pointer(PointerAction::Press(Left), 95.0, 90.0);
    assert_eq!(held.capture.unwrap().entity, f.buttons[1]);
    f.world.get_resource_or_insert_with(ScreenCameraTargets2D::default).set(a, ScreenCameraTarget2D::AuxiliaryPresented);
    f.layout([320, 180]);
    f.layout([320, 180]);
    f.assert_cancel(CanvasCancelReason::ReceiverInvalid);
    assert_eq!(f.runtime.frame().owner(f.roots[1]), None);
    assert_eq!(f.runtime.frame().owner(world_a), None);
    assert_eq!(f.runtime.frame().owner(f.roots[3]), Some(CanvasOwner::Overlay));
    assert!(!f.runtime.frame().diagnostics().iter().any(|issue| issue.canvas == f.roots[1]));
    assert!(f.pointer(PointerAction::Release(Left), 95.0, 90.0).click.is_none());
    assert_eq!(f.runtime.focused_input(), None);

    f.world.resource_mut::<ScreenCameraTargets2D>().set(a, ScreenCameraTarget2D::AuxiliaryUnavailable);
    f.layout([320, 180]);
    assert!(f.runtime.frame().diagnostics().iter().any(|issue| issue.canvas == f.roots[1] && issue.reason == CanvasIssue::CameraNotPresented));
    assert_eq!(f.runtime.frame().hit_test_detail([95.0, 90.0]).unwrap().entity, f.buttons[2]);
}

#[test]
fn camera_stack_canvas_cancels_an_open_dropdown_press_on_owner_change() {
    use me_scene::{DropdownOption, UiDropdown};

    let mut f = Fixture::new();
    let host = f.world.spawn((ParentEntity(f.roots[1]), RectTransform { size_delta: [60.0, 20.0], ..Default::default() }, UiImage::default(),
        UiDropdown { options: vec![DropdownOption { text: "Choice".into(), ..Default::default() }], ..Default::default() })).id();
    f.runtime.begin_play(&mut f.world);
    f.layout([320, 180]);
    assert!(f.runtime.open_dropdown_control(&mut f.world, host));
    assert!(f.pointer(PointerAction::Press(Left), 160.0, 110.0).consumed);
    f.world.get_mut::<UiCanvas>(f.roots[1]).unwrap().camera_binding = RuntimeCanvasCameraBinding::bind(f.cameras[2]);
    f.layout([320, 180]);
    f.layout([320, 180]);
    f.assert_cancel(CanvasCancelReason::CameraOwnerChanged);
    assert!(f.runtime.open_dropdown().is_none());
    assert!(f.pointer(PointerAction::Release(Left), 160.0, 110.0).click.is_none());
    assert!(f.runtime.take_pointer_cancels().is_empty());
}

#[test]
fn camera_stack_canvas_text_link_keeps_screen_plan_and_cancels_on_owner_change() {
    use me_scene::{UiText, UiTextAlignV, UiTextLinks};

    let mut f = Fixture::new();
    let link = f.world.spawn((ParentEntity(f.roots[1]), RectTransform { anchored_position: [60.0, 0.0], size_delta: [140.0, 48.0], ..Default::default() },
        UiText { text: "<link=stack>Stack</link>".into(), rich_text: true, font_size: 20.0, v_align: UiTextAlignV::Top, ..Default::default() },
        UiTextLinks::default())).id();
    let point = |runtime: &CanvasRuntime| {
        let rect = runtime.frame().text_link_segments(link)[0].rect;
        runtime.frame().project_local(link, [rect.x + rect.width * 0.5, -(rect.y + rect.height * 0.5)]).unwrap()
    };
    f.layout([320, 180]);
    let [x, y] = point(&f.runtime);
    assert_eq!(f.pointer(PointerAction::Press(Left), x, y).capture.unwrap().entity, link);
    f.world.get_mut::<CameraStack2D>(f.cameras[0]).unwrap().overlays.reverse();
    f.layout([400, 240]);
    let [x, y] = point(&f.runtime);
    assert_eq!(f.pointer(PointerAction::Release(Left), x, y).link_click.unwrap().entity, link);
    assert!(f.runtime.take_pointer_cancels().is_empty());
    assert_eq!(f.runtime.frame().owner(f.roots[1]), Some(CanvasOwner::Camera(f.cameras[1])));

    f.pointer(PointerAction::Press(Left), x, y);
    f.world.get_mut::<UiCanvas>(f.roots[1]).unwrap().camera_binding = RuntimeCanvasCameraBinding::bind(f.cameras[2]);
    f.layout([400, 240]);
    f.layout([400, 240]);
    let events = f.runtime.take_pointer_cancels();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].cancel_reason, Some(CanvasCancelReason::CameraOwnerChanged));
    assert_eq!(events[0].link_cancel.as_ref().unwrap().entity, link);
    assert!(f.pointer(PointerAction::Release(Left), x, y).link_click.is_none());
}

#[test]
fn camera_stack_canvas_offscreen_packets_match_hit_order_and_final_replay() {
    use me_gpu::{GlyphAtlas, GpuDevice, GpuDeviceConfig, wgpu};
    use me_render::{SceneRenderer, frame_debugger::PreviewOptions};

    let mut f = Fixture::new();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut renderer = SceneRenderer::new(gpu.clone(), format);
    let mut atlas = GlyphAtlas::new(&gpu, 256);
    let mut text = me_ui::TextEngine::new();
    for (entity, color) in f.buttons.into_iter().zip([[1.0, 0.0, 0.0, 1.0], [1.0, 1.0, 0.0, 1.0], [0.0, 1.0, 1.0, 1.0], [1.0; 4]]) {
        f.world.get_mut::<UiImage>(entity).unwrap().color = color;
    }
    for (size, center, reversed) in [([320, 180], [80, 90], false), ([400, 240], [120, 120], true)] {
        if reversed { f.world.get_mut::<CameraStack2D>(f.cameras[0]).unwrap().overlays.reverse(); }
        let scene = ExtractedScene::default();
        let screen = CanvasScreenPresentation::build(&mut f.world, &scene, CameraStackTarget2D { size, max_texture_side: 4096, has_depth: false }).unwrap();
        f.runtime.layout_screen(&mut f.world, 1, CanvasViewport::from_target(size[0], size[1], 1.0), screen.canvas_plan());
        let mut primitives = Vec::new();
        let mut spans = Vec::new();
        f.runtime.append_screen_primitives(&f.world, &gpu, &mut atlas, &mut text, |_, _, _| None, &mut primitives, &mut spans);
        assert_eq!(spans.len(), 4);
        assert_eq!(spans.iter().map(|span| span.primitives.len()).collect::<Vec<_>>(), [1; 4]);
        assert_eq!(spans.last().unwrap().owner, CanvasOwner::Overlay);
        let (pixels, _) = screen.with_draws(&scene, &primitives, &spans, Some(&atlas), |input| renderer.render_headless_camera_stack_2d(input)).unwrap();
        let mut replay = screen.with_draws(&scene, &primitives, &spans, Some(&atlas), |input| renderer.capture_camera_stack_2d(input, format)).unwrap();
        let last = replay.report().events.len() - 1;
        replay.replay(&gpu, &mut renderer, None, last, PreviewOptions::default()).unwrap();
        let replay_pixels = replay.preview().read_rgba8(&gpu).unwrap();
        assert_eq!(pixels.iter().zip(&replay_pixels).map(|(a, b)| a.abs_diff(*b)).max(), Some(0));
        assert_eq!(pixels.len(), replay_pixels.len());
        let [x, y] = center;
        for (dx, expected, button) in [(0, [255; 4], 3), (15, if reversed { [255, 255, 0, 255] } else { [0, 255, 255, 255] }, if reversed { 1 } else { 2 }),
            (21, [255, 255, 0, 255], 1), (28, [255, 0, 0, 255], 0)]
        {
            let offset = ((y * size[0] + x + dx) * 4) as usize;
            assert_eq!(&pixels[offset..offset + 4], &expected);
            assert_eq!(f.runtime.frame().hit_test_detail([(x + dx) as f32, y as f32]).unwrap().entity, f.buttons[button]);
        }
    }
}
