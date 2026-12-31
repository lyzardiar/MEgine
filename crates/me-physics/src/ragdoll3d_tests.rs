//! Unit tests for spherical cone-twist joints and rig-independent ragdoll simulation.

use super::*;
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{LocalTransform, WorldTransform};

fn app_with_floor() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app.world.spawn((
        LocalTransform::from_translation(Vec3::new(0.0, -0.5, 0.0)),
        WorldTransform::IDENTITY,
        RigidBody3D { kind: BodyKind::Fixed, ..Default::default() },
        Collider3D {
            shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(20.0, 0.5, 20.0) },
            ..Default::default()
        },
    ));
    sync_bodies_and_colliders_3d(&mut app.world);
    app
}

fn physics(app: &App) -> &PhysicsWorld3D {
    app.world.resource()
}

fn physics_mut(app: &mut App) -> me_ecs::Mut<'_, PhysicsWorld3D> {
    app.world.resource_mut()
}

#[test]
fn layer_matrix_filters_new_and_running_ragdoll_bones() {
    let mut app = app_with_floor();
    let sources = humanoid_chain_sources();
    let definition = build_ragdoll_definition(&sources, &RagdollBuildConfig { collision_layer: 31, collision_mask: 1, ..Default::default() }).unwrap();
    let poses = initial_world_poses(&sources, &definition, Vec3::ZERO);
    let mut matrix = PhysicsLayerMatrix::default();
    matrix.layers_3d[31] &= !1;
    matrix.layers_3d[0] &= !(1 << 31);
    app.world.insert_resource(matrix);
    sync_bodies_and_colliders_3d(&mut app.world);

    let ragdoll = physics_mut(&mut app).create_ragdoll(definition).unwrap();
    physics_mut(&mut app).enable_ragdoll(ragdoll, &poses, &[]).unwrap();
    let body = physics(&app).ragdoll_body_handle(ragdoll, 0).unwrap();
    let collider = physics(&app).rigid_body_set[body].colliders()[0];
    assert_eq!(physics(&app).collider_set[collider].collision_groups().filter.bits(), 0);

    app.world.insert_resource(PhysicsLayerMatrix::default());
    sync_bodies_and_colliders_3d(&mut app.world);
    assert_eq!(physics(&app).rigid_body_set[body].colliders(), [collider]);
    let groups = physics(&app).collider_set[collider].collision_groups();
    assert_eq!(groups.memberships.bits(), 1 << 31);
    assert_eq!(groups.filter.bits(), 1);
}

fn humanoid_chain_sources() -> Vec<RagdollBoneSource> {
    let mut pelvis = RagdollBoneSource::new(
        "pelvis",
        None,
        Mat4::from_translation(Vec3::new(0.0, 1.5, 0.0)),
    );
    pelvis.mass_override = Some(10.0);
    pelvis.shape_override = Some(RagdollBoneShape::Box {
        half_extents: Vec3::new(0.16, 0.12, 0.10),
    });

    let mut spine = RagdollBoneSource::new(
        "spine",
        Some(0),
        Mat4::from_translation(Vec3::new(0.0, 1.85, 0.0)),
    );
    spine.joint_limits = Some(ConeTwistLimits3D {
        use_cone_limit: true,
        cone_half_angle_deg: 30.0,
        use_twist_limit: true,
        twist_min_angle_deg: -25.0,
        twist_max_angle_deg: 25.0,
    });

    // Unincluded helper bone between spine and head to verify ancestor bridging.
    let mut neck_helper = RagdollBoneSource::new(
        "neck_helper",
        Some(1),
        Mat4::from_translation(Vec3::new(0.0, 2.05, 0.0)),
    );
    neck_helper.include = false;

    let mut head = RagdollBoneSource::new(
        "head",
        Some(2),
        Mat4::from_translation(Vec3::new(0.0, 2.25, 0.0)),
    );
    head.mass_override = Some(4.0);
    head.joint_limits = Some(ConeTwistLimits3D {
        use_cone_limit: true,
        cone_half_angle_deg: 35.0,
        use_twist_limit: true,
        twist_min_angle_deg: -40.0,
        twist_max_angle_deg: 40.0,
    });

    let mut thigh = RagdollBoneSource::new(
        "thigh_l",
        Some(0),
        Mat4::from_translation(Vec3::new(0.12, 1.4, 0.0)),
    );
    thigh.mass_override = Some(6.0);
    let mut shin = RagdollBoneSource::new(
        "shin_l",
        Some(4),
        Mat4::from_translation(Vec3::new(0.12, 0.95, 0.0)),
    );
    shin.mass_override = Some(4.0);
    shin.joint_kind = RagdollJointKind::Hinge {
        local_axis: Vec3::X,
        limits: JointAngleLimits3D { min_angle_deg: -10.0, max_angle_deg: 110.0 },
    };

    vec![pelvis, spine, neck_helper, head, thigh, shin]
}

fn initial_world_poses(sources: &[RagdollBoneSource], def: &RagdollDefinition, offset: Vec3) -> Vec<RagdollBonePose> {
    def.bones
        .iter()
        .map(|bone| {
            let mut pose = pose_from_matrix_3d(sources[bone.bone_index].bind_model_pose).unwrap();
            pose.translation += offset;
            pose
        })
        .collect()
}

#[test]
fn builds_bodies_and_joints_from_bone_list_and_validates_errors() {
    let sources = humanoid_chain_sources();
    let def = build_ragdoll_definition(&sources, &RagdollBuildConfig::default()).unwrap();
    // 6 source bones, 1 excluded -> 5 ragdoll bodies, 4 joints.
    assert_eq!(def.bones.len(), 5);
    assert_eq!(def.joints.len(), 4);
    assert!(matches!(def.bones[0].shape, RagdollBoneShape::Box { .. }));
    assert!((def.bones[0].mass - 10.0).abs() < 1e-6);
    assert!(matches!(def.bones[1].shape, RagdollBoneShape::Capsule { .. }));
    // Head (bone_index=3) must bridge over excluded neck_helper (bone_index=2) to spine (bone_index=1).
    let head_body_idx = def.body_index_for_bone(3).unwrap();
    let spine_body_idx = def.body_index_for_bone(1).unwrap();
    assert_eq!(def.bones[head_body_idx].parent_body_index, Some(spine_body_idx));
    // Shin keeps Hinge joint definition.
    let shin_joint = def
        .joints
        .iter()
        .find(|j| j.child_body_index == def.body_index_for_bone(5).unwrap())
        .unwrap();
    assert!(matches!(shin_joint.kind, RagdollJointKind::Hinge { .. }));

    // Cycle detection.
    let mut cyclic = vec![
        RagdollBoneSource::new("a", Some(1), Mat4::IDENTITY),
        RagdollBoneSource::new("b", Some(0), Mat4::from_translation(Vec3::Y)),
    ];
    assert!(matches!(
        build_ragdoll_definition(&cyclic, &RagdollBuildConfig::default()),
        Err(RagdollBuildError::CyclicHierarchy { .. })
    ));

    // Invalid mass detection.
    cyclic[0].parent = None;
    cyclic[0].mass_override = Some(0.0);
    assert_eq!(
        build_ragdoll_definition(&cyclic, &RagdollBuildConfig::default()),
        Err(RagdollBuildError::InvalidMass { bone_index: 0 })
    );
}

#[test]
fn spherical_cone_and_twist_limits_respected_after_steps() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);

    // Build a two-bone chain with tight cone (30°) and twist ([-20°, 20°]) limits.
    let cone_deg = 30.0;
    let twist_min = -20.0;
    let twist_max = 20.0;
    let sources = vec![
        {
            let mut root = RagdollBoneSource::new("root", None, Mat4::from_translation(Vec3::Y * 3.0));
            root.mass_override = Some(50.0);
            root
        },
        {
            let mut child = RagdollBoneSource::new("child", Some(0), Mat4::from_translation(Vec3::Y * 2.0));
            child.mass_override = Some(2.0);
            child.joint_limits = Some(ConeTwistLimits3D {
                use_cone_limit: true,
                cone_half_angle_deg: cone_deg,
                use_twist_limit: true,
                twist_min_angle_deg: twist_min,
                twist_max_angle_deg: twist_max,
            });
            child
        },
    ];
    let config = RagdollBuildConfig {
        leaf_length: 0.5,
        angular_damping: 0.2,
        linear_damping: 0.05,
        can_sleep: false,
        ..Default::default()
    };
    let def = build_ragdoll_definition(&sources, &config).unwrap();
    let poses = initial_world_poses(&sources, &def, Vec3::ZERO);

    let handle = physics_mut(&mut app).create_ragdoll(def).unwrap();
    physics_mut(&mut app).enable_ragdoll(handle, &poses, &[]).unwrap();

    // Pin root body in space so the child swings and twists under realistic impulse + gravity.
    let root_rb = physics(&app).ragdoll_body_handle(handle, 0).unwrap();
    physics_mut(&mut app).rigid_body_set[root_rb].set_body_type(rapier3d::prelude::RigidBodyType::Fixed, true);

    let child_rb = physics(&app).ragdoll_body_handle(handle, 1).unwrap();
    physics_mut(&mut app).rigid_body_set[child_rb].apply_impulse(Vec3::new(1.5, 0.0, 0.5), true);
    physics_mut(&mut app).rigid_body_set[child_rb].apply_torque_impulse(Vec3::new(0.0, 0.04, 0.0), true);

    let (mut max_cone, mut min_twist, mut max_twist) = (0.0f32, 0.0f32, 0.0f32);
    for _ in 0..120 {
        app.tick_fixed_once();
        let (cone, twist) = physics(&app).ragdoll_joint_angles_deg(handle, 0).unwrap();
        max_cone = max_cone.max(cone);
        min_twist = min_twist.min(twist);
        max_twist = max_twist.max(twist);
    }
    println!("cone_twist_limits: max_cone={max_cone:.2} deg (limit {cone_deg}), twist=[{min_twist:.2}, {max_twist:.2}] deg (limit [{twist_min}, {twist_max}])");
    // Confirm the limb actually swung and twisted substantially, staying within solver tolerance.
    assert!(max_cone > 15.0, "child should swing significantly, max_cone={max_cone}");
    assert!(max_cone <= cone_deg + 8.0, "cone exceeded limit: max_cone={max_cone}, limit={cone_deg}");
    assert!(min_twist.abs().max(max_twist.abs()) > 5.0, "child should twist significantly, got [{min_twist}, {max_twist}]");
    assert!(
        min_twist >= twist_min - 8.0 && max_twist <= twist_max + 8.0,
        "twist exceeded [{twist_min}, {twist_max}]: got [{min_twist}, {max_twist}]"
    );
}

#[test]
fn ragdoll_hinge_joint_limits_respected_after_steps() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);

    let sources = vec![
        RagdollBoneSource::new("upper", None, Mat4::from_translation(Vec3::Y * 3.0)),
        {
            let mut lower = RagdollBoneSource::new("lower", Some(0), Mat4::from_translation(Vec3::Y * 2.2));
            lower.mass_override = Some(2.0);
            lower.joint_kind = RagdollJointKind::Hinge {
                local_axis: Vec3::Z,
                limits: JointAngleLimits3D { min_angle_deg: -15.0, max_angle_deg: 60.0 },
            };
            lower
        },
    ];
    let config = RagdollBuildConfig { leaf_length: 0.5, can_sleep: false, ..Default::default() };
    let def = build_ragdoll_definition(&sources, &config).unwrap();
    let poses = initial_world_poses(&sources, &def, Vec3::ZERO);

    let handle = physics_mut(&mut app).create_ragdoll(def).unwrap();
    physics_mut(&mut app).enable_ragdoll(handle, &poses, &[]).unwrap();
    let upper_rb = physics(&app).ragdoll_body_handle(handle, 0).unwrap();
    physics_mut(&mut app).rigid_body_set[upper_rb].set_body_type(rapier3d::prelude::RigidBodyType::Fixed, true);
    physics_mut(&mut app).apply_ragdoll_impulse(handle, 1, Vec3::new(2.0, 0.0, 0.0), None);

    for _ in 0..90 {
        app.tick_fixed_once();
        let (_, hinge_deg) = physics(&app).ragdoll_joint_angles_deg(handle, 0).unwrap();
        assert!(
            hinge_deg >= -20.0 && hinge_deg <= 65.0,
            "hinge exceeded [-15, 60]: {hinge_deg}"
        );
    }
}

#[test]
fn ragdoll_fall_is_deterministic_across_worlds() {
    fn simulate() -> Vec<RagdollBonePose> {
        let mut app = app_with_floor();
        let sources = humanoid_chain_sources();
        let def = build_ragdoll_definition(&sources, &RagdollBuildConfig::default()).unwrap();
        let poses = initial_world_poses(&sources, &def, Vec3::new(0.0, 1.5, 0.0));
        let handle = physics_mut(&mut app).create_ragdoll(def).unwrap();
        physics_mut(&mut app).enable_ragdoll(handle, &poses, &[]).unwrap();
        physics_mut(&mut app).apply_ragdoll_impulse(handle, 1, Vec3::new(6.0, 0.0, 2.0), None);
        for _ in 0..120 {
            app.tick_fixed_once();
        }
        physics(&app).sample_ragdoll_poses(handle).unwrap()
    }

    let run_a = simulate();
    let run_b = simulate();
    assert_eq!(run_a.len(), run_b.len());
    for (idx, (a, b)) in run_a.iter().zip(&run_b).enumerate() {
        assert_eq!(
            a.translation.to_array().map(f32::to_bits),
            b.translation.to_array().map(f32::to_bits),
            "non-deterministic translation for body {idx}"
        );
        assert_eq!(
            a.rotation.to_array().map(f32::to_bits),
            b.rotation.to_array().map(f32::to_bits),
            "non-deterministic rotation for body {idx}"
        );
    }
    // Confirm the ragdoll actually fell onto the floor instead of staying suspended.
    assert!(run_a[0].translation.y < 1.2, "pelvis should fall, got y={}", run_a[0].translation.y);
}

#[test]
fn transition_velocity_impulse_blend_back_and_cleanup() {
    let mut app = app_with_floor();
    let sources = humanoid_chain_sources();
    let def = build_ragdoll_definition(&sources, &RagdollBuildConfig::default()).unwrap();
    let prev = initial_world_poses(&sources, &def, Vec3::new(0.0, 1.0, 0.0));
    let mut curr = prev.clone();
    for pose in &mut curr {
        pose.translation += Vec3::new(0.2, 0.0, 0.0);
        pose.rotation = (Quat::from_rotation_y(0.1) * pose.rotation).normalize();
    }
    let velocities = estimate_bone_velocities(&prev, &curr, 0.1);
    assert!((velocities[0].linear.x - 2.0).abs() < 1e-4);
    assert!((velocities[0].angular.y - 1.0).abs() < 1e-3);

    let handle = physics_mut(&mut app).create_ragdoll(def).unwrap();
    assert_eq!(physics(&app).ragdoll_mode(handle), Some(RagdollMode::Animated));
    assert_eq!(physics(&app).rigid_body_count(), 1); // only floor

    physics_mut(&mut app).enable_ragdoll(handle, &curr, &velocities).unwrap();
    assert_eq!(physics(&app).ragdoll_mode(handle), Some(RagdollMode::Ragdoll));
    assert_eq!(physics(&app).ragdoll_body_count(handle), 5);
    assert_eq!(physics(&app).ragdoll_joint_count(handle), 4);
    let sampled_vel = physics(&app).sample_ragdoll_velocities(handle).unwrap();
    assert!((sampled_vel[0].linear.x - 2.0).abs() < 1e-4);
    assert!((sampled_vel[0].angular.y - 1.0).abs() < 1e-3);

    let head_body = physics(&app).ragdoll_definition(handle).unwrap().body_index_for_bone(3).unwrap();
    let before = physics(&app).sample_ragdoll_poses(handle).unwrap();
    // Total chain mass is 29 kg; 60 N·s gives ~2.07 m/s upward impulse, lifting clearly against gravity.
    assert!(physics_mut(&mut app).apply_ragdoll_impulse(handle, 3, Vec3::new(0.0, 60.0, 0.0), None));
    for _ in 0..10 {
        app.tick_fixed_once();
    }
    let after = physics(&app).sample_ragdoll_poses(handle).unwrap();
    assert!(
        after[head_body].translation.y > before[head_body].translation.y,
        "impulse should lift head: before={}, after={}",
        before[head_body].translation.y,
        after[head_body].translation.y
    );

    // Disable with blend-back and verify all Rapier handles are released immediately.
    let captured = vec![RagdollLocalPose::default(); sources.len()];
    let animated = vec![
        RagdollLocalPose {
            translation: Vec3::new(1.0, 2.0, 3.0),
            rotation: Quat::from_rotation_x(0.5),
            scale: Vec3::ONE,
        };
        sources.len()
    ];
    let mut blended = captured.clone();
    assert!(physics_mut(&mut app).disable_ragdoll(handle, 0.5, Some(captured)));
    assert_eq!(physics(&app).ragdoll_mode(handle), Some(RagdollMode::BlendingToAnimated));
    assert_eq!(physics(&app).ragdoll_body_count(handle), 0);
    assert_eq!(physics(&app).ragdoll_joint_count(handle), 0);
    assert_eq!(physics(&app).rigid_body_count(), 1);
    assert_eq!(physics(&app).joint_count(), 0);

    let w_mid = physics_mut(&mut app)
        .advance_ragdoll_blend(handle, 0.25, &animated, &mut blended)
        .unwrap();
    assert!((w_mid - 0.5).abs() < 1e-5);
    assert!((blended[0].translation.x - 0.5).abs() < 1e-5);

    let w_end = physics_mut(&mut app)
        .advance_ragdoll_blend(handle, 0.25, &animated, &mut blended)
        .unwrap();
    assert!((w_end - 1.0).abs() < 1e-5);
    assert_eq!(physics(&app).ragdoll_mode(handle), Some(RagdollMode::Animated));
    assert!((blended[0].translation - animated[0].translation).length() < 1e-5);

    assert!(physics_mut(&mut app).remove_ragdoll(handle));
    assert_eq!(physics(&app).ragdoll_mode(handle), None);
}

#[test]
fn pose_writeback_and_skin_matrix_roundtrip() {
    let sources = humanoid_chain_sources();
    let parents: Vec<Option<usize>> = sources.iter().map(|s| s.parent).collect();
    let def = build_ragdoll_definition(&sources, &RagdollBuildConfig::default()).unwrap();

    // Non-identity root transform with uniform scale 2.0.
    let root_t = Vec3::new(3.0, 0.5, -2.0);
    let root_r = Quat::from_rotation_y(0.7).normalize();
    let root_s = Vec3::splat(2.0);
    let root_world = Mat4::from_scale_rotation_translation(root_s, root_r, root_t);
    let root_world_inv = root_world.inverse();

    let mut local_poses = vec![
        RagdollLocalPose { translation: Vec3::new(0.0, 1.5, 0.0), rotation: Quat::IDENTITY, scale: Vec3::ONE },
        RagdollLocalPose { translation: Vec3::new(0.0, 0.35, 0.0), rotation: Quat::from_rotation_z(0.2), scale: Vec3::ONE },
        RagdollLocalPose { translation: Vec3::new(0.0, 0.2, 0.0), rotation: Quat::from_rotation_x(0.15), scale: Vec3::ONE },
        RagdollLocalPose { translation: Vec3::new(0.0, 0.2, 0.0), rotation: Quat::IDENTITY, scale: Vec3::splat(1.25) },
        RagdollLocalPose { translation: Vec3::new(0.12, -0.1, 0.0), rotation: Quat::IDENTITY, scale: Vec3::ONE },
        RagdollLocalPose { translation: Vec3::new(0.0, -0.45, 0.0), rotation: Quat::from_rotation_x(-0.3), scale: Vec3::ONE },
    ];
    let inv_binds_identity = vec![Mat4::IDENTITY; sources.len()];
    let mut expected_model = Vec::new();
    let mut expected_palette = Vec::new();
    evaluate_skin_matrices_3d(&parents, &local_poses, &inv_binds_identity, &mut expected_model, &mut expected_palette);

    let body_world_poses: Vec<RagdollBonePose> = def
        .bones
        .iter()
        .map(|bone| pose_from_matrix_3d(root_world * expected_model[bone.bone_index]).unwrap())
        .collect();

    // Perturb simulated bone local poses while preserving original scale and unsimulated neck_helper pose.
    let saved_neck = local_poses[2];
    for bone in &def.bones {
        local_poses[bone.bone_index].translation = Vec3::new(9.0, -3.0, 4.0);
        local_poses[bone.bone_index].rotation = Quat::from_rotation_x(1.2);
    }

    write_ragdoll_to_local_poses(
        &parents,
        root_world_inv,
        root_r,
        &def,
        &body_world_poses,
        &mut local_poses,
    );
    assert_eq!(local_poses[2].translation, saved_neck.translation);
    assert!((local_poses[3].scale - Vec3::splat(1.25)).length() < 1e-6);

    let inv_binds: Vec<Mat4> = expected_model.iter().map(Mat4::inverse).collect();
    let mut out_model = Vec::new();
    let mut out_palette = Vec::new();
    evaluate_skin_matrices_3d(&parents, &local_poses, &inv_binds, &mut out_model, &mut out_palette);

    for (i, (got, exp)) in out_model.iter().zip(&expected_model).enumerate() {
        let diff = (got.w_axis.truncate() - exp.w_axis.truncate()).length();
        assert!(diff < 1e-4, "model translation mismatch at bone {i}: diff={diff}");
        let pal_diff = (out_palette[i] - Mat4::IDENTITY).to_cols_array().iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(pal_diff < 1e-4, "skin palette should match identity at bind pose for bone {i}: max_err={pal_diff}");
    }
}
