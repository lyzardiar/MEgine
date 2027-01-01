use super::*;

#[test]
fn prb_09_older_archives_and_missing_ron_replay_disabled() {
    use me_base::Mat4;
    use me_vfx::{EmitterInput2D, ParticleEmitResult2D, ParticleRingBuffer2D, ParticleSimulation2D};

    let old_ron = decode_scene_ron(PARTICLE_RON).unwrap();
    let old_prefab: PrefabAsset = ron::from_str(PARTICLE_RON).unwrap();
    let particle = |scene: SceneAsset| scene.entities.into_iter().find_map(|row| row.particle_system_2d).unwrap();
    let legacy = particle(old_ron);
    let old_latest = include_bytes!("../../../../me-scene/tests/fixtures/particle-ring-buffer-v69.bin");
    assert!(old_latest.starts_with(b"MSCENE69"));
    let old_latest = decode_scene_bin(old_latest).unwrap();
    let noise_ron = include_str!("../../../../../assets/particles-2d-noise/assets/scenes/Noise.mscene.ron");
    assert_eq!(old_latest, decode_scene_ron(noise_ron).unwrap());
    let v69 = particle(old_latest);
    let v17 = particle(decode_scene_bin(include_bytes!("../../../../me-scene/tests/fixtures/particle-v17.bin")).unwrap());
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
    let old = decode_scene_bin(include_bytes!("../../../../me-scene/tests/fixtures/particle-ring-buffer-v69.bin")).unwrap();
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
