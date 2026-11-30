use super::*;
use me_asset::{AssetMeta, ImporterKind, SpriteAssetIndex, SpriteAtlas, SpriteAtlasCatalog, SpriteAtlasEntry, SpriteKey, SpriteMode, TileAsset, bake_sprite_atlases};
use me_ecs::SceneActive;
use me_ecs::tilemap::{CellCoord, TileRef, Tilemap};
use me_gpu::GpuDeviceConfig;
use std::fs;
use std::path::PathBuf;

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn player_startup_checks_a_disabled_offscreen_tile_and_recovers() {
    let name = format!("me-player-tile-preflight-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
    let project = Project(std::env::temp_dir().join(name));
    fs::create_dir_all(project.0.join("assets")).unwrap();
    let source_path = "assets/Swatch.png";
    let source = project.0.join(source_path);
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(&source).unwrap();
    let mut meta = AssetMeta::for_path(source_path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.next_slice_id = 3;
    let slice_id = meta.sprite.add_slice("Red".into(), [0, 0, 2, 2]).unwrap();
    meta.write(&source).unwrap();
    let key = SpriteKey { guid: meta.guid, slice_id };
    let tile_path = "assets/Red.tile.ron";
    let tile = TileAsset::new(key, source_path).create(&project.0, tile_path).unwrap();

    let mut app = App::new();
    let mut layer = Tilemap::default();
    layer.enabled = false;
    layer.set_tile(CellCoord::new(320, -3), Some(TileRef { tile_guid: tile.meta.guid, tile_path: tile_path.to_owned() })).unwrap();
    app.world.spawn((layer, SceneActive(false)));
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let start = |app: &mut App| Presentation::new(app, Arc::clone(&gpu), wgpu::TextureFormat::Rgba8UnormSrgb, &project.0, None);
    assert!(start(&mut app).is_ok());

    let saved_tile = fs::read(&tile.path).unwrap();
    let sidecar = AssetMeta::sidecar_path(&tile.path);
    let saved_sidecar = fs::read(&sidecar).unwrap();
    fs::remove_file(&tile.path).unwrap();
    fs::remove_file(&sidecar).unwrap();
    let failure = start(&mut app).err().expect("missing Tile must fail Player startup");
    for text in ["Tilemap preflight failed", "cell (320,-3)", tile_path, &tile.meta.guid.to_string()] { assert!(failure.contains(text), "{failure}"); }
    fs::write(&tile.path, saved_tile).unwrap();
    fs::write(&sidecar, saved_sidecar).unwrap();
    assert!(start(&mut app).is_ok());

    let mut edited = meta.clone();
    edited.sprite.slices.clear();
    edited.write(&source).unwrap();
    let failure = start(&mut app).err().expect("missing slice must fail Player startup");
    for text in ["cell (320,-3)", "missing slice ID 3", &key.guid.to_string(), &tile.meta.guid.to_string()] { assert!(failure.contains(text), "{failure}"); }
    meta.write(&source).unwrap();
    assert!(start(&mut app).is_ok());

    let atlas_path = "assets/Swatch.spriteatlas.ron";
    let atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: key.guid, path: source_path.to_owned(), slice_id }], ..Default::default() };
    let atlas_meta = AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas);
    atlas.write(&project.0.join(atlas_path)).unwrap();
    atlas_meta.write(&project.0.join(atlas_path)).unwrap();
    bake_sprite_atlases(&project.0, false).unwrap();
    let catalog = SpriteAtlasCatalog::open(&project.0, &SpriteAssetIndex::scan(&project.0).unwrap()).unwrap();
    let (manifest, entry) = catalog.lookup(key).unwrap();
    let page = catalog.page_path(manifest, entry.page_index).unwrap();
    fs::remove_file(page).unwrap();
    assert!(start(&mut app).is_ok(), "a disabled offscreen reference still accepts valid source fallback");
    println!("Player Presentation startup: disabled offscreen reference failed for missing Tile and slice; both recovered; missing atlas page allowed");

}
