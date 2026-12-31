use super::*;
use crate::joints3d::{
    ConfigurableJoint3D, JointAngularLimit3D, JointDrive3D, JointLinearLimit3D, JointMotion3D,
    JointSpringModel, SerializedConfigurableJoint3D, orthonormal_frame_3d,
    validate_configurable_axes,
};
use me_base::{ReflectedType, Vec3};
use me_ecs::{Entity, LocalTransform};

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app
}

fn physics(app: &App) -> &PhysicsWorld3D {
    app.world.resource()
}

fn binding(entity: Entity) -> RuntimeBodyBinding {
    RuntimeBodyBinding::Entity { entity, stable_id: 99 }
}

fn fixed_body() -> RigidBody3D {
    RigidBody3D { kind: BodyKind::Fixed, ..Default::default() }
}

fn dynamic_zero_g() -> RigidBody3D {
    RigidBody3D {
        gravity_scale: 0.0,
        linear_damping: 0.0,
        angular_damping: 0.0,
        ..Default::default()
    }
}

#[test]
fn configurable_locked_linear_holds_anchor_while_free_angular_swings() {
    let mut app = app();
    let support = app.world.spawn(fixed_body()).id();
    let actor = app
        .world
        .spawn((
            LocalTransform::from_translation(Vec3::X * 2.0),
            RigidBody3D::default(),
            Collider3D::default(),
            ConfigurableJoint3D {
                connected_body: binding(support),
                auto_configure_connected_anchor: false,
                local_anchor_a: [-2.0, 0.0, 0.0],
                local_anchor_b: [0.0, 0.0, 0.0],
                x_motion: JointMotion3D::Locked,
                y_motion: JointMotion3D::Locked,
                z_motion: JointMotion3D::Locked,
                angular_x_motion: JointMotion3D::Free,
                angular_y_motion: JointMotion3D::Free,
                angular_z_motion: JointMotion3D::Free,
                ..Default::default()
            },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);
    assert!(physics(&app).configurable_joint_handle(actor).is_some());

    for _ in 0..45 {
        app.tick_fixed_once();
    }
    let lin = Vec3::from_array(physics(&app).configurable_linear_offset(actor).unwrap());
    assert!(lin.length() < 0.05, "locked linear anchor drifted: {lin:?}");
    let pos = Vec3::from_array(app.world.get::<LocalTransform>(actor).unwrap().translation);
    assert!(pos.y < -0.5, "free angular pendulum should swing downward under gravity, got y={}", pos.y);
}

#[test]
fn configurable_limited_linear_and_angular_axes_clamp_motion() {
    let mut app = app();
    let support = app.world.spawn(fixed_body()).id();
    let actor = app
        .world
        .spawn((
            dynamic_zero_g(),
            Collider3D::default(),
            ConfigurableJoint3D {
                connected_body: binding(support),
                x_motion: JointMotion3D::Limited,
                y_motion: JointMotion3D::Locked,
                z_motion: JointMotion3D::Locked,
                linear_limit_x: JointLinearLimit3D { min: -0.5, max: 1.0 },
                angular_x_motion: JointMotion3D::Locked,
                angular_y_motion: JointMotion3D::Limited,
                angular_z_motion: JointMotion3D::Locked,
                angular_limit_y: JointAngularLimit3D { min_deg: -30.0, max_deg: 30.0 },
                ..Default::default()
            },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);

    let bh = physics(&app).body_handle(actor).unwrap();
    {
        let pw = &mut *app.world.resource_mut::<PhysicsWorld3D>();
        pw.rigid_body_set[bh].set_linvel(Vec3::X * 8.0, true);
        pw.rigid_body_set[bh].set_angvel(Vec3::Y * 6.0, true);
    }
    for _ in 0..60 {
        app.tick_fixed_once();
    }
    let lin = physics(&app).configurable_linear_offset(actor).unwrap();
    let ang = physics(&app).configurable_angular_offset_deg(actor).unwrap();
    assert!(lin[0] <= 1.12 && lin[0] >= -0.62, "linear X should clamp to [-0.5, 1.0], got {}", lin[0]);
    assert!(lin[1].abs() < 0.05 && lin[2].abs() < 0.05, "locked Y/Z drifted: {lin:?}");
    assert!(ang[1] <= 35.0 && ang[1] >= -35.0, "angular Y should clamp to [-30, 30] deg, got {}", ang[1]);
}

#[test]
fn configurable_linear_and_angular_drives_reach_targets() {
    let mut app = app();
    let support = app.world.spawn(fixed_body()).id();
    let actor = app
        .world
        .spawn((
            dynamic_zero_g(),
            Collider3D::default(),
            ConfigurableJoint3D {
                connected_body: binding(support),
                x_motion: JointMotion3D::Free,
                y_motion: JointMotion3D::Locked,
                z_motion: JointMotion3D::Locked,
                angular_x_motion: JointMotion3D::Locked,
                angular_y_motion: JointMotion3D::Free,
                angular_z_motion: JointMotion3D::Locked,
                target_position: [1.5, 0.0, 0.0],
                target_rotation_deg: [0.0, 45.0, 0.0],
                x_drive: JointDrive3D {
                    stiffness: 120.0,
                    damping: 20.0,
                    max_force: 500.0,
                    model: JointSpringModel::ForceBased,
                },
                angular_y_drive: JointDrive3D {
                    stiffness: 120.0,
                    damping: 20.0,
                    max_force: 500.0,
                    model: JointSpringModel::ForceBased,
                },
                ..Default::default()
            },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);

    for _ in 0..180 {
        app.tick_fixed_once();
    }
    let lin = physics(&app).configurable_linear_offset(actor).unwrap();
    let ang = physics(&app).configurable_angular_offset_deg(actor).unwrap();
    assert!((lin[0] - 1.5).abs() < 0.1, "linear X drive target 1.5, got {}", lin[0]);
    assert!((ang[1] - 45.0).abs() < 4.0, "angular Y drive target 45 deg, got {}", ang[1]);
}

#[test]
fn configurable_secondary_axis_rotates_drive_and_limit_frame() {
    assert!(validate_configurable_axes([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]));
    assert!(!validate_configurable_axes([1.0, 0.0, 0.0], [2.0, 0.0, 0.0]));
    assert!(!validate_configurable_axes([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
    let frame = orthonormal_frame_3d([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]).unwrap();
    assert!((frame * Vec3::X - Vec3::Y).length() < 1e-5);
    assert!((frame * Vec3::Y - Vec3::Z).length() < 1e-5);
    assert!((frame * Vec3::Z - Vec3::X).length() < 1e-5);

    let mut app = app();
    let support = app.world.spawn(fixed_body()).id();
    let actor = app
        .world
        .spawn((
            dynamic_zero_g(),
            Collider3D::default(),
            ConfigurableJoint3D {
                connected_body: binding(support),
                local_axis_a: [0.0, 1.0, 0.0],
                local_secondary_axis_a: [0.0, 0.0, 1.0],
                x_motion: JointMotion3D::Free,
                y_motion: JointMotion3D::Free,
                z_motion: JointMotion3D::Locked,
                angular_x_motion: JointMotion3D::Locked,
                angular_y_motion: JointMotion3D::Locked,
                angular_z_motion: JointMotion3D::Locked,
                target_position: [2.0, 1.0, 0.0],
                x_drive: JointDrive3D { stiffness: 120.0, damping: 20.0, max_force: 500.0, ..Default::default() },
                y_drive: JointDrive3D { stiffness: 120.0, damping: 20.0, max_force: 500.0, ..Default::default() },
                ..Default::default()
            },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);

    for _ in 0..180 {
        app.tick_fixed_once();
    }
    let world_pos = Vec3::from_array(app.world.get::<LocalTransform>(actor).unwrap().translation);
    assert!((world_pos.y - 2.0).abs() < 0.12, "primary +Y drive should move y->2.0, got {world_pos:?}");
    assert!((world_pos.z - 1.0).abs() < 0.12, "secondary +Z drive should move z->1.0, got {world_pos:?}");
    assert!(world_pos.x.abs() < 0.08, "locked local Z (world +X) should stay near 0, got {world_pos:?}");
}

#[test]
fn configurable_break_force_and_torque_break_and_restore() {
    // Break force under gravity.
    let mut app = app();
    let support = app.world.spawn(fixed_body()).id();
    let actor = app
        .world
        .spawn((
            RigidBody3D::default(),
            Collider3D::default(),
            ConfigurableJoint3D {
                connected_body: binding(support),
                x_motion: JointMotion3D::Locked,
                y_motion: JointMotion3D::Locked,
                z_motion: JointMotion3D::Locked,
                angular_x_motion: JointMotion3D::Locked,
                angular_y_motion: JointMotion3D::Locked,
                angular_z_motion: JointMotion3D::Locked,
                break_force: 1.0,
                ..Default::default()
            },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);
    assert!(physics(&app).configurable_joint_handle(actor).is_some());

    for _ in 0..10 {
        app.tick_fixed_once();
    }
    let reaction = physics(&app).configurable_reaction(actor).unwrap();
    assert!(reaction.broken, "joint should break under gravity with break_force=1.0, got {reaction:?}");
    assert!(reaction.force > 1.0, "expected breaking force > 1.0, got {reaction:?}");
    assert!(physics(&app).configurable_joint_handle(actor).is_none());

    // Re-enabling restores the joint cleanly.
    app.world.get_mut::<ConfigurableJoint3D>(actor).unwrap().enabled = false;
    app.tick_fixed_once();
    assert!(physics(&app).configurable_reaction(actor).is_none());
    {
        let mut j = app.world.get_mut::<ConfigurableJoint3D>(actor).unwrap();
        j.break_force = 0.0;
        j.enabled = true;
    }
    sync_bodies_and_colliders_3d(&mut app.world);
    assert!(physics(&app).configurable_joint_handle(actor).is_some());

    // Explicit reset_broken_joint_3d also restores a torque-broken joint (cantilever arm under gravity).
    let mut torque_app = self::app();
    let t_support = torque_app.world.spawn(fixed_body()).id();
    let t_actor = torque_app
        .world
        .spawn((
            LocalTransform::from_translation(Vec3::X * 2.0),
            RigidBody3D::default(),
            Collider3D::default(),
            ConfigurableJoint3D {
                connected_body: binding(t_support),
                auto_configure_connected_anchor: false,
                local_anchor_a: [-2.0, 0.0, 0.0],
                local_anchor_b: [0.0, 0.0, 0.0],
                x_motion: JointMotion3D::Locked,
                y_motion: JointMotion3D::Locked,
                z_motion: JointMotion3D::Locked,
                angular_x_motion: JointMotion3D::Locked,
                angular_y_motion: JointMotion3D::Locked,
                angular_z_motion: JointMotion3D::Locked,
                break_force: 0.0,
                break_torque: 5.0,
                ..Default::default()
            },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut torque_app.world);
    for _ in 0..10 {
        torque_app.tick_fixed_once();
        if physics(&torque_app).configurable_reaction(t_actor).is_some_and(|r| r.broken) {
            break;
        }
    }
    let t_reaction = physics(&torque_app).configurable_reaction(t_actor).unwrap();
    assert!(t_reaction.broken && t_reaction.torque > 5.0, "expected torque break, got {t_reaction:?}");
    torque_app.world.get_mut::<ConfigurableJoint3D>(t_actor).unwrap().break_torque = 0.0;
    torque_app.world.resource_mut::<PhysicsWorld3D>().reset_broken_joint_3d(t_actor, JointKind3D::Configurable);
    sync_bodies_and_colliders_3d(&mut torque_app.world);
    assert!(physics(&torque_app).configurable_joint_handle(t_actor).is_some());
}

#[test]
fn configurable_serialization_round_trip_and_reflection() {
    assert_eq!(JointMotion3D::Locked.is_locked(), true);
    assert_eq!(JointMotion3D::Limited.is_limited(), true);
    assert_eq!(JointMotion3D::Free.is_free(), true);
    assert!(!JointDrive3D::default().is_active());

    assert_eq!(JointMotion3D::type_meta().name, "me.physics.JointMotion3D");
    assert_eq!(JointLinearLimit3D::type_meta().name, "me.physics.JointLinearLimit3D");
    assert!(JointLinearLimit3D::type_meta().is_pod);
    assert_eq!(JointAngularLimit3D::type_meta().name, "me.physics.JointAngularLimit3D");
    assert!(JointAngularLimit3D::type_meta().is_pod);
    assert_eq!(JointDrive3D::type_meta().name, "me.physics.JointDrive3D");
    assert!(JointDrive3D::type_meta().is_pod);
    assert_eq!(ConfigurableJoint3D::type_meta().name, "me.physics.ConfigurableJoint3D");

    let mut world = me_ecs::bevy_ecs::world::World::new();
    let dummy = world.spawn_empty().id();
    let joint = ConfigurableJoint3D {
        connected_body: RuntimeBodyBinding::Entity { entity: dummy, stable_id: 42 },
        x_motion: JointMotion3D::Limited,
        angular_y_motion: JointMotion3D::Locked,
        linear_limit_x: JointLinearLimit3D { min: -2.0, max: 3.0 },
        angular_limit_z: JointAngularLimit3D { min_deg: -15.0, max_deg: 60.0 },
        target_position: [1.0, 2.0, 3.0],
        target_rotation_deg: [10.0, 20.0, 30.0],
        x_drive: JointDrive3D { stiffness: 50.0, damping: 5.0, max_force: 250.0, model: JointSpringModel::AccelerationBased },
        limit_stiffness: 12.0,
        limit_damping: 1.5,
        break_force: 100.0,
        break_torque: 50.0,
        ..Default::default()
    };
    let archived = SerializedConfigurableJoint3D::from(joint);
    assert_eq!(archived.with_resolved_body(joint.connected_body), joint);
}

#[test]
fn configurable_pure_torque_matches_applied_torque_without_double_factor() {
    let mut app = app();
    let support = app.world.spawn(fixed_body()).id();
    let actor = app
        .world
        .spawn((
            dynamic_zero_g(),
            Collider3D::default(),
            ConfigurableJoint3D {
                connected_body: binding(support),
                auto_configure_connected_anchor: false,
                local_anchor_a: [0.0, 0.0, 0.0],
                local_anchor_b: [0.0, 0.0, 0.0],
                x_motion: JointMotion3D::Locked,
                y_motion: JointMotion3D::Locked,
                z_motion: JointMotion3D::Locked,
                angular_x_motion: JointMotion3D::Locked,
                angular_y_motion: JointMotion3D::Locked,
                angular_z_motion: JointMotion3D::Locked,
                ..Default::default()
            },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);

    let bh = physics(&app).body_handle(actor).unwrap();
    app.world.resource_mut::<PhysicsWorld3D>().rigid_body_set[bh].add_torque(Vec3::Y * 10.0, true);
    for _ in 0..8 {
        app.tick_fixed_once();
    }
    let reaction = physics(&app).configurable_reaction(actor).unwrap();
    assert!(
        (reaction.torque - 10.0).abs() <= 1.5,
        "expected pure torque reaction ~10.0 (within 15%, not 20.0), got {reaction:?}"
    );
}

#[test]
fn configurable_fixed_host_cantilever_breaks_on_torque() {
    let mut app = app();
    let anchor_body = app
        .world
        .spawn((LocalTransform::from_translation(Vec3::X * 2.0), RigidBody3D::default(), Collider3D::default()))
        .id();
    let fixed_host = app
        .world
        .spawn((
            fixed_body(),
            ConfigurableJoint3D {
                connected_body: binding(anchor_body),
                auto_configure_connected_anchor: false,
                local_anchor_a: [0.0, 0.0, 0.0],
                local_anchor_b: [-2.0, 0.0, 0.0],
                x_motion: JointMotion3D::Locked,
                y_motion: JointMotion3D::Locked,
                z_motion: JointMotion3D::Locked,
                angular_x_motion: JointMotion3D::Locked,
                angular_y_motion: JointMotion3D::Locked,
                angular_z_motion: JointMotion3D::Locked,
                break_torque: 5.0,
                ..Default::default()
            },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);

    for _ in 0..10 {
        app.tick_fixed_once();
        if physics(&app).configurable_reaction(fixed_host).is_some_and(|r| r.broken) {
            break;
        }
    }
    let reaction = physics(&app).configurable_reaction(fixed_host).unwrap();
    assert!(reaction.broken && reaction.torque > 5.0, "expected fixed-host cantilever torque break, got {reaction:?}");
}

#[test]
fn configurable_four_cantilevered_joints_report_accurate_torque() {
    let mut app = app();
    let support = app.world.spawn(fixed_body()).id();
    let mut actors = Vec::new();
    for i in 0..4 {
        let actor = app
            .world
            .spawn((
                LocalTransform::from_translation(Vec3::new(2.0, 0.0, i as f32 * 4.0)),
                RigidBody3D::default(),
                Collider3D::default(),
                ConfigurableJoint3D {
                    connected_body: binding(support),
                    auto_configure_connected_anchor: false,
                    local_anchor_a: [-2.0, 0.0, 0.0],
                    local_anchor_b: [0.0, 0.0, i as f32 * 4.0],
                    x_motion: JointMotion3D::Locked,
                    y_motion: JointMotion3D::Locked,
                    z_motion: JointMotion3D::Locked,
                    angular_x_motion: JointMotion3D::Locked,
                    angular_y_motion: JointMotion3D::Locked,
                    angular_z_motion: JointMotion3D::Locked,
                    ..Default::default()
                },
            ))
            .id();
        actors.push(actor);
    }
    sync_bodies_and_colliders_3d(&mut app.world);
    for _ in 0..8 {
        app.tick_fixed_once();
    }
    let bh = physics(&app).body_handle(actors[0]).unwrap();
    let expected = physics(&app).rigid_body_set[bh].mass() * 9.81 * 2.0;
    for (i, actor) in actors.into_iter().enumerate() {
        let reaction = physics(&app).configurable_reaction(actor).unwrap();
        assert!(
            (reaction.torque - expected).abs() <= expected * 0.2,
            "joint {i}: expected torque ~{expected:.2} (within 20%), got {reaction:?}"
        );
    }
}

#[test]
fn configurable_small_scale_axes_and_rewire_clears_broken_state() {
    let mut app = app();
    let support1 = app.world.spawn(fixed_body()).id();
    let support2 = app.world.spawn((LocalTransform::from_translation(Vec3::Z * 5.0), fixed_body())).id();
    let actor = app
        .world
        .spawn((
            LocalTransform::from_trs(Vec3::ZERO, me_base::Quat::IDENTITY, Vec3::splat(1e-4)),
            RigidBody3D::default(),
            Collider3D::default(),
            ConfigurableJoint3D {
                connected_body: binding(support1),
                local_axis_a: [0.0, 1e-3, 0.0],
                local_secondary_axis_a: [0.0, 0.0, 1e-3],
                x_motion: JointMotion3D::Locked,
                y_motion: JointMotion3D::Locked,
                z_motion: JointMotion3D::Locked,
                angular_x_motion: JointMotion3D::Locked,
                angular_y_motion: JointMotion3D::Locked,
                angular_z_motion: JointMotion3D::Locked,
                break_force: 1.0,
                ..Default::default()
            },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);

    let handle = physics(&app).configurable_joint_handle(actor).unwrap();
    let axis_x = physics(&app).impulse_joint_set.get(handle).unwrap().data.local_frame2.rotation * Vec3::X;
    assert!(axis_x.abs_diff_eq(Vec3::Y, 1e-3), "small-scale frame should align +X to +Y, got {axis_x:?}");

    // Normal-scale body verifies breaking under gravity and auto-clearing broken state on target rewire.
    let rewire_actor = app
        .world
        .spawn((
            RigidBody3D::default(),
            Collider3D::default(),
            ConfigurableJoint3D {
                connected_body: binding(support1),
                x_motion: JointMotion3D::Locked,
                y_motion: JointMotion3D::Locked,
                z_motion: JointMotion3D::Locked,
                angular_x_motion: JointMotion3D::Locked,
                angular_y_motion: JointMotion3D::Locked,
                angular_z_motion: JointMotion3D::Locked,
                break_force: 1.0,
                ..Default::default()
            },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);

    for _ in 0..10 {
        app.tick_fixed_once();
        if physics(&app).configurable_reaction(rewire_actor).is_some_and(|r| r.broken) {
            break;
        }
    }
    assert!(physics(&app).configurable_reaction(rewire_actor).is_some_and(|r| r.broken));

    // Rewiring to a different target entity clears the broken state automatically.
    {
        let mut j = app.world.get_mut::<ConfigurableJoint3D>(rewire_actor).unwrap();
        j.break_force = 0.0;
        j.connected_body = binding(support2);
    }
    sync_bodies_and_colliders_3d(&mut app.world);
    assert!(physics(&app).configurable_joint_handle(rewire_actor).is_some(), "rewired joint should clear broken state");
}
