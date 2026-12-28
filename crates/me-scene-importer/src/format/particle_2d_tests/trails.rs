use super::*;
use crate::{PrefabInstanceNode, PrefabParticleField, PrefabSourceRef, instantiate_linked_prefab, scene_record_id};
use crate::prefab_diff::PrefabFieldValue;
use crate::transaction::{ParticleEdit, PrefabApplyScope, SceneOp, TransactionBatch, TransactionLog, TxError, commit_prefab_apply, preview_prefab_apply};
use me_vfx::{ParticleColorKey, ParticleTrails2D};
use std::fs;

const TASK: &str = "subtask_9d523f9e";

fn custom_trails() -> ParticleTrails2D {
    ParticleTrails2D { max_points_per_particle: 24, min_vertex_distance: 0.25, width: 0.5, color_gradient: vec![
        ParticleColorKey { t: 0.0, value: [0.0, 0.25, 1.0, 0.0] },
        ParticleColorKey { t: 0.5, value: [0.25, 1.0, 0.0, 0.5] },
        ParticleColorKey { t: 1.0, value: [1.0, 0.0, 0.25, 1.0] },
    ] }
}

fn edit(op: SceneOp) -> TransactionBatch { TransactionBatch { label: "Edit 2D particle trails".into(), ops: vec![op] } }

fn replace(entity: Entity, config: SerializedParticleSystem2D) -> TransactionBatch {
    edit(SceneOp::EditParticle2D { entity_bits: entity.to_bits(), edit: ParticleEdit::Replace(Box::new(config)) })
}

#[test]
fn particle_trails_author_values_roundtrip_both_formats() {
    let dir = ArtifactDir::for_task(TASK, "roundtrip");
    let ron = dir.join("Trails.mscene.ron");
    let bin = dir.join("Trails.mscene.bin");
    let mut scene = decode_scene_ron(PARTICLE_RON).unwrap();
    for trails in [Some(custom_trails()), None] {
        scene.entities[0].particle_system_2d.as_mut().unwrap().trails.clone_from(&trails);
        save_scene_ron(&ron, &scene).unwrap();
        save_scene_bin(&bin, &scene).unwrap();
        assert!(fs::read(&bin).unwrap().starts_with(SCENE_BIN_MAGIC));
        assert_eq!(fs::read_to_string(&ron).unwrap().contains("trails:"), trails.is_some());
        for reopened in [load_scene_ron(&ron).unwrap(), load_scene_bin(&bin).unwrap()] {
            assert_eq!(reopened, scene);
            let mut world = World::new();
            let emitter = try_restore_scene_snapshot(&mut world, &reopened).unwrap()[&19];
            assert_eq!(world.get::<SerializedParticleSystem2D>(emitter).unwrap().trails, trails);
            assert!(!world.contains_resource::<ParticleRuntime2D>());
        }
    }
}

#[test]
fn particle_trails_legacy_archives_stay_read_only_until_explicit_save() {
    let dir = ArtifactDir::for_task(TASK, "legacy");
    let particles_v72 = include_bytes!("../../../../me-scene/src/format/fixtures/particle-trails-v72.bin");
    let joint_v72 = include_bytes!("../../../../me-scene/src/format/fixtures/relative-joint-no-particles-v72.bin");
    assert!(particles_v72.starts_with(b"MSCENE72") && joint_v72.starts_with(b"MSCENE72"));
    let old_ron = PARTICLE_RON.replace("schema_version: 14", "schema_version: 72");
    let expected = decode_scene_bin(include_bytes!("../../../../me-scene/tests/fixtures/particle-ring-buffer-v69.bin")).unwrap();
    for (filename, bytes, load, save) in [
        ("Old.mscene.ron", old_ron.as_bytes(), load_scene_ron as fn(&Path) -> Result<SceneAsset, SceneFormatError>, save_scene_ron as fn(&Path, &SceneAsset) -> Result<(), SceneFormatError>),
        ("Particles.mscene.bin", particles_v72.as_slice(), load_scene_bin, save_scene_bin),
        ("Joint.mscene.bin", joint_v72.as_slice(), load_scene_bin, save_scene_bin),
    ] {
        let path = dir.join(filename);
        fs::write(&path, bytes).unwrap();
        let guid = AssetMeta::load_or_create(&path, filename, ImporterKind::Scene).unwrap().guid;
        let sidecar = AssetMeta::sidecar_path(&path);
        let meta = fs::read(&sidecar).unwrap();
        let scene = load(&path).unwrap();
        if filename == "Particles.mscene.bin" {
            assert_eq!(scene.entities.len(), expected.entities.len());
            for (row, control) in scene.entities.iter().zip(&expected.entities) {
                assert_eq!(row.stable_id, control.stable_id);
                assert_eq!(row.particle_system_2d, control.particle_system_2d);
            }
            assert!(scene.entities.iter().any(|row| row.particle_system_2d.is_some()));
        } else if filename == "Joint.mscene.bin" {
            assert_eq!(scene.entities.len(), 2);
            assert!(scene.entities.iter().all(|row| row.particle_system_2d.is_none()));
            assert_eq!(scene.entities[0].relative_joint_2d.unwrap().linear_offset, [1.0, -1.0]);
        } else {
            assert_eq!(scene.entities[0].particle_system_2d, decode_scene_ron(PARTICLE_RON).unwrap().entities[0].particle_system_2d);
        }
        assert!(scene.entities.iter().filter_map(|row| row.particle_system_2d.as_ref()).all(|emitter| emitter.trails.is_none()));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read(&sidecar).unwrap(), meta);
        save(&path, &scene).unwrap();
        let saved = fs::read(&path).unwrap();
        if filename.ends_with(".bin") {
            assert!(saved.starts_with(SCENE_BIN_MAGIC));
        } else {
            assert!(std::str::from_utf8(&saved).unwrap().contains(&format!("schema_version: {SCENE_SCHEMA_VERSION}")));
        }
        assert_ne!(saved, bytes);
        assert_eq!(load(&path).unwrap(), scene);
        assert_eq!(fs::read(&sidecar).unwrap(), meta);
        assert_eq!(AssetMeta::read(&path, filename, ImporterKind::Scene).unwrap().guid, guid);
    }
}

#[test]
fn particle_trails_invalid_values_are_repairable_and_report_the_first_error() {
    let mut invalid = decode_scene_ron(PARTICLE_RON).unwrap();
    let config = invalid.entities[0].particle_system_2d.as_mut().unwrap();
    config.trails = Some(ParticleTrails2D { max_points_per_particle: 99, width: -1.0, ..Default::default() });
    let ron = ron::to_string(&invalid).unwrap();
    let dir = ArtifactDir::for_task(TASK, "invalid");
    let path = dir.join("Invalid.mscene.ron");
    fs::write(&path, &ron).unwrap();
    assert!(matches!(save_scene_ron(&path, &invalid), Err(SceneFormatError::InvalidParticleSettings { entity: 19, source, .. })
        if source.field == "trails.max_points_per_particle"));
    assert_eq!(fs::read_to_string(&path).unwrap(), ron);
    let mut bin = SCENE_BIN_MAGIC.to_vec();
    bin.extend_from_slice(&rkyv::to_bytes::<rkyv::rancor::Error>(&invalid).unwrap());
    for scene in [decode_scene_ron(&ron).unwrap(), decode_scene_bin(&bin).unwrap()] {
        assert_eq!(scene, invalid);
        let config = scene.entities[0].particle_system_2d.as_ref().unwrap();
        let mut world = World::new();
        world.init_resource::<me_app::Time>();
        let emitter = try_restore_scene_snapshot(&mut world, &scene).unwrap()[&19];
        initialize_particle_simulation_2d(&mut world).unwrap();
        let mut runtime = world.resource_mut::<ParticleRuntime2D>();
        runtime.simulation_mut().step();
        let state = runtime.simulation().emitter(emitter.to_bits()).unwrap();
        assert!(matches!(state.diagnostic, Some(me_vfx::ParticleDiagnostic2D::InvalidParameters(err)) if err.field == "trails.max_points_per_particle"));
        assert_eq!(state.stats.alive, 0);
        assert!(matches!(encode_scene_bin(&scene), Err(SceneFormatError::InvalidParticleSettings { entity: 19, name, source })
            if name == "Emitter" && source.field == "trails.max_points_per_particle"));

        let mut log = TransactionLog::default();
        let mut invalid_edit = config.clone();
        invalid_edit.duration = 0.0;
        assert!(matches!(log.apply(&mut world, replace(emitter, invalid_edit)), Err(TxError::InvalidParticleSettings { source, .. }) if source.field == "duration"));
        assert_eq!(log.undo_len(), 0);
        assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(config));

        let valid = SerializedParticleSystem2D { trails: Some(custom_trails()), ..config.clone() };
        log.apply(&mut world, replace(emitter, valid.clone())).unwrap();
        log.apply(&mut world, replace(emitter, SerializedParticleSystem2D::default())).unwrap();
        assert!(world.get::<SerializedParticleSystem2D>(emitter).unwrap().trails.is_none());
        log.undo(&mut world).unwrap();
        assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(&valid));
        log.redo(&mut world).unwrap();
        assert_eq!(world.get::<SerializedParticleSystem2D>(emitter), Some(&SerializedParticleSystem2D::default()));
    }
}

#[test]
fn particle_trails_prefab_override_apply_and_revert_roundtrip() {
    let dir = ArtifactDir::for_task(TASK, "prefab");
    let relative = "assets/Trail.prefab.ron";
    let path = dir.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let scene = decode_scene_ron(PARTICLE_RON).unwrap();
    let mut prefab = PrefabAsset { schema_version: 72, name: scene.name, entities: scene.entities };
    fs::write(&path, ron::to_string(&prefab).unwrap()).unwrap();
    let guid = AssetMeta::load_or_create(&path, relative, ImporterKind::Prefab).unwrap().guid;
    let sidecar = AssetMeta::sidecar_path(&path);
    let meta = fs::read(&sidecar).unwrap();
    let mut world = World::new();
    let entity = instantiate_linked_prefab(&mut world, &prefab, PrefabSourceRef { guid: Some(guid), path: relative.into() }, Vec3::ZERO).unwrap()[0];
    let field = PrefabParticleField::Trails;
    let key = field.key();
    let mut log = TransactionLog::default();
    let authored = SerializedParticleSystem2D { trails: Some(custom_trails()), ..world.get::<SerializedParticleSystem2D>(entity).unwrap().clone() };
    log.apply(&mut world, replace(entity, authored.clone())).unwrap();
    assert_eq!(prefab.particle_overrides(19, &authored).unwrap(), [field]);
    assert!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.contains(key));
    let mut typed = prefab.clone();
    assert!(typed.apply_particle_override(19, field, &authored).unwrap());
    assert_eq!(typed.entities[0].particle_system_2d.as_ref(), Some(&authored));

    let capture = capture_scene_document(&mut world, "Trail override");
    let record_id = scene_record_id(&world, entity).unwrap();
    for reopened in [decode_scene_ron(&ron::to_string(&capture).unwrap()).unwrap(), decode_scene_bin(&encode_scene_bin(&capture).unwrap()).unwrap()] {
        let mut reopened_world = World::new();
        let reopened_entity = try_restore_scene_snapshot(&mut reopened_world, &reopened).unwrap()[&record_id];
        assert_eq!(reopened_world.get::<SerializedParticleSystem2D>(reopened_entity), Some(&authored));
        assert!(reopened_world.get::<PrefabInstanceNode>(reopened_entity).unwrap().overridden_fields.contains(key));
    }

    let apply = preview_prefab_apply(&mut world, &dir.0, entity, PrefabApplyScope::Field(key.parse().unwrap())).unwrap();
    assert_eq!(commit_prefab_apply(&mut world, &dir.0, &apply).unwrap(), 1);
    prefab = ron::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(prefab.schema_version, SCENE_SCHEMA_VERSION);
    assert_eq!(prefab.entities[0].particle_system_2d.as_ref(), Some(&authored));
    assert_eq!(fs::read(&sidecar).unwrap(), meta);
    assert!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.is_empty());

    let value = PrefabFieldValue::new(&Option::<ParticleTrails2D>::None).unwrap();
    log.apply(&mut world, edit(SceneOp::SetPrefabField { entity_bits: entity.to_bits(), field_key: key.into(), value: Some(value) })).unwrap();
    assert!(world.get::<SerializedParticleSystem2D>(entity).unwrap().trails.is_none());
    assert!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.contains(key));
    log.apply(&mut world, edit(SceneOp::RevertPrefabField { entity_bits: entity.to_bits(), field_key: key.into() })).unwrap();
    assert_eq!(world.get::<SerializedParticleSystem2D>(entity), Some(&authored));
    assert!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.is_empty());
    log.undo(&mut world).unwrap();
    assert!(world.get::<SerializedParticleSystem2D>(entity).unwrap().trails.is_none());
    assert!(world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.contains(key));
}
