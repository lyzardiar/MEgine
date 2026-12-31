use crate::*;
use crate::joints2d::{
    DistanceJoint2D, JointLinearLimits2D, JointLinearMotor2D, JointSpringModel, PrismaticJoint2D,
    SpringJoint2D,
};
use me_app::{App, Time};
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform};

fn app(gravity: [f32; 2]) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity });
    app
}

fn steps(app: &mut App, count: usize) {
    let dt = app.world.resource::<Time>().fixed_dt;
    for _ in 0..count {
        app.tick(dt);
    }
}

fn physics(app: &App) -> &PhysicsWorld2D {
    app.world.resource()
}

fn position(app: &App, entity: Entity) -> Vec2 {
    app.world.get::<LocalTransform>(entity).unwrap().translation_vec().truncate()
}

fn transform(position: Vec3, angle_deg: f32) -> LocalTransform {
    LocalTransform::from_trs(position, Quat::from_rotation_z(angle_deg.to_radians()), Vec3::ONE)
}

fn fixed_body(app: &mut App, position: Vec3, angle_deg: f32) -> Entity {
    app.world.spawn((
        RigidBody2D { kind: BodyKind::Fixed, ..Default::default() },
        Collider2D::default(),
        transform(position, angle_deg),
    )).id()
}

fn dynamic_ball(app: &mut App, position: Vec3, density: f32) -> Entity {
    app.world.spawn((
        RigidBody2D { linear_damping: 0.0, angular_damping: 0.0, ..Default::default() },
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.25 }, density, ..Default::default() },
        transform(position, 0.0),
    )).id()
}

fn binding(entity: Entity) -> RuntimeBodyBinding {
    RuntimeBodyBinding::Entity { entity, stable_id: 99 }
}

#[test]
fn distance_joint_2d_exact_pulls_and_pushes_and_auto_distance_locks() {
    // 1. Auto-configure distance locks initial separation across steps (pendulum under gravity).
    let mut sim = app([0.0, -9.81]);
    let anchor = fixed_body(&mut sim, Vec3::ZERO, 0.0);
    let bob = dynamic_ball(&mut sim, Vec3::new(3.0, 0.0, 0.0), 1.0);
    sim.world.entity_mut(bob).insert(DistanceJoint2D {
        connected_body: binding(anchor),
        ..Default::default()
    });
    sync_bodies_and_colliders_2d(&mut sim.world);
    let gizmo = effective_runtime_joint_gizmo_2d(&sim.world, bob, JointKind2D::Distance).unwrap();
    assert_eq!(gizmo.target_distance, Some(3.0));
    assert!(!gizmo.max_distance_only);
    assert!(physics(&sim).distance_joint_handle(bob).is_some());

    steps(&mut sim, 60);
    let dist_auto = physics(&sim).joint_distance(bob, JointKind2D::Distance).unwrap();
    assert!((dist_auto - 3.0).abs() < 0.08, "auto distance should stay locked near 3.0, got {dist_auto}");
    assert!(position(&sim, bob).y < -1.0, "bob should swing downward under gravity");
    let runtime_gizmo = effective_runtime_joint_gizmo_2d(&sim.world, bob, JointKind2D::Distance).unwrap();
    assert_eq!(runtime_gizmo.target_distance, Some(3.0));

    // 2. Pull: start farther than target distance (4.0 -> 2.0).
    let mut pull = app([0.0, 0.0]);
    let anchor_p = fixed_body(&mut pull, Vec3::ZERO, 0.0);
    let body_p = dynamic_ball(&mut pull, Vec3::new(4.0, 0.0, 0.0), 1.0);
    pull.world.entity_mut(body_p).insert(DistanceJoint2D {
        connected_body: binding(anchor_p),
        auto_configure_distance: false,
        distance: 2.0,
        ..Default::default()
    });
    steps(&mut pull, 20);
    let dist_pull = physics(&pull).joint_distance(body_p, JointKind2D::Distance).unwrap();
    assert!((dist_pull - 2.0).abs() < 0.08, "exact rod should pull 4.0 -> 2.0, got {dist_pull}");

    // 3. Push: start closer than target distance (1.0 -> 3.0).
    let mut push = app([0.0, 0.0]);
    let anchor_s = fixed_body(&mut push, Vec3::ZERO, 0.0);
    let body_s = dynamic_ball(&mut push, Vec3::new(1.0, 0.0, 0.0), 1.0);
    push.world.entity_mut(body_s).insert(DistanceJoint2D {
        connected_body: binding(anchor_s),
        auto_configure_distance: false,
        distance: 3.0,
        ..Default::default()
    });
    steps(&mut push, 20);
    let dist_push = physics(&push).joint_distance(body_s, JointKind2D::Distance).unwrap();
    assert!((dist_push - 3.0).abs() < 0.08, "exact rod should push 1.0 -> 3.0, got {dist_push}");

    // 4. Zero-distance edge case pins anchors together.
    let mut zero = app([0.0, -9.81]);
    let anchor_z = fixed_body(&mut zero, Vec3::ZERO, 0.0);
    let body_z = dynamic_ball(&mut zero, Vec3::new(1.5, 0.0, 0.0), 1.0);
    zero.world.entity_mut(body_z).insert(DistanceJoint2D {
        connected_body: binding(anchor_z),
        auto_configure_distance: false,
        distance: 0.0,
        ..Default::default()
    });
    steps(&mut zero, 30);
    let dist_zero = physics(&zero).joint_distance(body_z, JointKind2D::Distance).unwrap();
    assert!(dist_zero < 0.05, "zero-distance joint should pin anchors, got {dist_zero}");
}

#[test]
fn distance_joint_2d_max_distance_only_allows_slack_and_stops_stretch() {
    let mut sim = app([0.0, -9.81]);
    let anchor = fixed_body(&mut sim, Vec3::ZERO, 0.0);
    let ball = dynamic_ball(&mut sim, Vec3::new(0.0, 2.0, 0.0), 1.0);
    sim.world.entity_mut(ball).insert(DistanceJoint2D {
        connected_body: binding(anchor),
        auto_configure_distance: false,
        distance: 3.0,
        max_distance_only: true,
        ..Default::default()
    });
    sync_bodies_and_colliders_2d(&mut sim.world);
    let gizmo = effective_runtime_joint_gizmo_2d(&sim.world, ball, JointKind2D::Distance).unwrap();
    assert!(gizmo.max_distance_only);
    assert_eq!(gizmo.target_distance, Some(3.0));

    // Falls freely while inside the rope length (slack allowed).
    steps(&mut sim, 30);
    let y_mid = position(&sim, ball).y;
    assert!(y_mid < 1.0, "rope should allow slack fall inside max distance, got y={y_mid}");
    assert!(physics(&sim).joint_distance(ball, JointKind2D::Distance).unwrap() < 3.0);

    // After falling further, rope clamps maximum stretch at 3.0.
    steps(&mut sim, 90);
    let dist = physics(&sim).joint_distance(ball, JointKind2D::Distance).unwrap();
    assert!(dist <= 3.12, "rope should prevent stretching beyond 3.0, got {dist}");
    assert!(position(&sim, ball).y < -2.5, "ball should hang near y=-3.0, got {}", position(&sim, ball).y);
}

#[test]
fn spring_joint_2d_oscillates_settles_and_zero_stiffness_is_limp() {
    // 1. Stretched spring pulls back and settles near rest length.
    let mut sim = app([0.0, 0.0]);
    let anchor = fixed_body(&mut sim, Vec3::ZERO, 0.0);
    let body = dynamic_ball(&mut sim, Vec3::new(4.0, 0.0, 0.0), 1.0);
    sim.world.entity_mut(body).insert(SpringJoint2D {
        connected_body: binding(anchor),
        auto_configure_distance: false,
        rest_length: 2.0,
        stiffness: 40.0,
        damping: 3.0,
        spring_model: JointSpringModel::ForceBased,
        ..Default::default()
    });
    sync_bodies_and_colliders_2d(&mut sim.world);
    assert!(physics(&sim).spring_joint_handle(body).is_some());
    assert_eq!(effective_runtime_joint_gizmo_2d(&sim.world, body, JointKind2D::Spring).unwrap().target_distance, Some(2.0));

    let mut min_dist = f32::MAX;
    for _ in 0..90 {
        steps(&mut sim, 1);
        min_dist = min_dist.min(physics(&sim).joint_distance(body, JointKind2D::Spring).unwrap());
    }
    assert!(min_dist < 2.0, "underdamped spring should overshoot below rest length 2.0, min={min_dist}");
    steps(&mut sim, 180);
    let settled = physics(&sim).joint_distance(body, JointKind2D::Spring).unwrap();
    assert!((settled - 2.0).abs() < 0.15, "spring should settle near 2.0, got {settled}");

    // 2. ForceBased vs AccelerationBased on heavy body.
    let measure = |model: JointSpringModel| {
        let mut s = app([0.0, 0.0]);
        let a = fixed_body(&mut s, Vec3::ZERO, 0.0);
        let b = dynamic_ball(&mut s, Vec3::new(4.0, 0.0, 0.0), 20.0);
        s.world.entity_mut(b).insert(SpringJoint2D {
            connected_body: binding(a),
            auto_configure_distance: false,
            rest_length: 2.0,
            stiffness: 10.0,
            damping: 0.5,
            spring_model: model,
            ..Default::default()
        });
        steps(&mut s, 10);
        4.0 - position(&s, b).x
    };
    let travel_force = measure(JointSpringModel::ForceBased);
    let travel_accel = measure(JointSpringModel::AccelerationBased);
    assert!(travel_accel > travel_force * 2.0, "accel={travel_accel} should exceed force={travel_force} on heavy mass");

    // 3. Zero stiffness and zero damping must be completely limp (no CFM=0 velocity lock).
    let mut limp = app([0.0, -9.81]);
    let anchor_l = fixed_body(&mut limp, Vec3::ZERO, 0.0);
    let attached = dynamic_ball(&mut limp, Vec3::new(0.0, -1.0, 0.0), 1.0);
    let free = dynamic_ball(&mut limp, Vec3::new(5.0, -1.0, 0.0), 1.0);
    limp.world.entity_mut(attached).insert(SpringJoint2D {
        connected_body: binding(anchor_l),
        auto_configure_distance: false,
        rest_length: 1.0,
        stiffness: 0.0,
        damping: 0.0,
        ..Default::default()
    });
    steps(&mut limp, 30);
    let y_attached = position(&limp, attached).y;
    let y_free = position(&limp, free).y;
    assert!((y_attached - y_free).abs() < 0.05, "limp spring should match free fall: attached={y_attached}, free={y_free}");
}

#[test]
fn prismatic_joint_2d_slides_only_along_axis_with_limits_and_motor() {
    let mut sim = app([0.0, -9.81]);
    let rail = fixed_body(&mut sim, Vec3::ZERO, 0.0);
    let slider = dynamic_ball(&mut sim, Vec3::ZERO, 1.0);
    sim.world.get_mut::<LocalTransform>(slider).unwrap().rotation = Quat::from_rotation_z(30.0_f32.to_radians()).to_array();
    sim.world.entity_mut(slider).insert(PrismaticJoint2D {
        connected_body: binding(rail),
        local_axis: [1.0, 0.0],
        use_limits: true,
        limits: JointLinearLimits2D { min_distance: -1.5, max_distance: 2.0 },
        use_motor: true,
        motor: JointLinearMotor2D { target_speed: 3.0, max_force: 1000.0 },
        ..Default::default()
    });
    sync_bodies_and_colliders_2d(&mut sim.world);
    let handle = physics(&sim).prismatic_joint_handle(slider).unwrap();
    let gizmo = effective_runtime_joint_gizmo_2d(&sim.world, slider, JointKind2D::Prismatic).unwrap();
    let expected_axis = Vec2::from_angle(30.0_f32.to_radians());
    assert!(gizmo.world_axis_a.distance(expected_axis) < 1e-4);
    assert!(gizmo.world_axis_b.unwrap().distance(expected_axis) < 1e-4);
    assert_eq!(gizmo.linear_limits, Some(JointLinearLimits2D { min_distance: -1.5, max_distance: 2.0 }));

    // Drive forward to max limit.
    steps(&mut sim, 20);
    assert!(physics(&sim).prismatic_speed(slider).unwrap() > 1.0);
    steps(&mut sim, 100);
    let pos_max = physics(&sim).prismatic_position(slider).unwrap();
    assert!((pos_max - 2.0).abs() < 0.08, "motor should stop at max limit 2.0, got {pos_max}");
    let offset = position(&sim, slider);
    let perp = offset.perp_dot(expected_axis).abs();
    assert!(perp < 0.02, "perpendicular drift must stay locked near 0, got {perp}");
    let angle = sim.world.get::<LocalTransform>(slider).unwrap().rotation_quat().to_euler(me_base::EulerRot::XYZ).2.to_degrees();
    assert!((angle - 30.0).abs() < 0.5, "rotation must stay locked near 30 deg, got {angle}");

    // Reverse motor to min limit.
    sim.world.get_mut::<PrismaticJoint2D>(slider).unwrap().motor.target_speed = -3.0;
    steps(&mut sim, 150);
    let pos_min = physics(&sim).prismatic_position(slider).unwrap();
    assert!((pos_min + 1.5).abs() < 0.08, "motor should stop at min limit -1.5, got {pos_min}");
    assert_eq!(physics(&sim).prismatic_joint_handle(slider), Some(handle));

    // Hot-edit limits tighter and confirm handle is preserved and body is pulled into range.
    sim.world.get_mut::<PrismaticJoint2D>(slider).unwrap().limits = JointLinearLimits2D { min_distance: -0.5, max_distance: 0.5 };
    steps(&mut sim, 30);
    let pos_tight = physics(&sim).prismatic_position(slider).unwrap();
    assert!(pos_tight >= -0.58 && pos_tight <= 0.58, "hot-edited limit should clamp body, got {pos_tight}");
    assert_eq!(physics(&sim).prismatic_joint_handle(slider), Some(handle));
}

#[test]
fn extended_joints_2d_contact_filtering_and_cleanup() {
    let mut sim = app([0.0, -9.81]);
    let b = fixed_body(&mut sim, Vec3::ZERO, 0.0);
    let a = fixed_body(&mut sim, Vec3::new(0.2, 0.0, 0.0), 0.0);
    sim.world.get_mut::<RigidBody2D>(a).unwrap().kind = BodyKind::Dynamic;
    sim.world.entity_mut(a).insert(DistanceJoint2D {
        connected_body: binding(b),
        collide_connected: false,
        auto_configure_distance: false,
        distance: 0.2,
        ..Default::default()
    });
    steps(&mut sim, 2);
    let a_col = physics(&sim).collider_handles(a).next().unwrap();
    let b_col = physics(&sim).collider_handles(b).next().unwrap();
    let has_contact = |s: &App| {
        physics(s).narrow_phase.contact_pair(a_col, b_col).is_some_and(|pair| pair.has_any_active_contact())
    };
    assert!(!has_contact(&sim), "collide_connected=false should block solid contact");

    sim.world.get_mut::<DistanceJoint2D>(a).unwrap().collide_connected = true;
    steps(&mut sim, 1);
    assert!(has_contact(&sim), "collide_connected=true should reopen solid contact");

    // Remove each extended joint type and verify cleanup + wake.
    let body = physics(&sim).body_handle(a).unwrap();
    sim.world.resource_mut::<PhysicsWorld2D>().rigid_body_set[body].sleep();
    sim.world.entity_mut(a).remove::<DistanceJoint2D>();
    steps(&mut sim, 1);
    assert_eq!(physics(&sim).joint_count(), 0);
    assert_eq!(physics(&sim).distance_joint_handle(a), None);
    assert_eq!(physics(&sim).joint_distance(a, JointKind2D::Distance), None);
    assert!(!physics(&sim).rigid_body_set[body].is_sleeping());

    sim.world.entity_mut(a).insert((
        SpringJoint2D { connected_body: binding(b), ..Default::default() },
        PrismaticJoint2D { connected_body: binding(b), ..Default::default() },
    ));
    sync_bodies_and_colliders_2d(&mut sim.world);
    assert_eq!(physics(&sim).joint_count(), 2);
    assert!(physics(&sim).spring_joint_handle(a).is_some());
    assert!(physics(&sim).prismatic_joint_handle(a).is_some());

    sim.world.entity_mut(a).remove::<SpringJoint2D>();
    sim.world.entity_mut(a).remove::<PrismaticJoint2D>();
    sync_bodies_and_colliders_2d(&mut sim.world);
    assert_eq!(physics(&sim).joint_count(), 0);
    assert_eq!(physics(&sim).spring_joint_handle(a), None);
    assert_eq!(physics(&sim).prismatic_joint_handle(a), None);
    assert_eq!(physics(&sim).prismatic_position(a), None);
    assert_eq!(physics(&sim).prismatic_speed(a), None);

    // Despawning connected body marks all 3 extended bindings Missing(stable_id).
    sim.world.entity_mut(a).insert((
        DistanceJoint2D { connected_body: binding(b), ..Default::default() },
        SpringJoint2D { connected_body: binding(b), ..Default::default() },
        PrismaticJoint2D { connected_body: binding(b), ..Default::default() },
    ));
    sync_bodies_and_colliders_2d(&mut sim.world);
    assert_eq!(physics(&sim).joint_count(), 3);
    sim.world.despawn(b);
    sync_bodies_and_colliders_2d(&mut sim.world);
    assert_eq!(physics(&sim).joint_count(), 0);
    assert_eq!(sim.world.get::<DistanceJoint2D>(a).unwrap().connected_body, RuntimeBodyBinding::Missing(99));
    assert_eq!(sim.world.get::<SpringJoint2D>(a).unwrap().connected_body, RuntimeBodyBinding::Missing(99));
    assert_eq!(sim.world.get::<PrismaticJoint2D>(a).unwrap().connected_body, RuntimeBodyBinding::Missing(99));
}
