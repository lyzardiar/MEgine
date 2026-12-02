use super::*;
use crate::tilemap::{TileAnimationClock, TilemapChunkStats, register_tile_animation_clock, reset_tile_animation_clock, tile_animation_clock};
use me_asset::{TileAnimation, TileAnimationFrame, TilePhaseMode};

const BLUE: [u8; 4] = [0, 0, 255, 255];

fn row(renderer: &SceneRenderer, layer: me_ecs::Entity, x: i32) -> TilemapChunkStats {
    *renderer.tilemap_chunk_stats().iter().find(|row| row.layer == layer && row.coord == [x, 0]).unwrap()
}

fn work(row: TilemapChunkStats) -> (bool, usize, usize, usize) {
    (row.visible, row.phase_evaluations, row.geometry_builds, row.uploaded_bytes)
}

fn camera(x: f32) -> ExtractedCamera {
    let mut camera = ExtractedCamera::from_pose_ortho(Vec3::new(x, 0.5, 10.0), Vec3::NEG_Z, Vec3::Y, 12.0, 1.0);
    camera.clear_flags = CameraClearFlags::SolidColor;
    camera.clear_color = [0.0, 0.0, 0.0, 1.0];
    camera
}

fn render(renderer: &mut SceneRenderer, scene: &mut ExtractedScene, tick: Option<u64>) -> (Vec<u8>, usize) {
    scene.tilemaps.set_animation_clock(tick.map(|completed_steps| TileAnimationClock { completed_steps, ..Default::default() }));
    let (rgba, stats) = renderer.render_headless_capture(scene, 96, 96).unwrap();
    let uploaded = renderer.tilemap_chunk_stats().iter().filter(|row| row.uploaded_bytes > 0).count();
    assert_eq!(stats.frame_2d.tilemap.uploaded_chunks, uploaded);
    (rgba, uploaded)
}

#[test]
fn animated_tilemap_culls_before_sampling_and_uploads_only_changed_instances() {
    let fixture = Fixture::new();
    let project = &fixture.0;
    let source = project.join(SWATCHES);
    fs::write(&source, PNG).unwrap();
    let mut source_meta = AssetMeta::for_path(SWATCHES, ImporterKind::Sprite);
    source_meta.sprite.mode = SpriteMode::Multiple;
    source_meta.sprite.filter_mode = SpriteFilterMode::Nearest;
    let red = source_meta.sprite.add_slice("Red".into(), [0, 0, 1, 1]).unwrap();
    let blue = source_meta.sprite.add_slice("Blue".into(), [1, 0, 1, 1]).unwrap();
    source_meta.write(&source).unwrap();

    let base = TileAsset::new(SpriteKey { guid: source_meta.guid, slice_id: red }, SWATCHES);
    let static_source = base.create(project, RED_TILE).unwrap();
    let mut animated = base.clone();
    animated.animation = Some(TileAnimation {
        phase_mode: TilePhaseMode::SpatialLinear { step_ticks_x: 1, step_ticks_y: 0 },
        frames: [red, blue, blue, 99, red].into_iter().map(|sprite_slice_id| TileAnimationFrame { sprite_slice_id, duration_ticks: 2, ..Default::default() }).collect(),
        ..Default::default()
    });
    let animated_source = animated.create(project, "assets/Animated.tile.ron").unwrap();
    let reference = |source: &me_asset::TileAssetSource| TileRef { tile_guid: source.meta.guid, tile_path: source.relative.clone() };
    let mut map = Tilemap::default();
    for (x, asset) in [(-1, &animated_source), (16, &static_source), (320, &animated_source)] {
        map.set_tile(CellCoord::new(x, 0), Some(reference(asset))).unwrap();
    }
    let revisions = |map: &Tilemap| map.chunks().map(|(coord, chunk)| (coord, chunk.revision())).collect::<Vec<_>>();
    let authored_revisions = revisions(&map);

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    register_tile_animation_clock(&mut app);
    register_tile_animation_clock(&mut app);
    let grid = app.world.spawn((Grid2D::default(), WorldTransform::IDENTITY)).id();
    let layer = app.world.spawn((map, ParentEntity(grid))).id();
    let used = authored_tile_references(&mut app.world);
    assert_eq!(tile_animation_clock(&app.world), TileAnimationClock::default());
    app.tick_edit_only();
    assert_eq!(tile_animation_clock(&app.world).completed_steps, 0);
    app.tick_fixed_once();
    app.tick_fixed_once();
    app.tick_edit_only();
    assert_eq!(tile_animation_clock(&app.world).completed_steps, 2);
    reset_tile_animation_clock(&mut app.world);
    assert_eq!(tile_animation_clock(&app.world), TileAnimationClock::default());
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    scene.camera = camera(8.0);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let adapter = gpu.adapter.get_info();
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut assets = TileAssets::default();
    let mut sprites = SpriteAssets::open(project);
    let refresh = |renderer: &mut SceneRenderer, assets: &mut TileAssets, sprites: &mut Result<SpriteAssets, String>| {
        assets.invalidate();
        sprites.as_mut().unwrap().refresh().unwrap();
        assets.sync(project, renderer, sprites, &used)
    };
    assert!(assets.sync(project, &mut renderer, &mut sprites, &used).is_empty());
    assets.preflight(&used).unwrap();
    assert_eq!(render(&mut renderer, &mut scene, None).1, 2);
    assert_eq!(work(row(&renderer, layer, -1)), (true, 0, 1, 128));
    assert_eq!(work(row(&renderer, layer, 20)), (false, 0, 0, 0));
    assert_eq!(render(&mut renderer, &mut scene, Some(0)).1, 0);
    assert_eq!(work(row(&renderer, layer, -1)), (true, 1, 0, 0));
    assert_eq!(work(row(&renderer, layer, 1)), (true, 0, 0, 0));
    assert_eq!(work(row(&renderer, layer, 20)), (false, 0, 0, 0));
    assert_eq!(render(&mut renderer, &mut scene, Some(0)).1, 0);
    assert_eq!(work(row(&renderer, layer, -1)), (true, 0, 0, 0));

    let (blue_pixels, uploaded) = render(&mut renderer, &mut scene, Some(3));
    assert_eq!(uploaded, 1);
    assert!(blue_pixels.as_chunks::<4>().0.contains(&BLUE));
    assert_eq!(work(row(&renderer, layer, -1)), (true, 1, 1, 128));
    assert_eq!(work(row(&renderer, layer, 1)), (true, 0, 0, 0));
    assert_eq!(render(&mut renderer, &mut scene, Some(5)).1, 0);
    assert_eq!(work(row(&renderer, layer, -1)), (true, 1, 0, 0));
    assert_eq!(work(row(&renderer, layer, 20)), (false, 0, 0, 0));

    let mut far = scene.clone();
    far.camera = camera(320.5);
    let (far_pixels, uploaded) = render(&mut renderer, &mut far, Some(5));
    assert_eq!(uploaded, 1);
    assert!(far_pixels.as_chunks::<4>().0.contains(&BLUE));
    assert_eq!(work(row(&renderer, layer, 20)), (true, 1, 1, 128));
    assert_eq!(work(row(&renderer, layer, -1)), (false, 0, 0, 0));

    let (failed_pixels, uploaded) = render(&mut renderer, &mut scene, Some(7));
    assert_eq!(uploaded, 1);
    assert!(!failed_pixels.as_chunks::<4>().0.contains(&BLUE));
    let warnings = renderer.take_tilemap_warnings();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("TileAnimationFrameFallback") && warnings[0].contains("frame #3"));
    assert_eq!(render(&mut renderer, &mut scene, Some(8)).1, 0);
    assert!(renderer.take_tilemap_warnings().is_empty());
    assert_eq!(render(&mut renderer, &mut scene, Some(9)).1, 0);
    assert!(renderer.take_tilemap_warnings().is_empty());
    let (_, uploaded) = render(&mut renderer, &mut scene, Some(3));
    assert_eq!(uploaded, 1);
    animated.animation.as_mut().unwrap().frames[4].duration_ticks = 3;
    animated.save(&animated_source.path).unwrap();
    assert!(assets.files_changed());
    assert!(refresh(&mut renderer, &mut assets, &mut sprites).is_empty());
    assert_eq!(render(&mut renderer, &mut scene, Some(3)).1, 0, "frame table edit kept the effective sample");

    let mut atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: source_meta.guid, path: SWATCHES.to_owned(), slice_id: blue }],
        padding_px: 2, ..Default::default() };
    let atlas_meta = AssetMeta::for_path(ATLAS, ImporterKind::SpriteAtlas);
    atlas_meta.write(&project.join(ATLAS)).unwrap();
    for padding_px in [2, 8] {
        atlas.padding_px = padding_px;
        atlas.write(&project.join(ATLAS)).unwrap();
        bake_sprite_atlases(project, false).unwrap();
        assert!(refresh(&mut renderer, &mut assets, &mut sprites).is_empty());
        let (pixels, uploaded) = render(&mut renderer, &mut scene, Some(3));
        assert_eq!(uploaded, 1);
        assert_eq!(work(row(&renderer, layer, 1)), (true, 0, 0, 0));
        assert_pixels(&pixels, &blue_pixels, "animated atlas rebake");
    }
    let catalog = SpriteAtlasCatalog::open(project, &SpriteAssetIndex::scan(project).unwrap()).unwrap();
    let page = catalog.page_path(catalog.manifest(atlas_meta.guid).unwrap(), 0).unwrap();
    fs::remove_file(page).unwrap();
    assert_eq!(refresh(&mut renderer, &mut assets, &mut sprites).len(), 1);
    let (pixels, uploaded) = render(&mut renderer, &mut scene, Some(3));
    assert_eq!(uploaded, 1);
    assert_pixels(&pixels, &blue_pixels, "animated missing-page source fallback");
    assert_eq!(render(&mut renderer, &mut scene, Some(3)).1, 0);

    use crate::{Light2D, Light2DKind};
    app.world.spawn(Light2D { kind: Light2DKind::Global, intensity: 1.0, ..Default::default() });
    app.tick_edit_only();
    scene.lighting_2d = app.world.resource::<ExtractedScene>().lighting_2d.clone();
    assert_eq!(render(&mut renderer, &mut scene, Some(3)).1, 2, "initial lit variants");
    assert_eq!(work(row(&renderer, layer, -1)), (true, 0, 1, 128));
    assert_eq!(render(&mut renderer, &mut scene, Some(7)).1, 1);
    assert_eq!(work(row(&renderer, layer, -1)), (true, 1, 2, 256));
    assert_eq!(work(row(&renderer, layer, 1)), (true, 0, 0, 0));

    let author = app.world.get::<Tilemap>(layer).unwrap();
    assert_eq!(revisions(author), authored_revisions);
    source_meta.sprite.slices.retain(|slice| slice.id != red);
    source_meta.write(&source).unwrap();
    refresh(&mut renderer, &mut assets, &mut sprites);
    assert!(assets.preflight(&used).unwrap_err().contains("cell (-1,0)"));
    let (pixels, _) = render(&mut renderer, &mut scene, Some(3));
    assert!(pixels.as_chunks::<4>().0.contains(&[255, 0, 255, 255]));
    println!("{} / {:?}: clipped 0/0/0, entering current frame, unchanged/frame fallback 0 bytes, atlas rebake parity", adapter.name, adapter.backend);
}
