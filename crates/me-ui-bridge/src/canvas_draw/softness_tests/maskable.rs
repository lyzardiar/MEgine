//! Exercise the production Canvas stream with the same offscreen renderer as the softness suite.

use super::*;
use me_scene::{CanvasRendererSettings, UiRawImage, UiText};

fn bypass() -> CanvasRendererSettings { CanvasRendererSettings { maskable: false, ..Default::default() } }

#[test]
fn canvas_renderer_maskable_nested_stencil_soft_rect_and_sibling_restore() {
    let mut capture = Capture::new();
    let mut world = World::new();
    let mut assets = CanvasMaskAssets::default();
    for (path, size, alpha) in [("left", [2, 1], 0u8), ("top", [1, 2], 51u8)] {
        let [w, h] = size;
        let texture = capture.textures.upload_rgba8(&capture.gpu, w, h, &[255, 255, 255, 255, 255, 255, 255, alpha], true);
        let sprite = CanvasSprite { texture, rect_px: [0, 0, w, h], texture_size: size, filter: QuadFilter::Nearest, ..Default::default() };
        assets.insert_probe(path, sprite, &[255, alpha]);
    }
    world.insert_resource(assets);
    let root = root(&mut world, CanvasRenderMode::ScreenSpaceOverlay, None, Mat4::IDENTITY);
    let soft = world.spawn((ParentEntity(root), SiblingIndex(0), rect(40.0, 32.0, 64.0, 64.0),
        RectMask2D { softness: [9, 0], ..Default::default() })).id();
    let outer = world.spawn((ParentEntity(soft), rect(0.0, 0.0, 64.0, 64.0),
        UiMask { show_mask_graphic: false, ..Default::default() }, UiImage { sprite_path: "left".into(), ..Default::default() })).id();
    let inner = world.spawn((ParentEntity(outer), SiblingIndex(0), rect(-16.0, 4.0, 96.0, 44.0),
        UiMask { alpha_cutoff: 0.5, show_mask_graphic: true, ..Default::default() },
        UiImage { sprite_path: "top".into(), color: [1.0, 0.0, 0.0, 1.0], ..Default::default() })).id();
    world.spawn((ParentEntity(inner), SiblingIndex(0), rect(0.0, 8.0, 96.0, 5.0), UiImage::default()));
    let raw = world.spawn((ParentEntity(inner), SiblingIndex(1), rect(0.0, 14.0, 96.0, 5.0), UiRawImage::default(), white_button())).id();
    world.spawn((ParentEntity(inner), SiblingIndex(2), rect(0.0, 24.0, 96.0, 5.0), UiImage::default()));
    world.spawn((ParentEntity(outer), SiblingIndex(1), rect(-16.0, 38.0, 96.0, 5.0), UiImage::default()));
    world.spawn((ParentEntity(root), SiblingIndex(1), rect(24.0, 84.0, 96.0, 5.0), UiImage::default()));
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0));
    let (_, baseline) = capture.frame(&runtime, &world, SIZE);
    gray(&baseline, SIZE[0], [30, 52], 0);
    gray(&baseline, SIZE[0], [90, 52], 0);

    // A paint-only change must work on the very same layout snapshot.
    world.entity_mut(inner).insert(bypass());
    world.entity_mut(raw).insert(bypass());
    let (stream, rgba) = capture.frame(&runtime, &world, SIZE);
    let boundaries = stream.iter().filter_map(|p| match p {
        OrderedPrimitive::MaskPush { parent_depth, show_graphic, .. } => {
            assert!(!*show_graphic);
            Some(i32::from(*parent_depth) + 1)
        }
        OrderedPrimitive::MaskPop { depth, .. } => Some(-i32::from(*depth)),
        _ => None,
    }).collect::<Vec<_>>();
    assert_eq!(boundaries, [1, 2, -2, -1]);
    for (x, y) in [(30, 38), (44, 38), (90, 38), (90, 46)] {
        let i = ((y * SIZE[0] + x) * 4) as usize;
        assert_eq!(&rgba[i..i + 4], &[255, 0, 0, 255], "mask graphic at {x},{y}");
    }
    for x in [30, 44, 52, 90] {
        gray(&rgba, SIZE[0], [x, 52], 255); // RawImage inside both stencil layers
        gray(&rgba, SIZE[0], [x, 62], 0);   // own source alpha 51/255 fails cutoff for both color and child
        gray(&rgba, SIZE[0], [x, 86], 255); // after both pops
    }
    gray(&rgba, SIZE[0], [52, 46], 255);
    for (x, value) in [(30, 0), (44, 188), (52, 255), (90, 0)] {
        gray(&rgba, SIZE[0], [x, 72], value); // sibling still has outer stencil and softness
    }
    let frame = runtime.frame();
    assert_eq!(frame.node(raw).unwrap().stencil_depth(), 2);
    assert_eq!(frame.hit_test_detail([52.5, 52.5]).unwrap().entity, raw);
    assert!(frame.hit_test_detail([30.5, 52.5]).is_none());
    assert!(frame.hit_test_detail([90.5, 52.5]).is_none());
    world.entity_mut(inner).remove::<CanvasRendererSettings>();
    world.entity_mut(raw).insert(CanvasRendererSettings::default());
    let (_, restored) = capture.frame(&runtime, &world, SIZE);
    assert_eq!(baseline, restored);
}

#[test]
fn canvas_renderer_maskable_empty_chain_preserves_viewport_text_and_hit_bounds() {
    let mut world = World::new();
    let root = root(&mut world, CanvasRenderMode::ScreenSpaceOverlay, None, Mat4::IDENTITY);
    let hard = world.spawn((ParentEntity(root), rect(40.0, 32.0, 20.0, 20.0), RectMask2D::default())).id();
    let empty = world.spawn((ParentEntity(hard), rect(60.0, 0.0, 20.0, 20.0),
        RectMask2D { softness: [4, 4], ..Default::default() })).id();
    let image = world.spawn((ParentEntity(empty), rect(-115.0, 0.0, 40.0, 20.0), UiImage::default(), white_button(), bypass())).id();
    let label = world.spawn((ParentEntity(empty), rect(-10.0, 0.0, 64.0, 42.0), UiText::default(), bypass())).id();
    let child = world.spawn((ParentEntity(image), rect(0.0, 0.0, 40.0, 20.0), UiImage::default())).id();
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0));
    let frame = runtime.frame();
    assert!(frame.clipped_out(image) && frame.clipped_out(label) && frame.clipped_out(child));
    assert!(frame.hit_test_detail([10.0, 42.0]).is_none());
    let commands = runtime.draw_commands(&world, |_, _, _| None);
    assert_eq!(commands.len(), 2);
    let paint = commands.iter().find(|c| c.entity == image).unwrap();
    assert_eq!(paint.clip.x, 0.0);
    assert_eq!(paint.clip.width, SIZE[0] as f32);
    let text = commands.iter().find(|c| c.entity == label).unwrap();
    assert_eq!(text.font_entity(), Some(label));
    assert_eq!(text.clip, text.rect);
    world.entity_mut(image).remove::<CanvasRendererSettings>();
    world.entity_mut(label).insert(CanvasRendererSettings::default());
    assert!(runtime.draw_commands(&world, |_, _, _| None).is_empty());
}

#[test]
fn canvas_renderer_maskable_projected_image_retains_child_clip() {
    use CanvasRenderMode::{ScreenSpaceCamera, WorldSpace};
    let mut capture = Capture::new();
    for mode in [ScreenSpaceCamera, WorldSpace] {
        let mut world = World::new();
        let camera = camera(&mut world, ExtractedCamera::from_pose_ortho(Vec3::X * 160.0, Vec3::NEG_Z, Vec3::Y, 90.0, ASPECT));
        let transform = Mat4::from_scale_rotation_translation(Vec3::new(2.0, 2.0, 1.0), me_base::Quat::IDENTITY, Vec3::new(0.0, 0.0, -80.0));
        let root = root(&mut world, mode, Some(camera), transform);
        let mask = world.spawn((ParentEntity(root), rect(40.0, 32.0, 64.0, 48.0), RectMask2D { softness: [9, 0], ..Default::default() })).id();
        let image = world.spawn((ParentEntity(mask), rect(-12.0, 0.0, 88.0, 20.0), UiImage::default(), bypass())).id();
        world.spawn((ParentEntity(image), rect(0.0, 24.0, 88.0, 20.0), UiImage::default()));
        let mut runtime = CanvasRuntime::default();
        runtime.layout_frame(&mut world, CanvasView::new(0, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0), Some(camera)));
        let (_, rgba) = capture.frame(&runtime, &world, SIZE);
        for (x, masked) in [(32, 0), (44, 188), (60, 255), (112, 0)] {
            gray(&rgba, SIZE[0], [x, 42], 255);
            gray(&rgba, SIZE[0], [x, 64], masked);
        }
    }
}
