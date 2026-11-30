use super::*;
use crate::tilemap::TileSamplingStats;
use crate::{CameraClearFlags, ExtractedCamera, ExtractedScene, RenderPlugin};
use crate::tilemap::authored_tile_references;
use me_app::{App, CorePlugin};
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteFilterMode, SpriteMode, TileAsset, bake_sprite_atlases};
use me_base::Vec3;
use me_ecs::{ParentEntity, WorldTransform};
use me_ecs::tilemap::{CellCoord, Grid2D, TileRef, Tilemap};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use std::fs;

const SWATCHES: &str = "assets/Swatches.png";
const ATLAS: &str = "assets/Swatches.spriteatlas.ron";
const RED_TILE: &str = "assets/Red.tile.ron";
const PNG: &[u8] = &[137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0, 244, 34, 127, 138, 0, 0, 0, 14, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 0, 66, 255, 1, 15, 249, 3, 253, 133, 17, 153, 118, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130];

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let name = format!("me-tilemap-state-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(path.join("assets")).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

fn assert_pixels(actual: &[u8], expected: &[u8], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label} buffer length");
    let differences = actual.as_chunks::<4>().0.iter().zip(expected.as_chunks::<4>().0).filter(|(actual, expected)| actual != expected).count();
    assert_eq!(differences, 0, "{label} differing pixels");
}

#[test]
fn tile_assets_classify_source_atlas_fallback_and_recovery() {
    let fixture = Fixture::new();
    let project = &fixture.0;
    let source = project.join(SWATCHES);
    fs::write(&source, PNG).unwrap();
    let mut source_meta = AssetMeta::for_path(SWATCHES, ImporterKind::Sprite);
    source_meta.sprite.mode = SpriteMode::Multiple;
    source_meta.sprite.next_slice_id = 3;
    source_meta.sprite.filter_mode = SpriteFilterMode::Nearest;
    let key = SpriteKey { guid: source_meta.guid, slice_id: source_meta.sprite.add_slice("Red".into(), [0, 0, 1, 1]).unwrap() };
    source_meta.write(&source).unwrap();
    let tile = TileAsset::new(key, SWATCHES).create(project, RED_TILE).unwrap();
    let reference = (tile.meta.guid, RED_TILE.to_owned());
    let atlas_meta = AssetMeta::for_path(ATLAS, ImporterKind::SpriteAtlas);
    let atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: key.guid, path: SWATCHES.to_owned(), slice_id: key.slice_id }], ..Default::default() };
    atlas.write(&project.join(ATLAS)).unwrap();
    atlas_meta.write(&project.join(ATLAS)).unwrap();

    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
    let grid = app.world.spawn((Grid2D::default(), WorldTransform::IDENTITY)).id();
    let mut tilemap = Tilemap::default();
    tilemap.set_tile(CellCoord::new(0, 0), Some(TileRef { tile_guid: reference.0, tile_path: reference.1.clone() })).unwrap();
    app.world.spawn((tilemap, ParentEntity(grid)));
    let used = authored_tile_references(&mut app.world);
    app.tick(0.0);
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    scene.camera = ExtractedCamera::from_pose_ortho(Vec3::new(0.0, 0.0, 10.0), Vec3::NEG_Z, Vec3::Y, 2.0, 1.0);
    scene.camera.clear_flags = CameraClearFlags::SolidColor;
    scene.camera.clear_color = [0.0, 0.0, 0.0, 1.0];
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut assets = TileAssets::default();
    let mut sprites = SpriteAssets::open(project);
    let refresh = |assets: &mut TileAssets, sprites: &mut Result<SpriteAssets, String>| {
        assets.invalidate();
        sprites.as_mut().unwrap().refresh().unwrap();
    };
    let capture = |renderer: &mut SceneRenderer, sampling| {
        let (rgba, stats) = renderer.render_headless_capture(&scene, 32, 32).unwrap();
        assert_eq!(stats.frame_2d.tilemap.sampling, sampling);
        rgba
    };
    let source_stats = TileSamplingStats { source: 1, ..Default::default() };
    let atlas_stats = TileSamplingStats { atlas: 1, ..Default::default() };
    let fallback_stats = TileSamplingStats { source_fallback: 1, ..Default::default() };
    let missing_stats = TileSamplingStats { missing: 1, ..Default::default() };
    let assert_ready = |assets: &TileAssets| {
        assets.preflight(&used).unwrap();
        match assets.state(&reference).unwrap() {
            TileAssetState::Ready(tile) => {
                assert_eq!(tile.sprite, key);
                assert!(tile.gpu.slot > 0 && tile.gpu.generation > 0);
                tile.as_ref().clone()
            }
            state => panic!("{state:?}"),
        }
    };
    assert!(assets.sync(project, &mut renderer, &mut sprites, &used).is_empty());
    let from_source = assert_ready(&assets);
    assert!(matches!(from_source.sampling, SpriteSampling::Source { .. }));
    let expected = capture(&mut renderer, source_stats);
    assert!(expected.as_chunks::<4>().0.contains(&[255, 0, 0, 255]));
    refresh(&mut assets, &mut sprites);
    assert!(assets.sync(project, &mut renderer, &mut sprites, &used).is_empty());
    assert_eq!(assert_ready(&assets).gpu, from_source.gpu, "unchanged source retains its actual binding generation");

    bake_sprite_atlases(project, false).unwrap();
    refresh(&mut assets, &mut sprites);
    assets.sync(project, &mut renderer, &mut sprites, &used);
    let from_atlas = assert_ready(&assets);
    let SpriteSampling::Atlas(origin) = from_atlas.sampling else { panic!("{from_atlas:?}"); };
    assert_eq!(origin.guid, atlas_meta.guid);
    assert_ne!(from_atlas.gpu.generation, from_source.gpu.generation);
    assert_pixels(&capture(&mut renderer, atlas_stats), &expected, "valid atlas");
    let catalog = SpriteAtlasCatalog::open(project, &SpriteAssetIndex::scan(project).unwrap()).unwrap();
    let path = catalog.page_path(catalog.manifest(origin.guid).unwrap(), origin.page).unwrap();
    let page = fs::read(&path).unwrap();
    for damage in [None, Some(b"invalid page".as_slice())] {
        if let Some(damage) = damage { fs::write(&path, damage).unwrap(); } else { fs::remove_file(&path).unwrap(); }
        assert!(sprites.as_ref().unwrap().atlas_pages_changed());
        refresh(&mut assets, &mut sprites);
        let messages = assets.sync(project, &mut renderer, &mut sprites, &used);
        assert_eq!(messages.len(), 1);
        let from_fallback = assert_ready(&assets);
        assert!(matches!(from_fallback.sampling, SpriteSampling::SourceFallback { atlas, .. } if atlas == origin));
        assert_eq!(from_fallback.gpu, from_source.gpu);
        assert_pixels(&capture(&mut renderer, fallback_stats), &expected, "missing or corrupt page");
        fs::write(&path, &page).unwrap();
        refresh(&mut assets, &mut sprites);
        assets.sync(project, &mut renderer, &mut sprites, &used);
    }
    let mut modified = source_meta.clone();
    modified.sprite.pixels_per_unit = 16.0;
    modified.write(&source).unwrap();
    assert!(assets.files_changed());
    refresh(&mut assets, &mut sprites);
    let messages = assets.sync(project, &mut renderer, &mut sprites, &used);
    assert_eq!(messages.len(), 1);
    assert!(matches!(assert_ready(&assets).sampling, SpriteSampling::SourceFallback { atlas, reason, .. } if atlas == origin && reason.contains("stale")));
    assert_pixels(&capture(&mut renderer, fallback_stats), &expected, "stale page");

    modified.sprite.slices.clear();
    modified.write(&source).unwrap();
    refresh(&mut assets, &mut sprites);
    assert_eq!(assets.sync(project, &mut renderer, &mut sprites, &used).len(), 1);
    assert!(matches!(assets.state(&reference), Some(TileAssetState::Missing { sprite: Some(missing), .. }) if *missing == key));
    assert!(assets.preflight(&used).unwrap_err().contains("cell (0,0)"));
    let placeholder = capture(&mut renderer, missing_stats);
    assert!(placeholder.as_chunks::<4>().0.contains(&[255, 0, 255, 255]));
    refresh(&mut assets, &mut sprites);
    assert!(assets.sync(project, &mut renderer, &mut sprites, &used).is_empty(), "continuous error is deduplicated across refresh");
    source_meta.write(&source).unwrap();

    let tile_text = fs::read(&tile.path).unwrap();
    fs::remove_file(&tile.path).unwrap();
    refresh(&mut assets, &mut sprites);
    assert_eq!(assets.sync(project, &mut renderer, &mut sprites, &used).len(), 1);
    assert!(matches!(assets.state(&reference), Some(TileAssetState::Missing { sprite: None, .. })));
    assert!(assets.preflight(&used).unwrap_err().contains(&reference.0.to_string()));
    assert_pixels(&capture(&mut renderer, missing_stats), &placeholder, "missing Tile placeholder");

    fs::write(&tile.path, tile_text).unwrap();
    refresh(&mut assets, &mut sprites);
    assert!(assets.sync(project, &mut renderer, &mut sprites, &used).is_empty());
    assert!(matches!(assert_ready(&assets).sampling, SpriteSampling::Atlas(_)));
    assert_pixels(&capture(&mut renderer, atlas_stats), &expected, "restored asset");

    let moved_tile = "assets/Moved.tile.ron";
    for (old, new) in [(&tile.path, project.join(moved_tile)), (&source, project.join("assets/Moved.png"))] {
        fs::rename(AssetMeta::sidecar_path(old), AssetMeta::sidecar_path(&new)).unwrap();
        fs::rename(old, new).unwrap();
    }
    assert!(assets.files_changed());
    refresh(&mut assets, &mut sprites);
    assets.sync(project, &mut renderer, &mut sprites, &used);
    assert_eq!(assert_ready(&assets).tile_path, moved_tile);
    let moved_stats = match assert_ready(&assets).sampling {
        SpriteSampling::Source { .. } => source_stats,
        SpriteSampling::Atlas(_) => atlas_stats,
        SpriteSampling::SourceFallback { .. } => fallback_stats,
    };
    assert_pixels(&capture(&mut renderer, moved_stats), &expected, "same-GUID Tile and source move");
    println!("Tile asset parity: source/atlas/missing/corrupt/stale page, same-GUID moves, and recovery; missing Tile and slice fail preflight with location");
}
