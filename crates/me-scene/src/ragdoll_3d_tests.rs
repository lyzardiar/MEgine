//! Integration tests for `Ragdoll3D` serialization, transactions, script SDK, and headless falling.

use super::*;
use crate::format::{capture_scene_document, decode_scene_bin, encode_scene_bin, restore_scene_snapshot};
use crate::transaction::{SceneOp, TransactionBatch, TransactionLog};
use crate::SceneName;
use me_anim::{Joint, JointPose, Skeleton, SkinMatrices};
use me_app::App;
use me_ecs::WorldTransform;
use me_physics::{BodyKind, Collider3D, ColliderShape3D, PhysicsPlugin, RigidBody3D};

fn build_humanoid_skeleton() -> Skeleton {
    let joints = vec![
        Joint {
            name: "pelvis".into(),
            parent: None,
            inverse_bind_matrix: Mat4::from_translation(Vec3::new(0.0, 1.5, 0.0)).inverse(),
            rest_pose: JointPose { translation: Vec3::new(0.0, 1.5, 0.0), ..Default::default() },
        },
        Joint {
            name: "spine".into(),
            parent: Some(0),
            inverse_bind_matrix: Mat4::from_translation(Vec3::new(0.0, 1.9, 0.0)).inverse(),
            rest_pose: JointPose { translation: Vec3::new(0.0, 0.4, 0.0), ..Default::default() },
        },
        Joint {
            name: "head".into(),
            parent: Some(1),
            inverse_bind_matrix: Mat4::from_translation(Vec3::new(0.0, 2.35, 0.0)).inverse(),
            rest_pose: JointPose { translation: Vec3::new(0.0, 0.45, 0.0), ..Default::default() },
        },
    ];
    Skeleton { joints }
}

fn spawn_floor(world: &mut World) {
    world.spawn((
        SceneName("Floor".into()),
        LocalTransform::from_translation(Vec3::new(0.0, -0.5, 0.0)),
        WorldTransform::IDENTITY,
        RigidBody3D { kind: BodyKind::Fixed, ..Default::default() },
        Collider3D {
            shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(20.0, 0.5, 20.0) },
            ..Default::default()
        },
    ));
}

#[test]
fn ragdoll_3d_roundtrips_through_scene_binary_and_ron() {
    let mut world = World::new();
    let authored = Ragdoll3D {
        enabled: true,
        start_as_ragdoll: true,
        default_mass_per_bone: 7.5,
        cone_half_angle_deg: 35.0,
        twist_min_angle_deg: -25.0,
        twist_max_angle_deg: 25.0,
        blend_out_duration: 0.4,
        excluded_bones: vec!["weapon_socket".into()],
        ..Default::default()
    };
    world.spawn((
        SceneName("Hero".into()),
        LocalTransform::from_translation(Vec3::new(1.0, 2.0, 3.0)),
        WorldTransform::IDENTITY,
        authored.clone(),
    ));

    let doc = capture_scene_document(&mut world, "RagdollTest");
    let bytes = encode_scene_bin(&doc).expect("encode rkyv");
    let decoded_bin = decode_scene_bin(&bytes).expect("decode rkyv");
    let mut restored_world = World::new();
    restore_scene_snapshot(&mut restored_world, &decoded_bin);
    let restored = restored_world.query::<&Ragdoll3D>().single(&restored_world).unwrap();
    assert_eq!(restored, &authored);

    #[cfg(feature = "ron-format")]
    {
        let ron = ron::to_string(&doc).expect("encode ron");
        let decoded_ron: crate::format::SceneAsset = ron::from_str(&ron).expect("decode ron");
        let mut ron_world = World::new();
        restore_scene_snapshot(&mut ron_world, &decoded_ron);
        let restored_ron = ron_world.query::<&Ragdoll3D>().single(&ron_world).unwrap();
        assert_eq!(restored_ron, &authored);
    }
}

#[test]
fn ragdoll_3d_transaction_commit_undo_redo_and_validation() {
    let mut world = World::new();
    let entity = world
        .spawn((SceneName("Hero".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY))
        .id();
    let mut log = TransactionLog::default();

    let invalid = Ragdoll3D { default_mass_per_bone: 0.0, ..Default::default() };
    let bad = TransactionBatch {
        label: "Bad Ragdoll".into(),
        ops: vec![SceneOp::SetRagdoll3D { entity_bits: entity.to_bits(), ragdoll: Some(Box::new(invalid)) }],
    };
    assert!(!log.dry_run(&world, &bad).valid);

    let cfg = Ragdoll3D { default_mass_per_bone: 8.0, ..Default::default() };
    let batch = TransactionBatch {
        label: "Add Ragdoll".into(),
        ops: vec![SceneOp::SetRagdoll3D { entity_bits: entity.to_bits(), ragdoll: Some(Box::new(cfg.clone())) }],
    };
    log.apply(&mut world, batch).expect("apply SetRagdoll3D");
    assert_eq!(world.get::<Ragdoll3D>(entity), Some(&cfg));

    log.undo(&mut world).expect("undo");
    assert!(world.get::<Ragdoll3D>(entity).is_none());
    log.redo(&mut world).expect("redo");
    assert_eq!(world.get::<Ragdoll3D>(entity), Some(&cfg));
}

#[test]
fn headless_skinned_character_falls_as_ragdoll_and_blends_back() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    register_ragdoll_3d_systems(&mut app);
    spawn_floor(&mut app.world);

    let skeleton = build_humanoid_skeleton();
    let rest_poses: Vec<JointPose> = skeleton.joints.iter().map(|j| j.rest_pose).collect();
    let mut skin_mats = SkinMatrices::default();
    skin_mats.evaluate(&skeleton, &rest_poses);

    let initial_pelvis_y = skin_mats.model_space[0].w_axis.y;
    let hero = app
        .world
        .spawn((
            SceneName("SkinnedHero".into()),
            LocalTransform::from_translation(Vec3::new(0.0, 1.0, 0.0)),
            WorldTransform::IDENTITY,
            skeleton,
            skin_mats,
            Ragdoll3D { start_as_ragdoll: true, blend_out_duration: 0.25, ..Default::default() },
        ))
        .id();

    // Measure the same impulse in free flight, before ground contact can rotate the chain.
    app.tick_fixed_once();
    let before_head_y = app.world.get::<SkinMatrices>(hero).unwrap().model_space[2].w_axis.y;
    assert!(apply_ragdoll_impulse_3d(
        &mut app.world,
        hero,
        RagdollImpulseTarget::BoneName("head".into()),
        Vec3::new(0.0, 45.0, 0.0),
        None,
    ));
    for _ in 0..10 {
        app.tick_fixed_once();
    }
    let after_head_y = app.world.get::<SkinMatrices>(hero).unwrap().model_space[2].w_axis.y;
    assert!(
        after_head_y > before_head_y,
        "impulse should lift head: before={before_head_y}, after={after_head_y}"
    );

    for _ in 0..90 {
        app.tick_fixed_once();
    }

    let rt = app.world.get::<RagdollRuntime3D>(hero).unwrap();
    assert_eq!(rt.mode, RagdollMode::Ragdoll);
    assert_eq!(rt.body_count, 3);
    assert_eq!(rt.joint_count, 2);

    let fallen_mats = app.world.get::<SkinMatrices>(hero).unwrap();
    let fallen_pelvis_y = fallen_mats.model_space[0].w_axis.y;
    assert!(
        fallen_pelvis_y < initial_pelvis_y - 0.5,
        "expected pelvis to fall from {initial_pelvis_y}, got {fallen_pelvis_y}"
    );
    // Skinning palette must deviate from identity after falling.
    let identity_err = (Mat4::from_cols_array_2d(&fallen_mats.palette[0].cols) - Mat4::IDENTITY)
        .to_cols_array()
        .iter()
        .fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(identity_err > 0.2, "skin palette did not update: err={identity_err}");

    // Disable with blend-back and step until returning to Animated mode.
    assert!(disable_ragdoll_3d(&mut app.world, hero, Some(0.25)));
    app.tick_fixed_once();
    assert_eq!(app.world.get::<RagdollRuntime3D>(hero).unwrap().mode, RagdollMode::BlendingToAnimated);
    assert_eq!(app.world.get::<RagdollRuntime3D>(hero).unwrap().body_count, 0);
    for _ in 0..20 {
        app.tick_fixed_once();
    }
    assert_eq!(app.world.get::<RagdollRuntime3D>(hero).unwrap().mode, RagdollMode::Animated);
}

#[test]
fn ragdoll_3d_rebuilds_after_physics_reset_with_stale_handles() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    register_ragdoll_3d_systems(&mut app);
    let spawn = |world: &mut World, x| world.spawn((LocalTransform::from_translation(Vec3::X * x),
        build_humanoid_skeleton(), Ragdoll3D { start_as_ragdoll: true, ..Default::default() })).id();
    let first = spawn(&mut app.world, -10.0);
    app.tick_fixed_once();
    let first_handle = app.world.get::<RagdollRuntime3D>(first).unwrap().handle.unwrap();
    let hero = spawn(&mut app.world, 10.0);
    app.tick_fixed_once();
    let old = app.world.get::<RagdollRuntime3D>(hero).unwrap();
    assert_eq!(old.mode, RagdollMode::Ragdoll);
    let old_handle = old.handle.unwrap();
    assert_ne!(first_handle, old_handle);

    assert!(app.world.despawn(first));
    me_physics::reset_physics_3d(&mut app.world, me_physics::PhysicsSettings3D::default());
    assert!(app.world.resource::<PhysicsWorld3D>().ragdoll_definition(old_handle).is_none());
    app.tick_fixed_once();

    let rebuilt = app.world.get::<RagdollRuntime3D>(hero).unwrap();
    assert_eq!((rebuilt.mode, rebuilt.body_count, rebuilt.joint_count), (RagdollMode::Ragdoll, 3, 2));
    let physics = app.world.resource::<PhysicsWorld3D>();
    assert!(physics.ragdoll_definition(rebuilt.handle.unwrap()).is_some());
    assert_eq!(physics.rigid_body_count(), 3);
}

#[cfg(feature = "script")]
#[test]
fn ragdoll_script_sdk_enables_impulses_and_disables() {
    use crate::SceneScriptHost;
    use me_base::AssetGuid;
    use me_script::{
        LoadedScriptModule, ScriptComponents, ScriptError, ScriptPlugin, ScriptSessionOptions,
        ScriptSlot, ScriptSourceLoader, begin_play_session,
    };
    use std::sync::Arc;

    struct RagdollModule;
    impl ScriptSourceLoader for RagdollModule {
        fn load(&self, _: Option<AssetGuid>, path: &str) -> Result<LoadedScriptModule, ScriptError> {
            Ok(LoadedScriptModule {
                module_specifier: path.into(),
                source_map_v3: None,
                content_blake3: [0; 32],
                executable_js: r#"
                    let step = 0;
                    export default {
                        onAwake(ctx) {
                            ctx.enableRagdoll();
                        },
                        onFixedUpdate(ctx) {
                            step += 1;
                            if (step === 2) ctx.applyRagdollImpulse("head", [0, 40, 0]);
                            if (step === 12) ctx.disableRagdoll(0.1);
                        },
                    };
                "#.into(),
            })
        }
    }

    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.add_plugin(ScriptPlugin);
    register_ragdoll_3d_systems(&mut app);
    spawn_floor(&mut app.world);

    let skeleton = build_humanoid_skeleton();
    let rest_poses: Vec<JointPose> = skeleton.joints.iter().map(|j| j.rest_pose).collect();
    let mut skin_mats = SkinMatrices::default();
    skin_mats.evaluate(&skeleton, &rest_poses);

    let hero = app
        .world
        .spawn((
            SceneName("ScriptHero".into()),
            LocalTransform::from_translation(Vec3::new(0.0, 1.0, 0.0)),
            WorldTransform::IDENTITY,
            skeleton,
            skin_mats,
            Ragdoll3D::default(),
            ScriptComponents::from_slots(
                vec![ScriptSlot { slot_id: 1, script_path: "assets/ragdoll.js".into(), ..Default::default() }],
                2,
            ),
        ))
        .id();

    let mut options = ScriptSessionOptions::player(".", None).with_adapter(SceneScriptHost);
    options.loader = Some(Arc::new(RagdollModule));
    begin_play_session(&mut app.world, options).expect("start script session");

    app.tick_fixed_once();
    assert_eq!(app.world.get::<RagdollRuntime3D>(hero).unwrap().mode, RagdollMode::Ragdoll);
    for _ in 0..12 {
        app.tick_fixed_once();
    }
    assert!(matches!(
        app.world.get::<RagdollRuntime3D>(hero).unwrap().mode,
        RagdollMode::BlendingToAnimated | RagdollMode::Animated
    ));
}

#[test]
fn entity_world_matrix_terminates_on_parent_cycle() {
    let mut world = World::new();
    let a = world.spawn(LocalTransform::from_translation(Vec3::new(1.0, 2.0, 3.0))).id();
    let b = world.spawn((LocalTransform::from_translation(Vec3::new(4.0, 5.0, 6.0)), ParentEntity(a))).id();
    world.entity_mut(a).insert(ParentEntity(b));

    let mat = entity_world_matrix(&world, a);
    assert_eq!(mat, Mat4::IDENTITY);
    let mat_self = {
        let c = world.spawn(LocalTransform::from_translation(Vec3::X)).id();
        world.entity_mut(c).insert(ParentEntity(c));
        entity_world_matrix(&world, c)
    };
    assert_eq!(mat_self, Mat4::IDENTITY);
}

#[test]
fn clear_ragdoll_3d_runtime_on_play_snapshot_and_scene_restore() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    register_ragdoll_3d_systems(&mut app);

    let hero = app
        .world
        .spawn((
            SceneName("Hero".into()),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
            build_humanoid_skeleton(),
            Ragdoll3D { start_as_ragdoll: true, ..Default::default() },
        ))
        .id();
    let snap = crate::PlayWorldSnapshot::capture(&mut app.world, "RagdollRestore");
    let doc = capture_scene_document(&mut app.world, "RagdollRestore");

    app.tick_fixed_once();
    assert!(app.world.contains_resource::<RagdollRegistry3D>());
    assert!(app.world.get::<RagdollRuntime3D>(hero).is_some());

    snap.restore(&mut app.world);
    assert!(!app.world.contains_resource::<RagdollRegistry3D>());
    assert_eq!(app.world.query_filtered::<Entity, With<RagdollRuntime3D>>().iter(&app.world).count(), 0);

    // Insert stale runtime state and verify full scene restore also clears it.
    app.world.init_resource::<RagdollRegistry3D>();
    let any_e = app.world.query::<Entity>().iter(&app.world).next().unwrap();
    app.world.entity_mut(any_e).insert(RagdollRuntime3D::default());
    restore_scene_snapshot(&mut app.world, &doc);
    assert!(!app.world.contains_resource::<RagdollRegistry3D>());
    assert_eq!(app.world.query_filtered::<Entity, With<RagdollRuntime3D>>().iter(&app.world).count(), 0);
}

#[test]
#[ignore = "Release microbenchmark"]
fn bench_m3_scene_idle_subsystems_10k_entities() {
    use std::time::Instant;
    let mut app = App::new();
    app.add_plugin(crate::ScenePlugin);
    app.add_plugin(PhysicsPlugin);
    for i in 0..10_000 {
        app.world.spawn((
            SceneName(format!("Prop_{i}")),
            LocalTransform::from_translation(Vec3::new((i % 100) as f32, 0.0, (i / 100) as f32)),
        ));
    }
    app.tick_fixed_once();
    app.tick(1.0 / 60.0);

    let iters = 200u32;
    let t_fixed = Instant::now();
    for _ in 0..iters {
        app.tick_fixed_once();
    }
    let fixed_us = t_fixed.elapsed().as_secs_f64() * 1e6 / iters as f64;

    let t_upd = Instant::now();
    for _ in 0..iters {
        app.tick(1.0 / 60.0);
    }
    let upd_us = t_upd.elapsed().as_secs_f64() * 1e6 / iters as f64;
    println!(
        "[BENCH me-scene 10k plain entities idle run_if] fixed_tick={fixed_us:.1}us | full_update={upd_us:.1}us"
    );
}
