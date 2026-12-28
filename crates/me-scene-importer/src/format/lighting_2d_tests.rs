use super::*;
use me_asset::{AssetMeta, ImporterKind};
use me_base::{AssetGuid, SpriteDrawMode};
use me_render::{Light2D, Light2DIssue, Light2DKind, LightMode2D, ShadowCaster2D, ShadowShape2D, SortingLayerMask2D};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures").join(name)
}

struct ArtifactDir(PathBuf);

impl ArtifactDir {
    fn new(case: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_402f4f18")
            .join(format!("{case}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf { self.0.join(name) }
}

impl Drop for ArtifactDir {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn assert_zero_light_defaults(scene: &SceneAsset) {
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().all(|record| record.light_2d.is_none() && record.shadow_caster_2d.is_none()
        && record.sprite.as_ref().is_none_or(|sprite| sprite.light_mode == LightMode2D::Lit && sprite.normal_scale == 1.0)));
}

#[test]
fn archives_v2_through_v10_decode_with_zero_lights() {
    for version in 2..=10 {
        assert_zero_light_defaults(&load_scene_bin(&fixture(&format!("legacy-v{version}.bin"))).unwrap());
    }
}

#[test]
fn actual_v8_archives_keep_sprite_and_layout_and_only_upgrade_on_explicit_save() {
    // Both fixtures were written by c19f4f1's original MSCENE08 writer.
    let v8_ron = std::fs::read(fixture("lighting-legacy-v8.ron")).unwrap();
    let v8_bin = std::fs::read(fixture("lighting-legacy-v8.bin")).unwrap();
    assert!(v8_bin.starts_with(b"MSCENE08"));
    let dir = ArtifactDir::new("v8");
    let ron = dir.join("Scene.mscene.ron");
    let bin = dir.join("Scene.mscene.bin");
    let sidecar = AssetMeta::sidecar_path(&ron);
    let meta = AssetMeta::for_path("assets/Frozen/Scene.mscene.ron", ImporterKind::Scene);
    let meta_bytes = ron::ser::to_string_pretty(&meta, ron::ser::PrettyConfig::default()).unwrap().into_bytes();
    for (path, bytes) in [(&ron, &v8_ron), (&bin, &v8_bin), (&sidecar, &meta_bytes)] { std::fs::write(path, bytes).unwrap(); }

    let scene = load_scene_ron(&ron).unwrap();
    assert_eq!(load_scene_bin(&bin).unwrap(), scene);
    assert_zero_light_defaults(&scene);
    let parent = scene.entities.iter().find(|record| record.name == "Frozen parent").unwrap();
    let child = scene.entities.iter().find(|record| record.name == "Frozen world Sprite").unwrap();
    assert_eq!((child.parent_id, child.sibling_index), (Some(parent.stable_id), 7));
    assert_eq!(parent.layout_group, Some(UiLayoutGroup::default()));
    assert_eq!(child.layout_element.unwrap().preferred_width, Some(17.0));
    let expected = SpriteRenderer {
        enabled: false, sprite_guid: Some(AssetGuid::from_bytes([23; 16])), sprite_path: "assets/Frozen/Sprite.png".into(),
        sprite_slice_id: 37, draw_mode: SpriteDrawMode::Tiled, size: Some([4.0, 6.0]), color: [0.25, 0.5, 0.75, 0.875],
        flip_x: true, flip_y: true, sorting_layer: "Foreground".into(), order_in_layer: -23, light_mode: LightMode2D::Lit, normal_scale: 1.0,
        mask_interaction: Default::default(), ..Default::default()
    };
    assert_eq!(child.sprite.as_ref(), Some(&expected));
    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &scene);
    assert_eq!(world.get::<SpriteRenderer>(entities[&child.stable_id]), Some(&expected));
    assert_eq!(world.get::<ParentEntity>(entities[&child.stable_id]).unwrap().0, entities[&parent.stable_id]);

    assert_eq!(std::fs::read(&ron).unwrap(), v8_ron);
    assert_eq!(std::fs::read(&bin).unwrap(), v8_bin);
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    let text = std::fs::read_to_string(&ron).unwrap();
    assert!(text.contains(&format!("schema_version: {SCENE_SCHEMA_VERSION}")));
    for key in ["light_2d:", "shadow_caster_2d:", "light_mode:", "normal_scale:"] { assert!(!text.contains(key)); }
    assert!(std::fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_ron(&ron).unwrap(), scene);
    assert_eq!(load_scene_bin(&bin).unwrap(), scene);
    let saved_meta = std::fs::read(&sidecar).unwrap();
    assert_eq!(saved_meta, meta_bytes);
    assert_eq!(ron::from_str::<AssetMeta>(std::str::from_utf8(&saved_meta).unwrap()).unwrap().guid, meta.guid);
}

#[test]
fn actual_v18_normal_witness_keeps_light_and_layout_defaults() {
    // The original MSCENE18 writer at ea1382f produced these fixtures, retained by 1e979c1.
    let scene = reopen_legacy_normal_fixture(
        "v18-normal", binary::SCENE_BIN_MAGIC_V18,
        include_bytes!("../../../me-scene/tests/fixtures/sprite-normal-legacy-v18.ron"),
        include_bytes!("../../../me-scene/tests/fixtures/sprite-normal-legacy-v18.bin"),
    );
    assert_eq!(scene.entities.len(), 7);
    let record = |id| scene.entities.iter().find(|record| record.stable_id == id).unwrap();
    assert_eq!(record(3).light_2d.as_ref().unwrap().height, 1.0);
    assert_eq!(record(9).sprite.as_ref().unwrap().light_mode, LightMode2D::Unlit);
    assert_eq!(record(700).ui_canvas_group.unwrap().alpha, 0.375);
    assert_eq!(record(701).parent_id, Some(700));
}

#[test]
fn actual_v23_normal_witness_keeps_flipbook_fill_and_skinning() {
    use me_vfx::{FlipbookStartPhase2D, FlipbookWrap2D, ParticleFlipbookMode2D};
    // Written by 4121ed7's original MSCENE23 writer from the MSCENE22 fill/skin witness with a flipbook and point light.
    let scene = reopen_legacy_normal_fixture(
        "v23-normal", binary::SCENE_BIN_MAGIC_V23,
        include_bytes!("../../../me-scene/src/format/fixtures/sprite-normal-legacy-v23.ron"),
        include_bytes!("../../../me-scene/src/format/fixtures/sprite-normal-legacy-v23.bin"),
    );
    assert_eq!(scene.entities.len(), 4);
    let record = |id| scene.entities.iter().find(|record| record.stable_id == id).unwrap();
    let gauge = record(23);
    let particle = gauge.particle_system_2d.as_ref().unwrap();
    assert!(particle.flipbook.is_active());
    assert_eq!(particle.flipbook.mode, ParticleFlipbookMode2D::FixedFps { fps: 18.0 });
    assert_eq!(particle.flipbook.start_phase, FlipbookStartPhase2D::FixedFrame(1));
    assert_eq!(particle.flipbook.wrap, FlipbookWrap2D::Clamp);
    assert_eq!((particle.flipbook.frames[1].sprite_path.as_str(), particle.flipbook.frames[1].sprite_slice_id), ("assets/FrameB.png", 8));
    assert_eq!(gauge.ui_image.as_ref().unwrap().fill.amount, 0.375);
    assert_eq!(record(29).sprite_skin_2d.as_ref().unwrap().rig_path, "assets/Arm.rig.ron");
    assert_eq!(record(31).skinned_mesh_3d.as_ref().unwrap().skin_index, 2);
    let light = record(29).light_2d.as_ref().unwrap();
    assert_eq!((light.kind, light.height, light.outer_radius), (Light2DKind::Point, 1.0, 6.5));
}

#[test]
fn actual_v24_normal_witness_keeps_orthographic_camera_and_follow_bindings() {
    use me_base::FollowTransitionMode;
    use me_render::{CameraClearFlags, CameraFollow2D, CameraProjection, RuntimeEntityBinding, SceneEntityBinding, SerializedCameraFollow2D};
    // The frozen e8ef297 CLI wrote this archive before normal strength and height were added.
    let scene = reopen_legacy_normal_fixture(
        "v24-normal", binary::SCENE_BIN_MAGIC_V24,
        include_bytes!("../../../me-scene/src/format/fixtures/sprite-normal-legacy-v24.ron"),
        include_bytes!("../../../me-scene/src/format/fixtures/sprite-normal-legacy-v24.bin"),
    );
    assert_eq!(scene.physics_2d.gravity, [0.25, -9.5]);
    let record = |id| scene.entities.iter().find(|record| record.stable_id == id).unwrap();
    let camera = record(10).camera.unwrap();
    let pixel = camera.pixel_perfect_2d.unwrap();
    assert_eq!((camera.projection, camera.orthographic_size, camera.clear_flags), (CameraProjection::Orthographic, 7.25, CameraClearFlags::SolidColor));
    assert_eq!((pixel.reference_resolution, pixel.assets_pixels_per_unit), ([320, 180], 32));
    let follow = SerializedCameraFollow2D {
        enabled: true, target: SceneEntityBinding::Entity(23), offset: [1.25, -2.5], dead_zone: [3.0, 4.0],
        damping: [0.25, 0.5], snap_on_start: false, on_target_changed: FollowTransitionMode::Snap, teleport_distance: 8.0,
        bounds_enabled: true, bounds_min: [-10.0, -6.0], bounds_max: [20.0, 12.0], ..Default::default()
    };
    assert_eq!(record(10).camera_follow_2d.as_ref(), Some(&follow));
    let sprite = record(23).sprite.as_ref().unwrap();
    assert_eq!((sprite.light_mode, sprite.normal_scale, sprite.order_in_layer), (LightMode2D::Unlit, 1.0, -7));
    let light = record(23).light_2d.as_ref().unwrap();
    assert_eq!((light.kind, light.height, light.outer_radius), (Light2DKind::Point, 1.0, 6.5));

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
    assert_eq!(world.get::<CameraFollow2D>(ids[&10]), Some(&follow.map_target(|_| RuntimeEntityBinding::Entity { entity: ids[&23], stable_id: 23 })));
    assert_eq!(world.get::<CameraFollow2D>(ids[&11]).unwrap().target, RuntimeEntityBinding::Missing(97));
    assert_eq!(world.get::<CameraFollow2D>(ids[&12]).unwrap().target, RuntimeEntityBinding::Unassigned);
}

fn reopen_legacy_normal_fixture(label: &str, magic: &[u8; 8], ron_bytes: &[u8], bin_bytes: &[u8]) -> SceneAsset {
    assert!(bin_bytes.starts_with(magic));
    let dir = ArtifactDir::new(label);
    let ron = dir.join("Scene.mscene.ron");
    let bin = dir.join("Scene.mscene.bin");
    let sidecar = AssetMeta::sidecar_path(&ron);
    let meta = AssetMeta::for_path("assets/Frozen/Scene.mscene.ron", ImporterKind::Scene);
    let bytes = ron::to_string(&meta).unwrap().into_bytes();
    for (path, content) in [(&ron, ron_bytes), (&bin, bin_bytes), (&sidecar, &bytes)] { std::fs::write(path, content).unwrap(); }
    let scene = load_scene_bin(&bin).unwrap();
    assert_eq!(scene, load_scene_ron(&ron).unwrap());
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().filter_map(|record| record.sprite.as_ref()).all(|sprite| sprite.normal_scale == 1.0));
    assert!(scene.entities.iter().filter_map(|record| record.light_2d.as_ref()).all(|light| light.height == 1.0));
    assert_eq!(std::fs::read(&ron).unwrap(), ron_bytes);
    assert_eq!(std::fs::read(&bin).unwrap(), bin_bytes);
    assert_eq!(std::fs::read(&sidecar).unwrap(), bytes);
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    let text = std::fs::read_to_string(&ron).unwrap();
    assert!(!text.lines().any(|line| line.trim_start().starts_with("height:")));
    assert!(!text.contains("normal_scale:"));
    assert!(std::fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(std::fs::read(&sidecar).unwrap(), bytes);
    assert_eq!(load_scene_ron(&ron).unwrap(), scene);
    assert_eq!(load_scene_bin(&bin).unwrap(), scene);
    scene
}

#[test]
fn ron_and_binary_keep_authored_parameters_and_normalize_layer_names() {
    let layers = SortingLayerMask2D::Layers(vec!["Gameplay".into(), "Typo".into(), "Background".into(), "Gameplay".into(), "Default".into()]);
    let expected_layers = SortingLayerMask2D::Layers(vec!["Background".into(), "Default".into(), "Gameplay".into(), "Typo".into()]);
    let light = Light2D {
        enabled: false, color: [0.25, 0.5, 0.75], intensity: 2.5, inner_radius: 0.625, outer_radius: 6.75,
        falloff_exponent: 2.0, shadows_enabled: false, shadow_strength: 0.5, height: 128.0, target_sorting_layers: layers.clone(), ..Light2D::default()
    };
    let caster = ShadowCaster2D {
        enabled: false, self_shadows: true, shape: ShadowShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 0.0], [1.0, 1.5]] },
        target_sorting_layers: layers,
    };
    let sprite = SpriteRenderer {
        sprite_guid: Some(AssetGuid::from_hash(b"lighting-atlas")), sprite_path: "assets/Lighting/Torch.png".into(),
        sprite_slice_id: 13, light_mode: LightMode2D::Unlit, normal_scale: 0.0, ..Default::default()
    };
    let mut world = World::new();
    let root = world.spawn((light.clone(), caster.clone(), sprite.clone())).id();
    let authored = capture_scene_snapshot(&mut world, "Authored Light");
    let dir = ArtifactDir::new("roundtrip");
    let ron = dir.join("Scene.mscene.ron");
    let bin = dir.join("Scene.mscene.bin");
    save_scene_ron(&ron, &authored).unwrap();
    save_scene_bin(&bin, &authored).unwrap();
    let text = std::fs::read_to_string(&ron).unwrap();
    assert!(text.contains("light_mode: Unlit"));
    assert!(text.contains("normal_scale: 0.0"));
    assert!(text.contains("height: 128.0"));
    assert!(text.find("\"Background\"").unwrap() < text.find("\"Gameplay\"").unwrap());

    let reopened = load_scene_ron(&ron).unwrap();
    assert_eq!(reopened, load_scene_bin(&bin).unwrap());
    assert_eq!(reopened.entities[0].sprite.as_ref(), Some(&sprite));
    assert_eq!(reopened.entities[0].light_2d.as_ref(), Some(&Light2D { target_sorting_layers: expected_layers.clone(), ..light }));
    assert_eq!(reopened.entities[0].shadow_caster_2d.as_ref(), Some(&ShadowCaster2D { target_sorting_layers: expected_layers, ..caster }));
    let restored = restore_scene_snapshot(&mut world, &reopened);
    let root = restored[&root.to_bits()];
    assert_eq!(world.get::<SpriteRenderer>(root), Some(&sprite));
    assert_eq!(world.get::<Light2D>(root).unwrap().height, 128.0);
}

#[test]
fn authored_global_height_roundtrips_and_point_repair_is_undoable() {
    let mut world = World::new();
    let global = Light2D { kind: Light2DKind::Global, height: 512.0, ..Default::default() };
    let entity = world.spawn(global.clone()).id();
    let source = capture_scene_snapshot(&mut world, "Global height");
    let dir = ArtifactDir::new("height-repair");
    let ron = dir.join("Scene.mscene.ron");
    let bin = dir.join("Scene.mscene.bin");
    save_scene_ron(&ron, &source).unwrap();
    save_scene_bin(&bin, &source).unwrap();
    let scene = load_scene_ron(&ron).unwrap();
    assert_eq!(load_scene_bin(&bin).unwrap(), scene);
    let entity = restore_scene_snapshot(&mut world, &scene)[&entity.to_bits()];
    assert_eq!(world.get::<Light2D>(entity), Some(&global));
    let change = |label: &str, light: Light2D| crate::TransactionBatch { label: label.into(), ops: vec![
        crate::SceneOp::UpdateLight2D { entity_bits: entity.to_bits(), light },
    ] };
    let mut log = crate::TransactionLog::default();
    let mut point = Light2D { kind: Light2DKind::Point, ..global.clone() };
    log.apply(&mut world, change("Switch to Point", point.clone())).unwrap();
    assert_eq!(world.get::<Light2D>(entity).unwrap().validate(), Err(Light2DIssue::Height));
    point.repair_point_height();
    log.apply(&mut world, change("Repair Point height", point.clone())).unwrap();
    assert_eq!(world.get::<Light2D>(entity), Some(&point));
    assert!(point.is_active(true));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Light2D>(entity).unwrap().height, global.height);
    assert_eq!(world.get::<Light2D>(entity).unwrap().validate(), Err(Light2DIssue::Height));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<Light2D>(entity), Some(&global));
    log.redo(&mut world).unwrap();
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<Light2D>(entity), Some(&point));
}

#[test]
fn malformed_parameters_load_as_authored_and_repair_is_reversible() {
    let text = r#"(
        schema_version: VERSION,
        name: "Repair",
        entities: [(
            stable_id: 1, name: "Broken", tag: "", parent_id: None,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            light_2d: Some((inner_radius: 8.0, outer_radius: 5.0, target_sorting_layers: Layers(["Gmaeplay"]))),
            shadow_caster_2d: Some((shape: Polygon(vertices: [(NaN, 2.0), (0.0, 1.0), (0.0, 1.0)]))),
        )],
    )"#;
    let dir = ArtifactDir::new("repair");
    let ron = dir.join("Scene.mscene.ron");
    let bin = dir.join("Scene.mscene.bin");
    std::fs::write(&ron, text.replace("VERSION", &SCENE_SCHEMA_VERSION.to_string())).unwrap();
    let scene = load_scene_ron(&ron).unwrap();
    save_scene_ron(&ron, &scene).unwrap();
    let scene = load_scene_ron(&ron).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    let scene = load_scene_bin(&bin).unwrap();
    let mut world = World::new();
    let entity = restore_scene_snapshot(&mut world, &scene)[&1];
    let assert_authored = |world: &World| {
        let light = world.get::<Light2D>(entity).unwrap();
        assert_eq!((light.inner_radius, light.outer_radius, light.target_sorting_layers.bits()), (8.0, 5.0, 0));
        assert_eq!(light.target_sorting_layers.unknown_layers(), ["Gmaeplay"]);
        assert!(light.enabled && !light.is_active(true));
        let caster = world.get::<ShadowCaster2D>(entity).unwrap();
        assert!(caster.validate().is_err());
        let ShadowShape2D::Polygon { vertices } = &caster.shape else { panic!("expected authored polygon"); };
        assert!(vertices[0][0].is_nan());
        assert_eq!(vertices[0][1], 2.0);
        assert_eq!(vertices[1..], [[0.0, 1.0]; 2]);
    };
    assert_authored(&world);
    let mut log = crate::TransactionLog::default();
    let entity_bits = entity.to_bits();
    let repaired = Light2D { outer_radius: 8.0, inner_radius: 5.0, ..Default::default() };
    let batch = crate::TransactionBatch { label: "Repair lighting".into(), ops: vec![
        crate::SceneOp::UpdateLight2D { entity_bits, light: repaired.clone() },
        crate::SceneOp::UpdateShadowCaster2D { entity_bits, caster: ShadowCaster2D::default() },
    ] };
    assert!(log.dry_run(&world, &batch).valid);
    log.apply(&mut world, batch).unwrap();
    assert_eq!(world.get::<Light2D>(entity), Some(&repaired));
    assert!(world.get::<ShadowCaster2D>(entity).unwrap().validate().is_ok());
    log.undo(&mut world).unwrap();
    assert_authored(&world);
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<Light2D>(entity), Some(&repaired));
}

#[test]
fn actual_v11_script_scene_keeps_authoring_data_and_only_upgrades_on_save() {
    use me_script::model::ScriptFieldValue;

    // Written by the unmodified 10997f0 MSCENE11 writer from the shipped script fixture.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/script-lifecycle-mvp/scenes/Main.mscene.ron");
    let v11_ron = std::fs::read(&source).unwrap();
    let v11_bin = std::fs::read(fixture("legacy-v11.bin")).unwrap();
    let meta_bytes = std::fs::read(AssetMeta::sidecar_path(&source)).unwrap();
    assert!(v11_bin.starts_with(binary::SCENE_BIN_MAGIC_V11));
    let dir = ArtifactDir::new("v11");
    let ron = dir.join("Main.mscene.ron");
    let bin = dir.join("Main.mscene.bin");
    let sidecar = AssetMeta::sidecar_path(&ron);
    for (path, bytes) in [(&ron, &v11_ron), (&bin, &v11_bin), (&sidecar, &meta_bytes)] { std::fs::write(path, bytes).unwrap(); }

    let scene = load_scene_bin(&bin).unwrap();
    assert_zero_light_defaults(&scene);
    assert_eq!(load_scene_ron(&ron).unwrap(), scene);
    let actor = scene.entities.iter().find(|record| record.stable_id == 2).unwrap();
    assert_eq!(actor.scripts.iter().map(|slot| slot.slot_id).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(actor.scripts[1].fields[0].value, ScriptFieldValue::F32(0.10));
    assert_eq!(actor.scripts[1].fields[1].value, ScriptFieldValue::Str("Live".into()));
    assert_eq!(actor.scripts[1].fields[2].value, ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(11)));

    let mut world = World::new();
    let entities = restore_scene_snapshot(&mut world, &scene);
    let live = world.get::<ScriptComponents>(entities[&2]).unwrap();
    let ScriptFieldValue::EntityRef(target) = live.slots[1].fields[2].value else { panic!("missing live script reference"); };
    assert_eq!(target.target(&world), Some(entities[&11]));
    assert!(world.get::<SerializedLight2D>(entities[&2]).is_none());

    assert_eq!(std::fs::read(&ron).unwrap(), v11_ron);
    assert_eq!(std::fs::read(&bin).unwrap(), v11_bin);
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    assert!(std::fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert!(std::fs::read_to_string(&ron).unwrap().contains(&format!("schema_version: {SCENE_SCHEMA_VERSION}")));
    assert_eq!(std::fs::read(&sidecar).unwrap(), meta_bytes);
    assert_eq!(load_scene_ron(&ron).unwrap(), scene);
    assert_eq!(load_scene_bin(&bin).unwrap(), scene);
}


#[test]
fn actual_v12_lights_and_tilemap_survive_navigation_upgrade() {
    // Written by the shared 4b1d2a4 MSCENE12 writer from Main and Grid/SeamWall.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/lighting-2d-mvp/scenes");
    let mut expected = load_scene_ron(&source.join("Main.mscene.ron")).unwrap();
    let layer = load_scene_ron(&source.join("TilemapSeam.mscene.ron")).unwrap();
    for mut record in layer.entities.into_iter().filter(|record| record.grid_2d.is_some() || record.tilemap.is_some()) {
        record.stable_id += 100;
        record.parent_id = record.parent_id.map(|id| id + 100);
        if let Some(tilemap) = &mut record.tilemap { tilemap.light_mode = LightMode2D::Unlit; }
        expected.entities.push(record);
    }
    let path = fixture("legacy-v12.bin");
    assert!(std::fs::read(&path).unwrap().starts_with(binary::SCENE_BIN_MAGIC_V12));
    let scene = load_scene_bin(&path).unwrap();
    assert_eq!(scene, expected);
    assert!(scene.entities.iter().any(|record| record.light_2d.is_some()));
    assert!(scene.entities.iter().filter_map(|record| record.light_2d.as_ref()).all(|light| light.height == 1.0));
    assert!(scene.entities.iter().filter_map(|record| record.sprite.as_ref()).all(|sprite| sprite.normal_scale == 1.0));
    assert!(scene.entities.iter().any(|record| matches!(record.shadow_caster_2d.as_ref().map(|caster| &caster.shape), Some(ShadowShape2D::TilemapSolidCells))));
    assert!(scene.entities.iter().any(|record| record.sprite.as_ref().is_some_and(|sprite| sprite.light_mode == LightMode2D::Unlit)));
    assert!(scene.entities.iter().any(|record| record.tilemap.as_ref().is_some_and(|map| map.light_mode == LightMode2D::Unlit)));

    let mut world = World::new();
    restore_scene_snapshot(&mut world, &scene);
    let reopened = capture_scene_document(&mut world, &scene.name);
    let dir = ArtifactDir::new("v12");
    let ron = dir.join("Light.mscene.ron");
    let bin = dir.join("Light.mscene.bin");
    save_scene_ron(&ron, &reopened).unwrap();
    save_scene_bin(&bin, &reopened).unwrap();
    assert!(std::fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    let reopened = load_scene_ron(&ron).unwrap();
    assert_eq!(load_scene_bin(&bin).unwrap(), reopened);
    for record in &scene.entities {
        let after = reopened.entities.iter().find(|after| after.stable_id == record.stable_id).unwrap();
        assert_eq!(after.light_2d, record.light_2d);
        assert_eq!(after.shadow_caster_2d, record.shadow_caster_2d);
        assert_eq!(after.sprite.as_ref().map(|sprite| sprite.light_mode), record.sprite.as_ref().map(|sprite| sprite.light_mode));
        assert_eq!(after.tilemap.as_ref().map(|map| map.light_mode), record.tilemap.as_ref().map(|map| map.light_mode));
    }
}
