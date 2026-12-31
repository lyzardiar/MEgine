use super::*;
use crate::joints3d::{
    DistanceJoint3D, JointLinearLimits3D, JointLinearMotor3D, JointSpringModel, PrismaticJoint3D,
    SerializedDistanceJoint3D, SerializedPrismaticJoint3D, SerializedSpringJoint3D,
    SpringJoint3D,
};
use me_base::{Quat, ReflectedType, Vec3};
use me_ecs::{Entity, LocalTransform, SceneActive};

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app
}

fn physics(app: &App) -> &PhysicsWorld3D { app.world.resource() }

fn events(app: &App) -> &PhysicsEvents3D { app.world.resource() }

fn binding(entity: Entity) -> RuntimeBodyBinding {
    RuntimeBodyBinding::Entity { entity, stable_id: 77 }
}

fn fixed_body() -> RigidBody3D {
    RigidBody3D { kind: BodyKind::Fixed, ..Default::default() }
}

fn test_body() -> RigidBody3D {
    RigidBody3D { gravity_scale: 0.0, linear_damping: 0.0, angular_damping: 0.0, ..Default::default() }
}

fn pos(app: &App, entity: Entity) -> Vec3 {
    Vec3::from_array(app.world.get::<LocalTransform>(entity).unwrap().translation)
}

fn sleep(app: &mut App, entity: Entity) {
    let handle = physics(app).body_handle(entity).unwrap();
    app.world.resource_mut::<PhysicsWorld3D>().rigid_body_set[handle].sleep();
}

#[test]
fn distance_joint_3d_exact_pulls_and_pushes_and_auto_distance_locks() {
    let defaults = DistanceJoint3D::default();
    assert!(!defaults.auto_configure_connected_anchor);
    assert!(defaults.auto_configure_distance);
    assert!(!defaults.max_distance_only);

    let mut app = app();
    let support = app.world.spawn(fixed_body()).id();
    let joint = DistanceJoint3D { connected_body: binding(support), ..Default::default() };
    let actor = app.world.spawn((
        LocalTransform::from_translation(Vec3::X * 2.0),
        test_body(),
        Collider3D::default(),
        joint,
    )).id();
    sync_bodies_and_colliders_3d(&mut app.world);

    let handle = physics(&app).distance_joint_handle(actor).unwrap();
    assert!((physics(&app).joint_distance(actor, JointKind3D::Distance).unwrap() - 2.0).abs() < 1e-4);
    let gizmo = effective_runtime_joint_gizmo_3d(&app.world, actor, JointKind3D::Distance).unwrap();
    assert_eq!(gizmo.target_distance, Some(2.0));
    assert!(!gizmo.max_distance_only);

    // Pulls when velocity pushes farther away.
    app.world.resource_mut::<PhysicsWorld3D>().set_body_velocity(actor, Vec3::X * 5.0);
    for _ in 0..30 { app.tick_fixed_once(); }
    let d_pull = physics(&app).joint_distance(actor, JointKind3D::Distance).unwrap();
    assert!((d_pull - 2.0).abs() < 0.08, "distance rod should pull back to 2.0, got {d_pull}");

    // Pushes when velocity drives closer together.
    app.world.resource_mut::<PhysicsWorld3D>().set_body_velocity(actor, Vec3::NEG_X * 5.0);
    for _ in 0..30 { app.tick_fixed_once(); }
    let d_push = physics(&app).joint_distance(actor, JointKind3D::Distance).unwrap();
    assert!((d_push - 2.0).abs() < 0.08, "distance rod should push out to 2.0, got {d_push}");

    // Locked auto-distance must not drift during simulation.
    let gizmo_after = effective_runtime_joint_gizmo_3d(&app.world, actor, JointKind3D::Distance).unwrap();
    assert_eq!(gizmo_after.target_distance, Some(2.0));
    assert_eq!(physics(&app).distance_joint_handle(actor), Some(handle));

    // Hot-editing authored distance updates the retained joint in place.
    {
        let mut edited = app.world.get_mut::<DistanceJoint3D>(actor).unwrap();
        edited.auto_configure_distance = false;
        edited.distance = 3.0;
    }
    for _ in 0..45 { app.tick_fixed_once(); }
    assert_eq!(physics(&app).distance_joint_handle(actor), Some(handle));
    let d_edit = physics(&app).joint_distance(actor, JointKind3D::Distance).unwrap();
    assert!((d_edit - 3.0).abs() < 0.1, "edited distance should reach 3.0, got {d_edit}");

    // Zero-distance pin edge case locks all linear axes under gravity.
    let mut pin_app = self::app();
    let pin_support = pin_app.world.spawn(fixed_body()).id();
    let pin_actor = pin_app.world.spawn((
        RigidBody3D::default(),
        Collider3D::default(),
        DistanceJoint3D {
            connected_body: binding(pin_support),
            auto_configure_distance: false,
            distance: 0.0,
            ..Default::default()
        },
    )).id();
    for _ in 0..30 { pin_app.tick_fixed_once(); }
    let d_pin = physics(&pin_app).joint_distance(pin_actor, JointKind3D::Distance).unwrap();
    assert!(d_pin < 0.05, "zero-distance joint should pin anchors together, got {d_pin}");
}

#[test]
fn distance_joint_3d_max_distance_only_allows_slack_and_stops_stretch() {
    let mut app = app();
    let support = app.world.spawn(fixed_body()).id();
    let actor = app.world.spawn((
        LocalTransform::from_translation(Vec3::X * 1.5),
        test_body(),
        Collider3D::default(),
        DistanceJoint3D {
            connected_body: binding(support),
            auto_configure_distance: false,
            distance: 2.0,
            max_distance_only: true,
            ..Default::default()
        },
    )).id();
    sync_bodies_and_colliders_3d(&mut app.world);
    let gizmo = effective_runtime_joint_gizmo_3d(&app.world, actor, JointKind3D::Distance).unwrap();
    assert!(gizmo.max_distance_only);
    assert_eq!(gizmo.target_distance, Some(2.0));

    // Inward motion should slack freely below 1.5.
    app.world.resource_mut::<PhysicsWorld3D>().set_body_velocity(actor, Vec3::NEG_X * 2.0);
    for _ in 0..20 { app.tick_fixed_once(); }
    let d_slack = physics(&app).joint_distance(actor, JointKind3D::Distance).unwrap();
    assert!(d_slack < 1.1, "rope should allow slack below 1.5, got {d_slack}");

    // Outward motion must stop at max distance 2.0.
    app.world.resource_mut::<PhysicsWorld3D>().set_body_velocity(actor, Vec3::X * 4.0);
    for _ in 0..60 { app.tick_fixed_once(); }
    let d_max = physics(&app).joint_distance(actor, JointKind3D::Distance).unwrap();
    assert!(d_max <= 2.1 && d_max >= 1.85, "rope should stop stretch near 2.0, got {d_max}");
}

#[test]
fn spring_joint_3d_oscillates_settles_and_zero_stiffness_is_limp() {
    let defaults = SpringJoint3D::default();
    assert!(!defaults.auto_configure_connected_anchor);
    assert!(defaults.auto_configure_distance);
    assert_eq!(defaults.spring_model, JointSpringModel::ForceBased);

    // ForceBased spring pulls, overshoots rest length, and settles.
    for model in [JointSpringModel::ForceBased, JointSpringModel::AccelerationBased] {
        let mut app = app();
        let support = app.world.spawn(fixed_body()).id();
        let actor = app.world.spawn((
            LocalTransform::from_translation(Vec3::X * 3.0),
            test_body(),
            Collider3D::default(),
            SpringJoint3D {
                connected_body: binding(support),
                auto_configure_distance: false,
                rest_length: 1.0,
                stiffness: 40.0,
                damping: if model == JointSpringModel::ForceBased { 1.5 } else { 3.0 },
                spring_model: model,
                ..Default::default()
            },
        )).id();
        sync_bodies_and_colliders_3d(&mut app.world);
        let mut min_d = f32::MAX;
        for _ in 0..240 {
            app.tick_fixed_once();
            let d = physics(&app).joint_distance(actor, JointKind3D::Spring).unwrap();
            min_d = min_d.min(d);
        }
        let settled = physics(&app).joint_distance(actor, JointKind3D::Spring).unwrap();
        assert!(min_d < 0.95, "{model:?} spring should oscillate past rest length 1.0, min={min_d}");
        assert!((settled - 1.0).abs() < 0.2, "{model:?} spring should settle near 1.0, got {settled}");
    }

    // Zero stiffness and damping must behave as limp (no Rapier cfm == 0 velocity lock).
    let mut limp_app = app();
    let limp_support = limp_app.world.spawn(fixed_body()).id();
    let limp_actor = limp_app.world.spawn((
        LocalTransform::from_translation(Vec3::X * 1.0),
        test_body(),
        Collider3D::default(),
        SpringJoint3D {
            connected_body: binding(limp_support),
            auto_configure_distance: false,
            rest_length: 1.0,
            stiffness: 0.0,
            damping: 0.0,
            spring_model: JointSpringModel::ForceBased,
            ..Default::default()
        },
    )).id();
    sync_bodies_and_colliders_3d(&mut limp_app.world);
    assert!(limp_app.world.resource::<PhysicsWorld3D>().spring_joint_handle(limp_actor).is_some());
    limp_app.world.resource_mut::<PhysicsWorld3D>().set_body_velocity(limp_actor, Vec3::X * 2.0);
    for _ in 0..15 { limp_app.tick_fixed_once(); }
    let d_limp = physics(&limp_app).joint_distance(limp_actor, JointKind3D::Spring).unwrap();
    assert!(d_limp > 1.35, "zero-stiffness/damping spring must move freely, got {d_limp}");
}

#[test]
fn prismatic_joint_3d_slides_only_along_axis_with_limits_and_motor() {
    let defaults = PrismaticJoint3D::default();
    assert!(defaults.auto_configure_connected_anchor);

    let axis = Vec3::new(1.0, 1.0, 0.0).normalize();
    for (speed, limit) in [(2.0, 1.5), (-2.0, -1.0)] {
        let mut app = app();
        let support = app.world.spawn(fixed_body()).id();
        let joint = PrismaticJoint3D {
            connected_body: binding(support),
            local_axis_a: axis.to_array(),
            use_limits: true,
            limits: JointLinearLimits3D { min_distance: -1.0, max_distance: 1.5 },
            use_motor: true,
            motor: JointLinearMotor3D { target_speed: speed, max_force: 200.0 },
            ..Default::default()
        };
        let actor = app.world.spawn((test_body(), Collider3D::default(), joint)).id();
        sync_bodies_and_colliders_3d(&mut app.world);

        let handle = physics(&app).prismatic_joint_handle(actor).unwrap();
        let gizmo = effective_runtime_joint_gizmo_3d(&app.world, actor, JointKind3D::Prismatic).unwrap();
        assert_eq!(gizmo.linear_limits, Some(joint.limits));
        assert!(gizmo.world_axis_a.distance(gizmo.world_axis_b.unwrap()) < 1e-5);
        let q_err = (gizmo.world_frame_a - gizmo.world_frame_b.unwrap())
            .length()
            .min((gizmo.world_frame_a + gizmo.world_frame_b.unwrap()).length());
        assert!(q_err < 1e-5, "auto-aligned prismatic frames should match, err={q_err}");

        // Lateral and angular disturbances must stay locked.
        let lateral = Vec3::Z;
        let body_handle = physics(&app).body_handle(actor).unwrap();
        {
            let world = &mut *app.world.resource_mut::<PhysicsWorld3D>();
            world.rigid_body_set[body_handle].apply_impulse(lateral * 5.0, true);
            world.rigid_body_set[body_handle].apply_torque_impulse(Vec3::new(3.0, -2.0, 4.0), true);
        }
        for _ in 0..5 { app.tick_fixed_once(); }
        let mid_speed = physics(&app).prismatic_speed(actor).unwrap();
        assert!(mid_speed * speed.signum() > 0.5, "motor speed={mid_speed}, target={speed}");

        for _ in 0..90 { app.tick_fixed_once(); }
        let slide = physics(&app).prismatic_position(actor).unwrap();
        let p = pos(&app, actor);
        let lateral_offset = (p - axis * p.dot(axis)).length();
        let rot = app.world.get::<LocalTransform>(actor).unwrap().rotation_quat();
        let rot_err = (rot - Quat::IDENTITY).length().min((rot + Quat::IDENTITY).length());
        assert!((slide - limit).abs() < 0.08, "slide={slide}, limit={limit}");
        assert!(lateral_offset < 0.05, "lateral_offset={lateral_offset}");
        assert!(rot_err < 0.05, "rot_err={rot_err}");
        assert_eq!(physics(&app).prismatic_joint_handle(actor), Some(handle));

        // Hot-edit: reverse motor to 0 and disable motor; handle remains retained.
        app.world.get_mut::<PrismaticJoint3D>(actor).unwrap().motor.target_speed = 0.0;
        for _ in 0..10 { app.tick_fixed_once(); }
        assert!(physics(&app).prismatic_speed(actor).unwrap().abs() < 0.15);
        app.world.get_mut::<PrismaticJoint3D>(actor).unwrap().use_motor = false;
        app.world.get_mut::<PrismaticJoint3D>(actor).unwrap().limits.max_distance = 2.0;
        app.tick_fixed_once();
        assert_eq!(physics(&app).prismatic_joint_handle(actor), Some(handle));
        let updated = effective_runtime_joint_gizmo_3d(&app.world, actor, JointKind3D::Prismatic).unwrap();
        assert_eq!(updated.linear_limits.unwrap().max_distance, 2.0);
    }
}

#[test]
fn extended_joints_3d_contact_filtering_and_cleanup() {
    let mut app = app();
    let support = app.world.spawn((fixed_body(), Collider3D::default(), SceneActive(true))).id();
    let actor = app.world.spawn((
        LocalTransform::from_translation(Vec3::X * 0.65),
        RigidBody3D::default(),
        Collider3D::default(),
        DistanceJoint3D { connected_body: binding(support), collide_connected: true, ..Default::default() },
        SpringJoint3D { connected_body: binding(support), collide_connected: true, ..Default::default() },
        PrismaticJoint3D { connected_body: binding(support), collide_connected: true, ..Default::default() },
    )).id();
    app.tick_fixed_once();
    assert_eq!(physics(&app).joint_count(), 3);
    assert_eq!(events(&app).collisions.iter().map(|e| e.kind).collect::<Vec<_>>(), [PhysicsEventKind::Enter]);
    let d_h = physics(&app).distance_joint_handle(actor).unwrap();
    let s_h = physics(&app).spring_joint_handle(actor).unwrap();
    let p_h = physics(&app).prismatic_joint_handle(actor).unwrap();

    // Turning off collide_connected on any joint between the pair suppresses solid contact.
    app.world.get_mut::<DistanceJoint3D>(actor).unwrap().collide_connected = false;
    app.tick_fixed_once();
    assert_eq!(events(&app).collisions.iter().map(|e| e.kind).collect::<Vec<_>>(), [PhysicsEventKind::Exit]);
    assert_eq!(physics(&app).distance_joint_handle(actor), Some(d_h));
    assert_eq!(physics(&app).spring_joint_handle(actor), Some(s_h));
    assert_eq!(physics(&app).prismatic_joint_handle(actor), Some(p_h));

    // Disabling, removing, and despawning clean up handles and write back Missing bindings.
    sleep(&mut app, actor);
    app.world.get_mut::<DistanceJoint3D>(actor).unwrap().enabled = false;
    app.world.entity_mut(actor).remove::<SpringJoint3D>();
    app.tick_fixed_once();
    assert_eq!(physics(&app).joint_count(), 1);
    assert!(physics(&app).distance_joint_handle(actor).is_none());
    assert!(physics(&app).spring_joint_handle(actor).is_none());
    assert!(physics(&app).prismatic_joint_handle(actor).is_some());

    app.world.get_mut::<DistanceJoint3D>(actor).unwrap().enabled = true;
    app.world.entity_mut(actor).insert(SpringJoint3D { connected_body: binding(support), ..Default::default() });
    sync_bodies_and_colliders_3d(&mut app.world);
    assert_eq!(physics(&app).joint_count(), 3);

    assert!(app.world.despawn(support));
    app.tick_fixed_once();
    assert_eq!(physics(&app).joint_count(), 0);
    assert_eq!(app.world.get::<DistanceJoint3D>(actor).unwrap().connected_body, RuntimeBodyBinding::Missing(77));
    assert_eq!(app.world.get::<SpringJoint3D>(actor).unwrap().connected_body, RuntimeBodyBinding::Missing(77));
    assert_eq!(app.world.get::<PrismaticJoint3D>(actor).unwrap().connected_body, RuntimeBodyBinding::Missing(77));

    // Reflection metadata & serialized archive round-trips.
    assert_eq!(JointLinearLimits3D::type_meta().name, "me.physics.JointLinearLimits3D");
    assert!(JointLinearLimits3D::type_meta().is_pod);
    assert_eq!(JointLinearMotor3D::type_meta().name, "me.physics.JointLinearMotor3D");
    assert!(JointLinearMotor3D::type_meta().is_pod);
    assert_eq!(JointSpringModel::type_meta().name, "me.physics.JointSpringModel");
    assert_eq!(DistanceJoint3D::type_meta().name, "me.physics.DistanceJoint3D");
    assert_eq!(SpringJoint3D::type_meta().name, "me.physics.SpringJoint3D");
    assert_eq!(PrismaticJoint3D::type_meta().name, "me.physics.PrismaticJoint3D");

    let d = DistanceJoint3D { connected_body: binding(actor), distance: 2.5, max_distance_only: true, ..Default::default() };
    assert_eq!(SerializedDistanceJoint3D::from(d).with_resolved_body(binding(actor)), d);
    let s = SpringJoint3D { connected_body: binding(actor), stiffness: 55.0, spring_model: JointSpringModel::AccelerationBased, ..Default::default() };
    assert_eq!(SerializedSpringJoint3D::from(s).with_resolved_body(binding(actor)), s);
    let p = PrismaticJoint3D { connected_body: binding(actor), use_limits: true, use_motor: true, ..Default::default() };
    assert_eq!(SerializedPrismaticJoint3D::from(p).with_resolved_body(binding(actor)), p);
}
