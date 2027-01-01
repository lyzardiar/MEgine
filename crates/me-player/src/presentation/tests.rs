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
fn script_image_sprite_loads_an_unreferenced_import_after_player_startup() {
    use me_script::{ScriptHostAdapter, ScriptRuntimeCommand};
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E541");
    fs::create_dir_all(&artifacts).unwrap();
    let project = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    fs::create_dir_all(project.path().join("assets")).unwrap();
    let path = "assets/Late.png";
    let source = project.path().join(path);
    image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 255, 0, 255])).save(&source).unwrap();
    let meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    meta.write(&source).unwrap();
    let key = SpriteKey { guid: meta.guid, slice_id: 0 };
    let mut app = App::new();
    let actor = app.world.spawn(UiImage::default()).id();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut presentation = Presentation::new(&mut app, gpu, HEADLESS_FORMAT, project.path(), None).unwrap();
    assert_eq!(app.world.resource::<ExtractedScene>().env.emissive_scale, 1.0);
    assert!(presentation.sprite_sample(Some(key.guid), path, 0).is_none());
    me_scene::SceneScriptHost.apply_runtime_command(&mut app.world, actor, ScriptRuntimeCommand::ImageSprite(Some((key, path.into()))));
    presentation.sync_canvas_mask_assets(&mut app);
    assert_eq!(presentation.sprite_sample(Some(key.guid), path, 0).unwrap().sprite.key, key);
    assert!(app.world.resource::<me_scene::ScriptImageSpriteChanges>().0.is_empty());
}

#[test]
fn player_image_mask_missing_slice_blocks_subtree_and_rebind_recovers() {
    use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, UiCanvas};
    use me_ui_bridge::{CanvasIssue, CanvasViewport};
    let name = format!("me-player-mask-preflight-{}", std::process::id());
    let project = Project(std::env::temp_dir().join(name));
    fs::create_dir_all(project.0.join("assets")).unwrap();
    let path = "assets/Mask.png";
    let source = project.0.join(path);
    image::RgbaImage::from_raw(2, 1, vec![255, 255, 255, 255, 255, 255, 255, 0]).unwrap().save(&source).unwrap();
    AssetMeta::for_path(path, ImporterKind::Sprite).write(&source).unwrap();

    let mut app = App::new();
    let root = app.world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let mask = app.world.spawn((me_ecs::ParentEntity(root), RectTransform { size_delta: [32.0; 2], ..Default::default() },
        UiMask { show_mask_graphic: false, ..Default::default() }, UiImage { sprite_path: path.into(), sprite_slice_id: 9999, ..Default::default() })).id();
    let child = app.world.spawn((me_ecs::ParentEntity(mask), RectTransform { size_delta: [32.0; 2], ..Default::default() }, UiImage::default())).id();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut presentation = Presentation::new(&mut app, gpu, HEADLESS_FORMAT, &project.0, None).unwrap();
    let mut canvas = CanvasRuntime::default();
    let view = CanvasViewport::from_target(64, 64, 1.0);
    canvas.layout_frame(&mut app.world, view);
    assert!(canvas.frame().hit_test_detail([22.0, 32.0]).is_none());
    assert_eq!(canvas.take_diagnostics()[0].reason, CanvasIssue::MissingMaskSprite);

    app.world.get_mut::<UiImage>(mask).unwrap().sprite_slice_id = 0;
    assert!(presentation.sync_canvas_mask_assets(&mut app));
    canvas.layout_frame(&mut app.world, view);
    assert_eq!(canvas.frame().hit_test_detail([22.0, 32.0]).unwrap().entity, child);
    assert!(canvas.frame().hit_test_detail([42.0, 32.0]).is_none());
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
fn player_sprite_normal_preflight_covers_world_animation_and_tiles() {
    use me_anim::anim2d::{AnimationClip2D, ClipRef, SpriteFrameRef, Track2D, TrackProperty2D, TrackValue2D};
    use me_render::sprite_assets::sprite_normal_assets::{SpriteNormalDiagnosticCode, SpriteNormalState};
    use me_scene::animation_2d::{AnimationDriver2D, SerializedAnimationPlayer2D};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask-628cab7a");
    fs::create_dir_all(&root).unwrap();
    let stage = me_project::StagingDir::new(&root).unwrap();
    let project = stage.path();
    fs::create_dir_all(project.join("assets")).unwrap();
    let png = |relative: &str, size: [u32; 2]| {
        image::RgbaImage::from_pixel(size[0], size[1], image::Rgba([128, 128, 255, 255])).save(project.join(relative)).unwrap();
    };
    let normal_path = "assets/Normal.png";
    png(normal_path, [4, 4]);
    let mut normal = AssetMeta::for_path(normal_path, ImporterKind::Sprite);
    normal.sprite.srgb = false;
    normal.write(&project.join(normal_path)).unwrap();
    let write_albedo = |path: &str| {
        png(path, [4, 4]);
        let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
        meta.sprite.normal_map_guid = Some(normal.guid);
        meta.sprite.normal_map_path = "assets/BeforeRename.png".into();
        meta.write(&project.join(path)).unwrap();
        SpriteKey { guid: meta.guid, slice_id: 0 }
    };
    let main_path = "assets/Main.png";
    let main = write_albedo(main_path);
    let frame_path = "assets/FutureFrame.png";
    let frame = write_albedo(frame_path);
    let tile_path = "assets/Tile.png";
    let tile = write_albedo(tile_path);
    let tile_asset = TileAsset::new(tile, tile_path).create(project, "assets/Normal.tile.ron").unwrap();
    let mut layer = Tilemap::default();
    layer.enabled = false;
    layer.set_tile(CellCoord::new(320, -3), Some(TileRef { tile_guid: tile_asset.meta.guid, tile_path: tile_asset.relative })).unwrap();
    let mut track = TrackProperty2D::SpriteFrame.empty_kind();
    assert!(track.upsert_key(30, TrackValue2D::SpriteFrame(SpriteFrameRef { sprite_guid: frame.guid, sprite_path: frame_path.into(), sprite_slice_id: 0 })));
    let clip = AnimationClip2D { tracks: vec![Track2D::new(0, track)], ..Default::default() };
    let clip_path = "assets/Future.anim2d.ron";
    fs::write(project.join(clip_path), clip.to_ron().unwrap()).unwrap();
    let clip_meta = AssetMeta::for_path(clip_path, ImporterKind::Animation2DClip);
    clip_meta.write(&project.join(clip_path)).unwrap();
    let motion = SerializedAnimationPlayer2D { driver: AnimationDriver2D::Timeline(ClipRef { guid: clip_meta.guid, path: clip_path.into() }), ..Default::default() };
    let atlas_path = "assets/Normal.spriteatlas.ron";
    SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: normal.guid, path: normal_path.into(), slice_id: 0 }], ..Default::default() }.write(&project.join(atlas_path)).unwrap();
    AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas).write(&project.join(atlas_path)).unwrap();
    let manifest = bake_sprite_atlases(project, false).unwrap().remove(0);
    let sprites = SpriteAssetIndex::scan(project).unwrap();
    let catalog = SpriteAtlasCatalog::open(project, &sprites).unwrap();
    let page = catalog.page_path(&manifest, 0).unwrap();

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let start = || {
        let mut app = App::new();
        app.world.spawn((SpriteRenderer { sprite_guid: Some(main.guid), sprite_path: main_path.into(), ..Default::default() }, motion.resolve(|_| None)));
        app.world.spawn((layer.clone(), SceneActive(false)));
        Presentation::new(&mut app, Arc::clone(&gpu), HEADLESS_FORMAT, project, None)
    };
    let assert_status = |expected, diagnostic| {
        let presentation = start().unwrap();
        let assets = presentation.assets.unwrap().unwrap();
        for key in [main, frame, tile] {
            let status = assets.normal_status(key).unwrap();
            assert_eq!(status.state, expected);
            assert_eq!(status.diagnostic.map(|issue| issue.code), diagnostic);
        }
    };
    assert_status(SpriteNormalState::AtlasLinearPage, None);
    fs::remove_file(page).unwrap();
    assert_status(SpriteNormalState::SourceFallback, None);
    png(normal_path, [2, 4]);
    assert_status(SpriteNormalState::FlatFallback, Some(SpriteNormalDiagnosticCode::SizeMismatch));
    fs::write(project.join(normal_path), b"broken normal").unwrap();
    assert_status(SpriteNormalState::FlatFallback, Some(SpriteNormalDiagnosticCode::Missing));
    fs::remove_file(project.join(main_path)).unwrap();
    assert!(start().err().expect("missing main Sprite must block startup").contains(main_path));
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

#[test]
fn player_preflight_blocks_broken_sprite_and_skips_self_intersecting_shape() {
    use me_ecs::{LocalTransform, WorldTransform};
    use me_render::{Camera3D, CameraClearFlags, CameraProjection, LightMode2D};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_299ece6b");
    fs::create_dir_all(&root).unwrap();
    let project = me_project::StagingDir::new(&root).unwrap();
    let path = "assets/Terrain.png";
    let source = project.path().join(path);
    fs::create_dir_all(source.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(&source).unwrap();
    let mut meta = AssetMeta::for_path(path, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.pixels_per_unit = 4.0;
    let slice_id = meta.sprite.add_slice("Terrain".into(), [0, 0, 4, 4]).unwrap();
    meta.write(&source).unwrap();

    let mut app = crate::new_player_app(true);
    app.world.spawn((Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor, ..Default::default() },
        LocalTransform::from_translation(me_base::Vec3::new(0.0, 0.0, 10.0)), WorldTransform::default()));
    let square = SpriteShape2D::default().control_points;
    let mut bowtie = square.clone();
    bowtie.swap(1, 2);
    bowtie[2].position[1] += 0.25;
    let entity = app.world.spawn((SceneName("Crossed terrain".into()), SpriteShape2D {
        control_points: bowtie, light_mode: LightMode2D::Unlit, fill_enabled: true, edge_enabled: true, ..Default::default()
    })).id();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let start = |app: &mut App| Presentation::new(app, Arc::clone(&gpu), HEADLESS_FORMAT, project.path(), None);
    assert!(start(&mut app).is_ok(), "enabled empty references are allowed");

    {
        let mut shape = app.world.get_mut::<SpriteShape2D>(entity).unwrap();
        shape.fill_sprite_guid = Some(meta.guid);
        shape.fill_sprite_path = path.into();
        shape.fill_sprite_slice_id = 37;
        shape.edge_sprite_guid = Some(meta.guid);
        shape.edge_sprite_path = path.into();
        shape.edge_sprite_slice_id = 38;
        shape.edge_enabled = false;
    }
    let assert_broken = |app: &mut App, channel, slice| {
        let error = start(app).err().expect("broken reference must block startup before capture");
        for expected in ["SpriteShape2D", "Crossed terrain", &meta.guid.to_string(), path, &format!("slice_id {slice}")] {
            assert!(error.contains(expected), "{error}");
        }
        assert!(error.to_ascii_lowercase().replace('"', "").contains(&format!("channel {channel},")), "{error}");
    };
    assert_broken(&mut app, "fill", 37);
    {
        let mut shape = app.world.get_mut::<SpriteShape2D>(entity).unwrap();
        shape.fill_enabled = false;
        shape.edge_enabled = true;
    }
    assert_broken(&mut app, "edge", 38);
    {
        let mut shape = app.world.get_mut::<SpriteShape2D>(entity).unwrap();
        shape.fill_enabled = true;
        shape.fill_sprite_slice_id = slice_id;
        shape.edge_enabled = false;
    }

    let atlas_path = "assets/Terrain.spriteatlas.ron";
    let atlas = SpriteAtlas { entries: vec![SpriteAtlasEntry::Sprite { guid: meta.guid, path: path.into(), slice_id }], ..Default::default() };
    atlas.write(&project.path().join(atlas_path)).unwrap();
    AssetMeta::for_path(atlas_path, ImporterKind::SpriteAtlas).write(&project.path().join(atlas_path)).unwrap();
    bake_sprite_atlases(project.path(), false).unwrap();
    let catalog = SpriteAtlasCatalog::open(project.path(), &SpriteAssetIndex::scan(project.path()).unwrap()).unwrap();
    let (manifest, entry) = catalog.lookup(SpriteKey { guid: meta.guid, slice_id }).unwrap();
    fs::remove_file(catalog.page_path(manifest, entry.page_index).unwrap()).unwrap();
    let mut presentation = start(&mut app).expect("missing atlas page falls back to the source and disabled edge is skipped");
    let mut capture = |app: &mut App| {
        app.tick_edit_only();
        presentation.capture(app, &gpu, 64, 64).unwrap().0
    };
    let skipped = capture(&mut app);
    app.world.get_mut::<SpriteShape2D>(entity).unwrap().enabled = false;
    assert!(capture(&mut app) == skipped, "self-intersecting shape must submit no visible geometry");
    {
        let mut shape = app.world.get_mut::<SpriteShape2D>(entity).unwrap();
        shape.enabled = true;
        shape.control_points = square;
    }
    assert!(capture(&mut app) != skipped, "correcting the contour must restore drawing");
}

#[test]
fn shared_sprite_player_startup_rejects_missing_root_before_presentation() {
    use me_render::{SpriteSkin2D, sprite_skin::SpritePartMember2D};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_447e4945");
    fs::create_dir_all(&root).unwrap();
    let staging = me_project::StagingDir::new(&root).unwrap();
    let scene = Path::new("MissingRoot.mscene.ron");
    let mut source = App::new();
    source.world.spawn((me_ecs::SceneRecordId(12), SpriteRenderer::default(), SpriteSkin2D {
        shared_member: Some(SpritePartMember2D { group_root_id: 7, category_id: 20, part_id: 201 }), ..Default::default()
    }));
    let document = me_scene::capture_scene_document(&mut source.world, "Missing root");
    me_scene::format::save_scene_ron(&staging.path().join(scene), &document).unwrap();
    let err = crate::load_app(staging.path(), Some(scene), true).err().expect("invalid member must fail scene startup");
    let json: serde_json::Value = serde_json::from_str(err.strip_prefix("shared Sprite preflight failed: ").unwrap()).unwrap();
    assert_eq!(json["code"], "SpritePartPreflightFailed");
    assert_eq!(json["diagnostics"][0]["member_id"], 12);
    assert_eq!(json["diagnostics"][0]["reason"], "GroupMissing");
}

#[test]
fn player_mesh_textures_publish_a_complete_startup_batch_after_repair() {
    use me_render::MeshRenderer;
    use me_scene::{MeshTextureRef, MeshTextureRefs};

    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = project.path();
    fs::create_dir_all(root.join("assets")).unwrap();
    let mut world = me_ecs::World::new();
    let mut entities = Vec::new();
    for i in 0u8..10 {
        let path = format!("assets/map-{i}.png");
        let reference = MeshTextureRef { guid: None, path: path.clone() };
        let refs = MeshTextureRefs { base: Some(reference.clone()), normal: Some(reference.clone()), orm: Some(reference.clone()), emission: Some(reference) };
        let entity = world.spawn((MeshRenderer::default(), refs)).id();
        // Two names resolve to the same pixels and content digest.
        image::RgbaImage::from_pixel(3, 2, image::Rgba([i % 9, 95, 128, 230])).save(root.join(&path)).unwrap();
        entities.push((entity, path));
    }
    let broken = root.join(&entities[5].1);
    let saved = fs::read(&broken).unwrap();
    fs::write(&broken, &saved[..saved.len() / 2]).unwrap();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::with_project_startup(gpu, HEADLESS_FORMAT, None);
    renderer.configure_textures_for_scene([10; 4], (8, 4, 2, 1));
    let capacity = renderer.remaining_material_texture_layers();
    let mut bindings = MeshTextureBindings::default();
    let layers = |world: &me_ecs::World, entity| {
        let mesh = world.get::<MeshRenderer>(entity).unwrap();
        [mesh.albedo_tex, mesh.normal_tex, mesh.orm_tex, mesh.emissive_tex]
    };
    let error = bindings.sync_startup(&mut world, &mut renderer, root).unwrap_err();
    assert!(error.contains("Base Map 'assets/map-5.png'"), "{error}");
    assert!(entities.iter().all(|&(entity, _)| layers(&world, entity) == [0; 4]));
    fs::write(&broken, saved).unwrap();
    bindings.sync_startup(&mut world, &mut renderer, root).unwrap();
    assert_eq!(renderer.remaining_material_texture_layers(), capacity.map(|n| n - 9));
    for (entity, path) in &entities {
        let digest = *blake3::hash(&fs::read(root.join(path)).unwrap()).as_bytes();
        for (slot, layer) in layers(&world, *entity).into_iter().enumerate() {
            assert_ne!(layer, 0);
            assert_eq!(renderer.project_texture_digest(slot, layer), Some(digest));
        }
    }
    assert_eq!(layers(&world, entities[0].0), layers(&world, entities[9].0));
}

#[test]
fn player_decal_albedo_binds_before_draw_and_caches_missing_source() {
    use me_render::DecalProjector;

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711_b65");
    fs::create_dir_all(&artifacts).unwrap();
    let project = me_project::StagingDir::new(&artifacts).unwrap();
    let root = project.path();
    fs::create_dir_all(root.join("assets")).unwrap();
    let path = "assets/decal.png";
    let missing = "assets/missing.png";
    image::RgbaImage::from_pixel(3, 2, image::Rgba([221, 53, 36, 220])).save(root.join(path)).unwrap();
    let digest = *blake3::hash(&fs::read(root.join(path)).unwrap()).as_bytes();

    let mut app = crate::new_player_app(true);
    let entities = [path, missing, ""].map(|path| app.world.spawn(DecalProjector {
        albedo_tex: 12, albedo_path: path.into(), ..Default::default()
    }).id());
    app.tick_edit_only();

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::with_project_startup(gpu, HEADLESS_FORMAT, None);
    renderer.configure_textures_for_scene([4; 4], (8, 4, 2, 1));
    let mut bindings = MeshTextureBindings::default();
    bindings.sync_startup(&mut app.world, &mut renderer, root).unwrap();
    refresh_extracted_mesh_textures(&mut app.world);
    let layers = |app: &App| entities.map(|entity| app.world.get::<DecalProjector>(entity).unwrap().albedo_tex);
    let draw_layers = |app: &App| entities.map(|entity| {
        app.world.resource::<ExtractedScene>().decals.iter().find(|draw| draw.entity == entity).unwrap().albedo_tex
    });
    let [base, _, _] = layers(&app);
    assert_ne!(base, 0);
    assert_eq!(renderer.project_texture_digest(0, base), Some(digest));
    assert_eq!(draw_layers(&app), [base, 0, 0]);

    fs::copy(root.join(path), root.join(missing)).unwrap();
    bindings.sync(&mut app.world, &mut renderer, root).unwrap();
    assert_eq!(layers(&app), [base, 0, 0], "a missing texture stays cached in this renderer");
    MeshTextureBindings::default().sync(&mut app.world, &mut renderer, root).unwrap();
    assert_eq!(layers(&app), [base, base, 0], "a cold binding resolves the repaired source and reuses the Base layer");
}

#[test]
fn player_mesh_textures_bind_cold_and_publish_new_references_before_capture() {
    use me_ecs::{LocalTransform, WorldTransform};
    use me_render::MeshRenderer;
    use me_scene::{MeshTextureRef, MeshTextureRefs};

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/recheck/a10/cold");
    fs::create_dir_all(&artifacts).unwrap();
    let project = me_project::StagingDir::new(&artifacts).unwrap();
    fs::create_dir_all(project.path().join("assets")).unwrap();
    let path = "assets/paint.png";
    let source = project.path().join(path);
    image::RgbaImage::from_pixel(4, 4, image::Rgba([221, 53, 36, 255])).save(&source).unwrap();
    let meta = AssetMeta::for_path(path, ImporterKind::TextureColor);
    meta.write(&source).unwrap();
    let reference = MeshTextureRef { guid: Some(meta.guid), path: path.into() };
    let mut app = crate::new_player_app(true);
    let old = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::default(),
        MeshRenderer { normal_tex: 17, ..Default::default() },
        MeshTextureRefs { base: Some(reference.clone()), ..Default::default() })).id();
    let legacy = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::default(),
        MeshRenderer { albedo_tex: 7, normal_tex: 8, ..Default::default() })).id();
    app.tick_edit_only(); // Deliberately extract before cold binding.
    app.world.resource_mut::<ExtractedScene>().env.ambient_intensity = 0.375;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut presentation = Presentation::new(&mut app, Arc::clone(&gpu), HEADLESS_FORMAT, project.path(), None).unwrap();
    assert_eq!(app.world.resource::<ExtractedScene>().env.ambient_intensity, 0.375);
    let base = app.world.get::<MeshRenderer>(old).unwrap().albedo_tex;
    assert_ne!(base, 0);
    assert_eq!(app.world.get::<MeshRenderer>(old).unwrap().normal_tex, 17);
    let draw_layer = |app: &App, entity| {
        let draw = app.world.resource::<ExtractedScene>().draws.iter().find(|draw| draw.entity == entity).unwrap();
        [draw.metallic_roughness_model[3] as u32, draw.emissive[3] as u32]
    };
    assert_eq!(draw_layer(&app, old), [base, 17]);
    assert_eq!(draw_layer(&app, legacy), [7, 8]);

    let canvas = crate::canvas::PlayerCanvas::new(&mut app, 64, 64, 1.0, gpu.device.limits().max_texture_dimension_2d).unwrap();
    canvas.refresh(&mut app);
    presentation.capture(&mut app, &gpu, 64, 64).unwrap();
    // A previously resolved source remains resident even if the source later disappears.
    fs::remove_file(&source).unwrap();
    let dynamic = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::default(), MeshRenderer::default(),
        MeshTextureRefs { base: Some(reference), ..Default::default() })).id();
    app.tick_edit_only();
    canvas.refresh(&mut app);
    presentation.capture(&mut app, &gpu, 64, 64).unwrap();
    assert_eq!(app.world.get::<MeshRenderer>(dynamic).unwrap().albedo_tex, base);
    assert_eq!(draw_layer(&app, dynamic)[0], base);
    assert_eq!(draw_layer(&app, legacy), [7, 8]);

    let bad = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::default(), MeshRenderer::default(),
        MeshTextureRefs { base: Some(MeshTextureRef { guid: None, path: "assets/missing.png".into() }), ..Default::default() })).id();
    app.tick_edit_only();
    canvas.refresh(&mut app);
    assert!(presentation.capture(&mut app, &gpu, 64, 64).unwrap_err().contains("missing.png"));
    assert_eq!(app.world.get::<MeshRenderer>(old).unwrap().albedo_tex, base);
    app.world.despawn(bad);
    app.tick_edit_only();
    canvas.refresh(&mut app);
    presentation.capture(&mut app, &gpu, 64, 64).unwrap();

    let normal_path = "assets/normal.png";
    let normal_file = project.path().join(normal_path);
    image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 128, 255, 255])).save(&normal_file).unwrap();
    let normal_meta = AssetMeta::for_path(normal_path, ImporterKind::TextureNormal);
    normal_meta.write(&normal_file).unwrap();
    let normal = MeshTextureRef { guid: Some(normal_meta.guid), path: normal_path.into() };
    let mut scratch = crate::new_player_app(true);
    let scratch_mesh = scratch.world.spawn((MeshRenderer::default(), MeshTextureRefs { normal: Some(normal.clone()), ..Default::default() })).id();
    let missing = scratch.world.spawn((MeshRenderer::default(), MeshTextureRefs {
        base: Some(MeshTextureRef { guid: None, path: "assets/missing-stage.png".into() }), ..Default::default()
    })).id();
    SpriteRigAssets2D::prepare_player(&mut scratch.world, project.path(), me_scene::scene_record_id).unwrap();
    assert!(presentation.stage_scene(&mut scratch.world, project.path()).err().unwrap().contains("missing-stage.png"));
    assert_eq!(scratch.world.get::<MeshRenderer>(scratch_mesh).unwrap().normal_tex, 0, "staging does not mutate scratch materials");
    assert_eq!(app.world.get::<MeshRenderer>(old).unwrap().albedo_tex, base, "failed staging preserves the live scene");
    presentation.capture(&mut app, &gpu, 64, 64).unwrap();

    scratch.world.despawn(missing);
    let staged = presentation.stage_scene(&mut scratch.world, project.path()).unwrap();
    assert_eq!(scratch.world.get::<MeshRenderer>(scratch_mesh).unwrap().normal_tex, 0);
    // The committed world has a different entity ID, as in a scene transition.
    let incoming = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::default(),
        MeshRenderer { albedo_tex: me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO, ..Default::default() },
        MeshTextureRefs { normal: Some(normal), ..Default::default() })).id();
    presentation.commit_scene(&mut app, staged);
    let new_mesh = app.world.get::<MeshRenderer>(incoming).unwrap();
    assert_ne!(new_mesh.normal_tex, 0);
    assert_eq!(new_mesh.albedo_tex, me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO);
    assert_eq!(app.world.get::<MeshRenderer>(old).unwrap().albedo_tex, base, "additive publication preserves old bindings");
    app.tick_edit_only();
    canvas.refresh(&mut app);
    presentation.capture(&mut app, &gpu, 64, 64).unwrap();
    assert_eq!(draw_layer(&app, incoming)[1], app.world.get::<MeshRenderer>(incoming).unwrap().normal_tex);
}

#[test]
fn reflection_probe_changes_revision_only_when_preview_resources_change() {
    use me_render::reflection_probe::{ReflectionProbe, reflection_probe_paths, save_reflection_probe};
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/reflection-probe");
    fs::create_dir_all(&artifacts).unwrap();
    let temp = me_project::StagingDir::new(&artifacts.canonicalize().unwrap()).unwrap();
    let scene = temp.path().join("Scene.mscene.ron");
    let probe = ReflectionProbe { position: [0.0; 3], radius: 4.0 };
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::with_project_startup(gpu, HEADLESS_FORMAT, None);
    let revision = |renderer: &SceneRenderer| renderer.static_preview_resources(0, [0.0; 4]).unwrap()[1];
    let initial = revision(&renderer);
    renderer.set_scene_reflection_probe(Some(&scene)).unwrap();
    assert_eq!(revision(&renderer), initial);
    save_reflection_probe(&scene, probe, 32, &vec![[1.0, 2.0, 4.0]; 128 * 64]).unwrap();
    renderer.set_scene_reflection_probe(Some(&scene)).unwrap();
    renderer.sync_scene_reflection_probe(Some(&scene)).unwrap();
    assert_eq!(revision(&renderer), initial + 1);
    renderer.set_scene_reflection_probe(None).unwrap();
    assert_eq!(revision(&renderer), initial + 2);
    renderer.set_scene_reflection_probe(Some(&scene)).unwrap();
    fs::write(&reflection_probe_paths(&scene)[1], b"broken").unwrap();
    assert!(renderer.set_scene_reflection_probe(Some(&scene)).is_err());
    assert_eq!(revision(&renderer), initial + 4);
    renderer.set_scene_reflection_probe(None).unwrap();
    assert_eq!(revision(&renderer), initial + 4);
}

#[test]
fn player_legacy_environment_changes_only_on_single_scene_switch() {
    use me_render::{RenderPipelineAsset, ShadowResolution};
    use me_script::{SceneSwitchQueue, SceneSwitchTarget, ScriptSessionOptions};

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();

    for project_hdr in [false, true] {
        let temp = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = me_scene::scene_switch::verify::prepare(temp.path()).unwrap().canonicalize().unwrap();
        let project = me_project::Project::open(&root).unwrap();
        let catalog = project.scene_list().unwrap().catalog;
        let write_hdr = |name: &str, pixel: [u8; 4]| {
            let mut bytes = b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n".to_vec();
            bytes.extend_from_slice(&pixel);
            fs::write(root.join(name), bytes).unwrap();
        };
        write_hdr("legacy.hdr", [128, 64, 32, 129]);
        if project_hdr {
            write_hdr("project.hdr", [32, 64, 128, 129]);
            let path = root.join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, r#"(hdr_texture: Some("project.hdr"), ambient_intensity: 0.5, main_light_shadows: Some((resolution: 2048, soft_shadows: false, softness: 2.0)))"#).unwrap();
        }

        let legacy = "Legacy.mscene";
        fs::write(root.join(legacy), r#"{"world":{"entities":[{"entity":1,"name":"Environment","components":{"EnvironmentLight":{"texture":"legacy.hdr","ambient_intensity":0.25,"emissive_scale":0.375}}}]}}"#).unwrap();
        let mut app = crate::load_app(&root, Some(Path::new(legacy)), true).unwrap();
        let scripts = ScriptSessionOptions::player(&root, None).with_adapter(me_scene::SceneScriptHost);
        me_scene::scene_switch::begin(&mut app.world, catalog, legacy, scripts, 0);
        crate::begin_player_session(&mut app, &root, None).unwrap();
        let canvas = crate::canvas::PlayerCanvas::new(&mut app, 64, 64, 1.0, gpu.device.limits().max_texture_dimension_2d).unwrap();
        let original_pipeline = *app.world.resource::<RenderPipelineAsset>();
        let mut presentation = Presentation::new(&mut app, Arc::clone(&gpu), HEADLESS_FORMAT, &root, Some(&root.join(legacy))).unwrap();
        canvas.refresh(&mut app);

        let lighting = |app: &App| {
            let env = app.world.resource::<ExtractedScene>().env;
            (env.ambient_intensity, env.emissive_scale)
        };
        let hdr_revision = |presentation: &Presentation| presentation.renderer.static_preview_resources(0, [0.0; 4]).unwrap()[1];
        let pipeline = |app: &App| app.world.resource::<ExtractedScene>().pipeline;
        let request = |app: &mut App, target| assert!(app.world.resource_mut::<SceneSwitchQueue>().request(target));
        let legacy_revision = hdr_revision(&presentation);
        assert_eq!(legacy_revision, 1);
        assert_eq!(lighting(&app), (0.25, 0.375));
        assert_eq!(pipeline(&app), original_pipeline);
        for (target, succeeds) in [(SceneSwitchTarget::Index(2), false), (SceneSwitchTarget::AdditiveIndex(1), true), (SceneSwitchTarget::UnloadAdditive, true)] {
            request(&mut app, target);
            assert_eq!(presentation.advance_scene(&mut app).unwrap(), succeeds, "{:?}", app.world.resource::<SceneSwitchQueue>().last_error);
            if succeeds { canvas.refresh(&mut app); }
            assert_eq!(lighting(&app), (0.25, 0.375));
            assert_eq!(hdr_revision(&presentation), legacy_revision);
            assert_eq!(pipeline(&app), original_pipeline);
        }

        request(&mut app, SceneSwitchTarget::Index(1));
        assert!(presentation.advance_scene(&mut app).unwrap(), "{:?}", app.world.resource::<SceneSwitchQueue>().last_error);
        canvas.refresh(&mut app);
        let ambient = if project_hdr { 0.5 } else { me_render::SceneEnvironment::default().ambient_intensity };
        let expected_pipeline = if project_hdr { RenderPipelineAsset { main_light_shadow_resolution: ShadowResolution::Res2048, soft_shadows: false, shadow_softness: 2.0, ..original_pipeline } } else { original_pipeline };
        assert_eq!(lighting(&app), (ambient, 1.0));
        assert_eq!(hdr_revision(&presentation), legacy_revision + 1);
        assert_eq!(pipeline(&app), expected_pipeline);

        request(&mut app, SceneSwitchTarget::Index(0));
        assert!(presentation.advance_scene(&mut app).unwrap(), "{:?}", app.world.resource::<SceneSwitchQueue>().last_error);
        canvas.refresh(&mut app);
        assert_eq!(lighting(&app), (ambient, 1.0));
        assert_eq!(hdr_revision(&presentation), legacy_revision + 1);
        assert_eq!(pipeline(&app), expected_pipeline);
        crate::end_player_session(&mut app);
    }
}

#[test]
fn player_mesh_textures_survive_failed_and_successful_scene_switches() {
    use me_ecs::{LocalTransform, SceneRecordId, WorldTransform};
    use me_render::MeshRenderer;
    use me_scene::{MeshTextureRef, MeshTextureRefs};
    use me_script::{SceneSwitchQueue, SceneSwitchTarget, ScriptSessionOptions};

    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/recheck/a10/cold");
    fs::create_dir_all(&artifacts).unwrap();
    let temp = me_project::StagingDir::new(&artifacts).unwrap();
    let fixture = me_scene::scene_switch::verify::prepare(temp.path()).unwrap();
    let project = me_project::Project::open(&fixture).unwrap();
    let root = project.root.clone();
    let catalog = project.scene_list().unwrap().catalog;
    let target = catalog.resolve(&me_project::SceneAddress::Index(1)).unwrap();
    let scene_path = root.join(target.load_path());
    let texture_path = "assets/textures/mesh-switch.png";
    let texture = root.join(texture_path);
    image::RgbaImage::from_pixel(4, 4, image::Rgba([60, 170, 80, 255])).save(&texture).unwrap();
    let meta = AssetMeta::for_path(texture_path, ImporterKind::TextureColor);
    meta.write(&texture).unwrap();
    let good = MeshTextureRef { guid: Some(meta.guid), path: texture_path.into() };
    let bad = MeshTextureRef { guid: None, path: "assets/textures/mesh-missing.png".into() };
    let original = me_scene::load_scene_ron(&scene_path).unwrap();
    let write_target = |reference: MeshTextureRef| {
        let mut extra = me_ecs::World::new();
        extra.spawn((SceneRecordId(900), SceneName("Incoming mesh".into()), LocalTransform::IDENTITY,
            MeshRenderer::default(), MeshTextureRefs { base: Some(reference), ..Default::default() }));
        let mut scene = original.clone();
        scene.entities.extend(me_scene::capture_scene_document(&mut extra, "mesh").entities);
        me_scene::save_scene_ron(&scene_path, &scene).unwrap();
    };
    write_target(bad);
    let mut app = crate::load_app(&root, Some(Path::new(me_scene::scene_switch::verify::OUTPOST)), true).unwrap();
    let main = app.world.spawn((SceneName("Main mesh".into()), LocalTransform::IDENTITY, WorldTransform::default(),
        MeshRenderer::default(), MeshTextureRefs { base: Some(good.clone()), ..Default::default() })).id();
    let options = ScriptSessionOptions::player(&root, None).with_adapter(me_scene::SceneScriptHost);
    me_scene::scene_switch::begin(&mut app.world, catalog, me_scene::scene_switch::verify::OUTPOST, options, 0);
    crate::begin_player_session(&mut app, &root, None).unwrap();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let canvas = crate::canvas::PlayerCanvas::new(&mut app, 64, 64, 1.0, gpu.device.limits().max_texture_dimension_2d).unwrap();
    let mut presentation = Presentation::new(&mut app, Arc::clone(&gpu), HEADLESS_FORMAT, &root, None).unwrap();
    let main_layer = app.world.get::<MeshRenderer>(main).unwrap().albedo_tex;
    assert_ne!(main_layer, 0);
    let request = |app: &mut App, target| assert!(app.world.resource_mut::<SceneSwitchQueue>().request(target));
    request(&mut app, SceneSwitchTarget::AdditiveIndex(1));
    assert!(!presentation.advance_scene(&mut app).unwrap());
    let error = app.world.resource::<SceneSwitchQueue>().last_error.as_ref().unwrap();
    assert!(error.message.contains("mesh-missing.png"), "{error:?}");
    assert_eq!(app.world.get::<MeshRenderer>(main).unwrap().albedo_tex, main_layer);

    write_target(good);
    request(&mut app, SceneSwitchTarget::AdditiveIndex(1));
    assert!(presentation.advance_scene(&mut app).unwrap(), "{:?}", app.world.resource::<SceneSwitchQueue>().last_error);
    let incoming = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world)
        .find_map(|(entity, name)| (name.0 == "Incoming mesh").then_some(entity)).unwrap();
    assert_ne!(incoming, main);
    assert_eq!(app.world.get::<MeshRenderer>(incoming).unwrap().albedo_tex, main_layer);
    assert_eq!(app.world.get::<MeshRenderer>(main).unwrap().albedo_tex, main_layer);
    app.tick_edit_only();
    canvas.refresh(&mut app);
    presentation.capture(&mut app, &gpu, 64, 64).unwrap();
    request(&mut app, SceneSwitchTarget::UnloadAdditive);
    assert!(presentation.advance_scene(&mut app).unwrap(), "{:?}", app.world.resource::<SceneSwitchQueue>().last_error);
    assert!(app.world.get_entity(incoming).is_err());
    // Single preflight reuses the successful binding without reopening its source.
    fs::remove_file(&texture).unwrap();
    request(&mut app, SceneSwitchTarget::Index(1));
    assert!(presentation.advance_scene(&mut app).unwrap(), "{:?}", app.world.resource::<SceneSwitchQueue>().last_error);
    let incoming = app.world.query::<(me_ecs::Entity, &SceneName)>().iter(&app.world)
        .find_map(|(entity, name)| (name.0 == "Incoming mesh").then_some(entity)).unwrap();
    assert_eq!(app.world.get::<MeshRenderer>(incoming).unwrap().albedo_tex, main_layer);
    app.tick_edit_only();
    canvas.refresh(&mut app);
    presentation.capture(&mut app, &gpu, 64, 64).unwrap();
    // The fallback replacement path uses the same resident bank and also fixes
    // an extracted snapshot taken before the new layer was installed.
    app.world.get_mut::<MeshRenderer>(incoming).unwrap().albedo_tex = 0;
    app.tick_edit_only();
    app.world.resource_mut::<SceneSwitchQueue>().revision += 1;
    assert!(presentation.sync_replaced_scene(&mut app).unwrap());
    assert_eq!(app.world.get::<MeshRenderer>(incoming).unwrap().albedo_tex, main_layer);
    let draw = app.world.resource::<ExtractedScene>().draws.iter().find(|draw| draw.entity == incoming).unwrap();
    assert_eq!(draw.metallic_roughness_model[3] as u32, main_layer);
    crate::end_player_session(&mut app);
}

#[test]
fn player_drains_pending_reflection_probe_renders_and_steps_realtime_probes() {
    use me_render::{ReflectionProbe3D, ReflectionProbeMode, ReflectionProbeRefreshMode, ReflectionProbeTimeSlicing};
    use me_scene::PendingReflectionProbeRenders;

    let mut app = crate::new_player_app(true);
    let probe = app.world.spawn(ReflectionProbe3D {
        mode: ReflectionProbeMode::Realtime,
        refresh_mode: ReflectionProbeRefreshMode::ViaScripting,
        time_slicing: ReflectionProbeTimeSlicing::NoTimeSlicing,
        resolution: 32,
        ..Default::default()
    }).id();
    app.tick_edit_only();

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let mut renderer = SceneRenderer::with_project_startup(gpu, HEADLESS_FORMAT, None);

    step_realtime_reflection_probes(&mut app.world, &mut renderer);
    assert_eq!(renderer.realtime_probe_stats().total_commits, 0);

    app.world.insert_resource(PendingReflectionProbeRenders(vec![probe]));
    step_realtime_reflection_probes(&mut app.world, &mut renderer);
    assert!(app.world.resource::<PendingReflectionProbeRenders>().0.is_empty());
    assert_eq!(renderer.realtime_probe_stats().total_commits, 1);
}
