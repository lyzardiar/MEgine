use crate::*;
use me_app::App;
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{LocalTransform, Name, ParentEntity, WorldTransform};

fn spawn_floor(app: &mut App) {
    app.world.spawn((
        LocalTransform::from_translation(Vec3::new(0.0, -0.5, 0.0)),
        WorldTransform::IDENTITY,
        RigidBody3D {
            kind: BodyKind::Fixed,
            ..Default::default()
        },
        Collider3D {
            shape: ColliderShape3D::Cuboid {
                half_extents: Vec3::new(200.0, 0.5, 200.0),
            },
            friction: 0.9,
            ..Default::default()
        },
    ));
}

fn spawn_vehicle(app: &mut App) -> (me_ecs::Entity, me_ecs::Entity) {
    // 2.0 * 1.0 * 4.0 = 8 m^3; density 150 kg/m^3 -> 1200 kg chassis.
    let vehicle_entity = app
        .world
        .spawn((
            LocalTransform::from_translation(Vec3::new(0.0, 1.0, 0.0)),
            WorldTransform::IDENTITY,
            RigidBody3D {
                kind: BodyKind::Dynamic,
                linear_damping: 0.05,
                angular_damping: 0.3,
                can_sleep: false,
                ..Default::default()
            },
            Collider3D {
                shape: ColliderShape3D::Cuboid {
                    half_extents: Vec3::new(0.9, 0.4, 2.0),
                },
                density: 187.5,
                ..Default::default()
            },
            Vehicle3D::default(),
        ))
        .id();

    let wheel_fl = app
        .world
        .spawn((
            Name::new("Wheel_FL"),
            ParentEntity(vehicle_entity),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ))
        .id();
    (vehicle_entity, wheel_fl)
}

#[test]
fn wave12_ackermann_steering_symmetry_and_inner_sharper() {
    let (l0, r0) = ackermann_steer_angles(0.0, 0.5, 2.6, 1.6, 1.0);
    assert_eq!(l0, 0.0);
    assert_eq!(r0, 0.0);

    let (lr, rr) = ackermann_steer_angles(0.8, 0.55, 2.6, 1.6, 1.0);
    assert!(lr > 0.0 && rr > 0.0, "right turn should yield positive angles: ({lr}, {rr})");
    assert!(rr.abs() > lr.abs(), "inner right wheel must steer sharper: left={lr}, right={rr}");

    let (ll, rl) = ackermann_steer_angles(-0.8, 0.55, 2.6, 1.6, 1.0);
    assert!(ll < 0.0 && rl < 0.0, "left turn should yield negative angles: ({ll}, {rl})");
    assert!((ll + rr).abs() < 1e-5 && (rl + lr).abs() < 1e-5, "left/right steering must be symmetric");

    let (lp, rp) = ackermann_steer_angles(0.6, 0.5, 2.6, 1.6, 0.0);
    assert!((lp - rp).abs() < 1e-6, "ackermann_factor=0 should yield parallel steering");
}

#[test]
fn wave12_pacejka_curve_and_friction_ellipse_bound() {
    let d = 4000.0;
    let f0 = pacejka_magic_formula(0.0, 8.5, 1.65, d, 0.92);
    let f_pos = pacejka_magic_formula(0.15, 8.5, 1.65, d, 0.92);
    let f_neg = pacejka_magic_formula(-0.15, 8.5, 1.65, d, 0.92);
    assert!(f0.abs() < 1e-4);
    assert!(f_pos > 0.0 && f_pos <= d + 1e-2);
    assert!((f_pos + f_neg).abs() < 1e-2, "Pacejka curve must be odd-symmetric");

    let mut vehicle = Vehicle3D::default();
    vehicle.throttle = 1.0;
    vehicle.steer = 1.0;
    let (_impulses, runtime) = solve_vehicle_step(
        &vehicle,
        None,
        Vec3::new(0.0, 0.7, 0.0),
        Quat::IDENTITY,
        1200.0,
        1.0 / 60.0,
        |_pt| Vec3::new(12.0, 0.0, -20.0),
        |origin, dir, _max_toi| {
            let t = -origin.y / dir.y;
            Some(VehicleWheelHit3D {
                toi: t,
                point: origin + dir * t,
                normal: Vec3::Y,
            })
        },
    );
    assert_eq!(runtime.grounded_wheels, 4);
    for (w, s) in vehicle.wheels.iter().zip(runtime.wheels.iter()) {
        let f_max = s.suspension_force * w.tire_grip;
        let mag = (s.longitudinal_force * s.longitudinal_force + s.lateral_force * s.lateral_force).sqrt();
        assert!(mag <= f_max + 1.0, "tire force {mag} exceeded friction ellipse limit {f_max}");
    }
}

#[test]
fn wave12_vehicle_settles_drives_steers_brakes_and_syncs_wheels() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    spawn_floor(&mut app);
    let (car, wheel_fl) = spawn_vehicle(&mut app);

    // Settle onto floor.
    for _ in 0..90 {
        app.tick(1.0 / 60.0);
    }
    let settled_rt = app.world.get::<VehicleRuntime3D>(car).expect("runtime attached");
    assert_eq!(settled_rt.grounded_wheels, 4, "all 4 wheels should be grounded after settling");
    assert!(settled_rt.speed_mps.abs() < 0.2, "parked car must not drift or oscillate: {}", settled_rt.speed_mps);
    let fl_local = app.world.get::<LocalTransform>(wheel_fl).unwrap();
    assert!(fl_local.translation[1] < 0.0, "visual wheel FL should hang below connection point: {:?}", fl_local.translation);

    // Drive forward.
    app.world.get_mut::<Vehicle3D>(car).unwrap().throttle = 1.0;
    let start_z = app.world.get::<LocalTransform>(car).unwrap().translation[2];
    for _ in 0..120 {
        app.tick(1.0 / 60.0);
    }
    let drive_rt = app.world.get::<VehicleRuntime3D>(car).unwrap().clone();
    let drive_pos = app.world.get::<LocalTransform>(car).unwrap().translation;
    assert!(drive_rt.speed_mps > 3.0, "expected positive forward speed, got {}", drive_rt.speed_mps);
    assert!(drive_pos[2] < start_z - 2.0, "car should move forward along -Z: start={start_z}, now={}", drive_pos[2]);

    // Steer right -> chassis yaw should change cleanly.
    let yaw_before = Quat::from_array(app.world.get::<LocalTransform>(car).unwrap().rotation).to_euler(me_base::EulerRot::YXZ).0;
    {
        let mut v = app.world.get_mut::<Vehicle3D>(car).unwrap();
        v.steer = 0.7;
    }
    for _ in 0..60 {
        app.tick(1.0 / 60.0);
    }
    let yaw_after = Quat::from_array(app.world.get::<LocalTransform>(car).unwrap().rotation).to_euler(me_base::EulerRot::YXZ).0;
    assert!((yaw_after - yaw_before).abs() > 0.08, "steering should rotate chassis yaw: before={yaw_before}, after={yaw_after}");

    // Brake -> speed drops significantly.
    let speed_before_brake = app.world.get::<VehicleRuntime3D>(car).unwrap().speed_mps;
    {
        let mut v = app.world.get_mut::<Vehicle3D>(car).unwrap();
        v.throttle = 0.0;
        v.brake = 1.0;
        v.steer = 0.0;
    }
    for _ in 0..90 {
        app.tick(1.0 / 60.0);
    }
    let speed_after_brake = app.world.get::<VehicleRuntime3D>(car).unwrap().speed_mps;
    assert!(speed_after_brake < speed_before_brake * 0.5, "braking should cut speed: before={speed_before_brake}, after={speed_after_brake}");
}

#[test]
fn wave12_vehicle_anti_roll_counters_asymmetric_bump() {
    let vehicle = Vehicle3D::default();
    let (_impulses, runtime) = solve_vehicle_step(
        &vehicle,
        None,
        Vec3::new(0.0, 0.7, 0.0),
        Quat::IDENTITY,
        1200.0,
        1.0 / 60.0,
        |_pt| Vec3::ZERO,
        |origin, dir, _max_toi| {
            // Left wheels hit a raised bump (y = 0.2), right wheels stay at y = 0.0.
            let ground_y = if origin.x < 0.0 { 0.2 } else { 0.0 };
            let t = (ground_y - origin.y) / dir.y;
            Some(VehicleWheelHit3D {
                toi: t,
                point: origin + dir * t,
                normal: Vec3::Y,
            })
        },
    );
    let fl_ar = runtime.wheels[0].anti_roll_force;
    let fr_ar = runtime.wheels[1].anti_roll_force;
    assert!(fl_ar > 0.0, "compressed left wheel should receive upward anti-roll force: {fl_ar}");
    assert!(fr_ar < 0.0, "extended right wheel should receive downward anti-roll force: {fr_ar}");
    assert!((fl_ar + fr_ar).abs() < 1e-3, "anti-roll pair forces should cancel: {fl_ar}, {fr_ar}");
}

#[test]
fn wave12_cloth_xpbd_pin_wind_sphere_collision_and_normals() {
    let cloth = Cloth3D {
        columns: 10,
        rows: 10,
        wind_velocity: [6.0, 0.0, 5.0],
        wind_turbulence: 0.5,
        ..Cloth3D::default()
    };
    let (rest_verts, rest_idx) = cloth.build_rest_mesh();
    assert_eq!(rest_verts.len(), 100);
    assert_eq!(rest_idx.len(), 9 * 9 * 6);

    let world_mat = Mat4::from_translation(Vec3::new(0.0, 3.0, 0.0));
    let mut state = cloth.build_xpbd_state(world_mat);
    let initial_top: Vec<Vec3> = (0..10).map(|i| state.positions[i]).collect();

    let sphere_center = Vec3::new(0.0, 2.0, 0.45);
    let sphere_radius = 0.4;
    let colliders = vec![ColliderPrimitive3D {
        entity: me_ecs::Entity::PLACEHOLDER,
        position: sphere_center,
        rotation: Quat::IDENTITY,
        shape: ColliderPrimitiveShape3D::Ball { radius: sphere_radius },
    }];
    let params = XpbdStepParams {
        substeps: cloth.substeps,
        damping: cloth.damping,
        gravity_scale: cloth.gravity_scale,
        wind_velocity: Vec3::from_array(cloth.wind_velocity),
        wind_turbulence: cloth.wind_turbulence,
        friction: 0.3,
        restitution: 0.0,
        collision_margin: cloth.collision_margin,
        ground_plane_y: None,
        is_cloth: true,
    };

    for _ in 0..90 {
        step_xpbd(&mut state, &params, world_mat, Vec3::new(0.0, -9.81, 0.0), &colliders, |_, _| None, 1.0 / 60.0);
    }

    // Top edge stays pinned.
    for (i, expected) in initial_top.iter().enumerate() {
        assert!((state.positions[i] - *expected).length() < 1e-4, "pinned vertex {i} drifted");
    }
    // Wind pushes bottom edge forward (+Z) and right (+X).
    let avg_bottom_z: f32 = (90..100).map(|i| state.positions[i].z).sum::<f32>() / 10.0;
    assert!(avg_bottom_z > 0.2, "wind should push cloth along +Z, got {avg_bottom_z}");

    // No vertex penetrates the sphere collider.
    let min_dist = sphere_radius + cloth.collision_margin - 1e-3;
    for (i, &p) in state.positions.iter().enumerate() {
        let d = (p - sphere_center).length();
        assert!(d >= min_dist, "vertex {i} penetrated sphere collider: dist={d} < {min_dist}");
    }

    // Normals remain finite and unit-length.
    let verts = state.build_cooked_vertices();
    for v in &verts {
        let n = Vec3::from_array(v.normal);
        assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-3, "invalid normal: {n:?}");
    }
}

#[test]
fn wave12_softbody_box_and_sphere_preserve_volume_and_take_impulse() {
    for shape in [
        SoftBodyShape::Box {
            half_extents: [0.5, 0.5, 0.5],
            subdivisions: [2, 2, 2],
        },
        SoftBodyShape::Sphere {
            radius: 0.5,
            rings: 8,
            sectors: 12,
        },
    ] {
        let sb = SoftBody3D {
            shape,
            ground_plane_y: Some(0.0),
            restitution: 0.25,
            ..SoftBody3D::default()
        };
        let world_mat = Mat4::from_translation(Vec3::new(0.0, 2.5, 0.0));
        let mut state = sb.build_xpbd_state(world_mat);
        let rest_vol = state.total_rest_volume();
        assert!(rest_vol > 0.1, "shape {shape:?} should have positive rest volume, got {rest_vol}");
        for c in &state.volume_constraints {
            assert!(c.rest_volume > 0.0, "every tet must have positive rest volume");
        }

        let params = XpbdStepParams {
            substeps: sb.substeps,
            damping: sb.damping,
            gravity_scale: sb.gravity_scale,
            wind_velocity: Vec3::ZERO,
            wind_turbulence: 0.0,
            friction: sb.friction,
            restitution: sb.restitution,
            collision_margin: sb.collision_margin,
            ground_plane_y: sb.ground_plane_y,
            is_cloth: false,
        };

        let mut min_ratio = f32::INFINITY;
        for _ in 0..120 {
            step_xpbd(&mut state, &params, world_mat, Vec3::new(0.0, -9.81, 0.0), &[], |_, _| None, 1.0 / 60.0);
            let vol = state.total_signed_volume();
            assert!(vol.is_finite(), "volume became non-finite for {shape:?}");
            min_ratio = min_ratio.min(vol / rest_vol);
        }
        assert!(min_ratio > 0.6, "soft body {shape:?} collapsed: min volume ratio={min_ratio:.3}");
        assert!(state.center_of_mass().y < 1.5, "soft body should fall onto ground plane");

        let com_before = state.center_of_mass();
        state.add_impulse(Vec3::new(20.0, 0.0, 0.0));
        for _ in 0..20 {
            step_xpbd(&mut state, &params, world_mat, Vec3::new(0.0, -9.81, 0.0), &[], |_, _| None, 1.0 / 60.0);
        }
        let com_after = state.center_of_mass();
        assert!(com_after.x > com_before.x + 0.2, "impulse should shift COM along +X: {com_before:?} -> {com_after:?}");
    }
}

#[test]
fn wave12_collider_primitives_snapshot_and_serde_roundtrip() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);

    let ball = app.world.spawn((
        LocalTransform::from_translation(Vec3::new(0.0, 1.0, 0.0)),
        WorldTransform::IDENTITY,
        Collider3D { shape: ColliderShape3D::Ball { radius: 0.7 }, ..Default::default() },
    )).id();
    let box_e = app.world.spawn((
        LocalTransform::from_translation(Vec3::new(3.0, 1.0, 0.0)),
        WorldTransform::IDENTITY,
        Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(0.5, 0.6, 0.7) }, ..Default::default() },
    )).id();
    let cap_x = app.world.spawn((
        LocalTransform::from_translation(Vec3::new(6.0, 1.0, 0.0)),
        WorldTransform::IDENTITY,
        Collider3D { shape: ColliderShape3D::CapsuleX { half_height: 0.8, radius: 0.2 }, ..Default::default() },
    )).id();
    let cap_y = app.world.spawn((
        LocalTransform::from_translation(Vec3::new(9.0, 1.0, 0.0)),
        WorldTransform::IDENTITY,
        Collider3D { shape: ColliderShape3D::CapsuleY { half_height: 0.8, radius: 0.2 }, ..Default::default() },
    )).id();
    let cap_z = app.world.spawn((
        LocalTransform::from_translation(Vec3::new(12.0, 1.0, 0.0)),
        WorldTransform::IDENTITY,
        Collider3D { shape: ColliderShape3D::CapsuleZ { half_height: 0.8, radius: 0.2 }, ..Default::default() },
    )).id();
    let sensor = app.world.spawn((
        LocalTransform::from_translation(Vec3::new(15.0, 1.0, 0.0)),
        WorldTransform::IDENTITY,
        Collider3D { is_sensor: true, ..Default::default() },
    )).id();

    sync_bodies_and_colliders_3d(&mut app.world);
    let snap = app.world.resource::<PhysicsWorld3D>().collider_primitives_snapshot(Some(ball));
    assert!(!snap.iter().any(|p| p.entity == ball), "excluded entity must be skipped");
    assert!(!snap.iter().any(|p| p.entity == sensor), "sensor must be skipped");
    assert!(snap.iter().any(|p| p.entity == box_e && matches!(p.shape, ColliderPrimitiveShape3D::Cuboid { .. })));
    assert!(snap.iter().any(|p| p.entity == cap_x && matches!(p.shape, ColliderPrimitiveShape3D::CapsuleX { .. })));
    assert!(snap.iter().any(|p| p.entity == cap_y && matches!(p.shape, ColliderPrimitiveShape3D::CapsuleY { .. })));
    assert!(snap.iter().any(|p| p.entity == cap_z && matches!(p.shape, ColliderPrimitiveShape3D::CapsuleZ { .. })));

    let v = Vehicle3D::default();
    let vb = rkyv::to_bytes::<rkyv::rancor::Error>(&v).unwrap();
    assert_eq!(rkyv::from_bytes::<Vehicle3D, rkyv::rancor::Error>(&vb).unwrap(), v);

    let c = Cloth3D::default();
    let cb = rkyv::to_bytes::<rkyv::rancor::Error>(&c).unwrap();
    assert_eq!(rkyv::from_bytes::<Cloth3D, rkyv::rancor::Error>(&cb).unwrap(), c);

    let s = SoftBody3D::default();
    let sb = rkyv::to_bytes::<rkyv::rancor::Error>(&s).unwrap();
    assert_eq!(rkyv::from_bytes::<SoftBody3D, rkyv::rancor::Error>(&sb).unwrap(), s);
}

#[test]
fn wave12_scaled_cloth_and_softbody_use_world_rest_metrics() {
    let scale_mat = Mat4::from_scale_rotation_translation(
        Vec3::splat(2.0),
        Quat::IDENTITY,
        Vec3::new(0.0, 4.0, 0.0),
    );

    // Cloth3D 2x scale: every rest_len is doubled and stays stable (no implosion/explosion).
    let cloth = Cloth3D {
        columns: 6,
        rows: 6,
        wind_velocity: [0.0; 3],
        wind_turbulence: 0.0,
        ..Cloth3D::default()
    };
    let unit_cloth = cloth.build_xpbd_state(Mat4::IDENTITY);
    let scaled_cloth = cloth.build_xpbd_state(scale_mat);
    for (u, s) in unit_cloth.distance_constraints.iter().zip(&scaled_cloth.distance_constraints) {
        assert!((s.rest_len - u.rest_len * 2.0).abs() < 1e-4);
    }
    let cloth_params = XpbdStepParams {
        substeps: cloth.substeps,
        damping: cloth.damping,
        gravity_scale: 0.0,
        wind_velocity: Vec3::ZERO,
        wind_turbulence: 0.0,
        friction: 0.0,
        restitution: 0.0,
        collision_margin: 0.0,
        ground_plane_y: None,
        is_cloth: true,
    };
    let mut sim_cloth = scaled_cloth.clone();
    step_xpbd(&mut sim_cloth, &cloth_params, scale_mat, Vec3::ZERO, &[], |_, _| None, 1.0 / 60.0);
    for (orig, now) in scaled_cloth.positions.iter().zip(&sim_cloth.positions) {
        assert!((*now - *orig).length() < 1e-4, "scaled cloth shifted at rest");
    }

    // SoftBody3D 2x scale: volume scales by 2^3 = 8 and stays preserved under stepping.
    let sb = SoftBody3D {
        shape: SoftBodyShape::Box {
            half_extents: [0.5, 0.5, 0.5],
            subdivisions: [2, 2, 2],
        },
        ground_plane_y: Some(0.0),
        ..SoftBody3D::default()
    };
    let unit_sb = sb.build_xpbd_state(Mat4::IDENTITY);
    let mut scaled_sb = sb.build_xpbd_state(scale_mat);
    let expected_vol = unit_sb.total_rest_volume() * 8.0;
    assert!((scaled_sb.total_rest_volume() - expected_vol).abs() < 1e-3);
    let sb_params = XpbdStepParams {
        substeps: sb.substeps,
        damping: sb.damping,
        gravity_scale: sb.gravity_scale,
        wind_velocity: Vec3::ZERO,
        wind_turbulence: 0.0,
        friction: sb.friction,
        restitution: sb.restitution,
        collision_margin: sb.collision_margin,
        ground_plane_y: sb.ground_plane_y,
        is_cloth: false,
    };
    for _ in 0..60 {
        step_xpbd(&mut scaled_sb, &sb_params, scale_mat, Vec3::new(0.0, -9.81, 0.0), &[], |_, _| None, 1.0 / 60.0);
    }
    let ratio = scaled_sb.total_signed_volume() / expected_vol;
    assert!(ratio > 0.7 && ratio < 1.3, "scaled softbody volume ratio out of range: {ratio}");

    // Negative scale mirror must auto-flip winding so every rest_volume stays positive.
    let mirror_mat = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let mirrored_sb = sb.build_xpbd_state(mirror_mat);
    assert!(mirrored_sb.volume_constraints.iter().all(|c| c.rest_volume > 0.0));
}

#[test]
fn wave12_sync_vehicle_visual_wheels_by_name_and_capsule_y_fallback() {
    use me_ecs::bevy_ecs;
    #[derive(me_ecs::Component)]
    struct CustomName(&'static str);

    let mut world = me_ecs::World::new();
    let vehicle = world.spawn((
        Vehicle3D::default(),
        VehicleRuntime3D {
            speed_mps: 0.0,
            grounded_wheels: 1,
            wheels: vec![WheelState3D {
                grounded: true,
                suspension_length: 0.25,
                steer_angle_rad: 0.2,
                spin_angle_rad: 0.5,
                ..Default::default()
            }; 4],
        },
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    )).id();

    // Child wheel uses CustomName only (no me_ecs::Name).
    let wheel = world.spawn((
        CustomName("Wheel_FL"),
        ParentEntity(vehicle),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    )).id();

    sync_vehicle_visual_wheels_by_name(&mut world, |w, e| {
        w.get::<CustomName>(e).map(|n| n.0.to_string())
    });
    let local = world.get::<LocalTransform>(wheel).unwrap();
    let expected_y = Vehicle3D::default().wheels[0].connection_point[1] - 0.25;
    assert!((local.translation[1] - expected_y).abs() < 1e-4);
    assert!(Quat::from_array(local.rotation) != Quat::IDENTITY);

    // CapsuleY degenerate center particle pushes radially outward along +X (not +Y).
    let cap = ColliderPrimitive3D {
        entity: me_ecs::Entity::PLACEHOLDER,
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        shape: ColliderPrimitiveShape3D::CapsuleY { half_height: 1.0, radius: 0.5 },
    };
    let mut state = XpbdBodyState {
        rest_local: vec![Vec3::ZERO],
        positions: vec![Vec3::ZERO],
        prev_positions: vec![Vec3::ZERO],
        velocities: vec![Vec3::ZERO],
        inv_masses: vec![1.0],
        ..Default::default()
    };
    let params = XpbdStepParams {
        substeps: 1, damping: 0.0, gravity_scale: 0.0, wind_velocity: Vec3::ZERO,
        wind_turbulence: 0.0, friction: 0.0, restitution: 0.0, collision_margin: 0.0,
        ground_plane_y: None, is_cloth: false,
    };
    step_xpbd(&mut state, &params, Mat4::IDENTITY, Vec3::ZERO, &[cap], |_, _| None, 1.0 / 60.0);
    assert!(state.positions[0].x > 0.4 && state.positions[0].y.abs() < 1e-4, "got {:?}", state.positions[0]);
}

#[test]
fn wave12_vehicle_wheel_visual_cache_isolated_across_worlds() {
    let make_world = |susp_len: f32| {
        let mut world = me_ecs::World::new();
        let vehicle = world.spawn((
            Vehicle3D::default(),
            VehicleRuntime3D {
                speed_mps: 0.0,
                grounded_wheels: 1,
                wheels: vec![WheelState3D {
                    grounded: true,
                    suspension_length: susp_len,
                    ..Default::default()
                }; 4],
            },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        )).id();
        let wheel = world.spawn((
            me_ecs::Name::new("Wheel_FL"),
            ParentEntity(vehicle),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        )).id();
        (world, wheel)
    };
    let (mut world_a, wheel_a) = make_world(0.1);
    let (mut world_b, wheel_b) = make_world(0.4);
    assert_eq!(wheel_a, wheel_b, "fresh worlds should alias entity IDs to exercise cache isolation");
    sync_vehicle_visual_wheels(&mut world_a);
    sync_vehicle_visual_wheels(&mut world_b);
    let base_y = Vehicle3D::default().wheels[0].connection_point[1];
    assert!((world_a.get::<LocalTransform>(wheel_a).unwrap().translation[1] - (base_y - 0.1)).abs() < 1e-4);
    assert!((world_b.get::<LocalTransform>(wheel_b).unwrap().translation[1] - (base_y - 0.4)).abs() < 1e-4);
}

#[test]
fn wave12_xpbd_clamps_negative_extents_bounds_checks_and_culls_far_colliders() {
    let params = XpbdStepParams {
        substeps: 2,
        damping: 0.0,
        gravity_scale: 1.0,
        wind_velocity: Vec3::new(1.0, 0.0, 0.0),
        wind_turbulence: 0.2,
        friction: 0.0,
        restitution: 0.0,
        collision_margin: 0.0,
        ground_plane_y: None,
        is_cloth: true,
    };
    let make_state = || XpbdBodyState {
        rest_local: vec![Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.0)],
        positions: vec![Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.0)],
        prev_positions: vec![Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.5, 0.5, 0.0)],
        velocities: vec![Vec3::ZERO; 2],
        inv_masses: vec![1.0, 1.0],
        surface_indices: vec![0, 1, 999], // out-of-range index must not panic
        distance_constraints: vec![XpbdDistanceConstraint { a: 0, b: 999, rest_len: 1.0, compliance: 0.0 }],
        volume_constraints: vec![XpbdVolumeConstraint { i0: 0, i1: 1, i2: 999, i3: 1000, rest_volume: 1.0, compliance: 0.0 }],
        ..Default::default()
    };
    let near_bad = ColliderPrimitive3D {
        entity: me_ecs::Entity::PLACEHOLDER,
        position: Vec3::new(0.0, 0.5, 0.0),
        rotation: Quat::IDENTITY,
        shape: ColliderPrimitiveShape3D::Cuboid { half_extents: [-2.0, -3.0, -4.0] },
    };
    let near_ball = ColliderPrimitive3D {
        entity: me_ecs::Entity::PLACEHOLDER,
        position: Vec3::new(0.0, 0.0, 0.0),
        rotation: Quat::IDENTITY,
        shape: ColliderPrimitiveShape3D::Ball { radius: 0.6 },
    };
    let far_collider = ColliderPrimitive3D {
        entity: me_ecs::Entity::PLACEHOLDER,
        position: Vec3::new(500.0, 500.0, 500.0),
        rotation: Quat::IDENTITY,
        shape: ColliderPrimitiveShape3D::Cuboid { half_extents: [1.0, 1.0, 1.0] },
    };

    let mut with_far = make_state();
    step_xpbd(&mut with_far, &params, Mat4::IDENTITY, Vec3::new(0.0, -9.81, 0.0), &[near_bad, near_ball, far_collider], |_, _| None, 1.0 / 60.0);
    assert_eq!(with_far.active_colliders.len(), 2, "far collider should be culled by broadphase AABB");

    let mut near_only = make_state();
    step_xpbd(&mut near_only, &params, Mat4::IDENTITY, Vec3::new(0.0, -9.81, 0.0), &[near_bad, near_ball], |_, _| None, 1.0 / 60.0);
    assert_eq!(with_far.positions, near_only.positions, "AABB culling must match unculled result exactly");
    assert!(with_far.positions.iter().all(|p| p.is_finite()));
    assert_eq!(with_far.total_signed_volume(), 0.0);
}
