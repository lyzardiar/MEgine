use me_app::{App, CorePlugin};
use me_asset::{CookedTexture, CookedTextureFormat, SpriteFilterMode, SpriteImportSettings, SpriteKey, cooker::MipSlice};
use me_base::{AssetGuid, SpriteDrawMode, SpriteTileMode, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, SceneActive};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig, OrderedQuad, QuadFilter};
use me_render::{Camera3D, CameraClearFlags, CameraProjection, CanvasOverlay, ExtractedScene, MeshRenderer, RenderPlugin, SceneRenderer, SpriteAdaptivePreview, SpriteRenderer, SpriteTexture};
use me_render::sprite_assets::LoadedSprite;

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.resource_mut::<ExtractedScene>().aspect = 1.0;
    app
}

fn spawn_sprite(app: &mut App, layer: &str, order: i32, z: f32, preorder: u32) -> Entity {
    app.world.spawn((SpriteRenderer { sorting_layer: layer.into(), order_in_layer: order, ..Default::default() },
        LocalTransform::from_translation(Vec3::new(0.0, 0.0, z)), HierarchyOrder(preorder))).id()
}

#[test]
fn extracts_stable_sort_keys_and_hierarchy_activity() {
    let mut app = app();
    let foreground = spawn_sprite(&mut app, "Foreground", -999, -20.0, 1);
    let sibling_last = spawn_sprite(&mut app, "Gameplay", 0, 1.00002, 11);
    let low_z = spawn_sprite(&mut app, "Gameplay", 0, 0.9, 12);
    let sibling_first = spawn_sprite(&mut app, "Gameplay", 0, 1.00001, 10);
    let negative = spawn_sprite(&mut app, "Gameplay", -7, 40.0, 13);
    let unknown = spawn_sprite(&mut app, "Missing", 20, 0.0, 14);
    let hidden = spawn_sprite(&mut app, "Overlay2D", 0, 0.0, 15);
    let inactive_parent = app.world.spawn((LocalTransform::default(), SceneActive(false))).id();
    let intermediate = app.world.spawn((LocalTransform::default(), ParentEntity(inactive_parent))).id();
    app.world.entity_mut(hidden).insert(ParentEntity(intermediate));
    let disabled = spawn_sprite(&mut app, "Overlay2D", 0, 0.0, 16);
    app.world.get_mut::<SpriteRenderer>(disabled).unwrap().enabled = false;
    let camera = app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, ..Default::default() },
        LocalTransform::from_translation(Vec3::Z * 10.0), ParentEntity(inactive_parent), me_ecs::WorldTransform::default())).id();

    app.tick(0.0);
    let frame = app.world.resource::<ExtractedScene>();
    assert_eq!(frame.camera.projection, CameraProjection::Perspective);
    assert_eq!(frame.sprites.iter().map(|s| s.entity).collect::<Vec<_>>(),
        [unknown, negative, low_z, sibling_first, sibling_last, foreground]);
    assert_eq!(frame.sprites[3].sort_key.2, frame.sprites[4].sort_key.2);

    app.world.entity_mut(inactive_parent).insert(SceneActive(true));
    app.tick(0.0);
    let frame = app.world.resource::<ExtractedScene>();
    assert_eq!(frame.camera.projection, CameraProjection::Orthographic);
    assert_eq!(frame.sprites.last().unwrap().entity, hidden);
    app.world.get_mut::<Camera3D>(camera).unwrap().active = false;
    app.tick(0.0);
    assert_eq!(app.world.resource::<ExtractedScene>().camera.projection, CameraProjection::Perspective);
}

#[test]
fn adaptive_preview_extraction_is_entity_scoped_and_preserves_sort_order() {
    let mut app = app();
    let front = spawn_sprite(&mut app, "Foreground", -10, -4.0, 1);
    let back = spawn_sprite(&mut app, "Gameplay", 10, 0.0, 2);
    let sprite = SpriteRenderer { draw_mode: SpriteDrawMode::Tiled, tile_mode: SpriteTileMode::Adaptive,
        size: Some([21.5, 14.0]), ..app.world.get::<SpriteRenderer>(front).unwrap().clone() };
    app.world.entity_mut(front).insert(sprite.clone());
    let lease = std::sync::Arc::new(());
    app.world.insert_resource(SpriteAdaptivePreview(front, 0.75, std::sync::Arc::downgrade(&lease)));
    app.tick(0.0);
    let frame = app.world.resource::<ExtractedScene>();
    assert_eq!(frame.sprites.iter().map(|sprite| sprite.entity).collect::<Vec<_>>(), [back, front]);
    assert_eq!(frame.sprites[0].adaptive_threshold, 0.5);
    assert_eq!(frame.sprites[1].adaptive_threshold, 0.75);
    assert_eq!(frame.sprites[1].tile_mode, SpriteTileMode::Adaptive);
    assert_eq!(app.world.get::<SpriteRenderer>(front), Some(&sprite));

    drop(lease);
    app.tick(0.0);
    assert_eq!(app.world.resource::<ExtractedScene>().sprites[1].adaptive_threshold, 0.5);
}

#[test]
fn adaptive_atlas_and_source_uv_use_directed_tail_and_full_center_clamp() {
    use me_base::sprite_geometry::{SpriteCenterMode, SpriteGeometry};
    let page = SpriteTexture { rect_px: [32, 16, 16, 12], texture_size: [128, 64], pixels_per_unit: 1.0,
        pivot: [0.25, 0.75], border: [2., 3., 4., 1.], ..Default::default() };
    let source = SpriteTexture { rect_px: [8, 4, 16, 12], texture_size: [32, 24], ..page };
    let geometry = SpriteGeometry::build_adaptive([21.5, 14.], page.size(), page.border, page.pixels_per_unit, [false; 2], 0.5);
    let tail = geometry.quads.iter().find(|quad| quad.target == [12., 1., 17.5, 11.]).unwrap();
    assert_eq!(page.uv_for_source(tail.source), [34. / 128., 17. / 64., 39.5 / 128., 25. / 64.]);
    assert_eq!(page.uv_clamp(tail.sample), [34.5 / 128., 17.5 / 64., 43.5 / 128., 24.5 / 64.]);
    assert_eq!(source.uv_for_source(tail.source), [10. / 32., 5. / 24., 15.5 / 32., 13. / 24.]);
    assert_eq!(source.uv_clamp(tail.sample), [10.5 / 32., 5.5 / 24., 19.5 / 32., 12.5 / 24.]);

    let sprite = SpriteRenderer { draw_mode: SpriteDrawMode::Tiled, tile_mode: SpriteTileMode::Adaptive, size: Some([21.5, 14.]), ..Default::default() };
    assert_eq!(page.local_bounds(sprite.draw_mode, sprite.size).map(|point| point.to_array()), [[-5.375, -10.5], [16.125, 3.5]]);
    for mode in [SpriteDrawMode::Simple, SpriteDrawMode::Filled] {
        assert_eq!(page.local_bounds(mode, Some([31., 21.])).map(|point| point.to_array()), [[-4., -9.], [12., 3.]]);
    }
    assert_eq!(page.geometry_readout(&sprite, None).center_modes, [SpriteCenterMode::Tile, SpriteCenterMode::Stretch]);
    assert_eq!(page.geometry_readout(&sprite, Some(0.75)).center_modes, [SpriteCenterMode::Stretch; 2]);
    for invalid in [[-1., 14.], [f32::NAN, 14.]] {
        let readout = page.geometry_readout(&SpriteRenderer { size: Some(invalid), ..sprite.clone() }, None);
        assert!(readout.invalid_size);
        assert_eq!(readout.size, [16., 12.]);
        assert_eq!(readout.center_modes, [SpriteCenterMode::Stretch; 2]);
    }
}

fn pixel(rgba: &[u8], x: usize, y: usize) -> [u8; 4] {
    rgba[(y * 64 + x) * 4..][..4].try_into().unwrap()
}

#[test]
fn orthographic_capture_composes_sprites_then_canvas() {
    let mut app = app();
    app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
        orthographic_size: 2.0, clear_color: [32.0 / 255.0, 64.0 / 255.0, 128.0 / 255.0, 1.0], ..Default::default() },
        LocalTransform::from_translation(Vec3::Z * 10.0), me_ecs::WorldTransform::default()));
    let back = spawn_sprite(&mut app, "Gameplay", 10, 0.0, 0);
    app.world.get_mut::<SpriteRenderer>(back).unwrap().color = [0.0, 1.0, 0.0, 1.0];
    let front = spawn_sprite(&mut app, "Foreground", -10, 0.0, 1);
    app.world.get_mut::<SpriteRenderer>(front).unwrap().color = [1.0, 0.0, 0.0, 1.0];
    let guid = AssetGuid::from_hash(b"stripe");
    app.world.spawn((SpriteRenderer { sprite_guid: Some(guid), flip_x: true, ..Default::default() },
        LocalTransform::from_translation(Vec3::new(-3.5, -0.5, 0.0)), HierarchyOrder(2)));
    app.tick(0.0);

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.upload_sprite_texture(guid, &CookedTexture {
        width: 2, height: 1, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 2, height: 1, offset: 0, byte_len: 8 }],
        data: vec![255, 0, 0, 255, 0, 0, 255, 255],
    }, SpriteImportSettings { pixels_per_unit: 1.0, pivot: [0.0; 2], filter_mode: SpriteFilterMode::Nearest, ..Default::default() });
    let quads = [OrderedQuad::solid([31.0, 12.0, 5.0, 8.0], [1.0, 1.0, 0.0, 1.0], 0.0, None)];
    let frame = app.world.resource::<ExtractedScene>();
    let (rgba, stats) = renderer.render_headless_capture_with_canvas(frame, 64, 32, CanvasOverlay { quads: &quads, glyph_atlas: None }).unwrap();
    assert_eq!(stats.draw_count, 0);
    assert_eq!(pixel(&rgba, 0, 0), [32, 64, 128, 255]);
    assert_eq!(pixel(&rgba, 29, 16), [255, 0, 0, 255]);
    assert_eq!(pixel(&rgba, 32, 16), [255, 255, 0, 255]);
    assert_eq!(pixel(&rgba, 5, 16), [0, 0, 255, 255]);
    assert_eq!(pixel(&rgba, 13, 16), [255, 0, 0, 255]);
    assert_eq!(pixel(&rgba, 5, 22), [32, 64, 128, 255]);

    // An active mesh routes the same view through URP, preserving the solid background and overlay.
    app.world.spawn((MeshRenderer::default(), LocalTransform::from_translation(Vec3::Y * 1.25), me_ecs::WorldTransform::default()));
    app.tick(0.0);
    let frame = app.world.resource::<ExtractedScene>();
    let (mixed, mixed_stats) = renderer.render_headless_capture_with_canvas(frame, 64, 32, CanvasOverlay { quads: &quads, glyph_atlas: None }).unwrap();
    assert_eq!(mixed_stats.draw_count, 1);
    assert_eq!(pixel(&mixed, 0, 0), [32, 64, 128, 255]);
    assert_eq!(pixel(&mixed, 32, 16), [255, 255, 0, 255]);
    assert_ne!(pixel(&mixed, 32, 5), pixel(&rgba, 32, 5));
}

#[test]
fn tiled_world_slice_uses_the_atlas_region_and_mirrors_its_partial_tail() {
    let mut app = app();
    app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
        orthographic_size: 2.0, clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default() },
        LocalTransform::from_translation(Vec3::Z * 10.0), me_ecs::WorldTransform::default()));
    let guid = AssetGuid::from_hash(b"tiled-atlas-slice");
    let entity = app.world.spawn((SpriteRenderer { sprite_guid: Some(guid), sprite_slice_id: 3, draw_mode: SpriteDrawMode::Tiled,
        size: Some([1.25, 0.25]), ..Default::default() }, LocalTransform::from_translation(Vec3::new(-2.0, 1.0, 0.0)))).id();
    app.tick(0.0);

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let page = renderer.upload_sprite_page(None, &CookedTexture {
        width: 5, height: 1, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 5, height: 1, offset: 0, byte_len: 20 }],
        data: vec![255, 255, 0, 255, 255, 0, 0, 255, 0, 255, 255, 255, 0, 0, 255, 255, 255, 0, 255, 255],
    }).unwrap();
    renderer.bind_sprite_asset(LoadedSprite { key: SpriteKey { guid, slice_id: 3 }, texture: SpriteTexture {
        texture: page.texture, texture_size: page.size, rect_px: [1, 0, 3, 1], pixels_per_unit: 4.0,
        pivot: [0.0, 1.0], filter: QuadFilter::Nearest, ..Default::default()
    } });
    let mut scan = |app: &App| {
        let frame = app.world.resource::<ExtractedScene>();
        let (rgba, _) = renderer.render_headless_capture_with_canvas(frame, 64, 32, CanvasOverlay::default()).unwrap();
        (15..=26).map(|x| pixel(&rgba, x, 9)).collect::<Vec<_>>()
    };
    let red = [255, 0, 0, 255];
    let cyan = [0, 255, 255, 255];
    let blue = [0, 0, 255, 255];
    let clear = [0, 0, 0, 255];
    assert_eq!(scan(&app), [clear, red, red, cyan, cyan, blue, blue, red, red, cyan, cyan, clear]);
    app.world.get_mut::<SpriteRenderer>(entity).unwrap().flip_x = true;
    app.tick(0.0);
    assert_eq!(scan(&app), [clear, cyan, cyan, red, red, blue, blue, cyan, cyan, red, red, clear]);
}
