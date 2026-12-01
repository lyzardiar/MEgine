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

#[test]
fn player_startup_checks_every_enabled_rule_in_a_disabled_offscreen_layer() {
    use me_asset::{NeighborCondition, RuleTileAsset};
    use me_scene::{SceneName, capture_scene_snapshot, save_scene_ron};
    let name = format!("me-player-rule-preflight-{}", std::process::id());
    let project = Project(std::env::temp_dir().join(name));
    fs::create_dir_all(project.0.join("assets")).unwrap();
    let path = "assets/RuleSource.png";
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(project.0.join(path)).unwrap();
    let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let default = meta.sprite.add_slice("Default".into(), [0, 0, 2, 2]).unwrap();
    let output = meta.sprite.add_slice("Rule".into(), [2, 0, 2, 2]).unwrap();
    meta.write(&project.0.join(path)).unwrap();
    let mut asset = RuleTileAsset::new(SpriteKey { guid: meta.guid, slice_id: default }, path);
    let id = asset.add_rule().unwrap();
    asset.rules[0].neighbors[0] = NeighborCondition::This;
    asset.rules[0].sprite_slice_id = output;
    let source = asset.create(&project.0, "assets/Offscreen.ruletile.ron").unwrap();

    let mut app = App::new();
    let mut layer = Tilemap::default();
    layer.enabled = false;
    layer.set_tile(CellCoord::new(-320, 80), Some(TileRef { tile_guid: source.meta.guid, tile_path: source.relative.clone() })).unwrap();
    let grid = app.world.spawn((me_ecs::tilemap::Grid2D::default(), me_ecs::LocalTransform::IDENTITY)).id();
    app.world.spawn((layer, me_ecs::ParentEntity(grid), me_ecs::LocalTransform::IDENTITY, SceneActive(false), SceneName("Hidden probe".into())));
    let scene = "assets/Proof.mscene.ron";
    let snapshot = capture_scene_snapshot(&mut app.world, "Proof");
    save_scene_ron(&project.0.join(scene), &snapshot).unwrap();
    assert!(crate::build_app(&project.0, Some(Path::new(scene)), None).is_ok());

    meta.sprite.slices.retain(|slice| slice.id != output);
    meta.write(&project.0.join(path)).unwrap();
    let failure = crate::build_app(&project.0, Some(Path::new(scene)), None).err().unwrap();
    for text in [scene.replace('/', std::path::MAIN_SEPARATOR_STR), "Hidden probe".into(), "cell (-320,80)".into(), format!("rule ID {id}"), source.meta.guid.to_string(), meta.guid.to_string(), format!("missing slice ID {output}")] {
        assert!(failure.replace('\\', "/").contains(&text.replace('\\', "/")), "{failure}");
    }
    asset.rules[0].enabled = false;
    asset.update(&project.0, &source.relative, source.meta.guid).unwrap();
    assert!(crate::build_app(&project.0, Some(Path::new(scene)), None).is_ok());
}

#[test]
fn sprite_skin_player_startup_rejects_invalid_weights_only_when_enabled() {
    use me_asset::SpriteRig2DAsset;
    use me_render::SpriteSkin2D;
    let name = format!("me-player-skin-preflight-{}", std::process::id());
    let project = Project(std::env::temp_dir().join(name));
    fs::create_dir_all(project.0.join("assets")).unwrap();
    let mut rig = SpriteRig2DAsset::default();
    rig.mesh.source_sprite_guid = AssetGuid::from_hash(b"arm reference");
    let source = rig.create(&project.0, "assets/Arm.spriterig.ron").unwrap();
    rig.mesh.vertices[1].influences[0].weight = 0.8;
    rig.mesh.vertices[1].influences[1].weight = 0.8;
    fs::write(&source.path, ron::to_string(&rig).unwrap()).unwrap();

    let mut app = App::new();
    let arm = app.world.spawn((SpriteRenderer::default(), SpriteSkin2D { rig_guid: Some(source.meta.guid), rig_path: source.relative, ..Default::default() })).id();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let start = |app: &mut App| Presentation::new(app, Arc::clone(&gpu), HEADLESS_FORMAT, &project.0, None);
    let failure = start(&mut app).err().expect("invalid enabled weights must fail Presenter startup");
    let json: serde_json::Value = serde_json::from_str(failure.strip_prefix("SpriteSkin2D preflight failed: ").unwrap()).unwrap();
    assert_eq!(json["code"], "SpriteSkinPreflightFailed");
    assert_eq!(json["diagnostics"][0]["code"], "InvalidWeights");
    assert_eq!(json["diagnostics"][0]["vertex_index"], 1);
    assert!(json["diagnostics"].get(1).is_none());
    app.world.get_mut::<SpriteSkin2D>(arm).unwrap().enabled = false;
    assert!(start(&mut app).is_ok());
}

#[test]
fn player_particle_flipbook_preflights_unused_slots_at_f0_and_accepts_source_fallback() {
    use me_scene::SceneName;
    use me_vfx::{ParticleFlipbook2D, ParticleFlipbookFrame2D, ParticleSystem2D};

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-6fb71191").join(format!("player-f0-{}", std::process::id()));
    let project = Project(path);
    fs::create_dir_all(project.0.join("assets")).unwrap();
    let source_path = "assets/Particle.png";
    let source = project.0.join(source_path);
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(&source).unwrap();
    let mut meta = AssetMeta::for_path(source_path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let slice = meta.sprite.add_slice("Frame".into(), [0, 0, 2, 2]).unwrap();
    meta.write(&source).unwrap();
    let valid = ParticleFlipbookFrame2D { sprite_guid: Some(meta.guid), sprite_path: source_path.into(), sprite_slice_id: slice };
    let solid = ParticleFlipbookFrame2D { sprite_slice_id: 15, ..Default::default() };
    let missing = ParticleFlipbookFrame2D { sprite_slice_id: 37, ..valid.clone() };

    let mut app = App::new();
    let entity = app.world.spawn((SceneName("Dormant emitter".into()), SceneActive(false), ParticleSystem2D { play_on_awake: false,
        sprite_path: "assets/Dormant.png".into(), flipbook: ParticleFlipbook2D { enabled: true, frames: vec![valid.clone(), solid, missing], ..Default::default() },
        ..Default::default() })).id();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let start = |app: &mut App| Presentation::new(app, Arc::clone(&gpu), HEADLESS_FORMAT, &project.0, None);
    let error = start(&mut app).err().expect("unused invalid slot must fail startup");
    for expected in ["Dormant emitter", "frames[2]", source_path, "missing slice ID 37", &meta.guid.to_string()] {
        assert!(error.contains(expected), "{error}");
    }
    app.world.get_mut::<ParticleSystem2D>(entity).unwrap().flipbook.frames[2] = valid.clone();
    assert!(start(&mut app).is_ok(), "active table ignores the legacy Sprite");

    let atlas_path = "assets/Particle.spriteatlas.ron";
    let key = SpriteKey { guid: meta.guid, slice_id: slice };
    let atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: meta.guid, path: source_path.into(), slice_id: slice }], ..Default::default() };
    atlas.write(&project.0.join(atlas_path)).unwrap();
    AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas).write(&project.0.join(atlas_path)).unwrap();
    bake_sprite_atlases(&project.0, false).unwrap();
    let catalog = SpriteAtlasCatalog::open(&project.0, &SpriteAssetIndex::scan(&project.0).unwrap()).unwrap();
    let (manifest, entry) = catalog.lookup(key).unwrap();
    fs::remove_file(catalog.page_path(manifest, entry.page_index).unwrap()).unwrap();
    assert!(start(&mut app).is_ok(), "missing atlas page accepts valid source fallback");

    let mut emitter = app.world.get_mut::<ParticleSystem2D>(entity).unwrap();
    emitter.flipbook.enabled = false;
    emitter.flipbook.frames[2].sprite_slice_id = 37;
    assert!(start(&mut app).err().unwrap().contains("assets/Dormant.png"));
    app.world.get_mut::<ParticleSystem2D>(entity).unwrap().sprite_path.clear();
    assert!(start(&mut app).is_ok(), "disabled table ignores its unavailable frames");
}
