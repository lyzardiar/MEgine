use super::*;
use crate::{SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteMode, bake_sprite_atlases};
use std::fs;

const TILE: &str = "assets/Red.tile.ron";
const SPRITE: &str = "assets/Swatches.png";

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("mengine-tile-{}", crate::file::unique_name()));
        fs::create_dir_all(root.join("assets")).unwrap();
        Self(root)
    }

    fn sprite(&self) -> (AssetMeta, TileAsset) {
        let path = self.0.join(SPRITE);
        image::RgbaImage::from_pixel(16, 8, image::Rgba([255, 0, 0, 255])).save(&path).unwrap();
        let mut meta = AssetMeta::for_path(SPRITE, ImporterKind::Sprite);
        meta.sprite.mode = SpriteMode::Multiple;
        meta.sprite.next_slice_id = 3;
        let slice_id = meta.sprite.add_slice("Red".into(), [0, 0, 8, 8]).unwrap();
        meta.sprite.next_slice_id = 7;
        meta.sprite.add_slice("Blue".into(), [8, 0, 8, 8]).unwrap();
        meta.write(&path).unwrap();
        let mut tile = TileAsset::new(SpriteKey { guid: meta.guid, slice_id }, SPRITE);
        tile.collision = TileCollision::SolidCell;
        (meta, tile)
    }

    fn move_pair(&self, from: &str, to: &str) {
        let from = self.0.join(from);
        let to = self.0.join(to);
        fs::rename(AssetMeta::sidecar_path(&from), AssetMeta::sidecar_path(&to)).unwrap();
        fs::rename(from, to).unwrap();
    }
}

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn schema_defaults_and_input_validation() {
    let project = Project::new();
    let (meta, _) = project.sprite();
    let guid = ron::to_string(&meta.guid).unwrap();
    let path = project.0.join(TILE);
    for (fields, expected) in [
        ("", ""),
        (", tint: (NaN, 1.0, 1.0, 1.0)", "tint"),
        (", tint: (1.5, 1.0, 1.0, 1.0)", "tint"),
        (", sprite_path: \"assets/../outside.png\"", "asset path"),
        (", sprite_path: \"C:/outside.png\"", "asset path"),
        (", sprite_path: \"assets/.hidden/Swatches.png\"", "asset path"),
        (", sprite_path: \"assets/Swatches.png/\"", "file path"),
        (", unknown: true", "unknown"),
    ] {
        fs::write(&path, format!("(version: 1, sprite_guid: {guid}{fields})")).unwrap();
        let result = TileAsset::load(&path);
        if expected.is_empty() {
            let tile = result.unwrap();
            assert_eq!(tile, TileAsset::new(SpriteKey { guid: meta.guid, slice_id: 0 }, ""));
        } else {
            assert!(result.unwrap_err().to_string().contains(expected), "{fields}");
        }
    }
    fs::write(&path, format!("(version: 2, sprite_guid: {guid})")).unwrap();
    assert!(TileAsset::load(&path).unwrap_err().to_string().contains("unsupported Tile version 2"));
}

#[test]
fn variant_sprite_uses_first_match_and_preserves_static_key() {
    let guid = AssetGuid::from_bytes([1; 16]);
    let key = SpriteKey { guid, slice_id: 3 };
    let tile = TileAsset::new(key, "");
    let authored = ron::to_string(&tile).unwrap();
    let mut neighbors = [None; 8];
    neighbors[4] = Some(guid);
    let rule = TileSpriteRule { neighbors, sprite: SpriteKey { guid, slice_id: 7 } };
    let mut missing = neighbors;
    missing[7] = Some(guid);
    let rules = [
        TileSpriteRule { neighbors: missing, sprite: SpriteKey { guid, slice_id: 1 } },
        rule,
        TileSpriteRule { sprite: SpriteKey { guid, slice_id: 9 }, ..rule },
    ];
    assert_eq!(tile.variant_sprite_key(&neighbors, &rules), rule.sprite);
    assert_eq!(tile.variant_sprite_key(&[None; 8], &rules), key);
    assert_eq!(tile.variant_sprite_key(&neighbors, &[]), key);
    assert_eq!(ron::to_string(&tile).unwrap(), authored);
}

#[test]
fn create_pair_preserves_existing_destinations_and_reuses_no_moved_guid() {
    let project = Project::new();
    let (_, tile) = project.sprite();
    let first = tile.create(&project.0, TILE).unwrap();
    let sidecar = AssetMeta::sidecar_path(&first.path);
    assert_eq!(first.meta.importer, ImporterKind::Tile);
    let asset_bytes = fs::read(&first.path).unwrap();
    let sidecar_bytes = fs::read(&sidecar).unwrap();
    assert!(tile.create(&project.0, TILE).unwrap_err().to_string().contains("destination already exists"));
    assert_eq!(fs::read(&first.path).unwrap(), asset_bytes);
    assert_eq!(fs::read(&sidecar).unwrap(), sidecar_bytes);
    fs::remove_file(&first.path).unwrap();
    assert!(tile.create(&project.0, TILE).is_err());
    assert!(!first.path.exists());
    assert_eq!(fs::read(&sidecar).unwrap(), sidecar_bytes);
    fs::write(&first.path, asset_bytes).unwrap();

    let moved = "assets/Moved.tile.ron";
    project.move_pair(TILE, moved);
    let second = tile.create(&project.0, TILE).unwrap();
    assert_ne!(first.meta.guid, second.meta.guid);
    let index = TileAssetIndex::scan(&project.0).unwrap();
    let resolved = index.resolve(first.meta.guid, TILE).unwrap();
    assert_eq!(resolved.source.relative, moved);
    assert!(resolved.stale_path_hint);
    assert_eq!(resolved.source.asset.collision, TileCollision::SolidCell);
    assert_eq!(index.resolve(second.meta.guid, "").unwrap().source.relative, TILE);
    let wrong = AssetGuid::from_hash(b"wrong Tile GUID");
    assert!(index.resolve(wrong, TILE).unwrap_err().to_string().contains("identity conflict"));
}

#[test]
fn concurrent_create_publishes_one_complete_pair() {
    let project = Project::new();
    let (_, tile) = project.sprite();
    let mut other = tile.clone();
    other.tint = [0.5; 4];
    let gate = std::sync::Barrier::new(2);
    let (left, right) = std::thread::scope(|scope| {
        let left = scope.spawn(|| { gate.wait(); tile.create(&project.0, TILE) });
        let right = scope.spawn(|| { gate.wait(); other.create(&project.0, TILE) });
        (left.join().unwrap(), right.join().unwrap())
    });
    assert_ne!(left.is_ok(), right.is_ok());
    let winner = left.or(right).unwrap();
    let index = TileAssetIndex::scan(&project.0).unwrap();
    assert_eq!(index.resolve(winner.meta.guid, TILE).unwrap().source.asset, winner.asset);
    assert_eq!(fs::read_dir(project.0.join("assets")).unwrap().count(), 4);
}

#[test]
fn refresh_classifies_missing_pair_and_duplicate_identity() {
    let project = Project::new();
    let (_, tile) = project.sprite();
    let first = tile.create(&project.0, TILE).unwrap();
    let sidecar = AssetMeta::sidecar_path(&first.path);
    let mut index = TileAssetIndex::scan(&project.0).unwrap();
    let sprites = SpriteAssetIndex::scan(&project.0).unwrap();
    fs::remove_file(&first.path).unwrap();
    index.refresh().unwrap();
    assert!(index.resolve(first.meta.guid, "").unwrap_err().to_string().contains("missing or non-regular Tile file"));
    assert!(index.validate_sprite_dependencies(&sprites).is_err());

    fs::write(&first.path, ron::to_string(&tile).unwrap()).unwrap();
    fs::remove_file(&sidecar).unwrap();
    index.refresh().unwrap();
    assert!(index.resolve(first.meta.guid, TILE).unwrap_err().to_string().contains("missing or non-regular Tile sidecar"));
    let mut other_guid = first.meta.clone();
    other_guid.guid = AssetGuid::from_hash(b"wrong sidecar GUID");
    other_guid.write(&first.path).unwrap();
    index.refresh().unwrap();
    assert!(index.resolve(first.meta.guid, TILE).unwrap_err().to_string().contains("identity conflict"));

    first.meta.write(&first.path).unwrap();
    let copy = project.0.join("assets/Duplicate.tile.ron");
    fs::copy(&first.path, &copy).unwrap();
    first.meta.write(&copy).unwrap();
    index.refresh().unwrap();
    assert!(index.resolve(first.meta.guid, TILE).unwrap_err().to_string().contains("duplicate Tile GUID"));
    assert_eq!(index.iter().count(), 0);
    fs::remove_file(AssetMeta::sidecar_path(&copy)).unwrap();
    fs::remove_file(copy).unwrap();
    index.refresh().unwrap();
    assert_eq!(index.iter().count(), 1);
}

#[test]
fn tile_sidecar_schema_and_importer_are_strict() {
    let project = Project::new();
    let (_, tile) = project.sprite();
    let first = tile.create(&project.0, TILE).unwrap();
    let sidecar = AssetMeta::sidecar_path(&first.path);
    let authored = fs::read_to_string(&sidecar).unwrap();
    for (from, to, expected) in [
        ("schema_version: 2", "schema_version: 99", "unsupported Tile sidecar schema 99"),
        ("importer: Tile", "importer: Raw", "expected Tile"),
        ("importer: Tile", "importer: Unrecognized", "Unrecognized"),
    ] {
        assert!(authored.contains(from));
        fs::write(&sidecar, authored.replace(from, to)).unwrap();
        let index = TileAssetIndex::scan(&project.0).unwrap();
        assert!(index.resolve(first.meta.guid, "").unwrap_err().to_string().contains(expected));
    }
}

#[test]
fn sprite_identity_region_and_collision_are_resolved_independently() {
    let project = Project::new();
    let (mut meta, tile) = project.sprite();
    let first = tile.create(&project.0, TILE).unwrap();
    let moved = "assets/Moved.png";
    project.move_pair(SPRITE, moved);
    let index = TileAssetIndex::scan(&project.0).unwrap();
    let sprites = SpriteAssetIndex::scan(&project.0).unwrap();
    let resolved = tile.resolve_sprite(&sprites).unwrap();
    assert_eq!(resolved.region.rect_px, [0, 0, 8, 8]);
    assert_eq!(resolved.source.relative, moved);
    assert!(resolved.stale_path_hint);
    let dependency = index.validate_sprite_dependencies(&sprites).unwrap().pop().unwrap();
    assert_eq!(dependency.tile_guid, first.meta.guid);
    assert_eq!(dependency.sprite, tile.sprite_key());
    assert!(dependency.stale_sprite_path_hint);

    meta.sprite.slices.retain(|slice| slice.id != 3);
    meta.write(&project.0.join(moved)).unwrap();
    let sprites = SpriteAssetIndex::scan(&project.0).unwrap();
    let error = index.validate_sprite_dependencies(&sprites).unwrap_err().to_string();
    assert!(error.contains(TILE) && error.contains("missing slice ID 3"));
    assert!(error.contains(&meta.guid.to_string()) && error.contains(&first.meta.guid.to_string()));
    let whole = TileAsset::new(SpriteKey { guid: meta.guid, slice_id: 0 }, "");
    assert_eq!(whole.resolve_sprite(&sprites).unwrap().region.rect_px, [0, 0, 16, 8]);
    assert!(tile.create(&project.0, "assets/Invalid.tile.ron").is_err());
    let invalid = project.0.join("assets/Invalid.tile.ron");
    assert!(!invalid.exists() && !AssetMeta::sidecar_path(&invalid).exists());
    assert_eq!(index.resolve(first.meta.guid, TILE).unwrap().source.asset.collision, TileCollision::SolidCell);
}

#[test]
fn sprite_source_errors_include_wrong_guid_importer_schema_and_invalid_data() {
    let project = Project::new();
    let (mut meta, tile) = project.sprite();
    let source = project.0.join(SPRITE);
    let sprite_error = || tile.resolve_sprite(&SpriteAssetIndex::scan(&project.0).unwrap()).unwrap_err().to_string();
    meta.sprite.slices[0].rect_px = [12, 0, 8, 8];
    meta.write(&source).unwrap();
    assert!(sprite_error().contains("outside source"));
    meta.schema_version = 99;
    meta.write(&source).unwrap();
    assert!(sprite_error().contains("unsupported Sprite sidecar schema 99"));
    meta.schema_version = ASSET_META_SCHEMA_VERSION;
    meta.importer = ImporterKind::TextureColor;
    meta.write(&source).unwrap();
    assert!(sprite_error().contains("expected Sprite"));
    meta.importer = ImporterKind::Sprite;
    let authored = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default()).unwrap();
    fs::write(AssetMeta::sidecar_path(&source), authored.replace("importer: Sprite", "importer: UnknownSprite")).unwrap();
    assert!(sprite_error().contains("UnknownSprite"));
    meta.guid = AssetGuid::from_hash(b"wrong Sprite GUID");
    meta.write(&source).unwrap();
    assert!(sprite_error().contains("identity conflict"));
    meta.guid = tile.sprite_guid;
    meta.write(&source).unwrap();
    fs::write(&source, b"not an image").unwrap();
    assert!(sprite_error().contains("image decode error"));
    fs::remove_file(AssetMeta::sidecar_path(&source)).unwrap();
    assert!(sprite_error().contains("missing Sprite source or sidecar"));
}

#[test]
fn sprite_key_reuses_atlas_and_source_after_page_loss() {
    let project = Project::new();
    let (_, mut tile) = project.sprite();
    let mut animation = TileAnimation::from_base_slice(tile.sprite_slice_id);
    animation.frames.push(TileAnimationFrame { sprite_slice_id: 7, ..Default::default() });
    tile.animation = Some(animation);
    tile.create(&project.0, TILE).unwrap();
    let atlas_path = project.0.join("assets/Sheet.spriteatlas.ron");
    let base = tile.sprite_key();
    let frame = tile.sprite_reference(Some(1)).unwrap();
    let entries = tile.sprite_dependencies().map(|reference| SpriteAtlasEntry::Sprite { guid: reference.sprite.guid, slice_id: reference.sprite.slice_id, path: SPRITE.into() }).collect();
    let atlas = SpriteAtlas { entries, ..Default::default() };
    atlas.write(&atlas_path).unwrap();
    AssetMeta::for_path("assets/Sheet.spriteatlas.ron", ImporterKind::SpriteAtlas).write(&atlas_path).unwrap();
    let sprites = SpriteAssetIndex::scan(&project.0).unwrap();
    let tiles = TileAssetIndex::scan(&project.0).unwrap();
    assert_eq!(bake_sprite_atlases(&project.0, false).unwrap().len(), 1);
    let catalog = SpriteAtlasCatalog::open(&project.0, &sprites).unwrap();
    assert!(catalog.lookup(base).is_some());
    let (manifest, entry) = catalog.lookup(frame.sprite).unwrap();
    assert_eq!(manifest.entries.len(), 2);
    assert!(catalog.load_page(manifest, entry.page_index).is_ok());
    fs::remove_file(catalog.page_path(manifest, entry.page_index).unwrap()).unwrap();
    assert!(catalog.load_page(manifest, entry.page_index).is_err());
    assert_eq!(tile.resolve_sprite(&sprites).unwrap().key, base);
    assert_eq!(frame.resolve(&sprites).unwrap().region.rect_px, [8, 0, 8, 8]);
    assert_eq!(tiles.validate_sprite_dependencies(&sprites).unwrap().len(), 2);
}

fn animated_tile_timing(durations: &[u32], loop_mode: TileAnimationLoopMode, phase_mode: TilePhaseMode) -> TileAnimation {
    let frames = durations.iter().map(|&duration_ticks| TileAnimationFrame { duration_ticks, ..Default::default() }).collect();
    TileAnimation { loop_mode, phase_mode, frames, ..Default::default() }
}

#[test]
fn animated_tile_strict_ron_defaults_and_limits() {
    let project = Project::new();
    let (meta, _) = project.sprite();
    let guid = ron::to_string(&meta.guid).unwrap();
    let path = project.0.join(TILE);
    let load = |fields: &str| {
        fs::write(&path, format!("(version:1,sprite_guid:{guid},animation:Some(({fields})))")).unwrap();
        TileAsset::load(&path)
    };
    assert_eq!(load("frames:[()]").unwrap().animation, Some(TileAnimation::default()));
    for (fields, expected) in [
        ("enabled:false", "missing field named `frames`"),
        ("frames:[]", "1..=64"),
        ("ticks_per_second:0,frames:[()]", "1..=240"),
        ("ticks_per_second:241,frames:[()]", "1..=240"),
        ("speed:NaN,frames:[()]", "speed"),
        ("speed:inf,frames:[()]", "speed"),
        ("speed:-0.1,frames:[()]", "speed"),
        ("speed:16.1,frames:[()]", "speed"),
        ("phase_mode:SpatialLinear(step_ticks_x:65537,step_ticks_y:0),frames:[()]", "phase steps"),
        ("phase_mode:SpatialLinear(step_ticks_x:0,step_ticks_y:-65537),frames:[()]", "phase steps"),
        ("phase_mode:CellHash(seed:1,extra:2),frames:[()]", "extra"),
        ("frames:[(duration_ticks:0)]", "duration_ticks"),
        ("ticks_per_second:1,frames:[(duration_ticks:3601)]", "duration_ticks"),
        ("frames:[(sprite_guid:Some(((0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0))))]", "nonzero"),
        ("frames:[(sprite_path:\"assets/Else.png\")]", "inherited Sprite path"),
        ("frames:[(sprite_path:\"assets/../outside.png\")]", "asset path"),
        ("frames:[(extra:2)]", "extra"),
        ("unknown:2,frames:[()]", "unknown"),
    ] {
        let error = load(fields).unwrap_err().to_string();
        assert!(error.contains(expected), "{fields}: {error}");
    }
    let frames = vec!["(duration_ticks:864000)"; 64].join(",");
    let tile = load(&format!("ticks_per_second:240,speed:16.0,phase_mode:SpatialLinear(step_ticks_x:-65536,step_ticks_y:65536),frames:[{frames}]")).unwrap();
    assert_eq!(TileAnimationSampler::new(tile.animation.as_ref().unwrap()).unwrap().total_ticks(), 55_296_000);
    assert!(load(&format!("frames:[{}]", vec!["()"; 65].join(","))).unwrap_err().to_string().contains("1..=64"));
}

#[test]
fn animated_tile_sampling_vectors_are_shared_and_preserve_full_step_count() {
    use TileAnimationLoopMode::*;
    use TilePhaseMode::*;
    let wave = animated_tile_timing(&[10; 4], Loop, SpatialLinear { step_ticks_x: 5, step_ticks_y: 10 });
    let sampler = TileAnimationSampler::new(&wave).unwrap();
    assert_eq!(sampler.prefix_ticks(), &[0, 10, 20, 30, 40]);
    for (x, y, phase, frame) in [(-17, -1, 25, 2), (-16, -1, 30, 3), (-1, -1, 25, 2), (0, -1, 30, 3), (15, -1, 25, 2), (16, -1, 30, 3), (-1_048_576, 1_048_575, 30, 3), (1_048_575, -1_048_576, 35, 3)] {
        assert_eq!(sampler.sample(0, x, y), TileAnimationSample { phase_ticks: phase, local_tick: phase as u32, frame_index: frame });
    }
    for (tick, frame) in [(0, 2), (4, 2), (5, 3), (14, 3), (15, 0), (25, 1), (40, 2), (u64::MAX, 0)] {
        let clock = TileAnimationClock { completed_steps: tick, ..Default::default() };
        assert_eq!(clock.tick(&wave), tick);
        assert_eq!(sampler.sample_runtime(clock, -17, -1), Some(sampler.sample(tick, -17, -1)));
        assert_eq!(sampler.sample(tick, -17, -1).frame_index, frame);
    }

    let hash = TileAnimationSampler::new(&animated_tile_timing(&[10; 4], Loop, CellHash { seed: 0x2026_A11E })).unwrap();
    for (x, y, phase) in [(-18, 4, 34), (-17, 4, 0), (-1_048_576, 1_048_575, 30), (1_048_575, -1_048_576, 32), (0, 0, 19), (i32::MAX, i32::MIN, 14)] {
        assert_eq!(cell_hash_phase(0x2026_A11E, x, y, 40), phase);
        assert_eq!(hash.sample(0, x, y).frame_index, phase as usize / 10);
    }
    assert_eq!(cell_hash_phase(0, i32::MIN, i32::MAX, 1), 0);
    assert_eq!(hash.sample(5, -18, 4).frame_index, 3);
    assert_eq!(hash.sample(6, -18, 4).frame_index, 0);

    let ping_pong = TileAnimationSampler::new(&animated_tile_timing(&[10, 15, 5], PingPong, Synchronized)).unwrap();
    assert_eq!(ping_pong.period_ticks(), 60);
    for tick in 0..60 {
        let forward = ping_pong.sample(tick, 0, 0);
        let mirrored = ping_pong.sample(59 - tick, 0, 0);
        assert_eq!(forward, mirrored);
        assert_eq!(forward.frame_index, match tick.min(59 - tick) { 0..=9 => 0, 10..=24 => 1, _ => 2 });
        assert_eq!(ping_pong.sample(tick + 60, 0, 0), forward);
    }
    let one = TileAnimationSampler::new(&animated_tile_timing(&[15], PingPong, CellHash { seed: u32::MAX })).unwrap();
    assert_eq!((one.period_ticks(), one.preview_period_ticks()), (30, 1));
    for tick in [0, 14, 15, 29, 30, u64::MAX] { assert_eq!(one.sample(tick, -1, 0).frame_index, 0); }

    let once = TileAnimationSampler::new(&animated_tile_timing(&[2, 3, 1], Once, SpatialLinear { step_ticks_x: 2, step_ticks_y: 0 })).unwrap();
    for (tick, local_tick, frame_index) in [(0, 0, 0), (4, 0, 0), (5, 1, 0), (6, 2, 1), (8, 4, 1), (9, 5, 2), (10, 5, 2), (u64::MAX, 5, 2)] {
        assert_eq!(once.sample(tick, -1, 0), TileAnimationSample { phase_ticks: 4, local_tick, frame_index });
    }

    let mut frozen = wave.clone();
    frozen.speed = 0.0;
    let at_100 = TileAnimationClock { completed_steps: 100, ..Default::default() };
    assert_eq!(at_100.tick(&frozen), 0);
    let stopped = TileAnimationSampler::new(&frozen).unwrap();
    assert_eq!(stopped.sample_runtime(at_100, -17, -1), None);
    assert_eq!(stopped.sample(0, -17, -1).frame_index, 2);
    frozen.speed = 1.0;
    frozen.enabled = false;
    assert_eq!(TileAnimationSampler::new(&frozen).unwrap().sample_runtime(at_100, -17, -1), None);
    let half_rate = TileAnimation { speed: 0.5, ..wave };
    for (steps, expected) in [(0, 0), (1, 0), (2, 1), (3, 1), (120, 60), (120_000_000, 60_000_000)] {
        assert_eq!(TileAnimationClock { completed_steps: steps, ..Default::default() }.tick(&half_rate), expected);
    }
    assert_eq!(TileAnimationClock { completed_steps: 1, fixed_dt: (2.0 - 1e-9) / 60.0 }.tick(&TileAnimation::default()), 2);
    assert_eq!(TileAnimationClock { completed_steps: 1, fixed_dt: (2.0 - 1e-7) / 60.0 }.tick(&TileAnimation::default()), 1);
}

#[test]
fn animated_tile_authoring_preserves_static_bytes_and_sidecar() {
    let project = Project::new();
    let (_, tile) = project.sprite();
    let created = tile.create(&project.0, TILE).unwrap();
    let sidecar = AssetMeta::sidecar_path(&created.path);
    let meta_bytes = fs::read(&sidecar).unwrap();
    let canonical = fs::read(&created.path).unwrap();
    let legacy = format!("\u{feff}// hand-written\r\n(version:1,sprite_guid:{},sprite_slice_id:3)\r\n", ron::to_string(&tile.sprite_guid).unwrap());
    fs::write(&created.path, &legacy).unwrap();
    let mut draft = TileAsset::load(&created.path).unwrap();
    draft.save(&created.path).unwrap();
    assert_eq!(fs::read(&created.path).unwrap(), legacy.as_bytes());
    draft.animation = Some(TileAnimation::from_base_slice(draft.sprite_slice_id));
    draft.save(&created.path).unwrap();
    assert_eq!(TileAsset::load(&created.path).unwrap(), draft);
    TileAsset::restore_bytes(&created.path, legacy.as_bytes()).unwrap();
    assert_eq!(fs::read(&created.path).unwrap(), legacy.as_bytes());
    assert!(TileAsset::restore_bytes(&created.path, b"(invalid: true)").is_err());
    assert_eq!(fs::read(&created.path).unwrap(), legacy.as_bytes());
    assert_eq!(fs::read(&sidecar).unwrap(), meta_bytes);

    TileAsset::restore_bytes(&created.path, &canonical).unwrap();
    let mut animated = tile.clone();
    animated.animation = Some(TileAnimation::from_base_slice(tile.sprite_slice_id));
    animated.save(&created.path).unwrap();
    tile.save(&created.path).unwrap();
    assert_eq!(fs::read(&created.path).unwrap(), canonical);
    assert_eq!(fs::read(&sidecar).unwrap(), meta_bytes);
}

#[test]
fn animated_tile_dependencies_dedup_by_slice_and_warn_for_each_broken_frame() {
    let project = Project::new();
    let (mut meta, mut tile) = project.sprite();
    let cross = "assets/Cross.png";
    let cross_path = project.0.join(cross);
    fs::copy(project.0.join(SPRITE), &cross_path).unwrap();
    let cross_meta = AssetMeta::for_path(cross, ImporterKind::Sprite);
    cross_meta.write(&cross_path).unwrap();
    let missing = AssetGuid::from_hash(b"missing frame source");
    let mut animation = TileAnimation::from_base_slice(tile.sprite_slice_id);
    animation.enabled = false;
    animation.frames.extend([
        TileAnimationFrame { sprite_slice_id: 7, ..Default::default() },
        TileAnimationFrame { sprite_guid: Some(cross_meta.guid), sprite_path: cross.into(), ..Default::default() },
        TileAnimationFrame { sprite_slice_id: 7, sprite_path: SPRITE.into(), ..Default::default() },
        TileAnimationFrame { sprite_guid: Some(missing), sprite_path: "assets/Missing.png".into(), ..Default::default() },
    ]);
    tile.animation = Some(animation);
    let created = tile.create(&project.0, TILE).unwrap();
    let authored: Vec<_> = created.asset.sprite_dependencies().map(|reference| (reference.frame_index, reference.sprite.guid, reference.sprite.slice_id)).collect();
    assert_eq!(authored, [(None, meta.guid, 3), (Some(1), meta.guid, 7), (Some(2), cross_meta.guid, 0), (Some(4), missing, 0)]);

    meta.sprite.slices.retain(|slice| slice.id != 7);
    meta.write(&project.0.join(SPRITE)).unwrap();
    let tiles = TileAssetIndex::scan(&project.0).unwrap();
    let sprites = SpriteAssetIndex::scan(&project.0).unwrap();
    let report = tiles.check_sprite_dependencies(&sprites).unwrap();
    assert_eq!(report.dependencies.iter().map(|dep| (dep.frame_index, dep.sprite_path.as_str(), dep.sprite.slice_id)).collect::<Vec<_>>(), [(None, SPRITE, 3), (Some(2), cross, 0)]);
    assert_eq!(report.frame_warnings.iter().map(|warning| warning.frame_index).collect::<Vec<_>>(), [1, 3, 4]);
    assert!(report.frame_warnings[0].reason.contains("missing slice ID 7"));
    assert!(report.frame_warnings[2].to_string().contains("TileAnimationFrameFallback"));

    meta.sprite.slices.clear();
    meta.write(&project.0.join(SPRITE)).unwrap();
    let sprites = SpriteAssetIndex::scan(&project.0).unwrap();
    let error = tiles.check_sprite_dependencies(&sprites).unwrap_err().to_string();
    assert!(error.contains(TILE) && error.contains("missing slice ID 3"), "{error}");
}
