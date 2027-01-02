//! Round-trip, snapshot, transaction, AI/BT/Perception, Cloth/SoftBody, Vehicle,
//! and SceneScriptHost tests for Wave 12 (v113 · `MSCEN113`).

use crate::format::{
    SCENE_BIN_MAGIC, SCENE_SCHEMA_VERSION, capture_scene_document, decode_scene_bin,
    encode_scene_bin, restore_scene_snapshot,
};
use crate::{
    AiNoiseQueue3D, AiPerception3D, AiPerceptionRuntime3D, AiStimulusSource3D,
    BehaviorTreeAgent3D, BehaviorTreeRuntime3D, ClothSoftBodyPreviewSync3D, PlayWorldSnapshot,
    SceneOp, ScenePlugin, SceneScriptHost, TransactionBatch, TransactionLog,
    sync_cloth_softbody_preview,
};
use me_ai::{AiSenseConfig, BehaviorTreeAsset, BlackboardEntry, BlackboardValue, NoiseEvent};
use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, World, WorldTransform};
use me_physics::{
    BodyKind, Cloth3D, ClothPinMode, ClothRuntime3D, Collider3D, ColliderShape3D,
    PhysicsPlugin, RigidBody3D, SoftBody3D, SoftBodyRuntime3D, SoftBodyShape, Vehicle3D,
    VehicleRuntime3D,
};
use me_render::DynamicMesh3D;
use me_script::{ScriptBlackboardValue, ScriptHostAdapter, ScriptRuntimeComponent, ScriptVehicleInput};

fn sample_bt() -> BehaviorTreeAgent3D {
    BehaviorTreeAgent3D {
        enabled: true,
        tick_interval_secs: 0.0,
        asset_guid: None,
        asset_path: String::new(),
        inline_tree: Some(BehaviorTreeAsset::patrol_and_chase_preset()),
        blackboard_overrides: vec![BlackboardEntry {
            key: "alert_level".into(),
            value: BlackboardValue::Int(2),
        }],
    }
}

fn sample_perception() -> AiPerception3D {
    AiPerception3D {
        enabled: true,
        config: AiSenseConfig {
            vision_range: 25.0,
            vision_half_angle_deg: 60.0,
            require_line_of_sight: false,
            vision_gain_rate: 10.0,
            hearing_range: 20.0,
            detect_teams_mask: 1,
            ..Default::default()
        },
        los_layer_mask: u32::MAX,
    }
}

fn sample_stimulus() -> AiStimulusSource3D {
    AiStimulusSource3D {
        enabled: true,
        team_id: 0,
        visible: true,
        visibility_multiplier: 1.0,
        noise_radius: 0.0,
        noise_loudness: 0.0,
        target_offset: [0.0, 1.0, 0.0],
    }
}

fn sample_vehicle() -> Vehicle3D {
    Vehicle3D {
        enabled: true,
        throttle: 0.5,
        steer: -0.1,
        ..Default::default()
    }
}

fn sample_cloth() -> Cloth3D {
    Cloth3D {
        enabled: true,
        width: 2.0,
        height: 1.5,
        columns: 6,
        rows: 5,
        pin_mode: ClothPinMode::TopCorners,
        wind_velocity: [3.0, 0.0, 1.0],
        ground_plane_y: Some(0.0),
        ..Default::default()
    }
}

fn sample_soft_body() -> SoftBody3D {
    SoftBody3D {
        enabled: true,
        shape: SoftBodyShape::Box {
            half_extents: [0.5, 0.5, 0.5],
            subdivisions: [1, 1, 1],
        },
        total_mass: 3.0,
        ground_plane_y: Some(0.0),
        ..Default::default()
    }
}

#[test]
fn v113_binary_and_ron_round_trip_all_wave12_components() {
    let mut world = World::new();
    let bt = sample_bt();
    let perc = sample_perception();
    let stim = sample_stimulus();
    let vehicle = sample_vehicle();
    let cloth = sample_cloth();
    let soft = sample_soft_body();

    world.spawn((
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
        bt.clone(),
        perc.clone(),
        stim.clone(),
        vehicle.clone(),
        cloth.clone(),
        soft.clone(),
    ));

    let doc = capture_scene_document(&mut world, "v113-roundtrip");
    assert_eq!(doc.schema_version, SCENE_SCHEMA_VERSION);
    let rec = &doc.entities[0];
    assert_eq!(rec.behavior_tree_3d.as_ref(), Some(&bt));
    assert_eq!(rec.ai_perception_3d.as_ref(), Some(&perc));
    assert_eq!(rec.ai_stimulus_3d.as_ref(), Some(&stim));
    assert_eq!(rec.vehicle_3d.as_ref(), Some(&vehicle));
    assert_eq!(rec.cloth_3d.as_ref(), Some(&cloth));
    assert_eq!(rec.soft_body_3d.as_ref(), Some(&soft));

    let bin = encode_scene_bin(&doc).expect("encode v113 bin");
    assert!(bin.starts_with(SCENE_BIN_MAGIC));
    assert!(bin.starts_with(SCENE_BIN_MAGIC));
    let decoded_bin = decode_scene_bin(&bin).expect("decode v113 bin");
    let dec_rec = &decoded_bin.entities[0];
    assert_eq!(dec_rec.behavior_tree_3d.as_ref(), Some(&bt));
    assert_eq!(dec_rec.ai_perception_3d.as_ref(), Some(&perc));
    assert_eq!(dec_rec.ai_stimulus_3d.as_ref(), Some(&stim));
    assert_eq!(dec_rec.vehicle_3d.as_ref(), Some(&vehicle));
    assert_eq!(dec_rec.cloth_3d.as_ref(), Some(&cloth));
    assert_eq!(dec_rec.soft_body_3d.as_ref(), Some(&soft));

    #[cfg(feature = "ron-format")]
    {
        let ron_text =
            ron::ser::to_string_pretty(&doc, ron::ser::PrettyConfig::default()).expect("encode ron");
        assert!(ron_text.contains("behavior_tree_3d"));
        assert!(ron_text.contains("ai_perception_3d"));
        assert!(ron_text.contains("ai_stimulus_3d"));
        assert!(ron_text.contains("vehicle_3d"));
        assert!(ron_text.contains("cloth_3d"));
        assert!(ron_text.contains("soft_body_3d"));
        let decoded_ron = crate::format::decode_scene_ron(&ron_text).expect("decode ron");
        let rr = &decoded_ron.entities[0];
        assert_eq!(rr.behavior_tree_3d.as_ref(), Some(&bt));
        assert_eq!(rr.ai_perception_3d.as_ref(), Some(&perc));
        assert_eq!(rr.ai_stimulus_3d.as_ref(), Some(&stim));
        assert_eq!(rr.vehicle_3d.as_ref(), Some(&vehicle));
        assert_eq!(rr.cloth_3d.as_ref(), Some(&cloth));
        assert_eq!(rr.soft_body_3d.as_ref(), Some(&soft));
    }

    let mut restored = World::new();
    restore_scene_snapshot(&mut restored, &decoded_bin);
    assert_eq!(restored.query::<&BehaviorTreeAgent3D>().iter(&restored).next(), Some(&bt));
    assert_eq!(restored.query::<&AiPerception3D>().iter(&restored).next(), Some(&perc));
    assert_eq!(restored.query::<&AiStimulusSource3D>().iter(&restored).next(), Some(&stim));
    assert_eq!(restored.query::<&Vehicle3D>().iter(&restored).next(), Some(&vehicle));
    assert_eq!(restored.query::<&Cloth3D>().iter(&restored).next(), Some(&cloth));
    assert_eq!(restored.query::<&SoftBody3D>().iter(&restored).next(), Some(&soft));
}

#[test]
fn v113_transactions_apply_undo_redo_and_reject_invalid_values() {
    let mut world = World::new();
    let mut log = TransactionLog::default();
    let e = world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            BehaviorTreeRuntime3D::default(),
            AiPerceptionRuntime3D::default(),
            VehicleRuntime3D::default(),
            ClothRuntime3D::default(),
            ClothSoftBodyPreviewSync3D::default(),
            DynamicMesh3D::default(),
        ))
        .id();
    let bt = sample_bt();
    let perc = sample_perception();
    let stim = sample_stimulus();
    let vehicle = sample_vehicle();
    let cloth = sample_cloth();
    let soft = sample_soft_body();

    log.apply(
        &mut world,
        TransactionBatch {
            label: "Set Wave 12 components".into(),
            ops: vec![
                SceneOp::SetBehaviorTreeAgent3D { entity_bits: e.to_bits(), value: Some(Box::new(bt.clone())) },
                SceneOp::SetAiPerception3D { entity_bits: e.to_bits(), value: Some(Box::new(perc.clone())) },
                SceneOp::SetAiStimulusSource3D { entity_bits: e.to_bits(), value: Some(Box::new(stim.clone())) },
                SceneOp::SetVehicle3D { entity_bits: e.to_bits(), value: Some(Box::new(vehicle.clone())) },
                SceneOp::SetCloth3D { entity_bits: e.to_bits(), value: Some(Box::new(cloth.clone())) },
                SceneOp::SetSoftBody3D { entity_bits: e.to_bits(), value: Some(Box::new(soft.clone())) },
            ],
        },
    )
    .expect("apply Wave 12 tx");

    assert_eq!(world.get::<BehaviorTreeAgent3D>(e), Some(&bt));
    assert_eq!(world.get::<AiPerception3D>(e), Some(&perc));
    assert_eq!(world.get::<AiStimulusSource3D>(e), Some(&stim));
    assert_eq!(world.get::<Vehicle3D>(e), Some(&vehicle));
    assert_eq!(world.get::<Cloth3D>(e), Some(&cloth));
    assert_eq!(world.get::<SoftBody3D>(e), Some(&soft));
    assert!(world.get::<BehaviorTreeRuntime3D>(e).is_none());
    assert!(world.get::<AiPerceptionRuntime3D>(e).is_none());
    assert!(world.get::<VehicleRuntime3D>(e).is_none());
    assert!(world.get::<ClothRuntime3D>(e).is_none());
    assert!(world.get::<ClothSoftBodyPreviewSync3D>(e).is_none());
    assert!(world.get::<DynamicMesh3D>(e).is_none());

    log.undo(&mut world).expect("undo");
    assert!(world.get::<BehaviorTreeAgent3D>(e).is_none());
    assert!(world.get::<AiPerception3D>(e).is_none());
    assert!(world.get::<AiStimulusSource3D>(e).is_none());
    assert!(world.get::<Vehicle3D>(e).is_none());
    assert!(world.get::<Cloth3D>(e).is_none());
    assert!(world.get::<SoftBody3D>(e).is_none());

    log.redo(&mut world).expect("redo");
    assert_eq!(world.get::<Cloth3D>(e), Some(&cloth));
    assert_eq!(world.get::<SoftBody3D>(e), Some(&soft));

    let mut bad_cloth = cloth.clone();
    bad_cloth.columns = 1;
    assert!(
        log.apply(
            &mut world,
            TransactionBatch {
                label: "Bad cloth".into(),
                ops: vec![SceneOp::SetCloth3D {
                    entity_bits: e.to_bits(),
                    value: Some(Box::new(bad_cloth)),
                }],
            },
        )
        .is_err()
    );
    let mut bad_bt = bt.clone();
    bad_bt.tick_interval_secs = -1.0;
    assert!(
        log.apply(
            &mut world,
            TransactionBatch {
                label: "Bad bt".into(),
                ops: vec![SceneOp::SetBehaviorTreeAgent3D {
                    entity_bits: e.to_bits(),
                    value: Some(Box::new(bad_bt)),
                }],
            },
        )
        .is_err()
    );
}

#[test]
fn v113_play_snapshot_strips_transient_runtime_and_dynamic_mesh() {
    let mut world = World::new();
    let mut queue = AiNoiseQueue3D::default();
    queue.push(NoiseEvent {
        source_entity_id: 99,
        position: [1.0, 0.0, 2.0],
        radius: 10.0,
        loudness: 1.0,
        team_id: 0,
    });
    world.insert_resource(queue);

    let e = world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            sample_bt(),
            sample_perception(),
            sample_stimulus(),
            sample_vehicle(),
            sample_cloth(),
            sample_soft_body(),
            BehaviorTreeRuntime3D::default(),
            AiPerceptionRuntime3D::default(),
            VehicleRuntime3D::default(),
            ClothRuntime3D::default(),
            SoftBodyRuntime3D::default(),
            ClothSoftBodyPreviewSync3D::default(),
            DynamicMesh3D::default(),
        ))
        .id();
    let orphan = world.spawn((BehaviorTreeRuntime3D::default(), DynamicMesh3D::default())).id();

    let snap = PlayWorldSnapshot::capture(&mut world, "play-v113");
    world.entity_mut(e).remove::<(BehaviorTreeAgent3D, Cloth3D, SoftBody3D)>();
    snap.restore(&mut world);

    assert!(world.resource::<AiNoiseQueue3D>().events.is_empty());
    assert!(world.get::<BehaviorTreeRuntime3D>(orphan).is_none());
    assert!(world.get::<DynamicMesh3D>(orphan).is_none());
    assert_eq!(world.query::<&BehaviorTreeAgent3D>().iter(&world).count(), 1);
    assert_eq!(world.query::<&Cloth3D>().iter(&world).count(), 1);
    assert_eq!(world.query::<&SoftBody3D>().iter(&world).count(), 1);
    assert_eq!(world.query::<&BehaviorTreeRuntime3D>().iter(&world).count(), 0);
    assert_eq!(world.query::<&AiPerceptionRuntime3D>().iter(&world).count(), 0);
    assert_eq!(world.query::<&VehicleRuntime3D>().iter(&world).count(), 0);
    assert_eq!(world.query::<&ClothRuntime3D>().iter(&world).count(), 0);
    assert_eq!(world.query::<&SoftBodyRuntime3D>().iter(&world).count(), 0);
    assert_eq!(world.query::<&DynamicMesh3D>().iter(&world).count(), 0);
    assert_eq!(world.query::<&ClothSoftBodyPreviewSync3D>().iter(&world).count(), 0);
}

#[test]
fn v113_end_to_end_ai_perception_bt_and_script_host() {
    let mut app = App::new();
    app.add_plugin(ScenePlugin);
    let host = SceneScriptHost;

    // Agent at origin facing -Z.
    let agent = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            sample_bt(),
            sample_perception(),
        ))
        .id();
    // Visible stimulus source at (0, 0, -6) — right in front of the agent.
    let target = app
        .world
        .spawn((
            LocalTransform::from_translation(Vec3::new(0.0, 0.0, -6.0)),
            WorldTransform::from_affine(me_base::Affine3A::from_translation(Vec3::new(0.0, 0.0, -6.0))),
            sample_stimulus(),
        ))
        .id();

    assert!(host.has_runtime_component(&app.world, agent, ScriptRuntimeComponent::BehaviorTreeAgent3D));
    assert!(host.has_runtime_component(&app.world, agent, ScriptRuntimeComponent::AiPerception3D));
    assert!(host.has_runtime_component(&app.world, target, ScriptRuntimeComponent::AiStimulusSource3D));

    // Script emits noise & sets blackboard key before first tick.
    assert!(host.emit_ai_noise(&mut app.world, Some(target), [0.0, 0.0, -6.0], 15.0, 1.0, 0).unwrap());
    assert!(host.set_blackboard_value(&mut app.world, agent, "squad", Some(ScriptBlackboardValue::String("alpha".into()))).unwrap());

    app.world.resource_mut::<Time>().fixed_dt = 0.05;
    for _ in 0..4 {
        app.tick(0.05);
    }

    let perceived = host.get_perceived_target(&app.world, agent).expect("agent should perceive target");
    assert_eq!(perceived.target, Some(target));
    assert!(perceived.visible);
    assert!(perceived.awareness >= 0.25);
    assert_eq!(
        host.get_blackboard_value(&app.world, agent, "squad"),
        Some(ScriptBlackboardValue::String("alpha".into()))
    );
    assert_eq!(
        host.get_blackboard_value(&app.world, agent, me_ai::BB_HAS_TARGET),
        Some(ScriptBlackboardValue::Bool(true))
    );

    // Agent should have moved forward toward -Z.
    let agent_z = app.world.get::<LocalTransform>(agent).unwrap().translation[2];
    assert!(agent_z < -0.1, "expected BT agent to chase toward -Z, got z={agent_z}");

    // Move agent within stop distance and tick again to emit the engage action.
    app.world.get_mut::<LocalTransform>(agent).unwrap().translation = [0.0, 0.0, -5.0];
    app.tick(0.05);
    app.tick(0.05);
    let actions = host.peek_behavior_actions(&app.world, agent);
    assert!(
        actions.iter().any(|a| a.name == "engage"),
        "expected engage action emitted, got {actions:?}"
    );
    host.clear_behavior_actions(&mut app.world, agent).unwrap();
    assert!(host.peek_behavior_actions(&app.world, agent).is_empty());
}

#[test]
fn v113_cloth_softbody_edit_preview_and_fixed_step() {
    let mut app = App::new();
    app.add_plugin(ScenePlugin);
    let host = SceneScriptHost;

    let cloth_e = app
        .world
        .spawn((
            LocalTransform::from_translation(Vec3::new(0.0, 3.0, 0.0)),
            WorldTransform::from_affine(me_base::Affine3A::from_translation(Vec3::new(0.0, 3.0, 0.0))),
            sample_cloth(),
        ))
        .id();
    let soft_e = app
        .world
        .spawn((
            LocalTransform::from_translation(Vec3::new(3.0, 2.0, 0.0)),
            WorldTransform::from_affine(me_base::Affine3A::from_translation(Vec3::new(3.0, 2.0, 0.0))),
            sample_soft_body(),
        ))
        .id();

    // Edit-mode preview produces local-space DynamicMesh3D.
    sync_cloth_softbody_preview(&mut app.world);
    let cloth_preview = app.world.get::<DynamicMesh3D>(cloth_e).expect("cloth preview");
    let soft_preview = app.world.get::<DynamicMesh3D>(soft_e).expect("soft preview");
    assert!(!cloth_preview.use_world_space);
    assert!(!soft_preview.use_world_space);
    assert!(!cloth_preview.vertices.is_empty());
    assert!(!soft_preview.vertices.is_empty());

    assert!(host.set_cloth_wind(&mut app.world, cloth_e, [8.0, 0.0, 2.0], Some(0.5)).unwrap());
    assert!(host.add_soft_body_impulse(&mut app.world, soft_e, [6.0, 0.0, 0.0]).unwrap());

    app.world.resource_mut::<Time>().fixed_dt = 1.0 / 60.0;
    for _ in 0..4 {
        app.tick(1.0 / 60.0);
    }

    let cloth_dm = app.world.get::<DynamicMesh3D>(cloth_e).expect("cloth runtime mesh");
    let soft_dm = app.world.get::<DynamicMesh3D>(soft_e).expect("soft runtime mesh");
    assert!(cloth_dm.use_world_space);
    assert!(soft_dm.use_world_space);
    assert!(cloth_dm.revision >= 4);
    assert!(soft_dm.revision >= 4);
    let soft_rt = app.world.get::<SoftBodyRuntime3D>(soft_e).unwrap();
    assert!(soft_rt.state.center_of_mass().x > 3.0, "impulse should move soft body +X");
}

#[cfg(feature = "physics-3d")]
#[test]
fn v113_vehicle_drives_forward_via_script_host() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.add_plugin(ScenePlugin);
    let host = SceneScriptHost;

    // Ground plane / slab at y = -0.5 with top surface at y = 0.0.
    app.world.spawn((
        LocalTransform::from_translation(Vec3::new(0.0, -0.5, 0.0)),
        WorldTransform::IDENTITY,
        RigidBody3D { kind: BodyKind::Fixed, ..Default::default() },
        Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(100.0, 0.5, 100.0) }, friction: 0.9, ..Default::default() },
    ));

    let car = app
        .world
        .spawn((
            LocalTransform::from_trs(Vec3::new(0.0, 1.0, 0.0), Quat::IDENTITY, Vec3::ONE),
            WorldTransform::IDENTITY,
            RigidBody3D {
                kind: BodyKind::Dynamic,
                linear_damping: 0.05,
                angular_damping: 0.3,
                can_sleep: false,
                ..Default::default()
            },
            Collider3D {
                shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(0.9, 0.4, 2.0) },
                density: 187.5,
                ..Default::default()
            },
            Vehicle3D::default(),
        ))
        .id();

    assert!(host.set_vehicle_input(&mut app.world, car, ScriptVehicleInput {
        throttle: Some(1.0),
        brake: Some(0.0),
        steer: Some(0.0),
        handbrake: Some(false),
    }).unwrap());

    for _ in 0..90 {
        app.tick(1.0 / 60.0);
    }

    let telemetry = host.get_vehicle_telemetry(&app.world, car).expect("vehicle telemetry");
    assert_eq!(telemetry.wheel_count, 4);
    assert!(telemetry.grounded_wheels > 0, "expected wheels grounded, got {telemetry:?}");
    let car_z = app.world.get::<LocalTransform>(car).unwrap().translation[2];
    assert!(car_z < -0.2, "expected vehicle to drive forward (-Z), got z={car_z}");
}

#[test]
fn v113_bt_registry_rejects_traversal_and_absolute_paths() {
    let mut registry = crate::BehaviorTreeRegistry3D::default();
    let root = std::env::temp_dir().join("me-scene-bt-sec-test");
    registry.set_project_root(root);
    assert!(registry.resolve_asset(None, "../evil.mbt.ron").is_none());
    assert!(registry.resolve_asset(None, "assets/../../evil.mbt.ron").is_none());
    assert!(registry.resolve_asset(None, "/abs/path.mbt.ron").is_none());
    assert!(registry.resolve_asset(None, "C:\\abs\\evil.mbt.ron").is_none());
    assert!(registry.resolve_asset(None, "assets/ai/NotABt.ron").is_none());
}

#[cfg(feature = "physics-3d")]
#[test]
fn v113_los_blocked_by_thin_wall_within_15cm_of_target() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.add_plugin(ScenePlugin);

    // Target at (0, 0, -5) with offset (0, 1, 0) -> (0, 1, -5).
    let _target = app
        .world
        .spawn((
            LocalTransform::from_translation(Vec3::new(0.0, 0.0, -5.0)),
            WorldTransform::from_affine(me_base::Affine3A::from_translation(Vec3::new(0.0, 0.0, -5.0))),
            sample_stimulus(),
        ))
        .id();
    // Thin wall 0.05m thick placed 0.08m in front of the target (at z = -4.92).
    app.world.spawn((
        LocalTransform::from_translation(Vec3::new(0.0, 1.0, -4.92)),
        WorldTransform::from_affine(me_base::Affine3A::from_translation(Vec3::new(0.0, 1.0, -4.92))),
        RigidBody3D { kind: BodyKind::Fixed, ..Default::default() },
        Collider3D {
            shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(2.0, 2.0, 0.025) },
            ..Default::default()
        },
    ));

    // Step once so the fixed wall collider is registered in PhysicsWorld3D before perception runs.
    app.world.resource_mut::<Time>().fixed_dt = 0.05;
    app.tick(0.05);

    // Observer at origin facing -Z.
    let observer = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            AiPerception3D {
                enabled: true,
                config: AiSenseConfig {
                    vision_range: 20.0,
                    vision_half_angle_deg: 60.0,
                    require_line_of_sight: true,
                    vision_gain_rate: 10.0,
                    detect_teams_mask: 1,
                    ..Default::default()
                },
                los_layer_mask: u32::MAX,
            },
        ))
        .id();

    for _ in 0..4 {
        app.tick(0.05);
    }

    let host = SceneScriptHost;
    assert!(
        host.get_perceived_target(&app.world, observer).is_none(),
        "thin wall within 0.15m of target must still block line of sight"
    );
}

#[cfg(feature = "physics-3d")]
#[test]
fn v113_scene_name_visual_wheel_syncs_with_vehicle() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.add_plugin(ScenePlugin);

    // Ground slab at y = -0.5, top surface at y = 0.0.
    app.world.spawn((
        LocalTransform::from_translation(Vec3::new(0.0, -0.5, 0.0)),
        WorldTransform::IDENTITY,
        RigidBody3D { kind: BodyKind::Fixed, ..Default::default() },
        Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(100.0, 0.5, 100.0) }, friction: 0.9, ..Default::default() },
    ));

    let car = app
        .world
        .spawn((
            LocalTransform::from_trs(Vec3::new(0.0, 0.7, 0.0), Quat::IDENTITY, Vec3::ONE),
            WorldTransform::IDENTITY,
            RigidBody3D {
                kind: BodyKind::Dynamic,
                can_sleep: false,
                ..Default::default()
            },
            Collider3D {
                shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(0.9, 0.4, 2.0) },
                density: 187.5,
                ..Default::default()
            },
            Vehicle3D {
                throttle: 0.8,
                steer: 0.75,
                ..Default::default()
            },
        ))
        .id();

    let wheel_child = app
        .world
        .spawn((
            crate::SceneName("Wheel_FL".into()),
            me_ecs::ParentEntity(car),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ))
        .id();

    for _ in 0..10 {
        app.tick(1.0 / 60.0);
    }

    let wheel_local = app.world.get::<LocalTransform>(wheel_child).unwrap();
    assert!(
        wheel_local.translation != [0.0, 0.0, 0.0],
        "SceneName wheel child translation should update from Vehicle3D suspension"
    );
    assert!(
        wheel_local.rotation_quat().angle_between(Quat::IDENTITY) > 0.05,
        "SceneName wheel child rotation should steer/spin with Vehicle3D"
    );
}

#[test]
fn v113_blackboard_remove_clears_authored_override_without_ghost_value() {
    let mut app = App::new();
    app.add_plugin(ScenePlugin);
    let host = SceneScriptHost;

    let agent = app
        .world
        .spawn((
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            sample_bt(),
        ))
        .id();

    // Before removal, authored override is visible.
    assert_eq!(
        host.get_blackboard_value(&app.world, agent, "alert_level"),
        Some(ScriptBlackboardValue::Number(2.0))
    );
    // Removing before first tick must eagerly initialize and not resurrect the override.
    assert!(host.set_blackboard_value(&mut app.world, agent, "alert_level", None).unwrap());
    assert_eq!(host.get_blackboard_value(&app.world, agent, "alert_level"), None);

    app.world.resource_mut::<Time>().fixed_dt = 0.05;
    app.tick(0.05);
    assert_eq!(host.get_blackboard_value(&app.world, agent, "alert_level"), None);
}

#[test]
fn v113_noise_queue_drains_without_perception_entities() {
    let mut app = App::new();
    app.add_plugin(ScenePlugin);
    app.world.resource_mut::<AiNoiseQueue3D>().push(me_ai::NoiseEvent {
        source_entity_id: 0,
        position: [1.0, 2.0, 3.0],
        radius: 10.0,
        loudness: 1.0,
        team_id: 0,
    });
    assert_eq!(app.world.resource::<AiNoiseQueue3D>().events.len(), 1);
    app.world.resource_mut::<Time>().fixed_dt = 0.05;
    app.tick(0.05);
    assert!(app.world.resource::<AiNoiseQueue3D>().events.is_empty());
}

#[test]
fn v113_bt_respects_tick_interval_on_init_and_registry_clear_invalidates_cache() {
    let mut app = App::new();
    app.add_plugin(ScenePlugin);
    let mut bt = sample_bt();
    bt.tick_interval_secs = 0.2;
    let agent = app
        .world
        .spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, bt))
        .id();

    app.world.resource_mut::<Time>().fixed_dt = 0.05;
    app.tick(0.05);
    let rt = app.world.get::<BehaviorTreeRuntime3D>(agent).expect("runtime initialized");
    assert!(rt.initialized);
    assert!((rt.tick_accumulator - 0.05).abs() < 1e-5);
    assert!(rt.pending_actions.is_empty());

    // Registry clear must bump revision and invalidate a loaded external asset on next tick.
    #[cfg(feature = "ron-format")]
    {
        let dir = std::env::temp_dir().join(format!("me-scene-bt-rev-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ai_dir = dir.join("assets").join("ai");
        std::fs::create_dir_all(&ai_dir).unwrap();
        let asset_file = ai_dir.join("guard.mbt.ron");
        let tree = sample_bt().inline_tree.unwrap();
        let ron_str = tree.to_ron_string().unwrap();
        std::fs::write(&asset_file, &ron_str).unwrap();

        let mut reg_app = App::new();
        reg_app.add_plugin(ScenePlugin);
        reg_app.world.resource_mut::<crate::BehaviorTreeRegistry3D>().set_project_root(dir.clone());
        let ext_agent = reg_app
            .world
            .spawn((
                LocalTransform::IDENTITY,
                WorldTransform::IDENTITY,
                BehaviorTreeAgent3D {
                    enabled: true,
                    tick_interval_secs: 0.0,
                    asset_guid: None,
                    asset_path: "assets/ai/guard.mbt.ron".into(),
                    inline_tree: None,
                    blackboard_overrides: Vec::new(),
                },
            ))
            .id();

        reg_app.world.resource_mut::<Time>().fixed_dt = 0.05;
        reg_app.tick(0.05);
        let first_rev = reg_app.world.resource::<crate::BehaviorTreeRegistry3D>().revision();
        assert!(
            reg_app.world.get::<BehaviorTreeRuntime3D>(ext_agent).unwrap().loaded_asset.is_some(),
            "expected external BT asset to load"
        );

        reg_app.world.resource_mut::<crate::BehaviorTreeRegistry3D>().clear();
        let second_rev = reg_app.world.resource::<crate::BehaviorTreeRegistry3D>().revision();
        assert!(second_rev > first_rev);

        // Removing the file after clear must drop the stale loaded asset on the next tick.
        std::fs::remove_file(&asset_file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        reg_app.tick(0.05);
        let rt_after = reg_app.world.get::<BehaviorTreeRuntime3D>(ext_agent).unwrap();
        assert!(!rt_after.initialized);
        assert!(rt_after.loaded_asset.is_none());
    }
}
