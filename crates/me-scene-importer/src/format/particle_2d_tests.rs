use super::*;
use me_asset::{AssetMeta, ImporterKind, SpriteKey};
use me_base::AssetGuid;
use me_render::{LightMode2D, ShadowShape2D};
use me_vfx::{ParticleBurst, ParticleLightMode2D, ParticleRuntime2D, ParticleSeed, ParticleShape, initialize_particle_simulation_2d};
use std::path::PathBuf;

mod trails;

const PARTICLE_RON: &str = r#"(
    schema_version: 14, name: "Particles",
    entities: [(
        stable_id: 19, name: "Emitter", tag: "", parent_id: None,
        translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        particle_system_2d: Some((
            duration: 0.1, looping: false, rate_per_second: 0.0,
            bursts: [(time_seconds: 0.0, count: 2)], max_particles: 3,
            shape: Disk(inner_radius: 0.25, radius: 1.0), lifetime: (2.0, 2.0),
            size_curve: [(t: 0.0, value: 1.0), (t: 1.0, value: 0.0)],
            color_gradient: [(t: 0.0, value: (1.0, 0.0, 0.0, 1.0)), (t: 1.0, value: (0.0, 0.0, 1.0, 1.0))],
            seed: Fixed(7),
            sprite_guid: Some(((23, 23, 23, 23, 23, 23, 23, 23, 23, 23, 23, 23, 23, 23, 23, 23))),
            sprite_path: "assets/Particles/Sheet.png", sprite_slice_id: 23,
        )),
    )],
)"#;

struct ArtifactDir(PathBuf);

impl ArtifactDir {
    fn new(case: &str) -> Self {
        Self::for_task("subtask-a8117f50", case)
    }

    fn for_task(task: &str, case: &str) -> Self {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts").join(task)
            .join(format!("{case}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn join(&self, name: &str) -> PathBuf { self.0.join(name) }
}

impl Drop for ArtifactDir {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

#[test]
fn particle_scene_prefab_and_snapshot_restore_author_data_only() {
    let dir = ArtifactDir::new("round-trip");
    let ron = dir.join("Scene.mscene.ron");
    let bin = dir.join("Scene.mscene.bin");
    let meta = AssetMeta::for_path("assets/scenes/Scene.mscene.ron", ImporterKind::Scene);
    let sidecar = AssetMeta::sidecar_path(&ron);
    meta.write(&ron).unwrap();
    let meta_bytes = std::fs::read(&sidecar).unwrap();
    std::fs::write(&ron, PARTICLE_RON).unwrap();

    let mut scene = load_scene_ron(&ron).unwrap();
    let particle = scene.entities[0].particle_system_2d.as_mut().unwrap();
    assert_eq!(particle.light_mode, ParticleLightMode2D::Unlit);
    assert!(particle.flipbook.is_default());
    assert!(particle.collision.is_default() && !particle.collision.enabled);
    assert!(!ron::to_string(particle).unwrap().contains("flipbook"));
    let legacy_prefab: PrefabAsset = ron::from_str(PARTICLE_RON).unwrap();
    assert_eq!(legacy_prefab.entities[0].particle_system_2d.as_ref(), Some(&*particle));
    particle.light_mode = ParticleLightMode2D::Lit;
    particle.flipbook = me_vfx::ParticleFlipbook2D {
        frames: vec![
            me_vfx::ParticleFlipbookFrame2D { sprite_guid: particle.sprite_guid, sprite_path: particle.sprite_path.clone(), sprite_slice_id: 24 },
            Default::default(),
        ],
        mode: me_vfx::ParticleFlipbookMode2D::FixedFps { fps: 12.0 },
        start_phase: me_vfx::FlipbookStartPhase2D::RandomFrame,
        wrap: me_vfx::FlipbookWrap2D::Clamp,
        ..Default::default()
    };
    let authored = scene.entities[0].particle_system_2d.as_ref().unwrap();
    let sprite_key = SpriteKey { guid: authored.sprite_guid.unwrap(), slice_id: authored.sprite_slice_id };
    assert_eq!(sprite_key, SpriteKey { guid: AssetGuid::from_bytes([23; 16]), slice_id: 23 });
    assert_eq!(authored.sprite_path, "assets/Particles/Sheet.png");
    assert_eq!(authored.shape, ParticleShape::Disk { inner_radius: 0.25, radius: 1.0 });
    assert_eq!(authored.bursts, [ParticleBurst { time_seconds: 0.0, count: 2 }]);
    assert_eq!(authored.seed, ParticleSeed::Fixed(7));
    assert_eq!(authored.acceleration, [0.0; 2]);
    assert!(authored.play_on_awake);

    let mut world = World::new();
    world.init_resource::<me_app::Time>();
    let entity = try_restore_scene_snapshot(&mut world, &scene).unwrap()[&19];
    initialize_particle_simulation_2d(&mut world).unwrap();
    let mut runtime = world.resource_mut::<ParticleRuntime2D>();
    runtime.simulation_mut().step();
    assert_eq!(runtime.simulation().stats(entity.to_bits()).unwrap().alive, 2);
    let snapshot = capture_scene_snapshot(&mut world, "Particles");
    let document = capture_scene_document(&mut world, "Particles");
    assert_eq!(document, scene);
    assert_eq!(snapshot.entities[0].particle_system_2d.as_ref(), Some(authored));

    let prefab = PrefabAsset { schema_version: snapshot.schema_version, name: "Emitter".into(), entities: snapshot.entities.clone() };
    let prefab: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    let mut prefab_world = World::new();
    let instance = instantiate_prefab(&mut prefab_world, &prefab, Vec3::X, &[])[0];
    assert_eq!(prefab_world.get::<SerializedParticleSystem2D>(instance), Some(authored));
    assert_eq!(prefab_world.get::<LocalTransform>(instance).unwrap().translation, [1.0, 0.0, 0.0]);
    assert!(!prefab_world.contains_resource::<ParticleRuntime2D>());

    let restored = try_restore_scene_snapshot(&mut world, &snapshot).unwrap()[&entity.to_bits()];
    assert_eq!(world.get::<SerializedParticleSystem2D>(restored), Some(authored));
    assert!(!world.contains_resource::<ParticleRuntime2D>());
    initialize_particle_simulation_2d(&mut world).unwrap();
    assert_eq!(world.resource::<ParticleRuntime2D>().simulation().stats(restored.to_bits()).unwrap().alive, 0);

    save_scene_ron(&ron, &document).unwrap();
    save_scene_bin(&bin, &document).unwrap();
    let text = std::fs::read_to_string(&ron).unwrap();
    assert!(text.contains("light_mode: Lit"));
    assert!(text.contains("flipbook:"));
    assert!(std::fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_ron(&ron).unwrap(), scene);
    assert_eq!(load_scene_bin(&bin).unwrap(), scene);

    scene.entities[0].particle_system_2d.as_mut().unwrap().flipbook.enabled = true;
    save_scene_ron(&ron, &scene).unwrap();
    save_scene_bin(&bin, &scene).unwrap();
    assert_eq!(load_scene_ron(&ron).unwrap(), scene);
    assert_eq!(load_scene_bin(&bin).unwrap(), scene);
    assert_eq!(std::fs::read(&sidecar).unwrap(), meta_bytes);
    assert_eq!(AssetMeta::read(&ron, "assets/scenes/Scene.mscene.ron", ImporterKind::Scene).unwrap().guid, meta.guid);
}

#[test]
fn particle_frozen_v17_and_v18_keep_their_original_layouts() {
    // Written by bc77e06 (MSCENE17) and 37cbd94 (MSCENE18).
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures");
    for version in [17, 18] {
        let path = fixtures.join(format!("particle-v{version}.bin"));
        assert!(std::fs::read(&path).unwrap().starts_with(format!("MSCENE{version}").as_bytes()));
        let loaded = load_scene_bin(&path).unwrap();
        assert_eq!(loaded.schema_version, SCENE_SCHEMA_VERSION);
        let emitter = &loaded.entities[0];
        assert_eq!(emitter.translation, [1.0, 2.0, 3.0]);
        assert_eq!(emitter.ui_canvas_group.as_ref().map(|group| group.alpha), (version == 18).then_some(0.5));
        let particle = emitter.particle_system_2d.as_ref().unwrap();
        assert_eq!(particle.duration, 1.25);
        assert_eq!(particle.light_mode, ParticleLightMode2D::Lit);
        assert_eq!((&*particle.sprite_path, particle.sprite_slice_id), ("assets/Frame.png", 5));
        assert_eq!(particle.ring_buffer, me_vfx::ParticleRingBuffer2D::Disabled);
        assert!(particle.flipbook.is_default());
    }
}

#[test]
fn particle_frozen_v19_preserves_author_data_with_default_flipbook() {
    // d43562b's original MSCENE19 writer generated this fixture.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures/particle-v19.bin");
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"MSCENE19"));
    let loaded = load_scene_bin(&path).unwrap();
    assert_eq!(loaded.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(loaded.name, "Particles");
    let emitter = &loaded.entities[0];
    let mut expected: SceneAsset = ron::from_str(PARTICLE_RON).unwrap();
    let particle = expected.entities[0].particle_system_2d.as_mut().unwrap();
    particle.light_mode = ParticleLightMode2D::Lit;
    assert_eq!(emitter.particle_system_2d.as_ref(), Some(&*particle));
    assert!(particle.flipbook.is_default());
    assert_eq!(emitter.fixed_joint_2d.as_ref().unwrap().local_anchor_a, [0.25, 0.75]);
    assert!(emitter.hinge_joint_2d.as_ref().unwrap().use_limits);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn particle_frozen_v22_preserves_canvas_fill_and_both_skin_bindings() {
    // Captured from the e18e325 writer using the adjacent RON.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/src/format/fixtures/particle_flipbook_v22.ron");
    let binary = path.with_extension("bin");
    let bytes = std::fs::read(&binary).unwrap();
    assert!(bytes.starts_with(b"MSCENE22"));
    let scene = load_scene_bin(&binary).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(scene, load_scene_ron(&path).unwrap());
    let particle = scene.entities[1].particle_system_2d.as_ref().unwrap();
    assert_eq!((&*particle.sprite_path, particle.sprite_slice_id, particle.light_mode), ("assets/Frame.png", 5, ParticleLightMode2D::Lit));
    assert!(particle.flipbook.is_default());
    assert_eq!(scene.entities[1].ui_image.as_ref().unwrap().fill.amount, 0.375);
    assert!(particle.collision.is_default() && !particle.collision.enabled);
    assert_eq!(scene.entities[2].sprite_skin_2d.as_ref().unwrap().rig_path, "assets/Arm.rig.ron");
    assert_eq!(scene.entities[3].skinned_mesh_3d.as_ref().unwrap().skin_index, 2);
    assert_eq!(std::fs::read(&binary).unwrap(), bytes);
}

#[test]
fn particle_collision_disabled_preconfiguration_roundtrips_and_reset_omits_ron() {
    use crate::transaction::{NOOP_TRANSACTION_ID, ParticleEdit, SceneOp, TransactionBatch, TransactionLog};

    let dir = ArtifactDir::new("collision-edit");
    let ron = dir.join("Collision.mscene.ron");
    let bin = dir.join("Collision.mscene.bin");
    std::fs::write(&ron, PARTICLE_RON).unwrap();
    let old = load_scene_ron(&ron).unwrap();
    let initial = old.entities[0].particle_system_2d.as_ref().unwrap();
    assert!(initial.collision.is_default() && !initial.collision.enabled);
    save_scene_ron(&ron, &old).unwrap();
    assert!(!std::fs::read_to_string(&ron).unwrap().contains("collision:"));

    let mut world = World::new();
    let emitter = try_restore_scene_snapshot(&mut world, &old).unwrap()[&19];
    let mut configured = initial.clone();
    configured.collision.collides_with = 1 << 31;
    configured.collision.radius_scale = 1.25;
    configured.collision.restitution = 0.8;
    configured.collision.dampen = 0.25;
    configured.collision.lifetime_loss = 0.125;
    configured.collision.max_bounces_per_step = 4;
    configured.collision.max_queries_per_step = 65_536;
    assert!(!configured.collision.enabled && !configured.collision.is_default());
    let replace = |label: &str, settings| TransactionBatch { label: label.into(), ops: vec![
        SceneOp::EditParticle2D { entity_bits: emitter.to_bits(), edit: ParticleEdit::Replace(Box::new(settings)) },
    ] };
    let mut log = TransactionLog::default();
    let edit = "Preconfigure particle collision";
    assert_ne!(log.apply(&mut world, replace(edit, configured.clone())).unwrap().0, NOOP_TRANSACTION_ID);
    assert_eq!((log.undo_len(), log.redo_len()), (1, 0));
    assert_eq!(log.undo(&mut world).unwrap(), edit);
    assert_eq!((log.undo_len(), log.redo_len()), (0, 1));
    assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(initial));
    assert_eq!(log.redo(&mut world).unwrap(), edit);
    assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(&configured));
    assert_eq!(log.apply(&mut world, replace(edit, configured.clone())).unwrap().0, NOOP_TRANSACTION_ID);

    let document = capture_scene_document(&mut world, "Collision");
    save_scene_ron(&ron, &document).unwrap();
    save_scene_bin(&bin, &document).unwrap();
    assert!(std::fs::read_to_string(&ron).unwrap().contains("collision:"));
    assert!(std::fs::read(&bin).unwrap().starts_with(format!("MSCENE{SCENE_SCHEMA_VERSION:02}").as_bytes()));
    for reopened in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
        assert_eq!(reopened.entities[0].particle_system_2d.as_ref(), Some(&configured));
    }

    let reset = "Reset Particle System 2D";
    let defaults = SerializedParticleSystem2D::default();
    log.apply(&mut world, replace(reset, defaults.clone())).unwrap();
    assert_eq!((log.undo_len(), log.redo_len()), (2, 0));
    assert_eq!(log.undo(&mut world).unwrap(), reset);
    assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(&configured));
    assert_eq!(log.redo(&mut world).unwrap(), reset);
    assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(&defaults));
    save_scene_ron(&ron, &capture_scene_document(&mut world, "Collision")).unwrap();
    assert!(!std::fs::read_to_string(&ron).unwrap().contains("collision:"));
    let reopened = load_scene_ron(&ron).unwrap();
    assert_eq!(reopened.entities[0].particle_system_2d.as_ref(), Some(&defaults));
}

#[test]
fn particle_collision_invalid_disabled_values_stay_repairable_and_cannot_be_saved_or_instantiated() {
    use crate::transaction::{ParticleEdit, SceneOp, TransactionBatch, TransactionLog, TxError};
    use me_vfx::ParticleValidationReason;

    let dir = ArtifactDir::new("collision-invalid");
    let ron = dir.join("InvalidCollision.mscene.ron");
    let bin = dir.join("InvalidCollision.mscene.bin");
    let text = PARTICLE_RON.replace("duration: 0.1", "collision: (enabled: false, restitution: 1.5), duration: 0.1");
    std::fs::write(&ron, &text).unwrap();
    let scene = load_scene_ron(&ron).unwrap();
    let invalid = scene.entities[0].particle_system_2d.as_ref().unwrap();
    assert_eq!(invalid.collision.restitution, 1.5);
    for error in [save_scene_ron(&ron, &scene).unwrap_err(), save_scene_bin(&bin, &scene).unwrap_err()] {
        assert!(matches!(error, SceneFormatError::InvalidParticleSettings { entity: 19, source, .. }
            if source.field == "collision.restitution" && source.reason == ParticleValidationReason::OutOfRange("[0, 1]")));
    }
    assert_eq!(std::fs::read_to_string(&ron).unwrap(), text);
    assert!(!bin.exists());
    let mut world = World::new();
    let prefab = PrefabAsset { schema_version: scene.schema_version, name: scene.name.clone(), entities: scene.entities.clone() };
    let before = world.entities().len();
    assert!(instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[]).is_empty());
    assert_eq!(world.entities().len(), before);

    let emitter = try_restore_scene_snapshot(&mut world, &scene).unwrap()[&19];
    assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(invalid));
    let batch = |settings| TransactionBatch { label: "Repair particle collision".into(), ops: vec![
        SceneOp::EditParticle2D { entity_bits: emitter.to_bits(), edit: ParticleEdit::Replace(Box::new(settings)) },
    ] };
    let mut log = TransactionLog::default();
    assert!(matches!(log.apply(&mut world, batch(invalid.clone())),
        Err(TxError::InvalidParticleSettings { source, .. }) if source.field == "collision.restitution"));
    assert_eq!((log.undo_len(), log.redo_len()), (0, 0));
    assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(invalid));
    let mut repaired = invalid.clone();
    repaired.collision.restitution = 0.5;
    log.apply(&mut world, batch(repaired.clone())).unwrap();
    assert_eq!((log.undo_len(), log.redo_len()), (1, 0));
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(invalid));
    log.redo(&mut world).unwrap();
    assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(&repaired));
}

#[test]
fn particle_frozen_v14_preserves_author_data_with_unlit_default() {
    // f9712ec's original writer saved selected v13 focus records plus the Particle Main and TilemapSeam scenes.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = root.join("../me-scene/tests/fixtures/particle-lighting-v14.bin");
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(binary::SCENE_BIN_MAGIC_V14));
    let scene = load_scene_bin(&path).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);

    let mut expected = load_scene_bin(&root.join("../me-scene/tests/fixtures/canvas-navigation-v13.bin")).unwrap();
    expected.name = "Particle lighting migration v14".into();
    expected.entities.retain(|record| [10, 11, 21, 22, 100, 200].contains(&record.stable_id));
    for (path, offset) in [("../../assets/particles-2d/scenes/Main.mscene.ron", 1000), ("../../assets/lighting-2d-mvp/scenes/TilemapSeam.mscene.ron", 2000)] {
        let source = load_scene_ron(&root.join(path)).unwrap();
        for mut record in source.entities.into_iter().filter(|record| record.camera.is_none()) {
            record.stable_id += offset;
            record.parent_id = record.parent_id.map(|id| id + offset);
            expected.entities.push(record);
        }
    }
    assert_eq!(scene, expected);
    let particle = scene.entities.iter().find_map(|record| record.particle_system_2d.as_ref()).unwrap();
    assert_eq!(particle.light_mode, ParticleLightMode2D::Unlit);
    assert!(scene.entities.iter().any(|record| record.tilemap.as_ref().is_some_and(|map| map.light_mode == LightMode2D::Lit)));
    assert!(scene.entities.iter().any(|record| record.sprite.as_ref().is_some_and(|sprite| sprite.light_mode == LightMode2D::Lit)));
    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
    let navigation = world.get::<crate::UiNavigation>(ids[&21]).unwrap();
    assert_eq!(navigation.select_on_right.resolve(&world), Some(ids[&22]));
    assert_eq!(navigation.select_on_up, crate::RuntimeCanvasEntityBinding::Missing(99999));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn particle_frozen_v16_preserves_fitter_lighting_and_standard_controls() {
    // Original MSCENE16 writer from 917240f with the standard controls scene, v15 Fitter fixture and TilemapSeam.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = root.join("../me-scene/tests/fixtures/particle-lighting-v16.bin");
    assert!(std::fs::read(&path).unwrap().starts_with(binary::SCENE_BIN_MAGIC_V16));
    let mut migrated = load_scene_bin(&path).unwrap();
    let mut expected = load_scene_ron(&root.join("../../assets/canvas-standard-controls/scenes/Main.mscene.ron")).unwrap();
    expected.name = "Particle lighting migration v16".into();
    let fitter = load_scene_bin(&root.join("../me-scene/tests/fixtures/fitter-particle-v15.bin")).unwrap();
    let seam = load_scene_ron(&root.join("../../assets/lighting-2d-mvp/scenes/TilemapSeam.mscene.ron")).unwrap();
    for (source, offset) in [(fitter, 1000), (seam, 2000)] {
        for mut record in source.entities {
            record.stable_id += offset;
            record.parent_id = record.parent_id.map(|id| id + offset);
            expected.entities.push(record);
        }
    }
    assert_eq!(migrated, expected);

    let emitter = migrated.entities.iter_mut().find(|record| record.particle_system_2d.is_some()).unwrap();
    assert!(emitter.content_size_fitter.is_some());
    let particle = emitter.particle_system_2d.as_mut().unwrap();
    assert_eq!(particle.light_mode, ParticleLightMode2D::Unlit);
    particle.light_mode = ParticleLightMode2D::Lit;

    let dir = ArtifactDir::new("v16-round-trip");
    let ron = dir.join("Migrated.mscene.ron");
    let bin = dir.join("Migrated.mscene.bin");
    save_scene_ron(&ron, &migrated).unwrap();
    save_scene_bin(&bin, &migrated).unwrap();
    assert!(std::fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
    assert_eq!(load_scene_ron(&ron).unwrap(), migrated);
    assert_eq!(load_scene_bin(&bin).unwrap(), migrated);

    let prefab = PrefabAsset { schema_version: migrated.schema_version, name: migrated.name.clone(), entities: migrated.entities.clone() };
    let reopened: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    assert_eq!(reopened.entities, migrated.entities);
    let mut scene_world = World::new();
    assert_eq!(try_restore_scene_snapshot(&mut scene_world, &migrated).unwrap().len(), migrated.entities.len());
    let mut prefab_world = World::new();
    let instances = instantiate_prefab(&mut prefab_world, &reopened, Vec3::ZERO, &[]);
    assert_eq!(instances.len(), migrated.entities.len());
    for entity in instances {
        let ordinal = prefab_world.get::<SiblingOrdinal>(entity).unwrap().0;
        prefab_world.entity_mut(entity).insert(SceneRecordId(migrated.entities[ordinal].stable_id));
    }
    let actual = capture_scene_document(&mut prefab_world, &migrated.name);
    let expected = capture_scene_document(&mut scene_world, &migrated.name);
    assert_eq!(actual.entities.len(), expected.entities.len());
    for (actual, expected) in actual.entities.iter().zip(&expected.entities) {
        assert!(actual == expected, "prefab changed authored fields on {}", expected.name);
    }
}

#[test]
fn particle_invalid_authored_ron_loads_inactive_and_rejects_writes_and_prefabs() {
    let dir = ArtifactDir::new("invalid");
    let path = dir.join("Invalid.mscene.ron");
    let text = PARTICLE_RON.replace("duration: 0.1", "duration: 0.0");
    std::fs::write(&path, &text).unwrap();
    let scene = load_scene_ron(&path).unwrap();
    let error = save_scene_ron(&path, &scene).unwrap_err();
    assert!(matches!(error, SceneFormatError::InvalidParticleSettings { entity: 19, name, source } if name == "Emitter" && source.field == "duration"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    let bin = dir.join("Invalid.mscene.bin");
    assert!(save_scene_bin(&bin, &scene).is_err());
    assert!(!bin.exists());

    let mut world = World::new();
    world.init_resource::<me_app::Time>();
    let valid: SceneAsset = ron::from_str(PARTICLE_RON).unwrap();
    let existing = try_restore_scene_snapshot(&mut world, &valid).unwrap()[&19];
    initialize_particle_simulation_2d(&mut world).unwrap();
    let mut prefab = PrefabAsset { schema_version: scene.schema_version, name: "Invalid".into(), entities: valid.entities };
    prefab.entities.extend(scene.entities.iter().cloned().map(|mut record| { record.stable_id = 20; record }));
    assert!(instantiate_prefab(&mut world, &prefab, Vec3::ZERO, &[]).is_empty());
    assert_eq!(world.query_filtered::<Entity, With<LocalTransform>>().iter(&world).count(), 1);
    assert!(world.get::<LocalTransform>(existing).is_some());
    assert!(world.contains_resource::<ParticleRuntime2D>());

    let emitter = try_restore_scene_snapshot(&mut world, &scene).unwrap()[&19];
    assert_eq!(world.get::<SerializedParticleSystem2D>(emitter).unwrap().duration, 0.0);
    initialize_particle_simulation_2d(&mut world).unwrap();
    let mut runtime = world.resource_mut::<ParticleRuntime2D>();
    runtime.simulation_mut().step();
    let emitter = runtime.simulation().emitter(emitter.to_bits()).unwrap();
    assert!(matches!(emitter.diagnostic, Some(me_vfx::ParticleDiagnostic2D::InvalidParameters(err)) if err.field == "duration"));
    assert_eq!(emitter.stats.alive, 0);
}

#[test]
fn particle_schema_reads_actual_v12_lights_sprite_and_tilemap() {
    // 4b1d2a4 wrote this archive from Main and the Grid/SeamWall records of TilemapSeam.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = root.join("../../assets/lighting-2d-mvp/scenes");
    let mut expected = load_scene_ron(&source.join("Main.mscene.ron")).unwrap();
    let layer = load_scene_ron(&source.join("TilemapSeam.mscene.ron")).unwrap();
    for mut record in layer.entities.into_iter().filter(|record| record.grid_2d.is_some() || record.tilemap.is_some()) {
        record.stable_id += 100;
        record.parent_id = record.parent_id.map(|id| id + 100);
        if let Some(tilemap) = &mut record.tilemap { tilemap.light_mode = LightMode2D::Unlit; }
        expected.entities.push(record);
    }
    let path = root.join("../me-scene/tests/fixtures/legacy-v12.bin");
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"MSCENE12"));
    let scene = load_scene_bin(&path).unwrap();
    assert_eq!(scene, expected);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert!(scene.entities.iter().all(|record| record.particle_system_2d.is_none()));
    assert!(scene.entities.iter().any(|record| record.light_2d.is_some()));
    assert!(scene.entities.iter().any(|record| matches!(record.shadow_caster_2d.as_ref().map(|caster| &caster.shape), Some(ShadowShape2D::TilemapSolidCells))));
    assert!(scene.entities.iter().any(|record| record.sprite.as_ref().is_some_and(|sprite| sprite.light_mode == LightMode2D::Unlit)));
    assert!(scene.entities.iter().any(|record| record.tilemap.as_ref().is_some_and(|map| map.light_mode == LightMode2D::Unlit)));
}

#[test]
fn canvas_frozen_v14_preserves_particle_and_navigation() {
    use crate::{CanvasEntityBinding as Binding, NavigationMode, RuntimeCanvasEntityBinding, UiNavigation};
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../me-scene/tests/fixtures/canvas-particle-navigation-v14.bin");
    assert!(std::fs::read(&path).unwrap().starts_with(b"MSCENE14"));
    let scene = load_scene_bin(&path).unwrap();
    let authored: SceneAsset = ron::from_str(PARTICLE_RON).unwrap();
    let emitter = &scene.entities[0];
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(emitter.particle_system_2d, authored.entities[0].particle_system_2d);
    assert!(emitter.ui_slider.is_none() && emitter.ui_toggle.is_none() && emitter.ui_toggle_group.is_none() && emitter.ui_dropdown.is_none());
    let navigation = emitter.ui_navigation.unwrap();
    assert_eq!(navigation.mode, NavigationMode::Explicit);
    assert!(navigation.wrap_around);
    assert_eq!(navigation.select_on_up, Binding::Entity(19));
    assert_eq!(navigation.select_on_right, Binding::Missing(77));
    let mut world = World::new();
    let entity = try_restore_scene_snapshot(&mut world, &scene).unwrap()[&19];
    assert_eq!(world.get::<SerializedParticleSystem2D>(entity), emitter.particle_system_2d.as_ref());
    let navigation = world.get::<UiNavigation>(entity).unwrap();
    assert_eq!(navigation.select_on_up.resolve(&world), Some(entity));
    assert_eq!(navigation.select_on_right, RuntimeCanvasEntityBinding::Missing(77));
}

#[test]
fn particle_collision_frozen_mscene30_keeps_legacy_defaults_and_geometry() {
    let bytes = include_bytes!("../../../me-scene/src/format/fixtures/particle_collision_v30.bin");
    assert!(bytes.starts_with(b"MSCENE30"));
    let scene = super::binary::decode_scene_bin(bytes).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/particles-2d/scenes/Main.mscene.ron");
    assert_eq!(scene, load_scene_ron(&source).unwrap());
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().filter_map(|entity| entity.particle_system_2d.as_ref())
        .all(|particle| particle.collision.is_default()));
    let reencoded = super::binary::encode_scene_bin(&scene).unwrap();
    assert!(reencoded.starts_with(super::binary::SCENE_BIN_MAGIC));
    assert_eq!(super::binary::decode_scene_bin(&reencoded).unwrap(), scene);
}
#[test]
fn prb_09_older_archives_and_missing_ron_replay_disabled() {
    use me_base::Mat4;
    use me_vfx::{EmitterInput2D, ParticleEmitResult2D, ParticleRingBuffer2D, ParticleSimulation2D};

    let old_ron = decode_scene_ron(PARTICLE_RON).unwrap();
    let old_prefab: PrefabAsset = ron::from_str(PARTICLE_RON).unwrap();
    let particle = |scene: SceneAsset| scene.entities.into_iter().find_map(|row| row.particle_system_2d).unwrap();
    let legacy = particle(old_ron);
    let old_latest = include_bytes!("../../../me-scene/tests/fixtures/particle-ring-buffer-v69.bin");
    assert!(old_latest.starts_with(b"MSCENE69"));
    let old_latest = decode_scene_bin(old_latest).unwrap();
    let noise_ron = include_str!("../../../../assets/particles-2d-noise/assets/scenes/Noise.mscene.ron");
    assert_eq!(old_latest, decode_scene_ron(noise_ron).unwrap());
    let v69 = particle(old_latest);
    let v17 = particle(decode_scene_bin(include_bytes!("../../../me-scene/tests/fixtures/particle-v17.bin")).unwrap());
    let prefab = old_prefab.entities.into_iter().find_map(|row| row.particle_system_2d).unwrap();
    let explicit = particle(decode_scene_ron(&PARTICLE_RON.replace("max_particles: 3,", "max_particles: 3, ring_buffer: Disabled,")).unwrap());
    let expected: [&[(u64, u64)]; 8] = [&[], &[(0, 0)], &[(0, 1), (1, 0)], &[(0, 2), (1, 1)],
        &[(0, 3), (1, 2)], &[(1, 3)], &[(3, 0)], &[(3, 1), (4, 0)]];
    for mut config in [legacy, prefab, v69, v17, explicit] {
        assert_eq!(config.ring_buffer, ParticleRingBuffer2D::Disabled);
        // Keep the archived mode and provide identical PRB author inputs to every source.
        config = SerializedParticleSystem2D {
            ring_buffer: config.ring_buffer, seed: ParticleSeed::Fixed(7), max_particles: 2,
            rate_per_second: 0.0, lifetime: [0.5; 2], start_speed: [0.0; 2], ..Default::default()
        };
        let mut simulation = ParticleSimulation2D::new(0.125).unwrap();
        simulation.sync_inputs([EmitterInput2D { key: 19, hierarchy_order: 0, hierarchy_active: true,
            config: &config, world_transform: Mat4::IDENTITY }]);
        simulation.capture_ring_buffer_trace(true);
        for (frame, count) in [0, 1, 1, 1, 0, 0, 1, 3].into_iter().enumerate() {
            if count != 0 { assert_eq!(simulation.queue_emit(19, count), ParticleEmitResult2D::Queued); }
            if frame != 0 { simulation.step(); }
            let trace = simulation.ring_buffer_trace(19).unwrap();
            let state: Vec<_> = trace.particles.iter().map(|sample| {
                assert!(sample.visible && !sample.frozen);
                (sample.ordinal, sample.age)
            }).collect();
            assert_eq!(state, expected[frame], "F{frame}");
        }
        let stats = simulation.stats(19).unwrap();
        assert_eq!((stats.requested, stats.spawned, stats.dropped_capacity, stats.expired, stats.replaced, stats.evicted_resize, stats.alive),
            (7, 4, 3, 2, 0, 0, 2));
    }
}

#[test]
fn prb_09_ring_modes_roundtrip_and_materialize_prefab_for_cook() {
    use crate::{PrefabSourceRef, PrefabSourceRegistry, instantiate_linked_prefab, materialize_scene_prefabs};
    use crate::prefab_diff::PrefabFieldValue;
    use crate::prefab_variant::{PrefabVariantDocument, PrefabVariantField, PrefabVariantOp, PrefabVariantPatch};
    use me_base::Mat4;
    use me_vfx::{EmitterInput2D, ParticleEmitResult2D, ParticleRingBuffer2D::*, ParticleSimulation2D};

    let dir = ArtifactDir::for_task("task_4d014f2d", "prb-09-cook");
    let mut scene = decode_scene_ron(PARTICLE_RON).unwrap();
    let ring_mode = |scene: &SceneAsset| scene.entities[0].particle_system_2d.as_ref().unwrap().ring_buffer;
    for mode in [Disabled, PauseUntilReplaced, LoopUntilReplaced { start: 0.25, end: 0.75 }] {
        scene.entities[0].particle_system_2d.as_mut().unwrap().ring_buffer = mode;
        let ron = ron::to_string(&scene).unwrap();
        assert_eq!(ron.contains("ring_buffer"), !mode.is_disabled());
        assert_eq!(ring_mode(&decode_scene_ron(&ron).unwrap()), mode);
        let archive = encode_scene_bin(&scene).unwrap();
        assert_eq!(&archive[..8], SCENE_BIN_MAGIC);
        let reloaded = decode_scene_bin(&archive).unwrap();
        assert_eq!(ring_mode(&reloaded), mode);
        let config = reloaded.entities[0].particle_system_2d.as_ref().unwrap();
        let mut simulation = ParticleSimulation2D::new(0.125).unwrap();
        simulation.sync_inputs([EmitterInput2D { key: 19, hierarchy_order: 0, hierarchy_active: true,
            config, world_transform: Mat4::IDENTITY }]);
        assert_eq!(simulation.stats(19).unwrap().alive, 0);
        assert_eq!(simulation.queue_emit(19, 1), ParticleEmitResult2D::Queued);
        simulation.step();
        assert_eq!(simulation.alive_ordinals(19).unwrap()[0], 0);
    }

    let base = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Emitter".into(), entities: scene.entities.clone() };
    let base_asset = me_asset::create_prefab_asset(&dir.0, "assets/Emitter.prefab.ron", ron::to_string(&base).unwrap().as_bytes()).unwrap();
    let override_mode = LoopUntilReplaced { start: 0.125, end: 0.875 };
    let document = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: "Derived".into(), base: PrefabSourceRef::from(&base_asset),
        patches: vec![PrefabVariantPatch { source_entity_id: 19, fields: vec![PrefabVariantField {
            key: "particle_system_2d.ring_buffer".into(), op: PrefabVariantOp::set(&PrefabFieldValue::new(&override_mode).unwrap()).unwrap(),
        }] }] };
    let variant = me_asset::create_prefab_asset(&dir.0, "assets/Derived.prefab.ron", document.to_ron().unwrap().as_bytes()).unwrap();
    let effective = document.materialize(&base).unwrap();
    let mut world = World::new();
    instantiate_linked_prefab(&mut world, &effective.template, PrefabSourceRef::from(&variant), Vec3::ZERO).unwrap();
    let mut scene = capture_scene_document(&mut world, "PRB Prefab Cook");
    scene.entities[0].particle_system_2d.as_mut().unwrap().ring_buffer = Disabled;
    let mut registry = PrefabSourceRegistry::scan(&dir.0).unwrap();
    assert_eq!(materialize_scene_prefabs(&mut scene, &mut registry).unwrap().resolved_instances, 1);
    let scene = decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap();
    assert_eq!(ring_mode(&scene), override_mode);
}

#[test]
fn prb_ue_09_invalid_ring_range_is_repairable_and_cook_rejects_it() {
    let invalid = PARTICLE_RON.replace("max_particles: 3,", "max_particles: 3, ring_buffer: LoopUntilReplaced(start: 0.75, end: 0.25),");
    let mut scene = decode_scene_ron(&invalid).unwrap();
    assert!(matches!(encode_scene_bin(&scene), Err(SceneFormatError::InvalidParticleSettings { source, .. }) if source.field == "ring_buffer"));
    scene.entities[0].particle_system_2d.as_mut().unwrap().ring_buffer = me_vfx::ParticleRingBuffer2D::LoopUntilReplaced { start: 0.0, end: 1.0 };
    let archive = encode_scene_bin(&scene).unwrap();
    assert_eq!(decode_scene_bin(&archive).unwrap(), scene);
}

#[test]
fn prewarm_old_scene_and_prefab_defaults_and_new_roundtrip() {
    let mut scene = decode_scene_ron(PARTICLE_RON).unwrap();
    assert!(!scene.entities[0].particle_system_2d.as_ref().unwrap().prewarm);
    let old = decode_scene_bin(include_bytes!("../../../me-scene/tests/fixtures/particle-ring-buffer-v69.bin")).unwrap();
    assert!(old.entities.iter().any(|row| row.particle_system_2d.is_some()));
    assert!(old.entities.iter().filter_map(|row| row.particle_system_2d.as_ref()).all(|value| !value.prewarm));
    scene.entities[0].particle_system_2d = Some(SerializedParticleSystem2D { prewarm: true, looping: false, ..Default::default() });
    let bin = encode_scene_bin(&scene).unwrap();
    assert!(bin.starts_with(SCENE_BIN_MAGIC));
    assert_eq!(decode_scene_bin(&bin).unwrap(), scene);
    assert_eq!(decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap(), scene);

    let old_prefab = PARTICLE_RON.replace("schema_version: 14", "schema_version: 1");
    let mut prefab: PrefabAsset = ron::from_str(&old_prefab).unwrap();
    let source = prefab.entities[0].stable_id;
    let cfg = scene.entities[0].particle_system_2d.as_ref().unwrap();
    assert!(!prefab.entities[0].particle_system_2d.as_ref().unwrap().prewarm);
    assert!(prefab.particle_overrides(source, cfg).unwrap().contains(&crate::PrefabParticleField::Prewarm));
    let mut world = me_ecs::World::new();
    let entity = world.spawn(cfg.clone()).id();
    let mut log = crate::TransactionLog::default();
    prefab.revert_particle_override(source, crate::PrefabParticleField::Prewarm, &mut world, entity, &mut log).unwrap();
    assert!(!world.get::<SerializedParticleSystem2D>(entity).unwrap().prewarm);
    assert!(prefab.apply_particle_override(source, crate::PrefabParticleField::Prewarm, cfg).unwrap());
    let reopened: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    assert!(reopened.entities[0].particle_system_2d.as_ref().unwrap().prewarm);
}

#[test]
fn plv_old_archives_and_disabled_author_values_roundtrip() {
    use me_vfx::ParticleLimitVelocity2D;

    let mut scene = decode_scene_ron(PARTICLE_RON).unwrap();
    let limit = |scene: &SceneAsset| scene.entities[0].particle_system_2d.as_ref().unwrap().limit_velocity;
    assert_eq!(limit(&scene), ParticleLimitVelocity2D::default());
    for bytes in [legacy::encode_sprite_shape_legacy_fixture(scene.clone()), legacy::encode_particle_limit_legacy_fixture(scene.clone())] {
        let restored = decode_scene_bin(&bytes).unwrap();
        assert_eq!(restored.entities[0].particle_system_2d, scene.entities[0].particle_system_2d);
    }
    let partial = PARTICLE_RON.replace("seed: Fixed(7),", "seed: Fixed(7), limit_velocity: (dampen: 0.25),");
    assert_eq!(limit(&decode_scene_ron(&partial).unwrap()), ParticleLimitVelocity2D { dampen: 0.25, ..Default::default() });
    let configured = ParticleLimitVelocity2D { enabled: false, speed_limit: 4.0, dampen: 0.25 };
    scene.entities[0].particle_system_2d.as_mut().unwrap().limit_velocity = configured;
    assert_eq!(limit(&decode_scene_ron(&ron::to_string(&scene).unwrap()).unwrap()), configured);
    assert_eq!(limit(&decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap()), configured);

    let mut prefab: PrefabAsset = ron::from_str(&PARTICLE_RON.replace("schema_version: 14", "schema_version: 1")).unwrap();
    let source = prefab.entities[0].stable_id;
    let cfg = scene.entities[0].particle_system_2d.as_ref().unwrap();
    let field = crate::PrefabParticleField::LimitVelocity;
    assert_eq!(prefab.entities[0].particle_system_2d.as_ref().unwrap().limit_velocity, ParticleLimitVelocity2D::default());
    assert!(prefab.particle_overrides(source, cfg).unwrap().contains(&field));
    let mut world = World::new();
    let entity = world.spawn(cfg.clone()).id();
    let mut log = crate::TransactionLog::default();
    prefab.revert_particle_override(source, field, &mut world, entity, &mut log).unwrap();
    assert_eq!(world.get::<SerializedParticleSystem2D>(entity).unwrap().limit_velocity, ParticleLimitVelocity2D::default());
    log.undo(&mut world).unwrap();
    assert_eq!(world.get::<SerializedParticleSystem2D>(entity).unwrap().limit_velocity, configured);
    assert!(prefab.apply_particle_override(source, field, cfg).unwrap());
    let reopened: PrefabAsset = ron::from_str(&ron::to_string(&prefab).unwrap()).unwrap();
    assert_eq!(reopened.entities[0].particle_system_2d.as_ref().unwrap().limit_velocity, configured);
}

#[test]
fn plv_variant_override_materializes_for_cook() {
    use crate::{PrefabSourceRef, PrefabSourceRegistry, instantiate_linked_prefab, materialize_scene_prefabs};
    use crate::prefab_diff::PrefabFieldValue;
    use crate::prefab_variant::{PrefabVariantDocument, PrefabVariantField, PrefabVariantOp, PrefabVariantPatch};
    use me_vfx::ParticleLimitVelocity2D;

    let dir = ArtifactDir::for_task("task_252d04d0", "plv-cook");
    let scene = decode_scene_ron(PARTICLE_RON).unwrap();
    let base = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: "Emitter".into(), entities: scene.entities };
    let asset = me_asset::create_prefab_asset(&dir.0, "assets/Emitter.prefab.ron", ron::to_string(&base).unwrap().as_bytes()).unwrap();
    let value = ParticleLimitVelocity2D { enabled: false, speed_limit: 4.0, dampen: 0.25 };
    let document = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: "Derived".into(), base: PrefabSourceRef::from(&asset),
        patches: vec![PrefabVariantPatch { source_entity_id: 19, fields: vec![PrefabVariantField {
            key: "particle_system_2d.limit_velocity".into(), op: PrefabVariantOp::set(&PrefabFieldValue::new(&value).unwrap()).unwrap(),
        }] }] };
    let variant = me_asset::create_prefab_asset(&dir.0, "assets/Derived.prefab.ron", document.to_ron().unwrap().as_bytes()).unwrap();
    let effective = document.materialize(&base).unwrap();
    let mut world = World::new();
    instantiate_linked_prefab(&mut world, &effective.template, PrefabSourceRef::from(&variant), Vec3::ZERO).unwrap();
    let mut scene = capture_scene_document(&mut world, "PLV Prefab Cook");
    scene.entities[0].particle_system_2d.as_mut().unwrap().limit_velocity = Default::default();
    let mut registry = PrefabSourceRegistry::scan(&dir.0).unwrap();
    assert_eq!(materialize_scene_prefabs(&mut scene, &mut registry).unwrap().resolved_instances, 1);
    let scene = decode_scene_bin(&encode_scene_bin(&scene).unwrap()).unwrap();
    assert_eq!(scene.entities[0].particle_system_2d.as_ref().unwrap().limit_velocity, value);
}

#[test]
fn plv_invalid_disabled_values_reject_writes_without_changing_history() {
    use crate::{SceneOp, TransactionBatch, TransactionLog, transaction::ParticleEdit};

    let mut scene = decode_scene_ron(PARTICLE_RON).unwrap();
    let valid = scene.entities[0].particle_system_2d.as_ref().unwrap().clone();
    let mut world = World::new();
    let entity = world.spawn(valid.clone()).id();
    let mut log = TransactionLog::default();
    let patch = |value| TransactionBatch { label: "Limit Velocity".into(),
        ops: vec![SceneOp::EditParticle2D { entity_bits: entity.to_bits(), edit: ParticleEdit::Replace(Box::new(value)) }] };
    let mut configured = valid.clone();
    configured.limit_velocity.speed_limit = 4.0;
    log.apply(&mut world, patch(configured)).unwrap();
    log.undo(&mut world).unwrap();
    let redo = log.redo_labels();
    for (speed, dampen) in [(f32::NAN, 0.25), (1001.0, 1.0), (0.0, f32::INFINITY), (1.0, 1.01)] {
        let mut invalid = valid.clone();
        invalid.limit_velocity.speed_limit = speed;
        invalid.limit_velocity.dampen = dampen;
        assert!(invalid.validate().is_err());
        assert!(log.apply(&mut world, patch(invalid.clone())).is_err());
        assert_eq!((log.undo_len(), log.redo_labels()), (0, redo.clone()));
        assert_eq!(world.get::<SerializedParticleSystem2D>(entity), Some(&valid));
        scene.entities[0].particle_system_2d = Some(invalid);
        assert!(encode_scene_bin(&scene).is_err());
    }
}

#[test]
fn plv_fixed_step_motion_matches_in_ron_and_bin() {
    use crate::particle_limit_velocity_evidence::{self as replay, COOKED, DT, SOURCE};

    let dir = ArtifactDir::for_task("task_252d04d0", "plv-truth");
    replay::prepare(&dir.0).unwrap();
    let mut ron = load_scene_ron(&dir.join(SOURCE)).unwrap();
    let cooked = load_scene_bin(&dir.join(COOKED)).unwrap();
    let old = ron.entities.iter().find(|row| row.name == "PLV-09").unwrap().clone();
    let legacy = legacy::encode_sprite_shape_legacy_fixture(SceneAsset { entities: vec![old], ..ron.clone() });
    let mut migrated = decode_scene_bin(&legacy).unwrap();
    *ron.entities.iter_mut().find(|row| row.name == "PLV-09").unwrap() = migrated.entities.remove(0);
    let check = |scene: &SceneAsset| {
        replay::replay(|| {
            let mut app = me_app::App::new();
            app.add_plugin(me_app::CorePlugin).add_plugin(me_physics::PhysicsPlugin).add_plugin(crate::ScenePlugin).add_plugin(crate::SceneParticlePlugin2D);
            app.world.resource_mut::<me_app::Time>().fixed_dt = DT;
            restore_scene_snapshot(&mut app.world, scene);
            app.tick_edit_only();
            me_physics::sync_bodies_and_colliders_2d(&mut app.world);
            initialize_particle_simulation_2d(&mut app.world)?;
            Ok(app)
        }).unwrap()
    };
    assert_eq!(check(&ron), check(&cooked));
}
