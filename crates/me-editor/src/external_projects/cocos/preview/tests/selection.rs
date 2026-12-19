use image::Rgba;

use super::*;

fn quad(image: RgbaImage) -> Sprite {
    let (width, height) = image.dimensions();
    Sprite {
        mapping: Mapping::Simple,
        frame: textures::Frame {
            image: Arc::new(image),
            crop: [0, 0, width, height],
            original_size: Vec2::new(width as f32, height as f32),
            offset: Vec2::ZERO,
            nearest: [true; 2],
        },
        world: Mat4::IDENTITY,
        min: Vec2::ZERO,
        max: Vec2::splat(4.0),
        color: [255; 4],
    }
}

fn solid() -> Sprite {
    quad(RgbaImage::from_pixel(1, 1, Rgba([255; 4])))
}

fn stack(layers: Vec<(usize, Sprite)>) -> Prepared {
    let (owners, sprites): (Vec<_>, Vec<_>) = layers.into_iter().unzip();
    Prepared {
        path: "selection".into(),
        status: PreviewStatus::Ready,
        issues: Vec::new(),
        sprite_count: sprites.len(),
        label_count: 0,
        spine_layers: 0,
        scene_diagnostic_count: 0,
        camera: Some(PreviewCamera {
            object_id: "camera".into(),
            position: [2.0, 2.0, 10.0],
            half_height: 2.0,
            design_resolution: [4.0, 4.0],
            visibility: u32::MAX,
            clear: [0; 4],
            viewport: [0.0, 0.0, 1.0, 1.0],
            near: 1.0,
            far: 12.0,
            view: Mat4::from_translation(Vec3::new(-2.0, -2.0, -10.0)),
        }),
        owners: owners.into(),
        sprites: sprites.into(),
        coverage: Arc::default(),
        branch: None,
    }
}

#[test]
fn external_preview_pick_uses_top_visible_texel_and_unions_owner_layers() {
    let dot = |x, y| {
        let mut image = RgbaImage::new(4, 4);
        image.put_pixel(x, y, Rgba([255, 255, 255, 128]));
        quad(image)
    };
    let mut invisible = solid();
    invisible.color[3] = 0;
    let scene = stack(vec![(1, solid()), (2, dot(1, 0)), (2, dot(2, 3)), (3, invisible)]);
    let visible = BTreeSet::new();
    assert_eq!(scene.pick([4, 4], [1.99, 0.99], &visible), Some(2));
    assert_eq!(scene.pick([4, 4], [2.5, 3.5], &visible), Some(2));
    assert_eq!(scene.pick([4, 4], [2.5, 0.5], &visible), Some(1));
    assert_eq!(scene.pick([4, 4], [1.5, 0.5], &BTreeSet::from([2])), Some(1));
    assert_eq!(scene.owner_bounds([4, 4], 2, &visible), Some([1.0, 0.0, 2.0, 4.0]));
    assert_eq!(scene.owner_bounds([4, 4], 2, &BTreeSet::from([2])), None);
    assert_eq!(scene.owner_bounds([8, 8], 2, &visible), Some([2.0, 0.0, 4.0, 8.0]));
    assert_eq!(scene.owner_bounds([4, 4], 3, &visible), None);
    for point in [[-0.1, 0.0], [0.0, 4.0], [4.0, 0.0], [f32::NAN, 1.0]] {
        assert_eq!(scene.pick([4, 4], point, &visible), None);
    }
    assert_eq!(scene.pick([2049, 2], [1.0, 1.0], &visible), None);
    assert_eq!(scene.owner_bounds([0, 2], 2, &visible), None);
}

#[test]
fn external_preview_pick_matches_rotated_bar_depth_clip_and_letterboxing() {
    let mut sprite = solid();
    sprite.world = Mat4::from_cols(Vec4::Y, -Vec4::X - Vec4::Z, Vec4::Z, Vec4::W + 4.0 * Vec4::X);
    sprite.mapping = Mapping::Bar {
        vertical: false,
        start: 0.0,
        end: 0.5,
    };
    let scene = stack(vec![(5, sprite)]);
    let visible = BTreeSet::new();
    let pixels = scene.render(8, 4, 1.0).unwrap().pixels.unwrap();
    for (x, y, rgba) in pixels.enumerate_pixels() {
        let owner = scene.pick([8, 4], [x as f32, y as f32], &visible);
        assert_eq!(owner, (rgba[3] != 0).then_some(5));
    }
    assert_eq!(scene.owner_bounds([8, 4], 5, &visible), Some([4.0, 2.0, 2.0, 2.0]));
}

#[test]
fn external_preview_pick_replays_budget_cutoff_after_hiding_an_owner() {
    let scene = stack((1..=16).map(|owner| (owner, solid())).collect());
    let size = [2048, 2048];
    let visible = BTreeSet::new();
    let masked = BTreeSet::from([1]);
    // At 2048² only fifteen complete layers fit into the 64M sample budget.
    assert_eq!(scene.pick(size, [5.0, 8.0], &visible), Some(15));
    assert_eq!(scene.pick(size, [5.0, 8.0], &masked), Some(16));
    assert_eq!(scene.owner_bounds(size, 16, &masked), Some([0.0, 0.0, 2048.0, 2048.0]));
    assert_eq!(scene.owner_bounds(size, 16, &visible), None);
}
