use super::*;

const BLUE: [u8; 4] = [0, 0, 255, 255];

#[test]
fn sliced_tiled_image_pixels_and_mask_follow_center_and_density() {
    let mut probe = Probe::new();
    let row = [RED, GREEN, BLUE, WHITE].concat();
    let texture = probe.textures.upload_rgba8(&probe.gpu, 4, 4, &row.repeat(4), true);
    let sprite = CanvasSprite { texture, rect_px: [0, 0, 4, 4], texture_size: [4; 2],
        filter: QuadFilter::Nearest, border: [1.0; 4], ..Default::default() };
    let image = UiImage { sprite_path: "half".into(), draw_mode: SpriteDrawMode::Sliced,
        pixels_per_unit_multiplier: 0.5, ..Default::default() };
    // A six-pixel interior samples each of the two texels three times without
    // placing any pixel center on the nearest-filter tie. Tiling ends halfway
    // through the second repeat, so its last two samples must both be green.
    let node = probe.world.spawn((ParentEntity(probe.root), rect(8.0, 8.0, 10.0, 9.0), image)).id();
    let read_row = |pixels: &[u8], y: u32| std::array::from_fn::<_, 10, _>(|x| pixel(pixels, 8 + x as u32, 8 + y));
    let stretched = [RED, RED, GREEN, GREEN, GREEN, BLUE, BLUE, BLUE, WHITE, WHITE];
    let repeated = [RED, RED, GREEN, GREEN, BLUE, BLUE, GREEN, GREEN, WHITE, WHITE];
    let hollow = [RED, RED, CLEAR, CLEAR, CLEAR, CLEAR, CLEAR, CLEAR, WHITE, WHITE];
    for (mode, expected) in [(SpriteDrawMode::Sliced, stretched), (SpriteDrawMode::Tiled, repeated)] {
        probe.world.get_mut::<UiImage>(node).unwrap().draw_mode = mode;
        for fill in [true, false] {
            probe.world.get_mut::<UiImage>(node).unwrap().fill_center = fill;
            let pixels = probe.capture(Some(sprite)).0;
            assert_eq!(read_row(&pixels, 1), expected);
            assert_eq!(read_row(&pixels, 2), if fill { expected } else { hollow });
            assert_eq!(read_row(&pixels, 7), expected);
        }
    }

    let mut assets = CanvasMaskAssets::default();
    assets.insert_probe("half", sprite, &[255; 16]);
    probe.world.insert_resource(assets);
    // Keep odd dimensions for the independent mask and hit-test boundary checks.
    probe.world.entity_mut(node).insert((
        rect(8.0, 8.0, 11.0, 9.0),
        UiMask { show_mask_graphic: false, ..Default::default() },
    ));
    let child = probe.world.spawn((ParentEntity(node), rect(0.0, 0.0, 11.0, 9.0),
        UiImage { color: [0.0, 1.0, 0.0, 1.0], ..Default::default() })).id();
    for mode in [SpriteDrawMode::Sliced, SpriteDrawMode::Tiled] {
        probe.world.get_mut::<UiImage>(node).unwrap().draw_mode = mode;
        let pixels = probe.capture(Some(sprite)).0;
        for (x, y, visible) in [(1, 4, true), (2, 4, false), (8, 6, false), (9, 4, true), (5, 7, true)] {
            assert_eq!(pixel(&pixels, 8 + x, 8 + y), if visible { GREEN } else { CLEAR });
            let hit = probe.runtime.frame().hit_test_detail([8.5 + x as f32, 8.5 + y as f32]);
            assert_eq!(hit.is_some_and(|hit| hit.entity == child), visible);
        }
    }
}
