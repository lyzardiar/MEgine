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
    let (_, tile) = project.sprite();
    tile.create(&project.0, TILE).unwrap();
    let atlas_path = project.0.join("assets/Sheet.spriteatlas.ron");
    let key = tile.sprite_key();
    let atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: key.guid, slice_id: key.slice_id, path: SPRITE.into() }], ..Default::default() };
    atlas.write(&atlas_path).unwrap();
    AssetMeta::for_path("assets/Sheet.spriteatlas.ron", ImporterKind::SpriteAtlas).write(&atlas_path).unwrap();
    let sprites = SpriteAssetIndex::scan(&project.0).unwrap();
    let tiles = TileAssetIndex::scan(&project.0).unwrap();
    assert_eq!(bake_sprite_atlases(&project.0, false).unwrap().len(), 1);
    let catalog = SpriteAtlasCatalog::open(&project.0, &sprites).unwrap();
    let (manifest, entry) = catalog.lookup(key).unwrap();
    assert_eq!(manifest.entries.len(), 1);
    assert!(catalog.load_page(manifest, entry.page_index).is_ok());
    fs::remove_file(catalog.page_path(manifest, entry.page_index).unwrap()).unwrap();
    assert!(catalog.load_page(manifest, entry.page_index).is_err());
    assert_eq!(tile.resolve_sprite(&sprites).unwrap().key, key);
    assert_eq!(tiles.validate_sprite_dependencies(&sprites).unwrap().len(), 1);
}
