use super::*;
use crate::{BodyKind, Collider2D, ColliderShape2D, CompositeCollider2D, CompositeMember2D, ComputedTileColliderChunks2D, PhysicsEvents2D,
    PhysicsPlugin, PhysicsSettings2D, RigidBody2D, RuntimeBodyBinding, SceneLayer, TileChunkCollisionShape2D, TileColliderChunk2D,
    TileColliderGeometryMode, TilemapCollider2D, reset_physics_2d, sync_bodies_and_colliders_2d};
use me_app::{App, Time};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneActive, SceneRecordId};
use std::collections::BTreeMap;

const SETTINGS: PhysicsSettings2D = PhysicsSettings2D { gravity: [0.0; 2] };

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, SETTINGS);
    app
}

fn sync(app: &mut App) { sync_bodies_and_colliders_2d(&mut app.world); }
fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource() }
fn reference(app: &App, entity: Entity) -> ColliderDistanceRef2D { physics(app).collider_distance_ref(entity).unwrap() }

fn shape(app: &mut App, x: f32, y: f32, shape: ColliderShape2D) -> Entity {
    app.world.spawn((LocalTransform::from_translation(Vec3::new(x, y, 0.0)), Collider2D { shape, ..Default::default() })).id()
}

fn ball(app: &mut App, x: f32, y: f32, radius: f32) -> Entity { shape(app, x, y, ColliderShape2D::Ball { radius }) }
fn cuboid(app: &mut App, x: f32, y: f32, half_extents: [f32; 2]) -> Entity { shape(app, x, y, ColliderShape2D::Cuboid { half_extents }) }

fn balls(x: f32, y: f32, radius_b: f32) -> (App, Entity, Entity) {
    let mut app = app();
    let a = ball(&mut app, 0.0, 0.0, 1.0);
    let b = ball(&mut app, x, y, radius_b);
    sync(&mut app);
    (app, a, b)
}

fn snapshot(app: &App) -> impl PartialEq + std::fmt::Debug + use<> {
    let physics = physics(app);
    let events = app.world.resource::<PhysicsEvents2D>();
    let colliders: Vec<_> = physics.collider_set.iter().map(|(handle, collider)| (handle, *collider.position())).collect();
    let bodies: Vec<_> = physics.rigid_body_set.iter().map(|(handle, body)| (handle, *body.position(), body.is_sleeping())).collect();
    (physics.fixed_steps, colliders, bodies, events.collisions.clone(), events.triggers.clone())
}

type Witnesses = ([f32; 2], [f32; 2], [f32; 2], f32);

#[track_caller]
fn check(app: &App, label: &str, a: ColliderDistanceRef2D, b: ColliderDistanceRef2D, expected: Option<Witnesses>) {
    let before = snapshot(app);
    let result = physics(app).collider_distance(a, b);
    println!("{label}: valid={} overlapped={} A={:?} B={:?} n={:?} d={:.9}", result.is_valid, result.is_overlapped,
        result.point_a.to_array(), result.point_b.to_array(), result.normal.to_array(), result.distance);
    assert_eq!(snapshot(app), before, "{label}: query changed published state");
    let Some((point_a, point_b, normal, distance)) = expected else {
        assert_eq!(result, ColliderDistance2D::default(), "{label}");
        assert_eq!(result.distance.to_bits(), 0, "{label}");
        return;
    };
    assert!(result.is_valid, "{label}");
    assert_eq!(result.is_overlapped, distance < 0.0, "{label}");
    assert_eq!(result.distance > 0.0, distance > 0.0, "{label}");
    assert_eq!(result.distance < 0.0, distance < 0.0, "{label}");
    if distance == 0.0 { assert_eq!(result.distance.to_bits(), 0, "{label}"); }
    for (actual, expected) in [(result.point_a, point_a), (result.point_b, point_b), (result.normal, normal)] {
        assert!(actual.distance(expected.into()) <= 1e-5, "{label}: {actual:?} != {expected:?}");
    }
    assert!((result.distance - distance).abs() <= 1e-5, "{label}");
    assert!((result.normal.length() - 1.0).abs() <= 1e-5, "{label}");
    assert!((result.point_a - result.point_b - result.normal * result.distance).length() <= 3e-5, "{label}");
    assert_eq!(physics(app).collider_distance(a, b), result, "{label}: repeat");
    assert_eq!(snapshot(app), before, "{label}: repeated query changed published state");
}

fn pair(app: &App, label: &str, a: Entity, b: Entity, expected: Witnesses) {
    check(app, label, reference(app, a), reference(app, b), Some(expected));
}

const TOUCH: Witnesses = ([1.0, 0.0], [1.0, 0.0], [-1.0, 0.0], 0.0);
const PENETRATION: Witnesses = ([1.0, 0.0], [-0.5, 0.0], [-1.0, 0.0], -1.5);
const GAP_TWO: Witnesses = ([1.0, 0.0], [3.0, 0.0], [-1.0, 0.0], 2.0);
const GAP_THREE: Witnesses = ([1.0, 0.0], [4.0, 0.0], [-1.0, 0.0], 3.0);

#[test]
fn cd2_01_separated() {
    let (app, a, b) = balls(3.0, 4.0, 2.0);
    pair(&app, "CD2-01", a, b, ([0.6, 0.8], [1.8, 2.4], [-0.6, -0.8], 2.0));
}

#[test]
fn cd2_02_tangent_and_both_sides() {
    let (mut app, a, b) = balls(2.0, 0.0, 1.0);
    let (a, b_ref) = (reference(&app, a), reference(&app, b));
    check(&app, "CD2-02 tangent", a, b_ref, Some(TOUCH));
    for (label, gap) in [("CD2-02 near-separated", 1.0 / 4096.0), ("CD2-02 near-penetrating", -1.0 / 4096.0)] {
        app.world.get_mut::<LocalTransform>(b).unwrap().translation[0] = 2.0 + gap;
        sync(&mut app);
        check(&app, label, a, b_ref, Some(([1.0, 0.0], [1.0 + gap, 0.0], [-1.0, 0.0], gap)));
    }
}

#[test]
fn cd2_03_penetration() {
    let (app, a, b) = balls(1.0, 0.0, 1.5);
    pair(&app, "CD2-03", a, b, PENETRATION);
}

#[test]
fn cd2_04_rotation_and_offset() {
    let mut app = app();
    let a = cuboid(&mut app, 1.0, 2.0, [2.0, 0.5]);
    app.world.entity_mut(a).insert(LocalTransform::from_trs(Vec3::new(1.0, 2.0, 0.0), Quat::from_rotation_z(4.0_f32.atan2(3.0)), Vec3::ONE));
    app.world.get_mut::<Collider2D>(a).unwrap().offset = [1.0, 0.0];
    let b = ball(&mut app, 0.0, 4.0, 0.5);
    sync(&mut app);
    pair(&app, "CD2-04", a, b, ([1.2, 3.1], [0.4, 3.7], [0.8, -0.6], 1.0));
}

fn swapped(app: &App, label: &str, a: Entity, b: Entity, expected: Witnesses) {
    pair(app, &format!("{label} forward"), a, b, expected);
    let (point_a, point_b, normal, distance) = expected;
    pair(app, &format!("{label} reverse"), b, a, (point_b, point_a, normal.map(|v| -v), distance));
    let (a, b) = (reference(app, a), reference(app, b));
    let mut result = physics(app).collider_distance(a, b);
    std::mem::swap(&mut result.point_a, &mut result.point_b);
    result.normal = -result.normal;
    assert_eq!(physics(app).collider_distance(b, a), result);
}

#[test]
fn cd2_05_swap_all_signs() {
    let (app, a, b) = balls(0.0, 3.0, 1.0);
    swapped(&app, "CD2-05 separated", a, b, ([0.0, 1.0], [0.0, 2.0], [0.0, -1.0], 1.0));
    let (app, a, b) = balls(2.0, 0.0, 1.0);
    swapped(&app, "CD2-05 tangent", a, b, TOUCH);
    let (app, a, b) = balls(1.0, 0.0, 1.5);
    swapped(&app, "CD2-05 penetrating", a, b, PENETRATION);
}

#[test]
fn cd2_06_destroy_and_recreate() {
    let (mut app, a, b) = balls(4.0, 0.0, 1.0);
    let (a, old) = (reference(&app, a), reference(&app, b));
    check(&app, "CD2-06 initial", a, old, Some(GAP_TWO));
    let new = app.world.despawn_no_free(b).unwrap();
    check(&app, "CD2-06 destroyed before sync", a, old, Some(GAP_TWO));
    sync(&mut app);
    check(&app, "CD2-06 destroyed after sync", a, old, None);
    app.world.spawn_at(new, (LocalTransform::from_translation(Vec3::new(5.0, 0.0, 0.0)),
        Collider2D { shape: ColliderShape2D::Ball { radius: 1.0 }, ..Default::default() })).unwrap();
    assert_eq!(new.index(), b.index());
    assert_ne!(new.to_bits(), b.to_bits());
    println!("CD2-06 recycled index=true");
    sync(&mut app);
    check(&app, "CD2-06 recreated old reference", a, old, None);
    check(&app, "CD2-06 recreated new reference", a, reference(&app, new), Some(GAP_THREE));
    assert_eq!(physics(&app).fixed_steps, 0);
}

#[test]
fn cd2_07_fixed_step_and_zero_step_publication() {
    let mut app = app();
    app.world.resource_mut::<Time>().fixed_dt = 1.0 / 64.0;
    let a = ball(&mut app, 0.0, 0.0, 1.0);
    let b = ball(&mut app, 4.0, 0.0, 1.0);
    app.world.entity_mut(b).insert(RigidBody2D { kind: BodyKind::KinematicPosition, linear_velocity: [64.0, 0.0], ..Default::default() });
    sync(&mut app);
    let (a, b_ref) = (reference(&app, a), reference(&app, b));
    check(&app, "CD2-07 initial", a, b_ref, Some(GAP_TWO));
    app.tick_fixed_once();
    assert_eq!(physics(&app).fixed_steps, 1);
    check(&app, "CD2-07 fixed step", a, b_ref, Some(GAP_THREE));
    app.world.get_mut::<LocalTransform>(b).unwrap().translation[0] = 9.0;
    app.tick(0.0);
    assert_eq!(physics(&app).fixed_steps, 1);
    check(&app, "CD2-07 zero-step frame", a, b_ref, Some(GAP_THREE));
}

#[test]
fn cd2_08_capsules_and_convex_polygon() {
    let mut scene = app();
    let a = shape(&mut scene, 0.0, 0.0, ColliderShape2D::CapsuleX { half_height: 1.5, radius: 0.5 });
    let b = ball(&mut scene, 3.5, 0.0, 0.5);
    sync(&mut scene);
    pair(&scene, "CD2-08 horizontal", a, b, ([2.0, 0.0], [3.0, 0.0], [-1.0, 0.0], 1.0));
    let mut scene = app();
    let a = shape(&mut scene, 0.0, 0.0, ColliderShape2D::CapsuleY { half_height: 1.5, radius: 0.5 });
    let b = ball(&mut scene, 0.0, 3.5, 0.5);
    sync(&mut scene);
    pair(&scene, "CD2-08 vertical", a, b, ([0.0, 2.0], [0.0, 3.0], [0.0, -1.0], 1.0));
    let mut scene = app();
    let a = shape(&mut scene, 0.0, 0.0, ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [4.0, 0.0], [0.0, 3.0]] });
    let b = ball(&mut scene, 1.0, -2.0, 0.5);
    sync(&mut scene);
    pair(&scene, "CD2-08 triangle", a, b, ([1.0, 0.0], [1.0, -1.5], [0.0, 1.0], 1.5));
}

#[test]
fn cd2_09_containment() {
    let mut app = app();
    let a = ball(&mut app, 0.0, 1.0, 0.5);
    let b = cuboid(&mut app, 0.0, 0.0, [3.0, 2.0]);
    sync(&mut app);
    pair(&app, "CD2-09", a, b, ([0.0, 0.5], [0.0, 2.0], [0.0, 1.0], -1.5));
}

#[test]
fn cd2_10_ties_and_reverse_order() {
    let (scene, a, b) = balls(0.0, 0.0, 1.0);
    let (a, b) = if a.to_bits() < b.to_bits() { (a, b) } else { (b, a) };
    swapped(&scene, "CD2-10 concentric", a, b, ([-1.0, 0.0], [1.0, 0.0], [1.0, 0.0], -2.0));
    let mut scene = app();
    let a = cuboid(&mut scene, 0.0, 0.0, [1.0; 2]);
    let b = cuboid(&mut scene, 0.0, 0.0, [1.0; 2]);
    let (a, b) = if a.to_bits() < b.to_bits() { (a, b) } else { (b, a) };
    scene.world.get_mut::<LocalTransform>(b).unwrap().translation[0] = 4.0;
    sync(&mut scene);
    swapped(&scene, "CD2-10 parallel", a, b, ([1.0, -1.0], [3.0, -1.0], [-1.0, 0.0], 2.0));
}

#[test]
fn cd2_11_identity_and_re_registration() {
    let (mut scene, a, b) = balls(4.0, 0.0, 1.0);
    let (a_ref, b_ref) = (reference(&scene, a), reference(&scene, b));
    let (foreign, _, foreign_b) = balls(4.0, 0.0, 1.0);
    check(&scene, "CD2-11 self", a_ref, a_ref, None);
    check(&scene, "CD2-11 foreign world", a_ref, reference(&foreign, foreign_b), None);
    reset_physics_2d(&mut scene.world, SETTINGS);
    sync(&mut scene);
    check(&scene, "CD2-11 prior session", reference(&scene, a), b_ref, None);
    let (a_ref, b_ref) = (reference(&scene, a), reference(&scene, b));
    scene.world.get_mut::<Collider2D>(b).unwrap().friction = 0.25;
    sync(&mut scene);
    check(&scene, "CD2-11 surface update", a_ref, b_ref, Some(GAP_TWO));
    scene.world.get_mut::<Collider2D>(b).unwrap().shape = ColliderShape2D::Ball { radius: 2.0 };
    sync(&mut scene);
    check(&scene, "CD2-11 replaced shape old", a_ref, b_ref, None);
    check(&scene, "CD2-11 replaced shape new", a_ref, reference(&scene, b), Some(([1.0, 0.0], [2.0, 0.0], [-1.0, 0.0], 1.0)));
    for mode in ["disabled", "removed", "inactive ancestor"] {
        let (mut scene, a, b) = balls(4.0, 0.0, 1.0);
        let (a, old) = (reference(&scene, a), reference(&scene, b));
        let collider = scene.world.get::<Collider2D>(b).unwrap().clone();
        let parent = scene.world.spawn((LocalTransform::IDENTITY, SceneActive(false))).id();
        match mode {
            "disabled" => scene.world.get_mut::<Collider2D>(b).unwrap().enabled = false,
            "removed" => { scene.world.entity_mut(b).remove::<Collider2D>(); }
            _ => { scene.world.entity_mut(b).insert(ParentEntity(parent)); }
        }
        check(&scene, &format!("CD2-11 {mode} before sync"), a, old, Some(GAP_TWO));
        sync(&mut scene);
        check(&scene, &format!("CD2-11 {mode} after sync"), a, old, None);
        assert!(physics(&scene).collider_distance_ref(b).is_none(), "{mode}");
        scene.world.entity_mut(b).insert(collider).remove::<ParentEntity>();
        sync(&mut scene);
        check(&scene, &format!("CD2-11 {mode} restored old"), a, old, None);
        check(&scene, &format!("CD2-11 {mode} restored new"), a, reference(&scene, b), Some(GAP_TWO));
    }
}

#[test]
fn cd2_11_unsupported_publications() {
    let mut app = app();
    let missing = app.world.spawn_empty().id();
    let invalid = ball(&mut app, 0.0, 0.0, 0.0);
    let edge = shape(&mut app, 0.0, 0.0, ColliderShape2D::Edge { vertices: vec![[0.0, 0.0], [2.0, 0.0]] });
    let concave = shape(&mut app, 0.0, 0.0, ColliderShape2D::Polygon { vertices: vec![[0.0, 0.0], [4.0, 0.0], [2.0, 1.0], [4.0, 4.0], [0.0, 4.0]] });
    let group = app.world.spawn((LocalTransform::IDENTITY, SceneRecordId(100), CompositeCollider2D::default())).id();
    let bars = [(0.0, -2.0, [3.0, 1.0]), (0.0, 2.0, [3.0, 1.0]), (-2.0, 0.0, [1.0; 2]), (2.0, 0.0, [1.0; 2]), (12.0, 0.0, [1.0; 2])];
    let sources: Vec<_> = bars.into_iter().map(|(x, y, half_extents)| {
        let source = cuboid(&mut app, x, y, half_extents);
        app.world.entity_mut(source).insert(CompositeMember2D { group: RuntimeBodyBinding::Entity { entity: group, stable_id: 100 } });
        source
    }).collect();
    let tilemap = app.world.spawn((LocalTransform::IDENTITY, TilemapCollider2D { geometry_mode: TileColliderGeometryMode::MergedRects, ..Default::default() },
        ComputedTileColliderChunks2D { chunks: BTreeMap::from([([0, 0], TileColliderChunk2D { revision: 1, shape: TileChunkCollisionShape2D::Rectangles(vec![([4.0, 0.5], [0.5, 0.5])]) })]) })).id();
    sync(&mut app);
    for (label, entity, published) in [("missing", missing, false), ("invalid shape", invalid, false), ("edge", edge, true), ("concave", concave, true),
        ("composite with hole and multiple islands", group, true), ("tilemap chunk", tilemap, true), ("composite source", sources[0], false)] {
        assert_eq!(physics(&app).collider_to_entity.values().any(|owner| owner.entity == entity), published, "{label}");
        let issued = physics(&app).collider_distance_ref(entity).is_some();
        println!("CD2-11 {label}: published={published} issued={issued}");
        assert!(!issued, "{label}");
    }
}

#[test]
fn cd2_12_filter_independence() {
    let (mut app, a, b) = balls(3.0, 0.0, 1.0);
    for (entity, layer, sensor) in [(a, 1, false), (b, 2, true)] {
        app.world.entity_mut(entity).insert(SceneLayer(layer));
        let mut collider = app.world.get_mut::<Collider2D>(entity).unwrap();
        collider.collision_mask = 0;
        collider.is_sensor = sensor;
    }
    sync(&mut app);
    pair(&app, "CD2-12", a, b, ([1.0, 0.0], [2.0, 0.0], [-1.0, 0.0], 1.0));
}
