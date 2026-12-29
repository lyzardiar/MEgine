use super::*;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive};
use rapier3d::prelude::JointAxis;

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app
}

fn physics(app: &App) -> &PhysicsWorld3D { app.world.resource() }

fn events(app: &App) -> &PhysicsEvents3D { app.world.resource() }

fn binding(entity: Entity) -> RuntimeBodyBinding { RuntimeBodyBinding::Entity { entity, stable_id: 42 } }

fn fixed_body() -> RigidBody3D { RigidBody3D { kind: BodyKind::Fixed, ..Default::default() } }

fn test_body() -> RigidBody3D { RigidBody3D { gravity_scale: 0.0, angular_damping: 0.0, ..Default::default() } }

fn position_y(app: &App, entity: Entity) -> f32 { app.world.get::<LocalTransform>(entity).unwrap().translation[1] }

fn sleep(app: &mut App, entity: Entity) {
    let handle = physics(app).body_handle(entity).unwrap();
    app.world.resource_mut::<PhysicsWorld3D>().rigid_body_set[handle].sleep();
}

fn signed_limits_and_motor() {
    let mut achieved = [0.0; 2];
    for (index, (speed, limit)) in [(120.0, 35.0), (-120.0, -20.0)].into_iter().enumerate() {
        let mut app = app();
        let support = app.world.spawn(fixed_body()).id();
        let hinge = HingeJoint3D { connected_body: binding(support), use_limits: true,
            limits: JointAngleLimits3D { min_angle_deg: -20.0, max_angle_deg: 35.0 }, use_motor: true,
            motor: JointMotor3D { target_speed_deg: speed, max_torque: 10.0 }, ..Default::default() };
        let actor = app.world.spawn((test_body(), Collider3D::default(), hinge)).id();
        sync_bodies_and_colliders_3d(&mut app.world);
        let handle = physics(&app).hinge_joint_handle(actor).unwrap();
        assert!(physics(&app).hinge_angle_deg(actor).unwrap().abs() < 1e-5);
        for _ in 0..5 { app.tick_fixed_once(); }
        let angular_speed = physics(&app).hinge_angular_speed_deg(actor).unwrap();
        assert!(angular_speed * speed.signum() > 20.0, "motor speed {angular_speed}, target {speed}");
        for _ in 0..70 { app.tick_fixed_once(); }
        let world = physics(&app);
        let start_angle = world.hinge_angle_deg(actor).unwrap();
        let dt = world.integration_parameters.dt;
        let substep_dt = dt / world.integration_parameters.num_solver_iterations as f32;
        let body = &world.rigid_body_set[world.body_handle(actor).unwrap()];
        let inertia = body.mass_properties().local_mprops.principal_inertia().x;
        // Just inside the stop, Rapier can apply one full motor impulse before activating the unilateral limit.
        let motor_step_speed = (hinge.motor.max_torque * substep_dt / inertia).to_degrees();
        const SETTLED_FRAMES: usize = 32;
        let mut angle = start_angle;
        for _ in 0..SETTLED_FRAMES {
            app.tick_fixed_once();
            angle = physics(&app).hinge_angle_deg(actor).unwrap();
            let angular_speed = physics(&app).hinge_angular_speed_deg(actor).unwrap();
            assert!((angle - limit).abs() < 0.6 && angular_speed.abs() < motor_step_speed + 2.0,
                "angle {angle}, speed {angular_speed}, limit {limit}, one substep {motor_step_speed}");
        }
        let drift_speed = (angle - start_angle).abs() / (dt * SETTLED_FRAMES as f32);
        assert!(drift_speed < 2.0, "angle {angle}, drift {drift_speed}, limit {limit}");
        achieved[index] = angle;

        app.world.get_mut::<HingeJoint3D>(actor).unwrap().motor.target_speed_deg = 0.0;
        for _ in 0..8 { app.tick_fixed_once(); }
        assert!(physics(&app).hinge_angular_speed_deg(actor).unwrap().abs() < 2.0);
        app.world.get_mut::<HingeJoint3D>(actor).unwrap().use_motor = false;
        for _ in 0..8 {
            app.tick_fixed_once();
            let angular_speed = physics(&app).hinge_angular_speed_deg(actor).unwrap();
            assert!(angular_speed.abs() < 2.0, "unpowered hinge speed {angular_speed}, limit {limit}");
        }
        assert_eq!(physics(&app).hinge_joint_handle(actor), Some(handle));
    }

    let mut unpowered = Vec::new();
    for use_motor in [false, true] {
        let mut app = app();
        let support = app.world.spawn(fixed_body()).id();
        let local = LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_y(0.4), Vec3::ONE);
        let initial_axis = local.rotation_quat() * Vec3::Z;
        let body = RigidBody3D { angular_velocity: (initial_axis * 2.0).to_array(), ..test_body() };
        let hinge = HingeJoint3D { connected_body: binding(support), local_axis_a: Vec3::Z.to_array(), reference_angle_deg: 10.0,
            use_motor, motor: JointMotor3D { target_speed_deg: -900.0, max_torque: 0.0 }, ..Default::default() };
        let actor = app.world.spawn((local, body, Collider3D::default(), hinge)).id();
        sync_bodies_and_colliders_3d(&mut app.world);
        assert!((physics(&app).hinge_angle_deg(actor).unwrap() + 10.0).abs() < 1e-4);
        for _ in 0..12 { app.tick_fixed_once(); }
        unpowered.push((physics(&app).hinge_angle_deg(actor).unwrap(), physics(&app).hinge_angular_speed_deg(actor).unwrap()));
    }
    assert_eq!(unpowered[0], unpowered[1]);
    assert!((unpowered[0].0 - (0.4_f32.to_degrees() - 10.0)).abs() < 0.1 && (unpowered[0].1 - 2.0_f32.to_degrees()).abs() < 0.1);
    println!("hinge limits: {:.2}, {:.2} deg; zero-torque speed: {:.2} deg/s", achieved[0], achieved[1], unpowered[0].1);
}

fn shared_frame_and_scale_recovery() {
    let mut app = app();
    let parent_pose = LocalTransform::from_trs(Vec3::Y, Quat::from_rotation_z(0.7), Vec3::new(-2.0, 3.0, 4.0));
    let parent = app.world.spawn(parent_pose).id();
    let support = app.world.spawn((fixed_body(), LocalTransform::from_trs(Vec3::X, Quat::from_rotation_x(0.37), Vec3::new(2.0, -3.0, 1.0)))).id();
    let hinge = HingeJoint3D { connected_body: binding(support), local_anchor_a: [0.5, 1.0, 0.5], local_axis_a: [1.0, 2.0, 3.0], ..Default::default() };
    let child_pose = LocalTransform::from_trs(Vec3::Z, Quat::from_rotation_y(0.25), Vec3::new(1.0, 0.5, 1.5));
    let actor = app.world.spawn((ParentEntity(parent), test_body(), child_pose, Collider3D::default(), hinge)).id();
    let preview = effective_joint_gizmo_3d(&app.world, actor, JointKind3D::Hinge).unwrap();
    let point = joint_anchor_local_to_world_3d(&app.world, actor, hinge.local_anchor_a).unwrap();
    let local = joint_anchor_world_to_local_3d(&app.world, actor, point).unwrap();
    assert!(Vec3::from_array(local).distance(Vec3::from_array(hinge.local_anchor_a)) < 1e-5);
    let matrix = parent_pose.to_affine() * child_pose.to_affine();
    let x = -Vec3::from(matrix.matrix3.x_axis).normalize();
    let y = Vec3::from(matrix.matrix3.y_axis);
    let y = (y - x * x.dot(y)).normalize();
    let z = x.cross(y);
    let signed_scale = Vec3::new(-Vec3::from(matrix.matrix3.x_axis).length(), Vec3::from(matrix.matrix3.y_axis).length(), Vec3::from(matrix.matrix3.z_axis).length());
    let offset = signed_scale * Vec3::from_array(hinge.local_anchor_a);
    assert!(point.distance(Vec3::from(matrix.translation) + x * offset.x + y * offset.y + z * offset.z) < 1e-5);

    sync_bodies_and_colliders_3d(&mut app.world);
    assert_eq!(physics(&app).rigid_body_count(), 2);
    assert!(events(&app).ordered.is_empty());
    let runtime = effective_runtime_joint_gizmo_3d(&app.world, actor, JointKind3D::Hinge).unwrap();
    assert!(runtime.active && preview.active);
    assert!(runtime.world_anchor_a.distance(point) < 1e-5);
    assert!(runtime.world_anchor_a.distance(runtime.world_anchor_b.unwrap()) < 1e-5);
    assert!(runtime.world_axis_a.distance(runtime.world_axis_b.unwrap()) < 1e-5);
    assert!(runtime.world_axis_a.distance(preview.world_axis_a) < 1e-5);

    let previous = physics(&app).hinge_joint_handle(actor).unwrap();
    let body = physics(&app).body_handle(actor).unwrap();
    let original_rotation = *physics(&app).rigid_body_set[body].rotation();
    app.world.resource_mut::<PhysicsWorld3D>().rigid_body_set[body].set_angvel(runtime.world_axis_a, true);
    app.tick_fixed_once();
    let solved_rotation = *physics(&app).rigid_body_set[body].rotation();
    let collider = app.world.get::<Collider3D>(actor).unwrap();
    let written_rotation = effective_collider_3d(&app.world, actor, collider).unwrap().rotation;
    assert!((original_rotation - solved_rotation).length() > 1e-4);
    assert!((written_rotation - solved_rotation).length().min((written_rotation + solved_rotation).length()) < 1e-5);

    app.world.get_mut::<LocalTransform>(parent).unwrap().scale = [1e-6; 3];
    app.tick_fixed_once();
    assert!(physics(&app).hinge_joint_handle(actor).is_none());
    assert_eq!(physics(&app).joint_count(), 0);
    assert_eq!(*app.world.get::<HingeJoint3D>(actor).unwrap(), hinge);
    assert!(joint_anchor_world_to_local_3d(&app.world, actor, point).is_none());
    app.world.get_mut::<LocalTransform>(parent).unwrap().scale = parent_pose.scale;
    sync_bodies_and_colliders_3d(&mut app.world);
    assert_ne!(physics(&app).hinge_joint_handle(actor).unwrap(), previous);
}

fn authored_values_survive_effective_fallbacks() {
    let mut app = app();
    let support = app.world.spawn(fixed_body()).id();
    let fixed = FixedJoint3D { connected_body: binding(support), auto_configure_connected_anchor: false,
        reference_rotation: [0.0, 0.0, f32::MAX, f32::MAX], ..Default::default() };
    let hinge = HingeJoint3D { connected_body: binding(support), auto_configure_connected_anchor: false,
        local_anchor_a: [f32::NAN, f32::MAX, 2.0], local_axis_a: [f32::MAX, f32::MAX, 0.0], local_axis_b: [0.0; 3],
        reference_angle_deg: f32::INFINITY, use_limits: true, limits: JointAngleLimits3D { min_angle_deg: f32::NAN, max_angle_deg: -230.0 },
        use_motor: true, motor: JointMotor3D { target_speed_deg: f32::INFINITY, max_torque: -1.0 }, ..Default::default() };
    let actor = app.world.spawn((LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(2.0)), fixed, hinge)).id();
    sync_bodies_and_colliders_3d(&mut app.world);
    let world = physics(&app);
    let hinge_data = &world.impulse_joint_set.get(world.hinge_joint_handle(actor).unwrap()).unwrap().data;
    assert_eq!(hinge_data.local_frame2.translation, Vec3::Z * 4.0);
    assert!((hinge_data.local_frame2.rotation * Vec3::X).distance(Vec3::new(1.0, 1.0, 0.0).normalize()) < 1e-5);
    assert!((hinge_data.local_frame1.rotation * Vec3::X).distance(Vec3::X) < 1e-5);
    let limits = hinge_data.limits(JointAxis::AngX).unwrap();
    assert_eq!([limits.min, limits.max], [-45.0_f32.to_radians(); 2]);
    assert!(hinge_data.motor(JointAxis::AngX).is_none());
    let fixed_data = &world.impulse_joint_set.get(world.fixed_joint_handle(actor).unwrap()).unwrap().data;
    assert!((fixed_data.local_frame1.rotation * Vec3::X).distance(Vec3::Y) < 1e-5);
    assert_eq!(*app.world.get::<FixedJoint3D>(actor).unwrap(), fixed);
    let authored = app.world.get::<HingeJoint3D>(actor).unwrap();
    assert!(authored.local_anchor_a[0].is_nan() && authored.reference_angle_deg.is_infinite() && authored.limits.min_angle_deg.is_nan());
    assert_eq!(authored.motor.max_torque, -1.0);
    let archived = SerializedFixedJoint3D::from(fixed);
    assert_eq!(archived.connected_body, SerializedBodyBinding::Entity(42));
    assert_eq!(archived.with_resolved_body(binding(support)), fixed);
}

fn retained_joint_handles_and_cleanup() {
    let mut app = app();
    let support = app.world.spawn((fixed_body(), SceneActive(true))).id();
    let actor = app.world.spawn((LocalTransform::from_translation(Vec3::Y * 3.0), RigidBody3D::default(), Collider3D::default(),
        FixedJoint3D { connected_body: binding(support), ..Default::default() },
        HingeJoint3D { connected_body: binding(support), ..Default::default() })).id();
    sync_bodies_and_colliders_3d(&mut app.world);
    let fixed = physics(&app).fixed_joint_handle(actor).unwrap();
    let hinge = physics(&app).hinge_joint_handle(actor).unwrap();
    assert_eq!(physics(&app).joint_count(), 2);
    let initial = effective_runtime_joint_gizmo_3d(&app.world, actor, JointKind3D::Fixed).unwrap();
    for (body, kind) in [(support, BodyKind::KinematicPosition), (actor, BodyKind::KinematicPosition),
        (support, BodyKind::Fixed), (actor, BodyKind::Dynamic)] {
        let old_body = physics(&app).body_handle(body).unwrap();
        app.world.get_mut::<RigidBody3D>(body).unwrap().kind = kind;
        app.tick_fixed_once();
        let world = physics(&app);
        assert_eq!(world.rigid_body_count(), 2);
        assert_ne!(world.body_handle(body).unwrap(), old_body);
        assert_eq!(world.body_entity(old_body), None);
        assert_eq!(world.fixed_joint_handle(actor), Some(fixed));
        assert_eq!(world.hinge_joint_handle(actor), Some(hinge));
        for handle in [fixed, hinge] {
            let joint = world.impulse_joint_set.get(handle).unwrap();
            assert_eq!(Some(joint.body1()), world.body_handle(support));
            assert_eq!(Some(joint.body2()), world.body_handle(actor));
        }
    }
    assert!((position_y(&app, actor) - 3.0).abs() < 1e-4);
    let runtime = effective_runtime_joint_gizmo_3d(&app.world, actor, JointKind3D::Fixed).unwrap();
    assert_eq!((runtime.local_anchor_b, runtime.reference_rotation), (initial.local_anchor_b, initial.reference_rotation));

    sleep(&mut app, actor);
    app.world.get_mut::<FixedJoint3D>(actor).unwrap().enabled = false;
    app.world.entity_mut(actor).remove::<HingeJoint3D>();
    let y = position_y(&app, actor);
    app.tick_fixed_once();
    assert_eq!(physics(&app).joint_count(), 0);
    assert!(physics(&app).impulse_joint_set.get(fixed).is_none() && physics(&app).impulse_joint_set.get(hinge).is_none());
    assert!(position_y(&app, actor) < y);

    app.world.get_mut::<FixedJoint3D>(actor).unwrap().enabled = true;
    sync_bodies_and_colliders_3d(&mut app.world);
    assert_eq!(physics(&app).joint_count(), 1);
    for inactive_by_scene in [true, false] {
        sleep(&mut app, actor);
        if inactive_by_scene { app.world.get_mut::<SceneActive>(support).unwrap().0 = false; }
        else { app.world.get_mut::<RigidBody3D>(support).unwrap().enabled = false; }
        let y = position_y(&app, actor);
        app.tick_fixed_once();
        assert_eq!(physics(&app).joint_count(), 0);
        assert!(position_y(&app, actor) < y);
        assert_eq!(app.world.get::<FixedJoint3D>(actor).unwrap().connected_body, binding(support));
        app.world.get_mut::<SceneActive>(support).unwrap().0 = true;
        app.world.get_mut::<RigidBody3D>(support).unwrap().enabled = true;
        sync_bodies_and_colliders_3d(&mut app.world);
        assert_eq!(physics(&app).joint_count(), 1);
    }
    sleep(&mut app, actor);
    let y = position_y(&app, actor);
    assert!(app.world.despawn(support));
    app.tick_fixed_once();
    assert_eq!(physics(&app).joint_count(), 0);
    assert!(position_y(&app, actor) < y);
    assert_eq!(app.world.get::<FixedJoint3D>(actor).unwrap().connected_body, RuntimeBodyBinding::Missing(42));
}

fn contact_exit_and_sensor_isolation() {
    let mut app = app();
    let support = app.world.spawn((fixed_body(), Collider3D::default())).id();
    let actor = app.world.spawn((LocalTransform::from_translation(Vec3::X * 0.65), test_body(), Collider3D::default(),
        FixedJoint3D { connected_body: binding(support), collide_connected: true, ..Default::default() })).id();
    app.tick_fixed_once();
    assert_eq!(events(&app).collisions.iter().map(|event| event.kind).collect::<Vec<_>>(), [PhysicsEventKind::Enter]);
    let handle = physics(&app).fixed_joint_handle(actor).unwrap();

    app.world.get_mut::<FixedJoint3D>(actor).unwrap().collide_connected = false;
    app.tick_fixed_once();
    assert_eq!(events(&app).collisions.iter().map(|event| event.kind).collect::<Vec<_>>(), [PhysicsEventKind::Exit]);
    assert!(events(&app).triggers.is_empty());
    assert_eq!(physics(&app).fixed_joint_handle(actor), Some(handle));
    app.tick_fixed_once();
    assert!(events(&app).ordered.is_empty());
    assert_eq!(physics(&app).interaction_counts(actor), (0, 0));

    app.world.get_mut::<Collider3D>(actor).unwrap().is_sensor = true;
    app.tick_fixed_once();
    assert_eq!(events(&app).triggers, [TriggerEvent3D { kind: PhysicsEventKind::Enter, sensor: actor, other: support }]);
    assert!(events(&app).collisions.is_empty());
    for enabled in [true, false] {
        app.world.get_mut::<FixedJoint3D>(actor).unwrap().collide_connected = enabled;
        app.tick_fixed_once();
        assert!(events(&app).ordered.is_empty());
        assert_eq!(physics(&app).interaction_counts(actor), (0, 1));
    }
    app.world.get_mut::<Collider3D>(actor).unwrap().is_sensor = false;
    app.tick_fixed_once();
    assert_eq!(events(&app).triggers, [TriggerEvent3D { kind: PhysicsEventKind::Exit, sensor: actor, other: support }]);
    assert!(events(&app).collisions.is_empty());
    app.world.get_mut::<FixedJoint3D>(actor).unwrap().collide_connected = true;
    app.tick_fixed_once();
    assert_eq!(events(&app).collisions.iter().map(|event| event.kind).collect::<Vec<_>>(), [PhysicsEventKind::Enter]);
}

#[test]
fn physics_3d_joint_fixed_step_contract() {
    signed_limits_and_motor();
    shared_frame_and_scale_recovery();
    authored_values_survive_effective_fallbacks();
    retained_joint_handles_and_cleanup();
    contact_exit_and_sensor_isolation();
    println!("3D joints: F0 frames, body rebuild, same-step cleanup, collision Exit and sensor continuity");
}
