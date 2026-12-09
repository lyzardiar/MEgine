use super::*;
use crate::*;
use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::{HierarchyOrder, LocalTransform, ParentEntity, SceneActive, SceneRecordId};
use std::collections::BTreeMap;

const DT: f32 = 1.0 / 60.0;

fn app(gravity: Vec2) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity: gravity.to_array() });
    app
}

fn local(point: Vec2) -> LocalTransform { LocalTransform::from_translation(point.extend(0.0)) }
fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource() }
fn position(app: &App, entity: Entity) -> Vec2 { app.world.get::<LocalTransform>(entity).unwrap().translation_vec().truncate() }
fn velocity(app: &App, entity: Entity) -> Vec2 { physics(app).body_velocity(entity).unwrap() }
fn config(speed: f32) -> SurfaceEffector2D { SurfaceEffector2D { speed, ..Default::default() } }

fn box_collider(half_extents: [f32; 2]) -> Collider2D {
    Collider2D { shape: ColliderShape2D::Cuboid { half_extents }, friction: 2.0, restitution: 0.0, ..Default::default() }
}

fn deck(app: &mut App, point: Vec2, speed: f32, order: u32) -> Entity {
    app.world.spawn((HierarchyOrder(order), local(point), box_collider([12.0, 0.2]), config(speed))).id()
}

fn actor(app: &mut App, point: Vec2, initial_velocity: Vec2, order: u32) -> Entity {
    app.world.spawn((HierarchyOrder(order), local(point), box_collider([0.25, 0.4]),
        RigidBody2D { linear_velocity: initial_velocity.to_array(), lock_rotation: true, ..Default::default() })).id()
}

fn run(app: &mut App, steps: usize) -> Vec<PhysicsEventKind> {
    let mut events = Vec::new();
    for _ in 0..steps {
        app.tick(DT);
        assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 1);
        events.extend(app.world.resource::<PhysicsEvents2D>().collisions.iter().map(|event| event.kind));
    }
    events
}

#[track_caller]
fn close(actual: Vec2, expected: Vec2, tolerance: f32) {
    assert!((actual - expected).length() <= tolerance, "actual {actual}, expected {expected}");
}

#[track_caller]
fn steady(app: &mut App, passenger: Entity, expected: Vec2) {
    let start = position(app, passenger);
    assert!(run(app, 30).is_empty());
    close(position(app, passenger) - start, expected * 0.5, 0.002);
    close(velocity(app, passenger), expected, 0.002);
}

#[test]
fn sfe_01_02_stationary_and_signed_motion_in_both_rapier_slots() {
    let mut slots = HashSet::new();
    for speed in [0.0, 1.2, -1.2] {
        for swapped in [false, true] {
            let mut app = app(Vec2::new(0.0, -9.81));
            let (platform, passenger) = if swapped {
                let passenger = actor(&mut app, Vec2::new(0.0, 0.8), Vec2::ZERO, 0);
                (deck(&mut app, Vec2::ZERO, speed, 1), passenger)
            } else {
                let platform = deck(&mut app, Vec2::ZERO, speed, 0);
                (platform, actor(&mut app, Vec2::new(0.0, 0.8), Vec2::ZERO, 1))
            };
            let mut enters = 0;
            for _ in 0..90 {
                run(&mut app, 1);
                for event in &app.world.resource::<PhysicsEvents2D>().collisions {
                    assert_eq!(event.kind, PhysicsEventKind::Enter);
                    let normal = if event.entity_a == platform {
                        assert_eq!(event.entity_b, passenger);
                        event.normal_a_to_b
                    } else {
                        assert_eq!((event.entity_a, event.entity_b), (passenger, platform));
                        -event.normal_a_to_b
                    };
                    close(normal, Vec2::Y, 1e-5);
                    enters += 1;
                }
            }
            assert_eq!(enters, 1);
            let physics = physics(&app);
            let handle = physics.collider_handles(platform).next().unwrap();
            let other = physics.collider_handles(passenger).next().unwrap();
            slots.insert(physics.narrow_phase.contact_pair(handle, other).unwrap().collider1 == handle);
            steady(&mut app, passenger, Vec2::X * speed);
        }
    }
    assert_eq!(slots.len(), 2, "fixtures must exercise both native collider slots");
}

#[test]
fn sfe_03_world_axis_and_rotated_hierarchy() {
    let rotation = Quat::from_rotation_z(30_f32.to_radians());
    let direction = (rotation * Vec3::X).truncate();
    let normal = (rotation * Vec3::Y).truncate();
    for (scale, parent, sign) in [(Vec3::ONE, false, 1.0), (Vec3::new(-1.0, 1.0, 1.0), false, -1.0),
        (Vec3::new(1.0, -1.0, 1.0), false, 1.0), (Vec3::new(-1.0, 1.0, 1.0), true, -1.0), (Vec3::new(2.0, 1.0, 1.0), false, 1.0)]
    {
        let mut app = app(Vec2::new(0.0, -9.81));
        let platform = deck(&mut app, Vec2::ZERO, 1.2, 0);
        let rotated = LocalTransform::from_trs(Vec3::ZERO, rotation, scale);
        if parent {
            let parent = app.world.spawn(rotated).id();
            app.world.entity_mut(platform).insert(ParentEntity(parent));
        } else {
            app.world.entity_mut(platform).insert(rotated);
        }
        let world = WorldTransform::from_affine(rotated.to_affine());
        close(effective_surface_effector_direction_2d(&world).unwrap(), direction * sign, 1e-6);
        let passenger = actor(&mut app, normal * 0.75, Vec2::ZERO, 1);
        app.world.entity_mut(passenger).insert(LocalTransform::from_trs((normal * 0.75).extend(0.0), rotation, Vec3::ONE));
        assert_eq!(run(&mut app, 90), [PhysicsEventKind::Enter]);
        steady(&mut app, passenger, direction * (1.2 * sign));
    }
}

#[test]
fn sfe_04_inertia_after_separation_and_speed_reversal() {
    let mut app = app(Vec2::new(0.0, -9.81));
    let platform = deck(&mut app, Vec2::ZERO, 1.2, 0);
    let passenger = actor(&mut app, Vec2::new(0.0, 0.8), Vec2::ZERO, 1);
    assert_eq!(run(&mut app, 120), [PhysicsEventKind::Enter]);
    let lifted = position(&app, passenger) + Vec2::Y * 1.5;
    app.world.entity_mut(passenger).insert(local(lifted));
    assert_eq!(run(&mut app, 1), [PhysicsEventKind::Exit]);
    app.world.entity_mut(platform).insert(config(-1.2));
    assert!(run(&mut app, 14).is_empty());
    assert!((position(&app, passenger).x - lifted.x - 0.3).abs() < 0.002);
    assert!((velocity(&app, passenger).x - 1.2).abs() < 0.002);
    assert!((0.6..lifted.y).contains(&position(&app, passenger).y));
}

#[test]
fn sfe_05_layer_31_hot_edit_and_independent_query_mask() {
    let mut app = app(Vec2::new(0.0, -9.81));
    let platform = deck(&mut app, Vec2::ZERO, 1.2, 0);
    app.world.entity_mut(platform).insert((SceneLayer(4), SurfaceEffector2D { affect_layers: 1 << 31, ..config(1.2) }));
    let passenger = actor(&mut app, Vec2::new(0.0, 0.8), Vec2::ZERO, 1);
    assert_eq!(run(&mut app, 120), [PhysicsEventKind::Enter]);
    steady(&mut app, passenger, Vec2::ZERO);
    let ray = |app: &App, layer_mask| physics(app).raycast(Vec2::NEG_Y, Vec2::Y, 2.0, true, QueryFilter2D { layer_mask, ..Default::default() });
    assert_eq!(ray(&app, 1 << 4).unwrap().entity, platform);
    assert!(ray(&app, 1 << 5).is_none());
    app.world.entity_mut(passenger).insert(SceneLayer(31));
    assert!(run(&mut app, 30).is_empty());
    steady(&mut app, passenger, Vec2::X * 1.2);
    app.world.entity_mut(passenger).insert(SceneLayer(255));
    steady(&mut app, passenger, Vec2::X * 1.2);
    app.world.entity_mut(platform).insert(SurfaceEffector2D { affect_layers: 1, ..config(1.2) });
    assert!(run(&mut app, 30).is_empty());
    steady(&mut app, passenger, Vec2::ZERO);
    assert_eq!(ray(&app, 1 << 4).unwrap().entity, platform);
}

#[test]
fn sfe_05_pair_mask_and_sensor_allow_free_flight() {
    for sensor in [false, true] {
        let mut app = app(Vec2::ZERO);
        let platform = deck(&mut app, Vec2::ZERO, 1.2, 0);
        let mut collider = app.world.get_mut::<Collider2D>(platform).unwrap();
        collider.is_sensor = sensor;
        if !sensor { collider.collision_mask = 0; }
        let passenger = actor(&mut app, Vec2::new(0.0, 0.7), Vec2::new(0.0, -3.0), 1);
        let mut triggers = Vec::new();
        for _ in 0..30 {
            assert!(run(&mut app, 1).is_empty());
            triggers.extend_from_slice(&app.world.resource::<PhysicsEvents2D>().triggers);
        }
        close(position(&app, passenger), Vec2::new(0.0, -0.8), 0.002);
        if sensor {
            assert_eq!(triggers, [PhysicsEventKind::Enter, PhysicsEventKind::Exit].map(|kind| TriggerEvent2D { kind, sensor: platform, other: passenger }));
        } else {
            assert!(triggers.is_empty());
            assert_eq!(physics(&app).raycast(Vec2::NEG_Y * 2.0, Vec2::Y, 3.0, true, QueryFilter2D { exclude_entity: Some(passenger), ..Default::default() }).unwrap().entity, platform);
        }
    }
}

#[test]
fn sfe_06_enable_sleeping_reverse_and_disable_or_remove() {
    for remove in [false, true] {
        let mut app = app(Vec2::new(0.0, -9.81));
        let platform = deck(&mut app, Vec2::ZERO, 0.0, 0);
        let passenger = actor(&mut app, Vec2::new(0.0, 0.8), Vec2::ZERO, 1);
        let excluded = actor(&mut app, Vec2::new(-6.0, 0.8), Vec2::ZERO, 2);
        app.world.entity_mut(excluded).insert(SceneLayer(1));
        assert_eq!(run(&mut app, 180), [PhysicsEventKind::Enter; 2]);
        assert_eq!(physics(&app).body_is_sleeping(passenger), Some(true));
        assert_eq!(physics(&app).body_is_sleeping(excluded), Some(true));
        app.world.entity_mut(platform).insert(SurfaceEffector2D { enabled: false, ..config(1.2) });
        steady(&mut app, passenger, Vec2::ZERO);
        for speed in [1.2, -1.2] {
            app.world.entity_mut(platform).insert(SurfaceEffector2D { affect_layers: 1, ..config(speed) });
            assert!(run(&mut app, 30).is_empty());
            steady(&mut app, passenger, Vec2::X * speed);
            assert_eq!(physics(&app).body_is_sleeping(excluded), Some(true));
        }
        if remove { app.world.entity_mut(platform).remove::<SurfaceEffector2D>(); }
        else { app.world.get_mut::<SurfaceEffector2D>(platform).unwrap().enabled = false; }
        assert!(run(&mut app, 30).is_empty());
        steady(&mut app, passenger, Vec2::ZERO);
        assert_eq!(physics(&app).body_is_sleeping(excluded), Some(true));
        let x = position(&app, passenger).x;
        app.world.get_mut::<Collider2D>(platform).unwrap().enabled = false;
        assert_eq!(run(&mut app, 30), [PhysicsEventKind::Exit; 2]);
        assert!(position(&app, passenger).y < -0.2);
        assert!((position(&app, passenger).x - x).abs() < 0.002);
    }
}

#[test]
fn sfe_07_one_way_filter_precedes_effector_and_drop_clears_contact() {
    let mut app = app(Vec2::new(0.0, -9.81));
    let platform = deck(&mut app, Vec2::ZERO, 1.2, 0);
    app.world.entity_mut(platform).insert(OneWayPlatform2D::default());
    let passenger = actor(&mut app, Vec2::new(0.0, 0.8), Vec2::ZERO, 1);
    assert_eq!(run(&mut app, 90), [PhysicsEventKind::Enter]);
    steady(&mut app, passenger, Vec2::X * 1.2);
    let before = position(&app, passenger);
    let requested = app.world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>| {
        physics.allow_one_way_pass_through(world, passenger, Some(platform), 0.5)
    });
    assert!(requested);
    app.world.entity_mut(platform).insert(config(-1.2));
    assert_eq!(run(&mut app, 1), [PhysicsEventKind::Exit]);
    assert!(run(&mut app, 14).is_empty());
    assert!((position(&app, passenger).x - before.x - 0.3).abs() < 0.002);
    assert!(position(&app, passenger).y < before.y);
    assert!((velocity(&app, passenger).x - 1.2).abs() < 0.002);
    app.world.entity_mut(platform).remove::<SurfaceEffector2D>();
    assert!(run(&mut app, 1).is_empty());
    let physics = physics(&app);
    let handle = physics.collider_handles(platform).next().unwrap();
    assert!(physics.collider_set[handle].active_hooks().contains(ActiveHooks::MODIFY_SOLVER_CONTACTS | ActiveHooks::FILTER_CONTACT_PAIRS));

    let mut reverse = self::app(Vec2::ZERO);
    let platform = deck(&mut reverse, Vec2::ZERO, 1.2, 0);
    reverse.world.entity_mut(platform).insert(OneWayPlatform2D::default());
    let passenger = actor(&mut reverse, Vec2::NEG_Y, Vec2::Y * 6.0, 1);
    assert!(run(&mut reverse, 20).is_empty());
    close(position(&reverse, passenger), Vec2::Y, 0.002);
}

#[test]
fn sfe_08_platform_qualification_and_normalization() {
    assert_eq!(SurfaceEffector2D::default(), SurfaceEffector2D { enabled: true, speed: 0.0, affect_layers: u32::MAX });
    for (input, expected) in [(f32::NAN, 0.0), (f32::INFINITY, 0.0), (1001.0, 1000.0), (-1001.0, -1000.0)] {
        assert_eq!(config(input).normalized().speed, expected);
    }
    let author = SurfaceEffector2D { enabled: false, speed: -1.25, affect_layers: 1 << 31 };
    let archived = rkyv::to_bytes::<rkyv::rancor::Error>(&author).unwrap();
    assert_eq!(rkyv::from_bytes::<SurfaceEffector2D, rkyv::rancor::Error>(&archived).unwrap(), author);
    let mut app = app(Vec2::ZERO);
    let deck = deck(&mut app, Vec2::ZERO, 1.2, 0);
    for (shape, active) in [
        (ColliderShape2D::Cuboid { half_extents: [1.0; 2] }, true),
        (ColliderShape2D::Ball { radius: 0.5 }, true),
        (ColliderShape2D::CapsuleX { half_height: 1.0, radius: 0.5 }, true),
        (ColliderShape2D::CapsuleY { half_height: 1.0, radius: 0.5 }, true),
        (ColliderShape2D::Polygon { vertices: vec![[-1.0, 0.0], [1.0, 0.0], [0.0, 1.0]] }, false),
        (ColliderShape2D::Edge { vertices: vec![[-1.0, 0.0], [1.0, 0.0]] }, false),
        (ColliderShape2D::Ball { radius: -1.0 }, false),
    ] {
        app.world.get_mut::<Collider2D>(deck).unwrap().shape = shape;
        run(&mut app, 1);
        assert_eq!(!physics(&app).surface_effectors.active.is_empty(), active);
    }
    app.world.entity_mut(deck).insert(box_collider([2.0, 0.2]));
    for (kind, enabled, active) in [(BodyKind::Fixed, true, true), (BodyKind::Dynamic, true, false),
        (BodyKind::KinematicPosition, true, false), (BodyKind::Dynamic, false, true)]
    {
        app.world.entity_mut(deck).insert(RigidBody2D { kind, enabled, ..Default::default() });
        run(&mut app, 1);
        assert_eq!(!physics(&app).surface_effectors.active.is_empty(), active);
    }
    app.world.entity_mut(deck).insert(LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(1.0, 0.0, 1.0)));
    run(&mut app, 1);
    assert!(physics(&app).surface_effectors.active.is_empty());
    app.world.entity_mut(deck).insert((LocalTransform::IDENTITY, SceneActive(false)));
    run(&mut app, 1);
    assert!(physics(&app).surface_effectors.active.is_empty());
    app.world.entity_mut(deck).insert(SceneActive(true)).remove::<Collider2D>();
    run(&mut app, 1);
    assert!(physics(&app).surface_effectors.active.is_empty());
    assert_eq!(*app.world.get::<SurfaceEffector2D>(deck).unwrap(), config(1.2));

    app.world.entity_mut(deck).insert((TilemapCollider2D::default(), ComputedTileColliderChunks2D {
        chunks: BTreeMap::from([([0, 0], TileColliderChunk2D { revision: 1,
            shape: TileChunkCollisionShape2D::Rectangles(vec![([0.5, 0.5], [0.5, 0.5])]) })]),
    }));
    run(&mut app, 1);
    assert!(physics(&app).chunk_collider_handle(deck, [0, 0]).is_some());
    assert!(physics(&app).surface_effectors.active.is_empty());
    let group = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(11), CompositeCollider2D::default(), config(1.2))).id();
    app.world.entity_mut(deck).insert((SceneRecordId(12), box_collider([2.0, 0.2]),
        CompositeMember2D { group: RuntimeBodyBinding::Entity { entity: group, stable_id: 11 } }));
    run(&mut app, 1);
    assert!(physics(&app).collider_handles(group).next().is_some());
    assert!(physics(&app).surface_effectors.active.is_empty());
}

#[test]
fn sfe_08_projection_and_zero_friction() {
    close(projected_velocity(Vec2::X * 1.2, Vec2::new(0.6, 0.8)), Vec2::new(0.768, -0.576), 1e-6);
    close(projected_velocity(Vec2::X * 1.2, Vec2::X), Vec2::ZERO, 1e-6);
    let mut app = app(Vec2::new(0.0, -9.81));
    let platform = deck(&mut app, Vec2::ZERO, 1.2, 0);
    let passenger = actor(&mut app, Vec2::new(0.0, 0.8), Vec2::ZERO, 1);
    for entity in [platform, passenger] { app.world.get_mut::<Collider2D>(entity).unwrap().friction = 0.0; }
    assert_eq!(run(&mut app, 90), [PhysicsEventKind::Enter]);
    steady(&mut app, passenger, Vec2::ZERO);
}

#[test]
fn sfe_08_curved_contact_uses_manifold_tangent() {
    let mut app = app(Vec2::ZERO);
    let platform = deck(&mut app, Vec2::ZERO, 1.2, 0);
    app.world.entity_mut(platform).insert((
        Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 }, friction: 2.0, restitution: 0.0, ..Default::default() },
        RigidBody2D { kind: BodyKind::Fixed, ..Default::default() },
    ));
    let normal = Vec2::new(0.6, 0.8);
    let passenger = actor(&mut app, normal * 1.22, -normal, 1);
    app.world.entity_mut(passenger).insert(Collider2D {
        shape: ColliderShape2D::Ball { radius: 0.25 }, friction: 2.0, restitution: 0.0, ..Default::default()
    });
    assert_eq!(run(&mut app, 1), [PhysicsEventKind::Enter]);
    let physics = physics(&app);
    let handle = physics.collider_handles(platform).next().unwrap();
    let other = physics.collider_handles(passenger).next().unwrap();
    let pair = physics.narrow_phase.contact_pair(handle, other).unwrap();
    let sign = if pair.collider1 == handle { 1.0 } else { -1.0 };
    let manifold = &pair.rigid().unwrap().manifolds[0];
    close(manifold.data.normal * sign, normal, 1e-5);
    assert!(!manifold.data.solver_contacts.is_empty());
    for contact in manifold.data.solver_contacts.iter() {
        close(contact.tangent_velocity * sign, Vec2::new(0.768, -0.576), 1e-5);
    }
}

#[test]
fn sfe_08_two_platforms_write_each_contact_in_either_creation_order() {
    for speeds in [[1.2, -0.6], [-0.6, 1.2]] {
        let mut app = app(Vec2::new(0.0, -9.81));
        let decks = speeds.map(|speed| {
            let x = if speed > 0.0 { -0.75 } else { 0.75 };
            let platform = deck(&mut app, Vec2::new(x, 0.0), speed, 0);
            app.world.entity_mut(platform).insert(box_collider([0.5, 0.2]));
            platform
        });
        let passenger = actor(&mut app, Vec2::new(0.0, 0.65), Vec2::ZERO, 1);
        app.world.entity_mut(passenger).insert(box_collider([1.5, 0.4]));
        assert_eq!(run(&mut app, 10), [PhysicsEventKind::Enter; 2]);
        let physics = physics(&app);
        let actor_handle = physics.collider_handles(passenger).next().unwrap();
        for (platform, speed) in decks.into_iter().zip(speeds) {
            let handle = physics.collider_handles(platform).next().unwrap();
            let pair = physics.narrow_phase.contact_pair(handle, actor_handle).unwrap();
            let sign = if pair.collider1 == handle { 1.0 } else { -1.0 };
            let contacts: Vec<_> = pair.rigid().unwrap().manifolds.iter().flat_map(|manifold| manifold.data.solver_contacts.iter()).collect();
            assert!(!contacts.is_empty());
            for contact in contacts { close(contact.tangent_velocity, Vec2::X * (sign * speed), 1e-6); }
        }
    }
}
