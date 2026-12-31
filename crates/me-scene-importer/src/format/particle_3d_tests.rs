use super::*;
use crate::transaction::{SceneOp, TransactionBatch, TransactionLog};
use me_base::AssetGuid;
use me_ecs::SceneRecordId;
use me_render::{CameraFollow2D, RuntimeEntityBinding, SceneEntityBinding};
use me_vfx::{ParticleBlendMode, ParticleBurst, ParticleColorKey, ParticleSeed, ParticleShape3D, ParticleSimulationSpace, ParticleSizeKey, ParticleSubEmitterSlot2D, ParticleSubEmitterTarget2D};
use std::path::Path;

#[test]
fn legacy_ron_and_mscene51_preserve_2d_author_data_references_and_hierarchy() {
    // Both files were saved by the unmodified MSCENE51 writer at 556c58d.
    let text = include_str!("../../../me-scene/src/format/fixtures/particles_3d_legacy_v51.ron");
    let bytes = include_bytes!("../../../me-scene/src/format/fixtures/particles_3d_legacy_v51.bin");
    assert!(!text.contains("particle_system_3d"));
    assert_eq!(&bytes[..8], b"MSCENE51");
    let scene = decode_scene_ron(text).unwrap();
    assert_eq!(binary::decode_scene_bin(bytes).unwrap(), scene);
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    assert!(scene.entities.iter().all(|row| row.particle_system_3d.is_none()));
    assert_eq!(scene.entities.iter().map(|row| (row.stable_id, row.parent_id, row.sibling_index)).collect::<Vec<_>>(),
        [(40, None, 2), (82, Some(40), 3), (75, Some(40), 9)]);
    let [emitter, camera, child] = scene.entities.as_slice() else { panic!("expected three legacy records"); };
    let mut particle = SerializedParticleSystem2D {
        duration: 2.5,
        looping: false,
        rate_per_second: 23.0,
        seed: ParticleSeed::Fixed(19),
        bursts: vec![ParticleBurst { time_seconds: 0.5, count: 3 }],
        lifetime: [0.5, 2.0],
        sprite_path: "sprites/sparks.png".into(),
        sprite_slice_id: 7,
        sorting_layer: "Effects".into(),
        order_in_layer: -2,
        ..Default::default()
    };
    particle.sub_emitters.on_collision = Some(ParticleSubEmitterSlot2D { target: ParticleSubEmitterTarget2D::Entity(75), count: 2 });
    particle.sub_emitters.on_lifetime_end = Some(ParticleSubEmitterSlot2D { target: ParticleSubEmitterTarget2D::Missing(999), count: 1 });
    let child_particle = SerializedParticleSystem2D { trigger_only: true, play_on_awake: false, ..Default::default() };
    assert_eq!(emitter.particle_system_2d.as_ref(), Some(&particle));
    assert_eq!(emitter.grid_2d, Some(SerializedGrid2D { layout: SerializedGridLayout2D::Isometric, cell_size: [2.0, 1.0] }));
    assert_eq!(camera.camera_follow_2d.as_ref().unwrap().target, SceneEntityBinding::Entity(75));
    assert_eq!(child.particle_system_2d.as_ref(), Some(&child_particle));

    let mut world = World::new();
    let ids = try_restore_scene_snapshot(&mut world, &scene).unwrap();
    assert!(ids.values().all(|&entity| world.get::<SerializedParticleSystem3D>(entity).is_none()));
    assert_eq!(world.get::<SerializedParticleSystem2D>(ids[&40]), Some(&particle));
    assert_eq!(world.get::<SerializedParticleSystem2D>(ids[&75]), Some(&child_particle));
    assert_eq!(world.get::<CameraFollow2D>(ids[&82]).unwrap().target, RuntimeEntityBinding::Entity { entity: ids[&75], stable_id: 75 });
    for row in &scene.entities {
        let entity = ids[&row.stable_id];
        assert_eq!(world.get::<ParentEntity>(entity).map(|parent| parent.0), row.parent_id.map(|id| ids[&id]));
        assert_eq!(world.get::<SiblingIndex>(entity).map(|index| index.0), Some(row.sibling_index));
    }
}

fn author_settings() -> SerializedParticleSystem3D {
    SerializedParticleSystem3D {
        enabled: false,
        play_on_awake: false,
        looping: false,
        duration: 2.5,
        seed: 0,
        rate_per_second: 31.0,
        bursts: vec![ParticleBurst { time_seconds: 0.0, count: 2 }, ParticleBurst { time_seconds: 0.5, count: 4 }],
        direction: [0.0, 0.6, 0.8],
        start_speed: [1.25, 2.5],
        lifetime: [0.5, 3.5],
        start_size: [0.125, 0.75],
        color_gradient: vec![ParticleColorKey { t: 0.0, value: [1.0, 0.5, 0.0, 1.0] },
            ParticleColorKey { t: 0.5, value: [0.0, 0.5, 1.0, 0.5] }, ParticleColorKey { t: 1.0, value: [0.0; 4] }],
        size_curve: vec![ParticleSizeKey { t: 0.0, value: 0.5 }, ParticleSizeKey { t: 0.75, value: 2.0 }, ParticleSizeKey { t: 1.0, value: 0.0 }],
        sprite_guid: Some(AssetGuid::from_bytes([23; 16])),
        sprite_path: "assets/Particles/Sheet.png".into(),
        sprite_slice_id: 23,
        blend_mode: ParticleBlendMode::Additive,
        max_particles: 47,
        shape: ParticleShape3D::Box { half_extents: [0.25, 0.5, 0.75] },
        spread_degrees: 25.0,
        simulation_space: ParticleSimulationSpace::Local,
        gravity: [0.0, -3.0, 1.0],
        simulation_backend: me_vfx::ParticleSimulationBackend3D::Cpu,
    }
}

fn author_world(particle: &SerializedParticleSystem3D) -> (World, Entity) {
    let mut world = World::new();
    let emitter = world.spawn((LocalTransform::IDENTITY, SceneName("3D emitter".into()), SceneRecordId(19),
        particle.clone(), SerializedParticleSystem2D::default())).id();
    (world, emitter)
}

#[test]
fn ron_and_binary_round_trip_all_3d_author_fields_and_texture() {
    let authored = author_settings();
    let (mut world, _) = author_world(&authored);
    let scene = capture_scene_document(&mut world, "3D particles");
    assert_eq!(scene.entities[0].particle_system_3d.as_ref(), Some(&authored));
    assert!(scene.entities[0].particle_system_2d.is_some());
    let ron = prepare_scene_ron_save(Path::new("unused.mscene.ron"), &scene).unwrap().unwrap();
    let bytes = encode_scene_bin(&scene).unwrap();
    assert!(bytes.starts_with(SCENE_BIN_MAGIC));
    for decoded in [decode_scene_ron(&ron).unwrap(), binary::decode_scene_bin(&bytes).unwrap()] {
        assert_eq!(decoded, scene);
        let mut reopened = World::new();
        let emitter = try_restore_scene_snapshot(&mut reopened, &decoded).unwrap()[&19];
        assert_eq!(reopened.get::<SerializedParticleSystem3D>(emitter), Some(&authored));
        assert_eq!(reopened.get::<SerializedParticleSystem2D>(emitter), Some(&SerializedParticleSystem2D::default()));
    }
}

#[test]
fn scene_snapshot_and_delete_undo_restore_the_3d_component() {
    let authored = author_settings();
    let (mut world, emitter) = author_world(&authored);
    let snapshot_key = emitter.to_bits();
    let snapshot = capture_scene_snapshot(&mut world, "Play");
    world.entity_mut(emitter).remove::<SerializedParticleSystem3D>();
    let restored = try_restore_scene_snapshot(&mut world, &snapshot).unwrap()[&snapshot_key];
    assert_eq!(world.get::<SceneRecordId>(restored).map(|id| id.0), Some(snapshot_key));
    assert_eq!(world.get::<SerializedParticleSystem3D>(restored), Some(&authored));

    let mut log = TransactionLog::default();
    log.apply(&mut world, TransactionBatch { label: "Delete emitter".into(), ops: vec![SceneOp::Despawn { entity_bits: restored.to_bits() }] }).unwrap();
    let (_, entities) = log.undo_with_restored(&mut world).unwrap();
    assert_eq!(entities.len(), 1);
    assert_eq!(world.get::<SerializedParticleSystem3D>(entities[0]), Some(&authored));
    assert_eq!(world.get::<SceneRecordId>(entities[0]).map(|id| id.0), Some(snapshot_key));
}

#[test]
fn invalid_3d_settings_report_entity_and_field_and_remain_repairable() {
    let mut authored = author_settings();
    authored.size_curve[1].value = 5.0;
    let (mut world, _) = author_world(&authored);
    let scene = capture_scene_document(&mut world, "Invalid 3D particles");
    let path = Path::new("unused.mscene.ron");
    for error in [prepare_scene_ron_save(path, &scene).unwrap_err(), encode_scene_bin(&scene).unwrap_err()] {
        assert!(matches!(error, SceneFormatError::InvalidParticle3DSettings { entity: 19, name, source }
            if name == "3D emitter" && source.field == "size_curve[1].value"));
    }
    let raw = ron::to_string(&scene).unwrap();
    let decoded = decode_scene_ron(&raw).unwrap();
    let restored = try_restore_scene_snapshot(&mut world, &decoded).unwrap()[&19];
    assert_eq!(world.get::<SerializedParticleSystem3D>(restored), Some(&authored));
}

#[test]
fn a_running_particle_session_does_not_change_saved_or_snapshot_data() {
    use bevy_ecs::system::RunSystemOnce;
    use me_ecs::WorldTransform;
    use me_vfx::{ParticleRuntime3D, initialize_particle_simulation_3d, particle_fixed_update_3d};

    let authored = SerializedParticleSystem3D { enabled: true, play_on_awake: true, ..author_settings() };
    let (mut world, emitter) = author_world(&authored);
    world.init_resource::<me_app::Time>();
    world.entity_mut(emitter).insert(WorldTransform::IDENTITY);
    let before = capture_scene_snapshot(&mut world, "Play");
    let before_save = capture_scene_document(&mut world, "Scene");

    initialize_particle_simulation_3d(&mut world).unwrap();
    world.run_system_once(particle_fixed_update_3d).unwrap();
    let running = world.resource::<ParticleRuntime3D>().simulation().emitter(emitter.to_bits()).unwrap();
    assert_eq!((running.fixed_step, running.stats.alive), (1, 2));

    assert_eq!(capture_scene_snapshot(&mut world, "Play"), before);
    let after_save = capture_scene_document(&mut world, "Scene");
    assert_eq!(encode_scene_bin(&after_save).unwrap(), encode_scene_bin(&before_save).unwrap());
    let path = Path::new("unused.mscene.ron");
    assert_eq!(prepare_scene_ron_save(path, &after_save).unwrap(), prepare_scene_ron_save(path, &before_save).unwrap());
    let restored = try_restore_scene_snapshot(&mut world, &before).unwrap()[&emitter.to_bits()];
    assert_eq!(world.get::<SerializedParticleSystem3D>(restored), Some(&authored));
    assert!(!world.contains_resource::<ParticleRuntime3D>());
}

#[test]
fn particle_3d_legacy_ron_defaults_omitted_emitter_fields() {
    let legacy = r#"(
        schema_version: 94,
        name: "Legacy emitter",
        entities: [(
            stable_id: 19, name: "Emitter", tag: "", parent_id: None,
            translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
            particle_system_3d: Some((duration: 2.5, seed: 317, direction: (0.0, 0.6, 0.8), max_particles: 95)),
        )],
    )"#;
    let scene = decode_scene_ron(legacy).unwrap();
    assert_eq!(scene.schema_version, SCENE_SCHEMA_VERSION);
    let particle = scene.entities[0].particle_system_3d.as_ref().unwrap();
    assert_eq!((particle.duration, particle.seed, particle.direction, particle.max_particles), (2.5, 317, [0.0, 0.6, 0.8], 95));
    assert_eq!(
        (&particle.shape, particle.spread_degrees, particle.simulation_space, particle.gravity),
        (&ParticleShape3D::Point, 0.0, ParticleSimulationSpace::World, [0.0; 3]),
    );
}

#[test]
fn particle_3d_prefab_tracks_and_reverts_each_emitter_field() {
    use crate::prefab_diff::{PrefabDifferenceKind, copy_prefab_field, diff_prefab_instance, track_prefab_edits};

    let (mut world, _) = author_world(&author_settings());
    let source = capture_scene_document(&mut world, "Source").entities.remove(0);
    let mut before = source.clone();
    before.prefab_link = Some(crate::SerializedPrefabLink {
        source: Default::default(), instance_root_id: 19, source_entity_id: 19, overridden_fields: Default::default(),
    });
    let mut after = before.clone();
    let particle = after.particle_system_3d.as_mut().unwrap();
    particle.shape = ParticleShape3D::Sphere { radius: 2.0 };
    particle.spread_degrees = 75.0;
    particle.simulation_space = ParticleSimulationSpace::World;
    particle.gravity = [1.0, -5.0, 2.0];

    let refs = [(19, 19)].into_iter().collect();
    let differences = diff_prefab_instance(&after, Some(&source), &refs).unwrap();
    let changed = track_prefab_edits(&before, &after, Some(&source), &refs).unwrap();
    let expected = ["shape", "spread_degrees", "simulation_space", "gravity"].map(|field| format!("particle_system_3d.{field}"));
    assert!(changed.has_effective_change);
    assert_eq!(changed.overridden_fields, expected.into_iter().collect());
    assert_eq!(differences.len(), 4);
    let field = "particle_system_3d.shape".parse().unwrap();
    for difference in differences {
        assert_eq!(difference.kind, PrefabDifferenceKind::Field);
        let mut instance = after.clone();
        copy_prefab_field(&mut instance, &source, &refs, &difference.field).unwrap();
        assert_eq!(diff_prefab_instance(&instance, Some(&source), &refs).unwrap().len(), 3);
        if difference.field == field {
            let reverted = instance.particle_system_3d.as_ref().unwrap();
            assert_eq!(reverted.shape, author_settings().shape);
            assert_eq!((reverted.spread_degrees, reverted.simulation_space, reverted.gravity), (75.0, ParticleSimulationSpace::World, [1.0, -5.0, 2.0]));
        }
    }
}
