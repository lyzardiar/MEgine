use super::*;
use crate::{BodyDisplayPose2D, BodyKind, Collider2D, ColliderShape2D, ComputedTileColliderChunks2D, PhysicsEventKind, PhysicsEvents2D,
    PhysicsPlugin, PhysicsSettings2D, RigidBody2D, SceneLayer, TileChunkCollisionShape2D, TileColliderChunk2D, TilemapCollider2D,
    reset_physics_2d, sync_bodies_and_colliders_2d};
use me_app::{App, PhysicsFixedUpdate, Stage, Time};
use me_base::{Quat, Vec3};
use me_ecs::{HierarchyOrder, IntoScheduleConfigs, LocalTransform, Resource, SceneRecordId, bevy_ecs};

const SETTINGS: PhysicsSettings2D = PhysicsSettings2D { gravity: [0.0; 2] };
const BALL: ColliderShape2D = ColliderShape2D::Ball { radius: 1.0 };

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, SETTINGS);
    app.world.resource_mut::<Time>().fixed_dt = 1.0 / 60.0;
    app
}

fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource() }

fn spawn(app: &mut App, shape: ColliderShape2D, xy: [f32; 2], order: u32, layer: u8, dynamic: bool) -> Entity {
    let mut entity = app.world.spawn((LocalTransform::from_translation(Vec3::new(xy[0], xy[1], 0.0)),
        Collider2D { shape, ..Default::default() }, HierarchyOrder(order), SceneLayer(layer), SceneRecordId(u64::from(order) + 1000)));
    if dynamic { entity.insert(RigidBody2D { kind: BodyKind::Dynamic, ..Default::default() }); }
    entity.id()
}

fn sync(app: &mut App) { sync_bodies_and_colliders_2d(&mut app.world); }

fn freeze(app: &mut App, entity: Entity) {
    sync(app);
    app.world.resource_mut::<PhysicsWorld2D>().set_body_frozen(entity, true);
}

fn circle_pair(x: f32) -> (App, Entity, Entity) {
    let mut app = app();
    let a = spawn(&mut app, BALL, [0.0, 0.0], 0, 0, true);
    let b = spawn(&mut app, BALL, [x, 0.0], 2, 2, false);
    freeze(&mut app, a);
    (app, a, b)
}

fn query(app: &App, entity: Entity, options: ContactQuery2D) -> Vec<ContactPoint2D> {
    physics(app).get_contacts(&app.world, entity, options)
}

fn read(app: &App, entity: Entity) -> Vec<ContactPoint2D> { query(app, entity, ContactQuery2D::default()) }

fn snapshot(world: &World, a: Entity) -> impl PartialEq + std::fmt::Debug + use<> {
    let physics = world.resource::<PhysicsWorld2D>();
    let events = world.resource::<PhysicsEvents2D>();
    let body = &physics.rigid_body_set[physics.body_handle(a).unwrap()];
    (physics.contact_fixed_step(), *body.position(), events.collisions.clone(), events.triggers.clone())
}

#[track_caller]
fn check(hit: ContactPoint2D, pair: [Entity; 2], slots: [ColliderSlot; 2], point: [f32; 2], normal: [f32; 2], separation: f32) {
    assert_eq!([hit.self_entity, hit.other_entity], pair);
    assert_eq!([hit.self_slot, hit.other_slot], slots);
    assert!((hit.point - Vec2::from_array(point)).abs().max_element() <= 1e-4, "{hit:?}");
    assert!((hit.normal - Vec2::from_array(normal)).abs().max_element() <= 1e-5, "{hit:?}");
    assert!((hit.normal.length() - 1.0).abs() <= 1e-5, "{hit:?}");
    assert!((hit.separation - separation).abs() <= 1e-4, "{hit:?}");
    for value in [hit.point.x, hit.point.y, hit.normal.x, hit.normal.y, hit.separation] {
        assert_ne!(value.to_bits(), (-0.0_f32).to_bits());
    }
}

#[track_caller]
fn circle(app: &App, a: Entity, b: Entity, point: f32, separation: f32) {
    let [forward] = read(app, a).try_into().expect("one contact on A");
    let [reverse] = read(app, b).try_into().expect("one contact on B");
    check(forward, [a, b], [ColliderSlot::Single; 2], [point, 0.0], [1.0, 0.0], separation);
    check(reverse, [b, a], [ColliderSlot::Single; 2], [point, 0.0], [-1.0, 0.0], separation);
    assert_eq!((forward.point, forward.normal, forward.separation), (reverse.point, -reverse.normal, reverse.separation));
}

#[test]
fn ct2_01_round_tangent_and_gap() {
    for x in [1.75, 2.0, 2.0 + 1.0 / 8192.0] {
        let (mut app, a, b) = circle_pair(x);
        app.tick_fixed_once();
        assert_eq!(physics(&app).contact_fixed_step(), 1);
        if x > 2.0 { assert!(read(&app, a).is_empty() && read(&app, b).is_empty()); }
        else { circle(&app, a, b, x * 0.5, x - 2.0); }
    }
}

#[test]
fn ct2_02_box_points_keep_order_when_insertion_reverses() {
    for reverse in [false, true] {
        let mut app = app();
        let actor = |app: &mut App| spawn(app, ColliderShape2D::Cuboid { half_extents: [1.0, 0.5] }, [0.0, 0.875], 0, 0, true);
        let floor = |app: &mut App| spawn(app, ColliderShape2D::Cuboid { half_extents: [2.0, 0.75] }, [0.0, -0.25], 1, 0, false);
        let (a, f) = if reverse { let f = floor(&mut app); sync(&mut app); (actor(&mut app), f) }
            else { let a = actor(&mut app); sync(&mut app); (a, floor(&mut app)) };
        freeze(&mut app, a);
        let collider_index = |entity| physics(&app).entity_to_colliders[&entity][&ColliderSlot::Single].handle.into_raw_parts().0;
        assert_eq!(collider_index(f) < collider_index(a), reverse);
        app.tick_fixed_once();
        assert!(physics(&app).body_grounded(a));
        let [a_left, a_right] = read(&app, a).try_into().expect("two A points");
        let [f_left, f_right] = read(&app, f).try_into().expect("two floor points");
        for (left, right, x) in [(a_left, f_left, -1.0), (a_right, f_right, 1.0)] {
            check(left, [a, f], [ColliderSlot::Single; 2], [x, 0.4375], [0.0, -1.0], -0.125);
            check(right, [f, a], [ColliderSlot::Single; 2], [x, 0.4375], [0.0, 1.0], -0.125);
        }
    }
}

#[test]
fn grounded2d_follows_support_normals() {
    for (degrees, grounded) in [(0.0_f32, true), (45.0, true), (75.0, false), (90.0, false), (180.0, false)] {
        let mut app = app();
        let angle = degrees.to_radians();
        let center = Vec2::new(-angle.sin(), angle.cos()) * 1.125;
        let actor = spawn(&mut app, BALL, center.to_array(), 0, 0, true);
        let floor = spawn(&mut app, ColliderShape2D::Cuboid { half_extents: [2.0, 0.25] }, [0.0, 0.0], 1, 0, false);
        *app.world.get_mut::<LocalTransform>(floor).unwrap() = LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(angle), Vec3::ONE);
        app.world.entity_mut(floor).insert(RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() });
        freeze(&mut app, actor);
        assert!(!physics(&app).body_grounded(actor));
        app.tick_fixed_once();
        assert!(!read(&app, actor).is_empty(), "angle {degrees}");
        assert_eq!(physics(&app).body_grounded(actor), grounded, "angle {degrees}");
        assert!(!physics(&app).body_grounded(floor), "angle {degrees}");
    }
}

#[test]
fn grounded2d_rejects_filtered_and_expired_support() {
    let mut app = app();
    let actor = spawn(&mut app, BALL, [0.0, 1.2421875], 0, 0, true);
    let floor = spawn(&mut app, ColliderShape2D::Cuboid { half_extents: [2.0, 0.25] }, [0.0, 0.0], 1, 1, false);
    app.world.get_mut::<Collider2D>(floor).unwrap().collision_mask &= !1;
    freeze(&mut app, actor);
    app.tick_fixed_once();
    assert!(!physics(&app).body_grounded(actor));
    app.world.get_mut::<Collider2D>(floor).unwrap().collision_mask |= 1;
    app.tick_fixed_once();
    assert!(physics(&app).body_grounded(actor));

    for ignore in [true, false] {
        let state = physics(&app);
        let own = state.get_collider_ref_2d(&app.world, actor).unwrap();
        let other = state.get_collider_ref_2d(&app.world, floor).unwrap();
        assert!(state.ignore_collision_2d(&app.world, own, other, ignore));
        assert_eq!(state.body_grounded(actor), ignore);
        app.tick_fixed_once();
        assert_eq!(physics(&app).body_grounded(actor), !ignore);
    }

    for sensor in [true, false] {
        app.world.get_mut::<Collider2D>(floor).unwrap().is_sensor = sensor;
        sync(&mut app);
        assert!(!physics(&app).body_grounded(actor));
    }
    app.tick_fixed_once();
    assert!(physics(&app).body_grounded(actor));
    app.world.entity_mut(floor).remove::<Collider2D>();
    sync(&mut app);
    assert!(!physics(&app).body_grounded(actor));
}

#[test]
fn ct2_03_and_08_chunk_order_filter_and_partial_retirement() {
    let mut app = app();
    let a = spawn(&mut app, ColliderShape2D::Cuboid { half_extents: [3.0, 0.5] }, [0.0, 0.875], 0, 0, true);
    let chunk = |x, revision| TileColliderChunk2D { revision, shape: TileChunkCollisionShape2D::Rectangles(vec![([x, -0.25], [0.5, 0.75])]) };
    let t = app.world.spawn((TilemapCollider2D::default(), HierarchyOrder(1), SceneRecordId(1001), ComputedTileColliderChunks2D {
        chunks: [([-1, 0], chunk(1.5, 1)), ([0, 0], chunk(-1.5, 1))].into(),
    })).id();
    freeze(&mut app, a);
    let removed = ColliderSlot::Chunk([-1, 0]);
    let kept = ColliderSlot::Chunk([0, 0]);
    for (slot, min, max) in [(removed, 1.0, 2.0), (kept, -2.0, -1.0)] {
        let handle = physics(&app).entity_to_colliders[&t][&slot].handle;
        let bounds = physics(&app).collider_set[handle].compute_aabb();
        assert_eq!((bounds.mins, bounds.maxs), (Vec2::new(min, -1.0), Vec2::new(max, 0.5)));
    }
    app.tick_fixed_once();
    let all = read(&app, a);
    assert_eq!(all.len(), 4);
    for (hit, (slot, x)) in all.iter().zip([(removed, 1.0), (removed, 2.0), (kept, -2.0), (kept, -1.0)]) {
        check(*hit, [a, t], [ColliderSlot::Single, slot], [x, 0.4375], [0.0, -1.0], -0.125);
    }
    let filtered = |slot| ContactQuery2D { self_slot: Some(slot), ..Default::default() };
    let reverse = query(&app, t, filtered(kept));
    assert_eq!(reverse.len(), 2);
    for (hit, x) in reverse.into_iter().zip([-2.0, -1.0]) { check(hit, [t, a], [kept, ColliderSlot::Single], [x, 0.4375], [0.0, 1.0], -0.125); }
    assert!(query(&app, t, filtered(ColliderSlot::Chunk([2, 0]))).is_empty());
    app.world.get_mut::<ComputedTileColliderChunks2D>(t).unwrap().chunks.remove(&[-1, 0]);
    sync(&mut app);
    assert_eq!(physics(&app).contact_fixed_step(), 1);
    assert_eq!(read(&app, a), all[2..]);
    assert!(query(&app, t, filtered(removed)).is_empty());
    app.tick_fixed_once();
    assert_eq!(read(&app, a), all[2..]);
    app.world.get_mut::<ComputedTileColliderChunks2D>(t).unwrap().chunks.insert([-1, 0], chunk(1.5, 2));
    sync(&mut app);
    assert_eq!(physics(&app).contact_fixed_step(), 2);
    assert_eq!(read(&app, a), all[2..]);
    app.tick_fixed_once();
    assert_eq!(physics(&app).contact_fixed_step(), 3);
    assert_eq!(read(&app, a), all);
}

#[test]
fn ct2_04_layer_and_other_entity_are_intersected() {
    let (mut app, a, b) = circle_pair(1.75);
    let c = spawn(&mut app, BALL, [-1.75, 0.0], 1, 31, false);
    app.tick_fixed_once();
    let [left, right] = read(&app, a).try_into().expect("both layers");
    check(left, [a, c], [ColliderSlot::Single; 2], [-0.875, 0.0], [-1.0, 0.0], -0.25);
    check(right, [a, b], [ColliderSlot::Single; 2], [0.875, 0.0], [1.0, 0.0], -0.25);
    let filter = |layer_mask, other_entity| ContactQuery2D { layer_mask, other_entity, ..Default::default() };
    assert_eq!(query(&app, a, filter(1 << 31, None)), [left]);
    assert_eq!(query(&app, a, filter(4, None)), [right]);
    assert_eq!(query(&app, a, filter((1 << 31) | 4, None)), [left, right]);
    assert!(query(&app, a, filter(0, None)).is_empty() && query(&app, a, filter(1 << 31, Some(b))).is_empty());
    assert_eq!(query(&app, c, filter(1, None)).len(), 1);
    assert!(query(&app, c, filter(1 << 31, None)).is_empty());
    app.world.get_mut::<Collider2D>(b).unwrap().collision_mask &= !1;
    app.world.get_mut::<SceneLayer>(c).unwrap().0 = 7;
    sync(&mut app);
    assert_eq!(query(&app, a, filter(1 << 31, None)), [left]);
    assert_eq!(read(&app, a), [left, right]);
    app.tick_fixed_once();
    assert_eq!(read(&app, a), [left]);
    assert_eq!(query(&app, a, filter(1 << 7, None)), [left]);
}

#[test]
fn ct2_05_trigger_classification_and_same_handle_round_trip() {
    let (mut app, a, b) = circle_pair(1.75);
    let sensor = |app: &mut App, value| { app.world.get_mut::<Collider2D>(b).unwrap().is_sensor = value; };
    sensor(&mut app, true);
    app.tick_fixed_once();
    assert!(app.world.resource::<PhysicsEvents2D>().triggers.iter().any(|event| event.kind == PhysicsEventKind::Enter && event.sensor == b && event.other == a));
    assert!(read(&app, a).is_empty() && read(&app, b).is_empty());
    sensor(&mut app, false);
    app.tick_fixed_once();
    circle(&app, a, b, 0.875, -0.25);
    sensor(&mut app, true);
    sync(&mut app);
    assert_eq!(physics(&app).contact_fixed_step(), 2);
    assert!(read(&app, a).is_empty() && read(&app, b).is_empty());
    sensor(&mut app, false);
    sync(&mut app);
    assert!(read(&app, a).is_empty() && read(&app, b).is_empty());
    sensor(&mut app, true);
    app.tick_fixed_once();
    assert!(app.world.resource::<PhysicsEvents2D>().triggers.iter().any(|event| event.kind == PhysicsEventKind::Enter && event.sensor == b && event.other == a));
    assert!(read(&app, a).is_empty() && read(&app, b).is_empty());
}

fn move_away(world: &mut World, entity: Entity) {
    assert!(world.resource_mut::<PhysicsWorld2D>().queue_body_pose_reset(entity, BodyDisplayPose2D { position: Vec2::new(5.0, 0.0), angle: 0.0 }));
}

#[test]
fn ct2_06_zero_step_keeps_contacts_and_exit_publishes_empty() {
    let (mut app, a, b) = circle_pair(1.75);
    assert_eq!(physics(&app).contact_fixed_step(), 0);
    assert!(read(&app, a).is_empty() && read(&app, b).is_empty());
    app.tick_fixed_once();
    let saved = read(&app, a);
    move_away(&mut app.world, a);
    for _ in 0..2 {
        app.tick(0.0);
        assert_eq!(physics(&app).contact_fixed_step(), 1);
        circle(&app, a, b, 0.875, -0.25);
    }
    app.tick_fixed_once();
    assert_eq!(physics(&app).contact_fixed_step(), 2);
    assert!(app.world.resource::<PhysicsEvents2D>().collisions.iter().any(|event| event.kind == PhysicsEventKind::Exit && event.entity_a == a && event.entity_b == b));
    assert!(read(&app, a).is_empty() && read(&app, b).is_empty());
    app.world.resource_mut::<PhysicsEvents2D>().clear();
    assert!(read(&app, a).is_empty());
    check(saved[0], [a, b], [ColliderSlot::Single; 2], [0.875, 0.0], [1.0, 0.0], -0.25);
}

#[test]
fn ct2_07_destroyed_and_reused_entities_expire_on_both_sides() {
    let (mut app, a, b) = circle_pair(1.75);
    app.tick_fixed_once();
    let new_b = app.world.despawn_no_free(b).unwrap();
    assert!(read(&app, a).is_empty() && read(&app, b).is_empty());
    app.world.spawn_at(new_b, (LocalTransform::from_translation(Vec3::new(1.75, 0.0, 0.0)),
        Collider2D { shape: BALL, ..Default::default() }, HierarchyOrder(2), SceneLayer(2), SceneRecordId(1002))).unwrap();
    assert_eq!(new_b.index(), b.index());
    assert_ne!(new_b, b);
    sync(&mut app);
    assert_eq!(physics(&app).contact_fixed_step(), 1);
    assert!(read(&app, a).is_empty() && read(&app, new_b).is_empty());
    app.tick_fixed_once();
    circle(&app, a, new_b, 0.875, -0.25);
    assert!(query(&app, a, ContactQuery2D { other_entity: Some(b), ..Default::default() }).is_empty());
    reset_physics_2d(&mut app.world, SETTINGS);
    assert_eq!(physics(&app).contact_fixed_step(), 0);
    assert!(read(&app, a).is_empty());
}

#[derive(Resource)]
struct BeforePhysics { actor: Entity, samples: Vec<(u64, Vec<ContactPoint2D>)> }

#[test]
fn ct2_09_fixed_callbacks_see_previous_snapshot_and_reads_leave_state_untouched() {
    let (mut app, a, b) = circle_pair(1.75);
    app.world.insert_resource(BeforePhysics { actor: a, samples: Vec::new() });
    app.add_systems(Stage::FixedUpdate, (|world: &mut World| {
        let a = world.resource::<BeforePhysics>().actor;
        let before = snapshot(world, a);
        let physics = world.resource::<PhysicsWorld2D>();
        let sample = (physics.contact_fixed_step(), physics.get_contacts(world, a, ContactQuery2D::default()));
        assert_eq!(snapshot(world, a), before);
        if sample.0 == 1 { move_away(world, a); }
        world.resource_mut::<BeforePhysics>().samples.push(sample);
    }).before(PhysicsFixedUpdate));
    let before = snapshot(&app.world, a);
    assert!(read(&app, a).is_empty() && read(&app, b).is_empty());
    assert_eq!(snapshot(&app.world, a), before);
    app.tick(2.0 / 60.0);
    let [(f0, empty), (f1, contacts)] = app.world.resource::<BeforePhysics>().samples.as_slice() else { panic!("expected two pre-physics samples"); };
    assert_eq!((*f0, *f1), (0, 1));
    assert!(empty.is_empty());
    assert_eq!(contacts.len(), 1);
    check(contacts[0], [a, b], [ColliderSlot::Single; 2], [0.875, 0.0], [1.0, 0.0], -0.25);
    let after = snapshot(&app.world, a);
    assert_eq!(physics(&app).contact_fixed_step(), 2);
    assert!(read(&app, a).is_empty() && read(&app, b).is_empty());
    assert_eq!(snapshot(&app.world, a), after);
}
