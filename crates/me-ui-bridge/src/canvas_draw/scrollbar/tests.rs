use super::*;

fn rect(x: f32, y: f32, width: f32, height: f32) -> UiRect { UiRect { x, y, width, height } }

fn appearance() -> Appearance {
    Appearance { track: rect(40.0, 160.0, 200.0, 24.0), handle: Some(rect(115.0, 160.0, 50.0, 24.0)), axis: ScrollbarAxis::Horizontal,
        state: SelectableVisualState::Normal, focused: false, no_travel: false, diagnostic: None }
}

fn parts(state: Appearance) -> Vec<Part> {
    let mut parts = Vec::new();
    state.parts(|part| parts.push(part));
    parts
}

#[test]
fn scrollbar_paint_matches_handle_geometry_and_state_priority() {
    use SelectableVisualState::*;
    let bar = appearance();
    let normal = parts(bar);
    assert_eq!((normal[0].rect, normal[0].color), (bar.track, TRACK));
    assert_eq!((normal[1].rect, normal[1].color, normal[1].radius), (bar.handle.unwrap(), HANDLE, 3.0));
    let grips = normal[2..4].iter().map(|part| (part.rect.width, part.rect.height, part.color)).collect::<Vec<_>>();
    assert_eq!(grips, [(1.0, 10.0, TRACK), (1.0, 10.0, TRACK)]);
    let hover = parts(Appearance { state: Hovered, ..bar });
    assert_eq!(hover[1].color, HOVER);
    assert_eq!(hover[8].rect, rect(41.0, 161.0, 198.0, 1.0));
    let focused = parts(Appearance { state: Focused, focused: true, ..bar });
    assert_eq!((focused[8].rect, focused[8].color), (rect(41.0, 161.0, 198.0, 2.0), FOCUS));
    let pressed = parts(Appearance { state: Pressed, focused: true, ..bar });
    assert_eq!(pressed[1].color, PRESS);
    assert_eq!(pressed[2].rect, rect(139.0, 167.0, 2.0, 10.0));
    assert_eq!((pressed[7].rect, pressed[7].color), (rect(41.0, 161.0, 198.0, 2.0), FOCUS));
    assert_eq!((pressed[11].rect, pressed[11].color), (rect(43.0, 163.0, 194.0, 1.0), PRESS));

    let full = Appearance { handle: Some(bar.track), no_travel: true, ..bar };
    let stopped = parts(full);
    assert_eq!((stopped[1].rect, stopped[1].color), (bar.track, NO_TRAVEL));
    assert_eq!((stopped[2].rect.x, stopped[3].rect.x), (43.0, 236.0));
    let disabled = parts(Appearance { state: Disabled, focused: true, ..full });
    assert_eq!((disabled[1].rect, disabled[1].color), (bar.track, DISABLED));
    assert_ne!(disabled[2].transform, Mat4::IDENTITY);
    assert_eq!(disabled.len(), 7);
    let small = parts(Appearance { handle: Some(rect(40.0, 160.0, 8.0, 24.0)), ..bar });
    assert_eq!((small.len(), small[1].radius), (6, 2.0));
    assert_eq!(parts(Appearance { diagnostic: Some("! Target missing"), focused: true, ..bar }).len(), 5);
}

#[test]
fn scrollbar_paint_diagnostic_rotates_along_the_track_and_falls_back() {
    let bar = Appearance { track: rect(260.0, 40.0, 24.0, 200.0), axis: ScrollbarAxis::Vertical, ..appearance() };
    let (line, transform) = bar.label_bounds();
    assert_eq!(line, rect(0.0, 0.0, 200.0, 24.0));
    assert_eq!(transform.transform_point3(Vec3::ZERO), Vec3::new(284.0, 40.0, 0.0));
    assert_eq!(transform.transform_point3(Vec3::new(200.0, 24.0, 0.0)), Vec3::new(260.0, 240.0, 0.0));
    let width = |text: &str| text.len() as f32 * 6.0;
    let reason = "! Target uses Unrestricted";
    assert_eq!(diagnostic_text(reason, line, width), reason);
    assert_eq!(diagnostic_text(reason, rect(0.0, 0.0, 84.0, 24.0), width), "! Unavailable");
    assert_eq!(diagnostic_text(reason, rect(0.0, 0.0, 40.0, 24.0), width), "!");
    assert_eq!(diagnostic_text(reason, rect(0.0, 0.0, 200.0, 9.0), width), "!");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn scrollbar_paint_production_clip_pixels_and_capture() {
    use crate::{CanvasPointerSample, CanvasViewport, MOUSE_POINTER_ID};
    use me_ecs::ParentEntity;
    use me_gpu::{BindlessTextureTable, GpuDeviceConfig, OffscreenCaptureTarget, OrderedPrimitivePass, OrderedQuadRenderer, OrderedQuadSpace, wgpu};
    use me_platform::MouseButton::Left;
    use me_scene::{CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasEntityBinding as Binding, UiCanvas, UiShadow};
    use me_ui::pointer::PointerAction;

    let place = |x, y: f32, width, height| RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0],
        size_delta: [width, height], anchored_position: [x, -y], ..Default::default() };
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let target = OffscreenCaptureTarget::new(&gpu, 400, 300);
    let mut textures = BindlessTextureTable::new(&gpu, 8);
    let mut atlas = GlyphAtlas::new(&gpu, 256);
    let renderer = OrderedQuadRenderer::new(&gpu, target.format, &textures);
    let mut text = TextEngine::new();
    let mut world = World::new();
    let mut runtime = CanvasRuntime::default();
    let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let clip = world.spawn((ParentEntity(root), place(80.0, 156.0, 140.0, 32.0), RectMask2D::default())).id();
    let bright_image = UiImage { color: [1.0, 0.0, 1.0, 1.0], ..Default::default() };
    let bar = world.spawn((ParentEntity(clip), place(-40.0, 4.0, 200.0, 24.0), bright_image.clone(), UiScrollbar {
        value: 0.5, axis: ScrollbarAxis::Horizontal, ..Default::default()
    })).id();
    let handle_position = place(140.0, 4.0, 28.0, 16.0);
    let handle = world.spawn((ParentEntity(bar), handle_position, bright_image.clone(), UiShadow::default())).id();
    world.get_mut::<UiScrollbar>(bar).unwrap().handle_rect = Binding::bind(handle);
    let broken = world.spawn((ParentEntity(root), place(260.0, 40.0, 24.0, 200.0), UiScrollbar {
        scroll_rect: Binding::Missing(57), ..Default::default()
    })).id();
    let broken_handle = world.spawn((ParentEntity(broken), place(0.0, 0.0, 24.0, 220.0), bright_image.clone())).id();
    world.get_mut::<UiScrollbar>(broken).unwrap().handle_rect = Binding::bind(broken_handle);
    runtime.begin_play(&mut world);
    let viewport = CanvasViewport::from_target(400, 300, 1.0);
    runtime.layout_frame(&mut world, viewport);

    let mut capture = |runtime: &CanvasRuntime, world: &World| {
        let mut stream = Vec::new();
        runtime.append_primitives(world, &gpu, &mut atlas, &mut text, |_, _, _| None, &mut stream);
        assert!(!stream.iter().any(|part| matches!(part, OrderedPrimitive::CanvasEffect(_) | OrderedPrimitive::MaskedEffect { .. })));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        renderer.render_canvas_primitives(&gpu, &mut encoder, &mut textures, OrderedPrimitivePass {
            target: &target.view, space: OrderedQuadSpace::Screen([400, 300]), primitives: &stream,
            glyph_atlas: Some(&atlas), clear: Some(wgpu::Color::TRANSPARENT),
        }, None, None);
        gpu.queue.submit([encoder.finish()]);
        target.readback_rgba8(&gpu).unwrap()
    };
    let pixel = |bytes: &[u8], x: usize, y: usize| -> [u8; 4] { let i = (y * 400 + x) * 4; bytes[i..i + 4].try_into().unwrap() };
    let initial = capture(&runtime, &world);
    assert_eq!(pixel(&initial, 79, 172), [0; 4]);
    assert_eq!(pixel(&initial, 125, 173), HANDLE);
    assert_eq!(pixel(&initial, 185, 171), TRACK);
    assert_eq!(pixel(&initial, 272, 247), [0; 4]);
    assert_eq!(runtime.frame().hit_test_detail([125.5, 173.5]).map(|hit| hit.entity), Some(bar));
    assert!(runtime.frame().hit_test_detail([79.5, 172.5]).is_none());
    assert!(runtime.frame().hit_test_detail([220.0, 172.0]).is_none());
    let warm = |p: [u8; 4]| p[0] > 120 && p[0].saturating_sub(p[2]) > 20;
    let label_rows = (40..240).filter(|&y| (260..284).any(|x| warm(pixel(&initial, x, y)))).count();
    assert!(label_rows > 24, "vertical diagnostic occupied {label_rows} rows");
    assert_eq!(pixel(&initial, 272, 50), TRACK);

    let mut time = 0;
    let mut input = |runtime: &mut CanvasRuntime, world: &mut World, action, position| {
        time += 1;
        runtime.route_pointer(world, CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position: Some(position), time })
    };
    input(&mut runtime, &mut world, PointerAction::Move, [125.5, 173.5]);
    assert_eq!(pixel(&capture(&runtime, &world), 125, 173), HOVER);
    input(&mut runtime, &mut world, PointerAction::Press(Left), [125.5, 173.5]);
    let pressed = capture(&runtime, &world);
    assert_eq!(pixel(&pressed, 125, 173), PRESS);
    assert_eq!(runtime.focused_entity(), Some(bar));
    assert_eq!([pixel(&pressed, 82, 161), pixel(&pressed, 82, 162), pixel(&pressed, 82, 163)], [FOCUS, FOCUS, PRESS]);
    assert_eq!(runtime.frame().scrollbar_status(bar).unwrap().progress, 0.5);
    input(&mut runtime, &mut world, PointerAction::Move, [245.5, 174.5]);
    assert_eq!(pixel(&capture(&runtime, &world), 205, 173), PRESS);
    input(&mut runtime, &mut world, PointerAction::Cancel, [245.5, 174.5]);
    assert_ne!(pixel(&capture(&runtime, &world), 205, 173), PRESS);

    world.get_mut::<UiScrollbar>(bar).unwrap().size = 1.0;
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(pixel(&capture(&runtime, &world), 125, 173), NO_TRAVEL);
    world.get_mut::<UiScrollbar>(bar).unwrap().interactable = false;
    runtime.layout_frame(&mut world, viewport);
    assert_eq!(pixel(&capture(&runtime, &world), 125, 173), DISABLED);
    assert_eq!(*world.get::<RectTransform>(handle).unwrap(), handle_position);
    assert_eq!(world.get::<UiImage>(handle).unwrap(), &bright_image);
}
