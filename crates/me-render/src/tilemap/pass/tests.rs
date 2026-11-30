use super::*;
use crate::{Camera3D, CameraClearFlags, CameraProjection, CanvasOverlay, ExtractedScene, PixelPerfectCamera2D, RenderPlugin, SceneRenderer, SpriteRenderer};
use crate::tile_assets::TileGpuBinding;
use crate::tilemap::authored_tile_references;
use me_app::{App, CorePlugin};
use me_asset::{CookedTexture, CookedTextureFormat, SpriteKey, cooker::MipSlice};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, WorldTransform};
use me_ecs::tilemap::{Grid2D, TileRef, Tilemap};
use me_gpu::{GpuDeviceConfig, QuadFilter, wgpu};

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];

fn tile_ref(tag: &str) -> TileRef {
    TileRef { tile_guid: AssetGuid::from_hash(tag.as_bytes()), tile_path: format!("assets/{tag}.tile.ron") }
}

fn set(world: &mut me_ecs::World, layer: Entity, cell: [i32; 2], tile: Option<&TileRef>) {
    world.get_mut::<Tilemap>(layer).unwrap().set_tile(CellCoord::new(cell[0], cell[1]), tile.cloned()).unwrap();
}

fn pixel(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    rgba[(y * width + x) * 4..][..4].try_into().unwrap()
}

#[test]
fn tilemap_banded_gpu_stream_preserves_seams_and_reuses_culled_chunks() {
    use crate::{FrameDebugCaptureInput, FrameDebugTarget, Light2D, Light2DKind, LightMode2D};
    use crate::sprite_assets::AtlasSample;
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.resource_mut::<ExtractedScene>().aspect = 1.0;
    app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 4.0,
        clear_flags: CameraClearFlags::SolidColor, clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default() },
        LocalTransform::from_translation(Vec3::Z * 10.0), WorldTransform::IDENTITY));
    let light = app.world.spawn((Light2D { kind: Light2DKind::Global, intensity: 0.25, ..Default::default() }, LocalTransform::IDENTITY)).id();
    let grid = app.world.spawn((Grid2D { cell_size: [2.0, 1.0], ..Grid2D::preset(GridLayout2D::Isometric) },
        LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let layer = app.world.spawn((Tilemap::default(), LightMode2D::Lit, ParentEntity(grid), LocalTransform::IDENTITY)).id();
    let ground = tile_ref("ground");
    let tall = tile_ref("tall");
    for cell in [[0, 2], [2, 0]] { set(&mut app.world, layer, cell, Some(&ground)); }
    for cell in [[-1, 2], [2, -1], [40, 40]] { set(&mut app.world, layer, cell, Some(&tall)); }
    app.tick(0.0);

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut renderer = SceneRenderer::new(gpu, format);
    let page = renderer.upload_sprite_page(None, &CookedTexture {
        width: 4, height: 2, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 4, height: 2, offset: 0, byte_len: 32 }],
        data: [RED, RED, BLUE, BLUE, RED, RED, BLUE, BLUE].concat(),
    }).unwrap();
    let binding_page = renderer.frame_2d.textures.as_ref().unwrap().binding_page(page.texture);
    let atlas = AtlasSample { guid: tall.tile_guid, generation: "fixture".into(), content_key: "fixture".into(), page: 0 };
    for (tile, rect_px, sampling) in [
        (&ground, [0, 0, 2, 1], SpriteSampling::Source { path: "ground.png".into() }),
        (&tall, [2, 0, 2, 2], SpriteSampling::Atlas(atlas)),
    ] {
        let sample = ReadyTile { tile_path: tile.tile_path.clone(), sampling, tint: [1.0; 4],
            texture: SpriteTexture { texture: page.texture, texture_size: [4, 2], rect_px, filter: QuadFilter::Nearest, ..Default::default() },
            sprite: SpriteKey { guid: tile.tile_guid, slice_id: rect_px[0] },
            gpu: TileGpuBinding { slot: page.texture, binding_page, generation: 1 } };
        renderer.frame_2d.tilemaps.set_sample(&(tile.tile_guid, tile.tile_path.clone()), Some(Arc::new(sample)));
    }
    let scene = app.world.resource::<ExtractedScene>();
    let (rgba, stats) = renderer.render_headless_capture(scene, 64, 64).unwrap();
    assert_eq!(stats.frame_2d.tilemap, TilemapStats { uploaded_chunks: 4, culled_chunks: 1, visible_chunks: 3, quads: 4, batches: 1,
        sampling: TileSamplingStats { source: 2, atlas: 2, ..Default::default() } });
    assert_eq!(stats.frame_2d.world.batches, 1);
    assert_eq!(stats.frame_2d.lighting.lightmap_slices, 1);
    for (x, color) in [(12, [0, 0, 137, 255]), (20, [137, 0, 0, 255]), (44, [137, 0, 0, 255]), (52, [0, 0, 137, 255])] {
        assert_eq!(pixel(&rgba, 64, x, 20), color);
    }

    let debug = renderer.capture_frame_debug(FrameDebugCaptureInput { target: FrameDebugTarget::GameView, size: [64; 2], format, scene,
        canvas: crate::CanvasDraw::default(), overlay: None }, None).unwrap();
    let sources: Vec<_> = debug.report().events.iter().flat_map(|event| &event.quad_sources).map(|source| source.sprite_slice_id).collect();
    assert_eq!(sources, [0, 2], "merging preserves the two ordered debug source runs");

    let mut preview = scene.clone();
    preview.tilemaps.mask_preview_cells(layer, [CellCoord::new(-1, 2)]);
    let (rgba, stats) = renderer.render_headless_capture(&preview, 64, 64).unwrap();
    assert_eq!(pixel(&rgba, 64, 12, 20), [137, 0, 0, 255]);
    assert_eq!((stats.frame_2d.tilemap.uploaded_chunks, stats.frame_2d.tilemap.quads, stats.frame_2d.tilemap.batches), (0, 3, 1));

    let mut moved = scene.clone();
    moved.camera.view = Mat4::from_translation(Vec3::new(0.0, -45.5, -10.0));
    let (rgba, stats) = renderer.render_headless_capture(&moved, 64, 64).unwrap();
    assert_eq!((stats.frame_2d.tilemap.uploaded_chunks, stats.frame_2d.tilemap.visible_chunks, stats.frame_2d.tilemap.culled_chunks), (0, 1, 3));
    assert_eq!(pixel(&rgba, 64, 32, 62), [0, 0, 137, 255], "visible tip is above the offscreen ground");

    app.world.despawn(light);
    app.tick(0.0);
    let (rgba, stats) = renderer.render_headless_capture(app.world.resource::<ExtractedScene>(), 64, 64).unwrap();
    assert_eq!(stats.frame_2d.tilemap.uploaded_chunks, 0);
    assert_eq!(pixel(&rgba, 64, 12, 20), BLUE);

    renderer.frame_2d.tilemaps.set_sample(&(tall.tile_guid, tall.tile_path.clone()), None);
    let (rgba, stats) = renderer.render_headless_capture(app.world.resource::<ExtractedScene>(), 64, 64).unwrap();
    assert_eq!((stats.frame_2d.tilemap.uploaded_chunks, stats.frame_2d.tilemap.sampling.missing), (3, 2));
    assert_eq!(pixel(&rgba, 64, 4, 14), BLACK, "missing sample loses the facade extension");
    assert_eq!(pixel(&rgba, 64, 4, 24), [255, 0, 255, 255]);
}

#[test]
fn tilemap_invalid_grid_notice_is_shared_and_rearmed_on_recovery() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let grid = app.world.spawn((Grid2D { cell_size: [0.0, 1.0], ..Grid2D::preset(GridLayout2D::HexagonalFlatTop) },
        LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let tile = tile_ref("invalid-grid-ref");
    for i in 0..2 {
        let layer = app.world.spawn((Tilemap::default(), ParentEntity(grid), LocalTransform::IDENTITY)).id();
        set(&mut app.world, layer, [i, 0], Some(&tile));
    }
    let mut cache = TilemapCache::default();
    let sync = |app: &mut App, cache: &mut TilemapCache| {
        app.tick(0.0);
        let scene = &app.world.resource::<ExtractedScene>().tilemaps;
        assert_eq!(scene.used_references().len(), 1);
        cache.sync_scene(scene);
        (TilemapCache::has_visible_layers(scene), cache.take_warnings())
    };
    let (visible, warnings) = sync(&mut app, &mut cache);
    assert!(!visible && warnings.len() == 1 && warnings[0].contains("InvalidGridCellSize"));
    assert!(sync(&mut app, &mut cache).1.is_empty());
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size[0] = -0.0;
    assert_eq!(sync(&mut app, &mut cache).1.len(), 1, "signed zero has a distinct bit pattern");
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size[0] = 0.0;
    assert!(sync(&mut app, &mut cache).1.is_empty());
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size[0] = 2.0;
    assert_eq!(sync(&mut app, &mut cache), (true, Vec::new()));
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size[0] = 0.0;
    assert_eq!(sync(&mut app, &mut cache).1.len(), 1);
}

#[test]
fn particle_lighting_keeps_tilemap_modes_blends_and_debug_sources_independent() {
    use crate::{CanvasDraw, FrameDebugCaptureInput, FrameDebugTarget, FrameTarget, Light2D, Light2DKind, LightMode2D, Lighting2DPreview, SortingLayerMask2D};
    use crate::particle_2d_assets::{ParticleSpritePolicy, ParticleSpriteState, append_particle_quads};
    use crate::particle_2d_frame::{ExtractedParticles2D, ParticleDrawFrame2D};
    use me_gpu::OffscreenCaptureTarget;
    use me_vfx::{ParticleBlendMode, ParticleBurst, ParticleLightMode2D, ParticlePlugin2D, ParticleSystem2D, initialize_particle_simulation_2d};
    use std::path::Path;

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let target = OffscreenCaptureTarget::new(&gpu, 64, 64);
    let mut renderer = SceneRenderer::new(Arc::clone(&gpu), target.format);
    let tile = tile_ref("particle-lighting");
    let page = renderer.upload_sprite_page(None, &CookedTexture { width: 1, height: 1, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 1, height: 1, offset: 0, byte_len: 4 }], data: RED.to_vec() }).unwrap();
    renderer.frame_2d.tilemaps.set_sample(&(tile.tile_guid, tile.tile_path.clone()), Some(Arc::new(ReadyTile {
        tile_path: tile.tile_path.clone(), sampling: SpriteSampling::Source { path: "assets/red.png".into() },
        texture: SpriteTexture { texture: page.texture, texture_size: [1, 1], rect_px: [0, 0, 1, 1], filter: QuadFilter::Nearest, ..Default::default() },
        tint: [1.0; 4], gpu: TileGpuBinding { slot: page.texture, binding_page: renderer.frame_2d.textures.as_ref().unwrap().binding_page(page.texture), generation: 1 },
        sprite: SpriteKey { guid: AssetGuid::from_hash(b"particle lighting red tile"), slice_id: 7 },
    })));

    let render = |renderer: &mut SceneRenderer, scene: &ExtractedScene, preview| {
        let stats = renderer.render_frame_with_world_draws_lighting(scene, FrameTarget { color: &target.view, depth: None, size: [64; 2], format: target.format },
            CanvasDraw::default(), &[], preview);
        let rgba = target.readback_rgba8(&gpu).unwrap();
        ([17, 20, 28, 41, 44].map(|x| pixel(&rgba, 64, x, if x == 28 { 24 } else { 30 })), stats)
    };

    for blend in [ParticleBlendMode::Alpha, ParticleBlendMode::Additive] {
        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin).add_plugin(ParticlePlugin2D);
        app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 4.0,
            clear_flags: CameraClearFlags::SolidColor, clear_color: [0.0; 4], ..Default::default() },
            LocalTransform::from_translation(Vec3::Z * 10.0), WorldTransform::IDENTITY));
        let light = app.world.spawn((Light2D { kind: Light2DKind::Global, intensity: 0.25,
            target_sorting_layers: SortingLayerMask2D::Layers(vec!["Default".into()]), ..Default::default() }, LocalTransform::IDENTITY)).id();
        let emitter = |light_mode, layer: &str| ParticleSystem2D { light_mode, sorting_layer: layer.into(), blend_mode: blend,
            rate_per_second: 0.0, bursts: vec![ParticleBurst { time_seconds: 0.0, count: 1 }], start_speed: [0.0; 2],
            start_size: [0.5; 2], start_color: [0.0, 1.0, 0.0, 0.5], ..Default::default() };
        let pairs = [(-2.0, LightMode2D::Unlit, ParticleLightMode2D::Lit), (1.0, LightMode2D::Lit, ParticleLightMode2D::Unlit)].map(|(x, tile_mode, particle_mode)| {
            let grid = app.world.spawn((Grid2D::default(), LocalTransform::from_translation(Vec3::X * x), WorldTransform::IDENTITY)).id();
            let entity = app.world.spawn((Tilemap::default(), tile_mode, emitter(particle_mode, "Default"), ParentEntity(grid),
                LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
            set(&mut app.world, entity, [0, 0], Some(&tile));
            entity
        });
        let unmatched = app.world.spawn((emitter(ParticleLightMode2D::Lit, "Foreground"),
            LocalTransform::from_translation(Vec3::new(-0.5, 1.0, 0.0)), WorldTransform::IDENTITY)).id();
        app.tick_edit_only();
        initialize_particle_simulation_2d(&mut app.world).unwrap();
        app.tick_fixed_once();
        let extracted = app.world.resource::<ExtractedParticles2D>();
        let mut scene = app.world.resource::<ExtractedScene>().clone();
        let alpha = blend == ParticleBlendMode::Alpha;
        let lit = [[if alpha { 188 } else { 255 }, 99, 0, 255], RED, [0, 0, 0, if alpha { 128 } else { 0 }],
            [if alpha { 99 } else { 137 }, 188, 0, 255], [137, 0, 0, 255]];
        for policy in [ParticleSpritePolicy::Editor, ParticleSpritePolicy::Player] {
            scene.particle_draws_2d = ParticleDrawFrame2D::prepare(extracted, &mut renderer, &mut None, Path::new("."), policy, |_| true).unwrap();
            let (pixels, stats) = render(&mut renderer, &scene, Lighting2DPreview::Enabled);
            assert_eq!(pixels, lit, "{blend:?} {policy:?}");
            assert_eq!((stats.world.quads, stats.tilemap.quads, stats.lighting.lightmap_slices), (5, 2, 2));
        }
        let input = FrameDebugCaptureInput { target: FrameDebugTarget::GameView, size: [64; 2], format: target.format, scene: &scene, canvas: CanvasDraw::default(), overlay: None };
        let debug = renderer.capture_frame_debug(input, None).unwrap();
        let sources: Vec<_> = debug.report().events.iter().flat_map(|event| &event.quad_sources)
            .map(|source| (source.entity_bits, source.sprite_sort_key.is_some(), source.sprite_slice_id)).collect();
        assert_eq!(sources.len(), 5);
        for entity in pairs {
            let same_entity: Vec<_> = sources.iter().filter(|source| source.0 == entity.to_bits()).map(|source| (source.1, source.2)).collect();
            assert_eq!(same_entity, [(false, 7), (true, 0)]);
        }
        assert_eq!(sources[4], (unmatched.to_bits(), true, 0));

        let passthrough = [[if alpha { 188 } else { 255 }, 188, 0, 255], RED, [0, 188, 0, if alpha { 128 } else { 0 }],
            [if alpha { 188 } else { 255 }, 188, 0, 255], RED];
        let (pixels, stats) = render(&mut renderer, &scene, Lighting2DPreview::Scene { enabled: false });
        assert_eq!(pixels, passthrough);
        assert_eq!(stats.lighting.lightmap_slices, 0);

        let emitter = extracted.emitters().iter().find(|emitter| emitter.stats.entity == pairs[0]).unwrap();
        let mut preview_quads = Vec::new();
        let batch = append_particle_quads(&mut preview_quads, &emitter.quads, emitter.blend, &ParticleSpriteState::Solid).unwrap();
        let preview = ParticleDrawFrame2D::from_preview_with_light_mode(preview_quads, emitter.order, batch.blend, emitter.light_mode);
        let mut preview_scene = scene.clone();
        preview_scene.particle_draws_2d = preview;
        let (pixels, stats) = render(&mut renderer, &preview_scene, Lighting2DPreview::Scene { enabled: true });
        assert_eq!(pixels[..2], lit[..2]);
        assert_eq!((stats.world.quads, stats.lighting.lightmap_slices), (3, 1));

        app.world.get_mut::<Light2D>(light).unwrap().enabled = false;
        app.tick_edit_only();
        scene.lighting_2d = app.world.resource::<ExtractedScene>().lighting_2d.clone();
        let (pixels, stats) = render(&mut renderer, &scene, Lighting2DPreview::Enabled);
        assert_eq!(pixels, passthrough);
        assert!(stats.lighting.zero_light_passthrough());
        assert_eq!(stats.lighting.lightmap_slices, 0);
    }
}

#[test]
fn tilemap_world_stream_reuses_visible_chunks_and_preserves_sampling_order() {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.resource_mut::<ExtractedScene>().aspect = 320.0 / 180.0;
    let camera = app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 11.25,
        clear_flags: CameraClearFlags::SolidColor, clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default() },
        LocalTransform::from_translation(Vec3::new(0.0, 0.0, 10.0)), WorldTransform::IDENTITY)).id();
    let grid = app.world.spawn((Grid2D::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let mut base_map = Tilemap::default();
    base_map.order_in_layer = -1;
    let mut front_map = Tilemap::default();
    front_map.order_in_layer = 1;
    let base = app.world.spawn((base_map, ParentEntity(grid), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let front = app.world.spawn((front_map, ParentEntity(grid), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let red = tile_ref("red");
    let blue = tile_ref("blue");
    let missing = tile_ref("disabled-offscreen-missing");
    let mut disabled_map = Tilemap::default();
    disabled_map.enabled = false;
    let disabled = app.world.spawn((disabled_map, ParentEntity(grid), SceneActive(false))).id();
    set(&mut app.world, disabled, [350, 0], Some(&missing));

    for (x, tile) in [(-17, &blue), (-16, &red), (-1, &blue), (0, &red), (15, &blue), (16, &red), (320, &red)] {
        set(&mut app.world, base, [x, 0], Some(tile));
    }
    for x in -17..=15 { set(&mut app.world, base, [x, -1], Some(&red)); }
    set(&mut app.world, front, [15, 0], Some(&red));
    for x in [0.5, 15.5] {
        app.world.spawn((SpriteRenderer { color: [0.0, 1.0, 0.0, 1.0], ..Default::default() },
            LocalTransform::from_translation(Vec3::new(x, 0.5, 0.0)), WorldTransform::IDENTITY));
    }
    let authored = authored_tile_references(&mut app.world);
    let used = authored.get(&(missing.tile_guid, missing.tile_path.clone())).unwrap();
    assert_eq!((used.layer, used.cell), (disabled, CellCoord::new(350, 0)));
    app.tick(0.0);

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let adapter = gpu.adapter.get_info();
    println!("Tilemap test adapter: {} / {:?}", adapter.name, adapter.backend);
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let source = renderer.upload_sprite_page(None, &CookedTexture {
        width: 2, height: 1, format: CookedTextureFormat::Rgba8Srgb,
        mips: vec![MipSlice { width: 2, height: 1, offset: 0, byte_len: 8 }], data: [RED, BLUE].concat(),
    }).unwrap();
    let binding_page = renderer.frame_2d.textures.as_ref().unwrap().binding_page(source.texture);
    let mut samples = Vec::new();
    for (index, tile) in [red, blue].into_iter().enumerate() {
        let reference = (tile.tile_guid, tile.tile_path);
        let sample = Arc::new(ReadyTile {
            tile_path: reference.1.clone(),
            sampling: SpriteSampling::Source { path: "assets/swatch.png".into() },
            texture: SpriteTexture { texture: source.texture, texture_size: [2, 1], rect_px: [index as u32, 0, 1, 1], filter: QuadFilter::Nearest, ..Default::default() },
            tint: [1.0; 4], gpu: TileGpuBinding { slot: source.texture, binding_page, generation: 1 },
            sprite: SpriteKey { guid: AssetGuid::from_hash(b"swatch"), slice_id: [3, 7][index] },
        });
        renderer.frame_2d.tilemaps.set_sample(&reference, Some(Arc::clone(&sample)));
        samples.push((reference, sample));
    }

    let capture = |renderer: &mut SceneRenderer, app: &App| {
        renderer.render_headless_capture_with_canvas(app.world.resource::<ExtractedScene>(), 320, 180, CanvasOverlay::default()).unwrap()
    };
    let (rgba, first) = capture(&mut renderer, &app);
    assert_eq!(first.frame_2d.tilemap, TilemapStats { visible_chunks: 8, culled_chunks: 1, uploaded_chunks: 8, quads: 40, batches: 8, sampling: TileSamplingStats { source: 40, ..Default::default() } });
    assert_eq!(first.frame_2d.sprite_stats(), me_gpu::OrderedQuadStats { quads: 2, batches: 1 });
    assert_eq!(first.frame_2d.world.quads, 42);
    for (x, color) in [(28, BLUE), (36, RED), (156, BLUE), (164, GREEN), (284, RED), (292, RED)] {
        assert_eq!(pixel(&rgba, 320, x, 86), color, "sorting point ({x},86)");
    }
    for (x, color) in [(28, RED), (164, RED), (284, RED), (292, BLACK)] {
        assert_eq!(pixel(&rgba, 320, x, 94), color, "brush result ({x},94)");
    }
    let (_, steady) = capture(&mut renderer, &app);
    assert_eq!(steady.frame_2d.tilemap.uploaded_chunks, 0);

    let mut second_view = app.world.resource::<ExtractedScene>().clone();
    second_view.camera.view = Mat4::from_translation(Vec3::new(-1.0, 0.0, -10.0));
    let (_, moved) = renderer.render_headless_capture(&second_view, 320, 180).unwrap();
    assert_eq!(moved.frame_2d.tilemap, steady.frame_2d.tilemap);
    second_view.camera.view = Mat4::from_translation(Vec3::new(-320.0, 0.0, -10.0));
    let (_, far) = renderer.render_headless_capture(&second_view, 320, 180).unwrap();
    assert_eq!(far.frame_2d.tilemap, TilemapStats { visible_chunks: 1, culled_chunks: 8, uploaded_chunks: 1, quads: 1, batches: 1, sampling: TileSamplingStats { source: 1, ..Default::default() } });
    assert_eq!(capture(&mut renderer, &app).1.frame_2d.tilemap.uploaded_chunks, 0);

    let mut integer_view = app.world.resource::<ExtractedScene>().clone();
    integer_view.camera.pixel_perfect_2d = Some(PixelPerfectCamera2D { assets_pixels_per_unit: 8, reference_resolution: [320, 180] });
    let canvas = [OrderedQuad::solid([4.0, 4.0, 16.0, 16.0], [1.0, 1.0, 0.0, 1.0], 0.0, None)];
    let (integer, stats) = renderer.render_headless_capture_with_canvas(&integer_view, 1024, 768, CanvasOverlay { quads: &canvas, glyph_atlas: None }).unwrap();
    assert_eq!(stats.frame_2d.tilemap.uploaded_chunks, 0);
    assert_eq!(pixel(&integer, 1024, 32 + 3 * 292, 114 + 3 * 86), RED);
    assert_eq!(pixel(&integer, 1024, 940, 86), BLACK);
    assert_eq!(pixel(&integer, 1024, 8, 8), [255, 255, 0, 255]);

    let (blue_ref, blue_sample) = &samples[1];
    renderer.frame_2d.tilemaps.set_sample(blue_ref, None);
    let (rgba, invalidated) = capture(&mut renderer, &app);
    assert_eq!(invalidated.frame_2d.tilemap.uploaded_chunks, 3);
    assert_eq!(invalidated.frame_2d.tilemap.sampling.missing, 3);
    assert_eq!(pixel(&rgba, 320, 28, 86), [255, 0, 255, 255]);
    assert_eq!(pixel(&rgba, 320, 36, 86), RED);
    renderer.frame_2d.tilemaps.set_sample(blue_ref, Some(Arc::clone(blue_sample)));
    let (rgba, repaired) = capture(&mut renderer, &app);
    assert_eq!(repaired.frame_2d.tilemap.uploaded_chunks, 3);
    assert_eq!(pixel(&rgba, 320, 28, 86), BLUE);

    set(&mut app.world, base, [2, -1], None);
    app.tick(0.0);
    assert_eq!(capture(&mut renderer, &app).1.frame_2d.tilemap.uploaded_chunks, 1);
    app.world.despawn(front);
    app.tick(0.0);
    assert_eq!(capture(&mut renderer, &app).1.frame_2d.tilemap.visible_chunks, 7);
    assert!(renderer.frame_2d.tilemaps.blocks.keys().all(|key| key.layer != front));
    let mut layer_and_sprite = Tilemap::default();
    layer_and_sprite.order_in_layer = 2;
    let combined = app.world.spawn((layer_and_sprite, ParentEntity(grid), WorldTransform::IDENTITY,
        SpriteRenderer { order_in_layer: 2, color: [0.0, 1.0, 0.0, 1.0], ..Default::default() })).id();
    let ((tile_guid, tile_path), _) = &samples[0];
    let red = TileRef { tile_guid: *tile_guid, tile_path: tile_path.clone() };
    set(&mut app.world, combined, [0, 0], Some(&red));
    app.tick(0.0);
    assert_eq!(pixel(&capture(&mut renderer, &app).0, 320, 162, 88), GREEN, "same sort key and entity puts its Sprite over the Tilemap");
    app.world.get_mut::<SpriteRenderer>(combined).unwrap().enabled = false;
    app.world.get_mut::<Tilemap>(combined).unwrap().color = [0.5, 1.0, 1.0, 1.0];
    app.tick(0.0);
    let (red_ref, mut red_sample) = samples[0].clone();
    Arc::make_mut(&mut red_sample).tint = [0.5, 1.0, 1.0, 1.0];
    renderer.frame_2d.tilemaps.set_sample(&red_ref, Some(red_sample));
    assert_eq!(pixel(&capture(&mut renderer, &app).0, 320, 162, 88), [137, 0, 0, 255], "half-linear tints multiply before display encoding");
    use crate::{Light2D, Light2DKind, LightMode2D};
    app.world.spawn(Light2D { kind: Light2DKind::Global, intensity: 0.0, ..Default::default() });
    renderer.frame_2d.tilemaps.set_sample(blue_ref, None);
    app.tick(0.0);
    let (dark, lit) = capture(&mut renderer, &app);
    assert_eq!(lit.frame_2d.lighting.lightmap_slices, 1);
    assert_eq!(pixel(&dark, 320, 162, 88), BLACK);
    assert_eq!(pixel(&dark, 320, 28, 86), [255, 0, 255, 255], "lighting preserves the solid missing Tile diagnostic");
    assert_eq!(capture(&mut renderer, &app).1.frame_2d.tilemap.uploaded_chunks, 0);
    app.world.entity_mut(combined).insert(LightMode2D::Unlit);
    app.tick(0.0);
    assert_eq!(pixel(&capture(&mut renderer, &app).0, 320, 162, 88), [137, 0, 0, 255]);
    assert!(app.world.get::<Camera3D>(camera).is_some());
    println!("Tilemap baseline: 8 visible, 1 culled, 40 quads, 8 batches; camera moves 0 reuploads of resident chunks; edit 1; blue failure/recovery 3 each");
}


#[test]
fn tile_world_stream_keeps_three_binding_runs_and_exposes_surfaces() {
    use crate::{CanvasDraw, FrameTarget, World2dDraw, world_sort_key};
    use me_gpu::{OffscreenCaptureTarget, QuadBlend};

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, orthographic_size: 11.25,
        clear_flags: CameraClearFlags::SolidColor, clear_color: [0.0, 0.0, 0.0, 1.0], ..Default::default() },
        LocalTransform::from_translation(Vec3::new(0.0, 0.0, 10.0)), WorldTransform::IDENTITY));
    let grid = app.world.spawn((Grid2D::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let layer = app.world.spawn((Tilemap::default(), ParentEntity(grid), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    let red = tile_ref("red");
    let blue = tile_ref("blue");
    for (x, tile) in [&red, &blue, &red].into_iter().enumerate() {
        set(&mut app.world, layer, [x as i32, 0], Some(tile));
    }
    app.tick(0.0);
    let scene = app.world.resource::<ExtractedScene>().clone();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    let target = OffscreenCaptureTarget::new(&gpu, 320, 180);
    let mut renderer = SceneRenderer::new(Arc::clone(&gpu), target.format);
    renderer.frame_2d.textures = Some(BindlessTextureTable::new(&gpu, 1));
    let mut samples = vec![];
    for (tile, color) in [(&red, RED), (&blue, BLUE)] {
        let uploaded = renderer.upload_sprite_page(None, &CookedTexture {
            width: 1, height: 1, format: CookedTextureFormat::Rgba8Srgb,
            mips: vec![MipSlice { width: 1, height: 1, offset: 0, byte_len: 4 }], data: color.to_vec(),
        }).unwrap();
        let table = renderer.frame_2d.textures.as_ref().unwrap();
        let reference = (tile.tile_guid, tile.tile_path.clone());
        let sample = Arc::new(ReadyTile { tile_path: tile.tile_path.clone(), sprite: SpriteKey { guid: tile.tile_guid, slice_id: 0 },
            texture: SpriteTexture { texture: uploaded.texture, texture_size: [1, 1], rect_px: [0, 0, 1, 1], filter: QuadFilter::Nearest, ..Default::default() },
            tint: [1.0; 4], sampling: SpriteSampling::Source { path: format!("{}.png", tile.tile_path) },
            gpu: TileGpuBinding { slot: uploaded.texture, binding_page: table.binding_page(uploaded.texture),
                generation: renderer.frame_2d.sprite_slot_generations[&uploaded.texture] },
        });
        renderer.frame_2d.tilemaps.set_sample(&reference, Some(Arc::clone(&sample)));
        samples.push((reference, sample));
    }
    let pages = [samples[0].1.gpu.binding_page, samples[1].1.gpu.binding_page, samples[0].1.gpu.binding_page];
    assert_ne!(pages[0], pages[1]);
    let (rgba, capture) = renderer.render_headless_capture(&scene, 320, 180).unwrap();
    assert_eq!(capture.frame_2d.tilemap, TilemapStats { visible_chunks: 1, culled_chunks: 0, uploaded_chunks: 1, quads: 3, batches: 3,
        sampling: TileSamplingStats { source: 3, ..Default::default() } });
    assert_eq!([164, 172, 180].map(|x| pixel(&rgba, 320, x, 86)), [RED, BLUE, RED]);

    let surfaces = |renderer: &SceneRenderer, scene: &ExtractedScene| {
        let mut captured = vec![];
        renderer.visit_tile_surfaces(scene, |s| {
            assert_eq!(s.entity, layer);
            assert_eq!(s.chunk, [0, 0]);
            assert_eq!(s.cell, CellCoord::new(i32::from(s.index), 0));
            assert_eq!(s.world_quad[3], Vec3::new(f32::from(s.index), 1.0, 0.0));
            captured.push((s.scene, s.index, s.order, s.sample.unwrap().gpu.binding_page, s.revision));
        });
        captured
    };
    let first = surfaces(&renderer, &scene);
    assert_eq!(first.iter().map(|s| s.1).collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(first.iter().map(|s| s.3).collect::<Vec<_>>(), pages);

    let quad = |color| [OrderedQuad::world_solid([0.0, 1.0, 0.0], [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]], color)];
    let add = quad([0.0, 1.0, 0.0, 0.5]);
    let alpha = quad([0.0, 0.0, 1.0, 1.0]);
    let particle = |key, quads, blend| World2dDraw::new(World2dOrder::new(key, layer, World2dDrawKind::Particle), OrderedQuadDraw::stream(quads, blend));
    let items = [
        particle(first[0].2.key, &add, QuadBlend::Additive),
        particle(world_sort_key("Background", 0, 0.0, layer, None), &alpha, QuadBlend::Alpha),
    ];
    let stats = renderer.render_frame_with_world_draws(&scene, FrameTarget { color: &target.view, depth: None, size: [320, 180], format: target.format },
        CanvasDraw::default(), &items);
    assert_eq!(stats, me_gpu::OrderedQuadStats { quads: 5, batches: 5 });
    let rgba = target.readback_rgba8(&gpu).unwrap();
    assert_eq!(pixel(&rgba, 320, 164, 86), [255, 188, 0, 255]);

    let mut moved_view = scene.clone();
    moved_view.camera.view = Mat4::from_translation(Vec3::new(-1.0, 0.0, -10.0));
    assert_eq!(surfaces(&renderer, &moved_view), first);
    assert_eq!(renderer.render_headless_capture(&moved_view, 320, 180).unwrap().1.frame_2d.tilemap.uploaded_chunks, 0);
    let (reference, mut refreshed) = samples[1].clone();
    Arc::make_mut(&mut refreshed).gpu.generation += 1;
    renderer.frame_2d.tilemaps.set_sample(&reference, Some(refreshed));
    let second = surfaces(&renderer, &scene);
    assert_eq!(second[0], first[0]);
    assert_ne!(second[1].4, first[1].4);
    assert_eq!(second[2], first[2]);
    assert_eq!(renderer.render_headless_capture(&scene, 320, 180).unwrap().1.frame_2d.tilemap.uploaded_chunks, 1);

    let grid_key_before = first[0].2.key;
    *app.world.get_mut::<LocalTransform>(grid).unwrap() = LocalTransform::from_translation(Vec3::new(0.0, 0.0, 0.01234));
    app.tick(0.0);
    let moved_grid = app.world.resource::<ExtractedScene>();
    assert_eq!(renderer.render_headless_capture(moved_grid, 320, 180).unwrap().1.frame_2d.tilemap.uploaded_chunks, 1);
    renderer.visit_tile_surfaces(moved_grid, |surface| {
        assert_eq!(surface.order.key.2, grid_key_before.2 + 123);
        assert_eq!(surface.world_quad[0].z, 0.01234);
        assert_ne!(surface.revision, first[surface.index as usize].4);
    });
    *app.world.get_mut::<LocalTransform>(grid).unwrap() = LocalTransform::IDENTITY;
    app.world.resource_mut::<ExtractedScene>().tilemaps.begin_scene();
    app.tick(0.0);
    let replacement = app.world.resource::<ExtractedScene>();
    assert_ne!(surfaces(&renderer, replacement)[0].0, first[0].0);
    assert_eq!(renderer.render_headless_capture(replacement, 320, 180).unwrap().1.frame_2d.tilemap.uploaded_chunks, 1);
    assert_eq!(renderer.frame_2d.tilemaps.blocks.len(), 1);
    println!("Tilemap GPU pages {pages:?}: 3 ordered draws, verified source pixels, Alpha/Additive insertion, scene instance and surface revisions");
}
