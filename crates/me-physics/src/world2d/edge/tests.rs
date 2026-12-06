use super::*;
use crate::{PhysicsEventKind, PhysicsPlugin, QueryFilter2D};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::ParentEntity;

const H: [[f32; 2]; 3] = [[0.0, 0.0], [2.0, 0.0], [4.0, 0.0]];
const U: [[f32; 2]; 4] = [[0.0, 2.0], [0.0, 0.0], [4.0, 0.0], [4.0, 2.0]];

fn app(gravity: [f32; 2]) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity });
    app
}

fn edge(vertices: &[[f32; 2]]) -> Collider2D {
    Collider2D { shape: ColliderShape2D::Edge { vertices: vertices.to_vec() }, restitution: 0.0, friction: 0.0, ..Default::default() }
}

fn ball(radius: f32) -> Collider2D {
    Collider2D { shape: ColliderShape2D::Ball { radius }, ..edge(&[]) }
}

fn pose(x: f32, y: f32) -> LocalTransform { LocalTransform::from_translation(Vec3::new(x, y, 0.0)) }

#[test]
fn edge_collider_open_queries_at_zero_and_one_step() {
    let mut app = app([0.0; 2]);
    let entity = app.world.spawn(edge(&U)).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    for _ in 0..2 {
        let physics = app.world.resource::<PhysicsWorld2D>();
        let filter = QueryFilter2D::default();
        assert!(physics.raycast(Vec2::new(2.0, 3.0), Vec2::NEG_Y, 2.9, true, filter).is_none());
        let hit = physics.raycast(Vec2::new(2.0, 3.0), Vec2::NEG_Y, 3.0, false, filter).unwrap();
        assert_eq!((hit.toi, hit.point, hit.normal), (3.0, Vec2::new(2.0, 0.0), Vec2::Y));
        let hit = physics.raycast(Vec2::new(2.0, -1.0), Vec2::Y, 2.0, true, filter).unwrap();
        assert_eq!((hit.toi, hit.normal), (1.0, Vec2::NEG_Y));
        let hits = physics.raycast_all(Vec2::new(-1.0, 2.0), Vec2::X, 6.0, true, filter);
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].toi, hits[0].normal), (1.0, Vec2::NEG_X));
        let hit = physics.raycast(Vec2::new(-1.0, 0.0), Vec2::X, 6.0, true, filter).unwrap();
        assert_eq!((hit.toi, hit.normal), (1.0, Vec2::NEG_X));
        for solid in [false, true] {
            let hit = physics.raycast(Vec2::new(1.0, 0.0), Vec2::X, 6.0, solid, filter).unwrap();
            assert_eq!((hit.toi, hit.normal), (0.0, Vec2::Y));
        }
        assert_eq!(physics.intersect_point(Vec2::new(4.000005, 1.0), filter), [entity]);
        assert!(physics.intersect_point(Vec2::new(4.00002, 1.0), filter).is_empty());
        assert!(physics.intersect_point(Vec2::new(2.0, 2.0), filter).is_empty());
        let cast = |at, dir, distance| physics.box_cast(at, Vec2::splat(0.5), 0.0, dir, distance, filter);
        assert!(cast(Vec2::new(2.0, 3.0), Vec2::NEG_Y, 2.7).is_none());
        let hit = cast(Vec2::new(2.0, 3.0), Vec2::NEG_Y, 3.0).unwrap();
        assert_eq!((hit.distance, hit.center, hit.normal), (2.75, Vec2::new(2.0, 0.25), Vec2::Y));
        let hit = cast(Vec2::new(2.0, 0.1), Vec2::Y, 3.0).unwrap();
        assert_eq!((hit.distance, hit.normal), (0.0, Vec2::NEG_Y));
        app.tick_fixed_once();
    }
}

#[test]
fn edge_collider_two_sided_contact_and_continuous_seam() {
    for sign in [-1.0, 1.0] {
        let mut chain_track = Vec::new();
        for vertices in [&H[..], &[H[0], H[2]][..]] {
            let mut app = app([0.0, -9.81 * sign]);
            let boundary = app.world.spawn(edge(vertices)).id();
            let probe = app.world.spawn((pose(0.25, 0.5 * sign), ball(0.15), RigidBody2D { lock_rotation: true, ..Default::default() })).id();
            sync_bodies_and_colliders_2d(&mut app.world);
            let mut changes = Vec::new();
            for step in 1..=270 {
                if step == 61 { app.world.resource_mut::<PhysicsWorld2D>().set_body_velocity(probe, Vec2::X); }
                app.tick_fixed_once();
                let sample = sample_physics_2d(&app.world, &[], &[], &[probe]);
                changes.extend(sample.events.collisions.iter().map(|event| event.kind));
                if step >= 61 {
                    let body = sample.bodies[0].unwrap();
                    if vertices.len() == H.len() {
                        chain_track.push(body.position);
                    } else {
                        let difference = body.position - chain_track[step - 61];
                        assert!(difference.abs().max_element() <= 0.01, "step {step}: {difference:?}");
                    }
                    assert!((0.12..=0.18).contains(&(body.position.y * sign)), "step {step}: {body:?}");
                    assert!((0.95..=1.05).contains(&body.linear_velocity.x), "step {step}: {body:?}");
                    assert!(sample.contacts.iter().all(|contact| {
                        let normal = if contact.entity_a == boundary { contact.normal_a_to_b } else { -contact.normal_a_to_b };
                        normal.y * sign >= 0.99
                    }));
                    if step == 270 { assert!((3.65..=3.85).contains(&body.position.x), "{body:?}"); }
                }
            }
            assert_eq!(changes, [PhysicsEventKind::Enter]);
        }
    }
}

#[test]
fn edge_collider_concave_corner_keeps_both_support_faces() {
    let mut app = app([0.0, -9.81]);
    app.world.spawn(edge(&[[0.0, 1.0], [2.0, 0.0], [4.0, 1.0]]));
    let probe = app.world.spawn((pose(2.0, 0.8), ball(0.2), RigidBody2D { lock_rotation: true, ..Default::default() })).id();
    let mut changes = Vec::new();
    for step in 1..=120 {
        app.tick_fixed_once();
        let sample = sample_physics_2d(&app.world, &[], &[], &[probe]);
        changes.extend(sample.events.collisions.iter().map(|event| event.kind));
        if step >= 91 {
            let at = sample.bodies[0].unwrap().position;
            assert!((1.97..=2.03).contains(&at.x) && (0.20..=0.25).contains(&at.y), "step {step}: {at:?}");
            assert!(sample.contacts.len() >= 2, "step {step}: {:?}", sample.contacts);
        }
    }
    assert_eq!(changes, [PhysicsEventKind::Enter]);
}

#[test]
fn edge_collider_sensor_tracks_final_pose_at_free_endpoint() {
    let mut app = app([0.0; 2]);
    let sensor = app.world.spawn(Collider2D { is_sensor: true, ..edge(&[H[0], H[2]]) }).id();
    let probe = app.world.spawn((pose(-0.3, 0.0), ball(0.25), RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    for (target, expected) in [(-0.3, None), (-0.25, Some(PhysicsEventKind::Enter)), (-0.3, Some(PhysicsEventKind::Exit))] {
        *app.world.get_mut::<LocalTransform>(probe).unwrap() = pose(target, 0.0);
        app.tick_fixed_once();
        let sample = sample_physics_2d(&app.world, &[], &[], &[probe]);
        assert_eq!(sample.bodies[0].unwrap().position.x, target);
        assert_eq!(sample.events.triggers.first().map(|event| (event.sensor, event.other, event.kind)), expected.map(|kind| (sensor, probe, kind)));
        assert_eq!(sample.events.triggers.len(), usize::from(expected.is_some()));
        assert!(sample.events.collisions.is_empty());
    }
}

#[test]
fn edge_collider_mirrored_mount_and_invalid_state_recovery() {
    let mut app = app([0.0; 2]);
    let parent = app.world.spawn(LocalTransform::from_trs(Vec3::new(10.0, 0.0, 0.0), Quat::IDENTITY, Vec3::new(-2.0, 1.5, 1.0))).id();
    let entity = app.world.spawn((ParentEntity(parent), Collider2D { offset: [1.0, 0.5], ..edge(&U) },
        RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() })).id();
    let hit = |app: &App| app.world.resource::<PhysicsWorld2D>().raycast(Vec2::new(4.0, 6.0), Vec2::NEG_Y, 10.0, true, QueryFilter2D::default());
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!((hit(&app).unwrap().toi - 5.25).abs() < 1e-4);
    app.world.get_mut::<RigidBody2D>(entity).unwrap().kind = BodyKind::Dynamic;
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!(hit(&app).is_none());
    app.world.get_mut::<RigidBody2D>(entity).unwrap().kind = BodyKind::Fixed;
    sync_bodies_and_colliders_2d(&mut app.world);
    assert!((hit(&app).unwrap().toi - 5.25).abs() < 1e-4);
    let invalid = [[0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]];
    app.world.get_mut::<Collider2D>(entity).unwrap().shape = edge(&invalid).shape;
    for _ in 0..2 { sync_bodies_and_colliders_2d(&mut app.world); }
    let diagnostic = app.world.resource::<PhysicsWorld2D>().edge_collider_diagnostic(entity).unwrap();
    assert_eq!(diagnostic.issue, EdgeColliderIssue2D::InvalidShape(EdgeError::NonAdjacentIntersection(0, 2)));
    assert_eq!(diagnostic.occurrences, 2);
    assert!(hit(&app).is_none());
}
