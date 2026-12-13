use super::*;
use me_base::ImageFillMethod;
use me_scene::{UiImageGradientDirection, UiImageLinearGradient};

fn colors() -> UiImageLinearGradient {
    UiImageLinearGradient { start_color: [1.0, 0.0, 0.0, 1.0], end_color: [0.0, 0.0, 1.0, 1.0], ..Default::default() }
}

fn alpha_gradient() -> UiImageLinearGradient {
    UiImageLinearGradient { start_color: [1.0, 1.0, 1.0, 0.0], end_color: [1.0; 4], ..Default::default() }
}

fn assert_pixel(actual: [u8; 4], expected: [u8; 4]) {
    assert!(actual.into_iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1), "actual {actual:?}, expected {expected:?}");
}

fn srgb(t: f32) -> u8 {
    ((if t <= 0.0031308 { 12.92 * t } else { 1.055 * t.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as u8
}

#[test]
fn canvas_image_gradient_inspector_uses_control_tint_and_straight_alpha() {
    let mut world = World::new();
    let root = world.spawn(UiCanvas::default()).id();
    let gradient = UiImageLinearGradient { direction: UiImageGradientDirection::Vertical, reverse: true,
        start_color: [0.5, 0.0, 0.0, 0.0], end_color: [0.0, 0.0, 1.0, 1.0] };
    let image = UiImage { color: [1.0, 0.5, 1.0, 0.5], linear_gradient: Some(gradient), ..Default::default() };
    let node = world.spawn((ParentEntity(root), rect(8.0, 8.0, 4.0, 4.0), image, CanvasGroup { alpha: 0.5, ..Default::default() },
        me_scene::UiButton { normal_color: [1.0, 1.0, 1.0, 0.5], ..Default::default() })).id();
    let mut runtime = CanvasRuntime::default();
    runtime.layout_frame(&mut world, CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0));
    let tint = runtime.effective_image_tint(&world, node).unwrap();
    assert_eq!(tint, [1.0, 0.5, 1.0, 0.25]);
    let rgba = crate::evaluate_image_gradient(&gradient, tint, [0.1, 0.75]).unwrap();
    assert!((rgba[0] - 0.75 * 0.21404114).abs() < 1.0e-6);
    assert_eq!(rgba[1..], [0.0, 0.25, 0.0625]);
}

#[test]
fn canvas_image_gradient_pixels_and_geometry() {
    let mut probe = Probe::new();
    let texture = probe.textures.upload_rgba8(&probe.gpu, 4, 4, &[255; 64], true);
    let sprite = CanvasSprite { texture, rect_px: [0, 0, 4, 4], texture_size: [4, 4], border: [1.0; 4], filter: QuadFilter::Nearest, ..Default::default() };
    let node = probe.world.spawn((ParentEntity(probe.root), rect(8.0, 8.0, 4.0, 4.0), UiImage::default())).id();
    let expected = [[240, 0, 99, 255], [207, 0, 165, 255], [165, 0, 207, 255], [99, 0, 240, 255]];
    for textured in [false, true] {
        let sample = textured.then_some(sprite);
        probe.world.get_mut::<UiImage>(node).unwrap().sprite_path = if textured { "half".into() } else { String::new() };
        for direction in [UiImageGradientDirection::Horizontal, UiImageGradientDirection::Vertical] {
            for reverse in [false, true] {
                probe.world.get_mut::<UiImage>(node).unwrap().linear_gradient = Some(UiImageLinearGradient { direction, reverse, ..colors() });
                let (pixels, stats) = probe.capture(sample);
                assert_eq!(stats, CanvasEffectStats::default());
                for y in 0..4 {
                    for x in 0..4 {
                        let index = if direction == UiImageGradientDirection::Horizontal { x } else { y };
                        assert_pixel(pixel(&pixels, 8 + x, 8 + y), expected[if reverse { 3 - index } else { index } as usize]);
                    }
                }
            }
        }
        probe.world.get_mut::<UiImage>(node).unwrap().linear_gradient = Some(UiImageLinearGradient { start_color: [1.0, 0.0, 0.0, 0.0], ..colors() });
        let pixels = probe.capture(sample).0;
        for (x, expected) in [[93, 0, 34, 32], [133, 0, 105, 96], [133, 0, 168, 159], [93, 0, 227, 223]].into_iter().enumerate() {
            assert_pixel(pixel(&pixels, 8 + x as u32, 9), expected);
        }
        probe.world.get_mut::<UiImage>(node).unwrap().linear_gradient = None;
        let baseline = probe.capture(sample).0;
        probe.world.get_mut::<UiImage>(node).unwrap().linear_gradient = Some(UiImageLinearGradient { end_color: [1.0; 4], ..Default::default() });
        assert_eq!(probe.capture(sample).0, baseline);
    }

    probe.world.entity_mut(node).insert(rect(8.0, 8.0, 9.0, 4.0));
    for mode in [SpriteDrawMode::Sliced, SpriteDrawMode::Tiled, SpriteDrawMode::Simple, SpriteDrawMode::Filled] {
        let mut image = probe.world.get_mut::<UiImage>(node).unwrap();
        image.draw_mode = mode;
        image.preserve_aspect = mode == SpriteDrawMode::Simple;
        image.fill = ImageFillConfig { method: ImageFillMethod::Horizontal, amount: 0.5, ..ImageFillConfig::DEFAULT };
        image.linear_gradient = Some(colors());
        let drawn = probe.capture(Some(sprite)).0;
        probe.world.get_mut::<UiImage>(node).unwrap().linear_gradient = None;
        let baseline = probe.capture(Some(sprite)).0;
        let visible = (0..9).filter(|&x| pixel(&baseline, x + 8, 9)[3] == 255).count();
        if matches!(mode, SpriteDrawMode::Sliced | SpriteDrawMode::Tiled) { assert_eq!(visible, 9); }
        else { assert!((4..=5).contains(&visible)); }
        for x in 0..9 {
            let t = (x as f32 + 0.5) / 9.0;
            let expected = if pixel(&baseline, x + 8, 9)[3] == 0 { CLEAR } else { [srgb(1.0 - t), 0, srgb(t), 255] };
            assert_pixel(pixel(&drawn, x + 8, 9), expected);
        }
    }
    probe.world.get_mut::<UiImage>(node).unwrap().linear_gradient = Some(colors());
    let missing = probe.capture(None).0;
    probe.world.get_mut::<UiImage>(node).unwrap().linear_gradient = None;
    assert_eq!(probe.capture(None).0, missing);

    let mut image = probe.world.get_mut::<UiImage>(node).unwrap();
    image.draw_mode = SpriteDrawMode::Simple;
    image.preserve_aspect = false;
    image.color = [128.0 / 255.0, 1.0, 128.0 / 255.0, 0.5];
    image.linear_gradient = Some(colors());
    probe.world.entity_mut(node).insert((rect(8.0, 8.0, 4.0, 4.0), CanvasGroup { alpha: 0.5, ..Default::default() }));
    let texture = probe.textures.upload_rgba8(&probe.gpu, 1, 1, &[255, 255, 128, 255], true);
    let sprite = CanvasSprite { texture, filter: QuadFilter::Nearest, ..Default::default() };
    let expected = [[61, 0, 5, 64], [52, 0, 14, 64], [39, 0, 21, 64], [19, 0, 26, 64]];
    let pixels = probe.capture(Some(sprite)).0;
    for (x, expected) in expected.into_iter().enumerate() { assert_pixel(pixel(&pixels, x as u32 + 8, 9), expected); }
}

#[test]
fn canvas_image_gradient_render_texture_consumer_uses_image_coordinates() {
    use me_render::{RenderTextureFrameState, RenderTextureState, RenderTextureStatus};
    let mut probe = Probe::new();
    let guid = AssetGuid::from_hash(b"Canvas gradient Render Texture");
    let node = probe.world.spawn((ParentEntity(probe.root), rect(8.0, 8.0, 8.0, 4.0), UiImage {
        render_texture_guid: Some(guid), preserve_aspect: true, linear_gradient: Some(colors()), ..Default::default()
    })).id();
    let texture = probe.textures.upload_rgba8(&probe.gpu, 1, 1, &[255; 4], true);
    let mut state = RenderTextureFrameState::new(1);
    state.set_consumer(node, RenderTextureState { guid: Some(guid), status: RenderTextureStatus::LiveProduced, ..Default::default() });
    state.set_sample(guid, CanvasSprite { texture, filter: QuadFilter::Nearest, ..Default::default() });
    probe.world.insert_resource(state);
    let pixels = probe.capture(None).0;
    for x in 0..8 {
        let t = (x as f32 + 0.5) / 8.0;
        let expected = if (2..6).contains(&x) { [srgb(1.0 - t), 0, srgb(t), 255] } else { CLEAR };
        assert_pixel(pixel(&pixels, x + 8, 9), expected);
    }
    let mut image = probe.world.get_mut::<UiImage>(node).unwrap();
    image.linear_gradient = Some(UiImageLinearGradient { direction: UiImageGradientDirection::Unknown, ..colors() });
    let invalid = probe.capture(None).0;
    probe.world.get_mut::<UiImage>(node).unwrap().linear_gradient = None;
    assert_eq!(probe.capture(None).0, invalid);
}

#[test]
fn canvas_image_gradient_effects_and_mask_isolation() {
    let mut probe = Probe::new();
    let root = probe.root;
    let graphic = probe.world.spawn((ParentEntity(root), rect(8.0, 8.0, 4.0, 4.0),
        UiImage { linear_gradient: Some(alpha_gradient()), ..Default::default() }, UiShadow { offset: [4.0, 0.0], ..shadow() })).id();
    let (pixels, stats) = probe.capture(None);
    assert_eq!(stats.coverage_hosts, 1);
    for (x, alpha) in [32, 96, 159, 223].into_iter().enumerate() {
        assert_pixel(pixel(&pixels, 12 + x as u32, 9), [srgb(alpha as f32 / 255.0), 0, 0, alpha]);
    }
    probe.world.entity_mut(graphic).remove::<UiShadow>().insert(UiOutline { width: 1.0, ..outline() });
    assert_pixel(pixel(&probe.capture(None).0, 12, 9), [0, 240, 240, 223]);

    let alphas = [255, 0, 128, 255];
    let rgba: Vec<_> = alphas.into_iter().flat_map(|alpha| [255, 255, 255, alpha]).collect();
    let texture = probe.textures.upload_rgba8(&probe.gpu, 4, 1, &rgba, true);
    let sprite = CanvasSprite { texture, rect_px: [0, 0, 4, 1], texture_size: [4, 1], filter: QuadFilter::Nearest, ..Default::default() };
    let mut assets = CanvasMaskAssets::default();
    assets.insert_probe("half", sprite, &alphas);
    probe.world.insert_resource(assets);
    let source = probe.world.spawn((ParentEntity(root), rect(16.0, 8.0, 4.0, 4.0), UiImage { sprite_path: "half".into(), ..Default::default() })).id();
    let transparent = UiImageLinearGradient { start_color: [0.0; 4], end_color: [0.0; 4], reverse: true, ..Default::default() };
    probe.world.entity_mut(source).insert(UiMask { alpha_cutoff: 128.0 / 255.0, ..Default::default() });
    probe.world.spawn((ParentEntity(source), rect(0.0, 0.0, 4.0, 2.0), UiImage { color: [0.0, 1.0, 0.0, 1.0], ..Default::default() }));
    for (show, cull) in [(false, true), (true, false), (true, true)] {
        probe.world.get_mut::<UiMask>(source).unwrap().show_mask_graphic = show;
        probe.world.entity_mut(source).insert(me_scene::CanvasRendererSettings { cull_transparent_mesh: cull, ..Default::default() });
        probe.world.get_mut::<UiImage>(source).unwrap().linear_gradient = None;
        let baseline = probe.capture(Some(sprite)).0;
        probe.world.get_mut::<UiImage>(source).unwrap().linear_gradient = Some(transparent);
        let stream = probe.stream(Some(sprite));
        let mut trace = MaskTrace::default();
        let (pixels, _) = probe.render_with_trace(&stream, Some(OrderedPassTrace { label: "Canvas Image gradient mask", writes: None, draws: &mut trace }));
        assert_eq!(trace.0.iter().filter_map(|draw| draw.stencil.filter(|state| state.writes())).collect::<Vec<_>>(),
            [CanvasStencilState::Push { parent_depth: 0, show_graphic: show && !cull }, CanvasStencilState::Pop { depth: 1 }]);
        for (x, expected) in [GREEN, CLEAR, GREEN, GREEN].into_iter().enumerate() {
            let x = 16 + x as u32;
            assert_eq!(pixel(&pixels, x, 9), expected);
            assert_eq!(pixel(&pixels, x, 9), pixel(&baseline, x, 9));
            assert_eq!(pixel(&pixels, x, 11), CLEAR);
        }
    }
}
