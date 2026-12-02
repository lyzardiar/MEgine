use super::*;
use crate::{PrefabSourceRef, capture_prefab_subtree, capture_scene_subtree, instantiate_linked_prefab, scene_record_id, upgrade_prefab};
use crate::transaction::{ParticleEdit, SceneOp, TransactionBatch, TransactionLog};
use me_ecs::{SceneRecordId, WorldTransform};
use me_vfx::{ParticleSubEmitterSlot2D as Slot, ParticleSubEmitterTarget2D as Target, ParticleSystem2D};

fn emitters(world: &mut World, target: Target) -> (Entity, Entity) {
    let mut source = ParticleSystem2D::default();
    source.sub_emitters.on_collision = Some(Slot { target, count: 2 });
    source.sub_emitters.on_lifetime_end = Some(Slot::new(target));
    let root = world.spawn((LocalTransform::IDENTITY, SceneRecordId(110), SceneName("Root".into()), source)).id();
    let child = world.spawn((LocalTransform::IDENTITY, SceneRecordId(220), SceneName("Target".into()), ParentEntity(root),
        ParticleSystem2D { trigger_only: true, ..Default::default() })).id();
    (root, child)
}

fn slot(world: &World, owner: Entity) -> Slot { world.get::<ParticleSystem2D>(owner).unwrap().sub_emitters.on_collision.unwrap() }

fn tx(op: SceneOp) -> TransactionBatch { TransactionBatch { label: "Sub emitter".into(), ops: vec![op] } }

#[test]
fn old_collision_archives_and_ron_default_to_no_subemitters() {
    let previous = include_bytes!("fixtures/subemitters_v33.bin");
    assert!(previous.starts_with(b"MSCENE33"));
    let v31 = binary::decode_scene_bin(include_bytes!("fixtures/particle_collision_v31.bin")).unwrap();
    let v33 = binary::decode_scene_bin(previous).unwrap();
    let settings = |scene: SceneAsset| scene.entities.into_iter().find_map(|record| record.particle_system_2d).unwrap();
    let old = settings(v33);
    assert_eq!(old, settings(v31));
    assert!(old.collision.enabled && old.sub_emitters.is_empty() && !old.trigger_only);
    let legacy: ParticleSystem2D = ron::from_str("(collision: (enabled: true, restitution: 0.75))").unwrap();
    assert!(legacy.sub_emitters.is_empty() && !legacy.trigger_only && legacy.collision.enabled);
    assert_eq!(legacy.collision.restitution, 0.75);
    let text = ron::to_string(&legacy).unwrap();
    assert!(!text.contains("sub_emitters") && !text.contains("trigger_only"));
}

#[test]
fn archive_and_play_stop_keep_authored_ids_instead_of_session_handles() {
    let mut world = World::new();
    let (root, child) = emitters(&mut world, Target::Entity(220));
    assert_ne!(child.to_bits(), 220);
    let scene = capture_scene_document(&mut world, "Sub emitters");
    let ron = ron::to_string(&scene).unwrap();
    assert!(ron.contains("Entity(220)") && ron.contains("trigger_only:true"));
    let bin = encode_scene_bin(&scene).unwrap();
    assert!(bin.starts_with(b"MSCENE34"));
    for decoded in [decode_scene_ron(&ron).unwrap(), binary::decode_scene_bin(&bin).unwrap()] {
        assert_eq!(decoded, scene);
        let mut reopened = World::new();
        let ids = try_restore_scene_snapshot(&mut reopened, &decoded).unwrap();
        assert_eq!(slot(&reopened, ids[&110]).target, Target::Entity(220));
        assert!(reopened.get::<ParticleSystem2D>(ids[&220]).unwrap().trigger_only);
    }
    let play = capture_scene_snapshot(&mut world, "Play");
    world.entity_mut(child).remove::<ParticleSystem2D>();
    let ids = try_restore_scene_snapshot(&mut world, &play).unwrap();
    assert_eq!(scene_record_id(&world, ids[&child.to_bits()]), Some(220));
    assert!(world.get::<ParticleSystem2D>(ids[&child.to_bits()]).unwrap().trigger_only);
    assert_eq!(slot(&world, ids[&root.to_bits()]).target, Target::Entity(220));
}

#[test]
fn clipboard_and_prefab_instances_use_their_own_targets() {
    let mut world = World::new();
    let (root, _) = emitters(&mut world, Target::Missing(220));
    let captured = capture_prefab_subtree(&mut world, root).unwrap().prefab;
    let prefab = upgrade_prefab(ron::from_str(&ron::to_string(&captured).unwrap()).unwrap()).unwrap();
    let source = PrefabSourceRef { path: "assets/Particles.mprefab.ron".into(), ..Default::default() };
    let left = instantiate_linked_prefab(&mut world, &prefab, source.clone(), Vec3::ZERO).unwrap();
    let right = instantiate_linked_prefab(&mut world, &prefab, source, Vec3::ZERO).unwrap();
    let left_id = scene_record_id(&world, left[1]).unwrap();
    let right_id = scene_record_id(&world, right[1]).unwrap();
    assert_ne!(left_id, right_id);
    assert_eq!(slot(&world, left[0]).target, Target::Missing(left_id));
    assert_eq!(slot(&world, right[0]).target, Target::Missing(right_id));
    let plain = instantiate_prefab_with_map(&mut world, &prefab, Vec3::ZERO, &[]);
    assert_eq!(slot(&world, plain[&110]).target.record_id(), scene_record_id(&world, plain[&220]).unwrap());

    let subtree = capture_scene_subtree(&mut world, root).unwrap();
    let mut log = TransactionLog::default();
    let (_, copy) = log.apply(&mut world, tx(SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] })).unwrap();
    let copy_id = scene_record_id(&world, copy[1]).unwrap();
    let copy_root = scene_record_id(&world, copy[0]).unwrap();
    assert_ne!(copy_id, 220);
    assert_eq!(slot(&world, copy[0]).target, Target::Missing(copy_id));
    log.undo(&mut world).unwrap();
    assert!(world.get_entity(copy[0]).is_err());
    log.redo(&mut world).unwrap();
    let mut ids = world.query::<(Entity, &SceneRecordId)>();
    let restored = ids.iter(&world).find(|(_, id)| id.0 == copy_root).unwrap().0;
    assert_eq!(slot(&world, restored).target, Target::Missing(copy_id));
}

#[test]
fn cross_boundary_rejection_and_same_identity_recovery() {
    let mut world = World::new();
    let (root, child) = emitters(&mut world, Target::Entity(220));
    world.entity_mut(child).remove::<ParentEntity>();
    assert!(matches!(capture_prefab_subtree(&mut world, root), Err(SceneFormatError::InvalidPrefab(_))));
    let subtree = capture_scene_subtree(&mut world, root).unwrap();
    let mut other = World::new();
    other.spawn((LocalTransform::IDENTITY, SceneRecordId(220), ParticleSystem2D { trigger_only: true, ..Default::default() }));
    let mut log = TransactionLog::default();
    assert!(log.apply(&mut other, tx(SceneOp::PasteSubtree { subtree: Box::new(subtree), parent: None, root_offset: [0.0; 3] })).is_err());
    log.apply(&mut world, tx(SceneOp::Despawn { entity_bits: child.to_bits() })).unwrap();
    let namesake = world.spawn((LocalTransform::IDENTITY, SceneRecordId(221), SceneName("Target".into()),
        ParticleSystem2D { trigger_only: true, ..Default::default() })).id();
    let broken = capture_scene_document(&mut world, "Broken link");
    assert_eq!(broken.entities.iter().find(|e| e.stable_id == 110).unwrap().particle_system_2d.as_ref().unwrap().sub_emitters.on_collision.unwrap().target, Target::Entity(220));
    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    assert_ne!(restored[0], namesake);
    assert_eq!(scene_record_id(&world, restored[0]), Some(220));
    assert_eq!(slot(&world, root).target, Target::Entity(220));

    let mut after = world.get::<ParticleSystem2D>(root).unwrap().clone();
    after.sub_emitters.on_collision = Some(Slot::new(Target::Entity(110)));
    let replace = |after| tx(SceneOp::EditParticle2D { entity_bits: root.to_bits(), edit: ParticleEdit::Replace(Box::new(after)) });
    let invalid = replace(after.clone());
    assert!(!log.dry_run(&world, &invalid).valid);
    assert!(matches!(log.apply(&mut world, invalid),
        Err(crate::transaction::TxError::InvalidSubEmitterReference { reason: "SubEmitterSelfReference", .. })));
    assert_eq!(slot(&world, root).count, 2);

    let mut trigger_only = world.get::<ParticleSystem2D>(root).unwrap().clone();
    trigger_only.trigger_only = true;
    let invalid = replace(trigger_only.clone());
    assert!(!log.dry_run(&world, &invalid).valid);
    assert!(matches!(log.apply(&mut world, invalid),
        Err(crate::transaction::TxError::InvalidSubEmitterReference { reason: "SubEmitterTargetIneligible", .. })));
    trigger_only.sub_emitters = Default::default();
    assert!(log.dry_run(&world, &replace(trigger_only)).valid);

    after.sub_emitters.on_collision = Some(Slot { target: Target::Entity(221), count: 4 });
    let valid = replace(after);
    assert!(log.dry_run(&world, &valid).valid);
    let before = log.undo_len();
    log.apply(&mut world, valid).unwrap();
    assert_eq!(log.undo_len(), before + 1);
    log.undo(&mut world).unwrap();
    assert_eq!(slot(&world, root), Slot { target: Target::Entity(220), count: 2 });
    log.redo(&mut world).unwrap();
    assert_eq!(slot(&world, root), Slot { target: Target::Entity(221), count: 4 });

    let unrelated = world.spawn((LocalTransform::IDENTITY, SceneName("Target".into()))).id();
    let old_id = unrelated.to_bits();
    world.get_mut::<ParticleSystem2D>(root).unwrap().sub_emitters.on_lifetime_end = Some(Slot::new(Target::Missing(old_id)));
    let saved = capture_scene_document(&mut world, "Reserved missing identity");
    assert_ne!(scene_record_id(&world, unrelated), Some(old_id));
    let parent = saved.entities.iter().find(|row| row.stable_id == 110).unwrap().particle_system_2d.as_ref().unwrap();
    assert_eq!(parent.sub_emitters.on_lifetime_end.unwrap().target, Target::Missing(old_id));
}

#[test]
fn prefab_variant_dormant_particle_reference_must_stay_inside_the_template() {
    use crate::prefab_variant::{PREFAB_VARIANT_SCHEMA_VERSION, PrefabVariantDocument};

    let mut world = World::new();
    let (root, _) = emitters(&mut world, Target::Entity(220));
    let mut base = capture_prefab_subtree(&mut world, root).unwrap().prefab;
    base.entities.iter_mut().find(|record| record.stable_id == 110).unwrap().particle_system_2d = None;
    let variant = |target| PrefabVariantDocument::from_ron(&format!(r#"(
        schema_version: {PREFAB_VARIANT_SCHEMA_VERSION}, name: "Sub emitters", base: (path: "assets/Base.prefab.ron"), patches: [
            (source_entity_id: 110, fields: [(key: "particle_system_2d.sub_emitters.on_collision", op: Set(Some((target: Entity({target})))))]),
        ],)"#)).unwrap();
    assert!(variant(220).materialize(&base).unwrap().dormant_keys.contains_key(&110));
    assert!(variant(221).materialize(&base).unwrap_err().to_string().contains("reference to 221 is outside the base Prefab"));
}

#[test]
fn fixed_step_uses_restored_identity_and_never_the_namesake() {
    use crate::particle_subemitter_evidence::Report;
    use bevy_ecs::system::RunSystemOnce;
    use me_vfx::{ParticleBurst, ParticleRuntime2D, ParticleSubEmitterRejection2D as Rejection};

    let mut world = World::new();
    world.init_resource::<me_app::Time>();
    let dt = world.resource::<me_app::Time>().fixed_step_seconds();
    let (root, child) = emitters(&mut world, Target::Missing(220));
    let namesake = world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneRecordId(221), SceneName("Target".into()),
        ParticleSystem2D { trigger_only: true, ..Default::default() })).id();
    world.entity_mut(root).insert(WorldTransform::IDENTITY);
    world.entity_mut(child).insert(WorldTransform::IDENTITY);
    {
        let mut source = world.get_mut::<ParticleSystem2D>(root).unwrap();
        source.looping = false;
        source.rate_per_second = 0.0;
        source.lifetime = [dt; 2];
        source.bursts = [0.0, 2.0 * dt].map(|time_seconds| ParticleBurst { time_seconds, count: 1 }).to_vec();
    }
    me_vfx::initialize_particle_simulation_2d(&mut world).unwrap();
    let mut report = Report::begin(&mut world, Default::default()).unwrap();
    report.sample(&world, 0).unwrap();
    let step = |world: &mut World| world.run_system_once(me_vfx::particle_fixed_update_2d).unwrap();

    step(&mut world);
    report.sample(&world, 1).unwrap();
    let mut log = TransactionLog::default();
    log.apply(&mut world, tx(SceneOp::Despawn { entity_bits: child.to_bits() })).unwrap();
    step(&mut world);
    report.sample(&world, 2).unwrap();
    let sim = world.resource::<ParticleRuntime2D>().simulation();
    assert!(sim.sub_emitter_births().is_empty());
    assert_eq!(sim.sub_emitter_requests()[0].rejected, Some(Rejection::SubEmitterTargetMissing));
    assert_eq!(sim.stats(namesake.to_bits()).unwrap().alive, 0);

    let (_, restored) = log.undo_with_restored(&mut world).unwrap();
    assert_ne!(restored[0], child);
    assert_eq!(scene_record_id(&world, restored[0]), Some(220));
    step(&mut world);
    report.sample(&world, 3).unwrap();
    assert!(world.resource::<ParticleRuntime2D>().simulation().sub_emitter_births().is_empty());
    step(&mut world);
    report.sample(&world, 4).unwrap();
    let sim = world.resource::<ParticleRuntime2D>().simulation();
    assert_eq!(sim.sub_emitter_births().len(), 1);
    assert_eq!(sim.sub_emitter_births()[0].target_id, 220);
    assert_eq!(sim.stats(restored[0].to_bits()).unwrap().alive, 1);
    assert_eq!(sim.stats(namesake.to_bits()).unwrap().alive, 0);
    let json = serde_json::to_value(report).unwrap();
    let frames = json["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 5);
    assert_eq!(frames[2]["subemitters"]["requests"][0]["rejected"], "SubEmitterTargetMissing");
    let birth = &frames[4]["subemitters"]["births"][0];
    assert_eq!(birth["target_id"], 220);
    assert_eq!(birth["age_ticks"], 0);
    let target = frames[4]["emitters"].as_array().unwrap().iter().find(|row| row["id"] == 220).unwrap();
    assert_eq!(target["quads"][0]["center"], birth["world_xyz"]);
}
