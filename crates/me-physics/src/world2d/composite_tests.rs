use super::{PhysicsWorld2D, sample_physics_2d};
use crate::{BodyKind, Collider2D, ColliderShape2D, CompositeBuildError2D, CompositeCollider2D, CompositeIssue2D, CompositeMember2D, CompositeMemberStatus2D, ComputedTileColliderChunks2D,
    PhysicsEventKind::{Enter, Exit}, PhysicsEvents2D, PhysicsPlugin, PhysicsRayHit2D, PhysicsSettings2D, QueryFilter2D, RigidBody2D,
    RuntimeBodyBinding, SceneLayer, TileChunkCollisionShape2D, TileColliderChunk2D, TileColliderGeometryMode, TilemapCollider2D,
    TriggerEvent2D, reset_physics_2d, sync_bodies_and_colliders_2d};
use me_app::App;
use me_base::{Quat, Vec2, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, SceneRecordId};
use rapier2d::{parry::{query::details::distance_segment_segment, shape::Segment}, prelude::{ColliderHandle, Pose}};
use std::collections::{BTreeMap, BTreeSet};

const DT: f32 = 1.0 / 60.0;
const TOL: f32 = 1e-4;
const GROUP_ID: u32 = 100;
const GROUP_LAYER: u8 = 3;
const SENSOR_LAYER: u8 = 4;
const SOURCE_LAYER: u8 = 7;

fn app(gravity: [f32; 2]) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity });
    app
}

fn physics(app: &App) -> &PhysicsWorld2D { app.world.resource() }
fn events(app: &App) -> &PhysicsEvents2D { app.world.resource() }
fn pose(p: Vec2) -> LocalTransform { LocalTransform::from_translation(p.extend(0.0)) }

fn f0(app: &mut App) {
    sync_bodies_and_colliders_2d(&mut app.world);
    let sample = sample_physics_2d(&app.world, &[], &[], &[]);
    assert_eq!(sample.fixed_step, 0);
    assert_eq!(sample.fixed_dt, DT);
    assert!(sample.events.collisions.is_empty() && sample.events.triggers.is_empty());
}

fn at_step(app: &App, step: u64) { assert_eq!(physics(app).fixed_steps, step); }

#[test]
#[ignore = "the individual scenarios already run in the default test set"]
fn composite_fixed_step_co_01_through_06() {
    macro_rules! cases {
        ($($case:ident),+ $(,)?) => { [$( (stringify!($case), $case as fn()) ),+] };
    }
    let cases = cases![
        co_01_slides_across_the_shared_edge_for_210_steps,
        co_02_overlap_queries_and_events_use_group_identity_and_both_masks,
        co_03_concave_queries_agree_at_f0_and_f1_with_polygon_winding_and_inherited_mirror,
        co_04_hole_is_empty_and_its_inner_walls_have_outward_normals,
        co_05_disconnected_and_point_touching_islands_query_once_per_group,
        co_05_circle_and_both_capsule_axes_bound_the_inscribed_error_and_hit_the_poles,
        co_06_surface_updates_and_zero_step_replacements_keep_logical_overlap,
        co_06_moving_a_member_retires_the_generation_and_emits_one_real_exit,
        co_06_removing_a_member_preserves_overlap_until_the_last_member_unbinds,
        co_06_disabled_failed_and_deleted_groups_restore_independent_identity,
        co_06_same_entity_tilemap_chunk_keeps_its_handle_query_and_trigger_identity,
    ];
    let mut failures = Vec::new();
    for (name, run) in cases {
        let passed = std::panic::catch_unwind(run).is_ok();
        println!("{} {name}", if passed { "PASS" } else { "FAIL" });
        if !passed { failures.push(name); }
    }
    println!("CO-01 through CO-06: {} passed, {} failed", cases.len() - failures.len(), failures.len());
    assert!(failures.is_empty(), "failed composite scenarios: {failures:?}");
}

fn group(app: &mut App, id: u32, mask: u32) -> Entity {
    app.world.spawn((LocalTransform::IDENTITY, HierarchyOrder(id), SceneRecordId(u64::from(id)), SceneLayer(GROUP_LAYER),
        CompositeCollider2D { friction: 0.0, restitution: 0.0, collision_mask: mask, ..Default::default() })).id()
}

fn bind(app: &mut App, member: Entity, group: Entity) {
    let stable_id = app.world.get::<SceneRecordId>(group).unwrap().0;
    app.world.entity_mut(member).insert(CompositeMember2D { group: RuntimeBodyBinding::Entity { entity: group, stable_id } });
}

fn shape(app: &mut App, group: Entity, id: u32, center: Vec2, shape: ColliderShape2D) -> Entity {
    let member = app.world.spawn((HierarchyOrder(id), SceneRecordId(u64::from(id)), SceneLayer(SOURCE_LAYER), pose(center), Collider2D { shape, ..Default::default() })).id();
    bind(app, member, group);
    member
}

fn rect(app: &mut App, group: Entity, id: u32, min: [f32; 2], max: [f32; 2]) -> Entity {
    let (min, max) = (Vec2::from_array(min), Vec2::from_array(max));
    shape(app, group, id, (min + max) * 0.5, ColliderShape2D::Cuboid { half_extents: ((max - min) * 0.5).to_array() })
}

fn move_to(app: &mut App, entity: Entity, p: Vec2) {
    app.world.get_mut::<LocalTransform>(entity).unwrap().translation = p.extend(0.0).to_array();
}

fn sensor(app: &mut App, p: Vec2, mask: u32) -> Entity {
    app.world.spawn((HierarchyOrder(200), SceneRecordId(200), SceneLayer(SENSOR_LAYER), pose(p), RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() },
        Collider2D { is_sensor: true, collision_mask: mask, shape: ColliderShape2D::Ball { radius: 0.15 }, ..Default::default() })).id()
}

fn overlap(app: &mut App, mask: u32) -> (Entity, Entity, Entity) {
    let group = group(app, GROUP_ID, mask);
    let a = rect(app, group, 101, [0.0, 0.0], [3.0, 1.0]);
    let b = rect(app, group, 102, [2.0, 0.0], [5.0, 1.0]);
    (group, a, b)
}

#[track_caller]
fn close(actual: f32, expected: f32) { assert!((actual - expected).abs() <= TOL, "expected {expected}, got {actual}"); }

#[track_caller]
fn point_close(actual: Vec2, expected: Vec2) { assert!(actual.distance(expected) <= TOL, "expected {expected:?}, got {actual:?}"); }

#[track_caller]
fn check_hit(hit: PhysicsRayHit2D, entity: Entity, toi: f32, point: Vec2, normal: Vec2) {
    assert_eq!(hit.entity, entity);
    assert!(!hit.is_sensor);
    close(hit.toi, toi);
    point_close(hit.point, point);
    assert!(hit.normal.dot(normal) >= 0.99, "expected normal {normal:?}, got {:?}", hit.normal);
}

#[track_caller]
fn owners(app: &App, point: Vec2, expected: &[Entity]) {
    assert_eq!(physics(app).intersect_point(point, QueryFilter2D::default()), expected, "point {point:?} at step {}", physics(app).fixed_steps);
}

#[track_caller]
fn triggers(app: &App, expected: &[TriggerEvent2D]) {
    assert_eq!(events(app).triggers, expected, "fixed step {}", physics(app).fixed_steps);
    assert!(events(app).collisions.is_empty(), "unexpected solid events: {:?}", events(app).collisions);
}

#[track_caller]
fn handles(app: &App, entity: Entity) -> Vec<ColliderHandle> {
    let handles: Vec<_> = physics(app).collider_handles(entity).collect();
    for &handle in &handles { assert_eq!(physics(app).collider_entity(handle), Some(entity)); }
    handles
}

#[track_caller]
fn retired(app: &App, old: &[ColliderHandle]) {
    assert!(!old.is_empty(), "expected a published generation before rebuild");
    for &handle in old {
        assert_eq!(physics(app).collider_entity(handle), None, "stale reverse index for {handle:?}");
        assert!(physics(app).collider_set.get(handle).is_none(), "stale Rapier handle {handle:?}");
    }
}

#[track_caller]
fn topology(app: &App, group: Entity, area: Option<f64>, islands: usize, holes: usize) -> Vec<Vec<Vec2>> {
    let snapshot = physics(app).composite_snapshot(group).expect("published composite snapshot");
    if let Some(area) = area { assert!((snapshot.area - area).abs() <= f64::from(TOL), "expected area {area}, got {}", snapshot.area); }
    let outlines: Vec<_> = snapshot.rings.iter().filter(|ring| !ring.is_hole).collect();
    assert_eq!(outlines.len(), islands);
    let island_ids: BTreeSet<_> = outlines.iter().map(|ring| ring.island).collect();
    assert_eq!(island_ids.len(), islands);
    assert_eq!(snapshot.rings.len() - outlines.len(), holes);
    assert!(snapshot.rings.iter().all(|ring| island_ids.contains(&ring.island)));
    outlines.into_iter().map(|ring| ring.vertices.iter().copied().map(Vec2::from_array).collect()).collect()
}

#[test]
fn co_06_surface_updates_and_zero_step_replacements_keep_logical_overlap() {
    let mut app = app([0.0; 2]);
    let (group, a, _) = overlap(&mut app, u32::MAX);
    let sensor = sensor(&mut app, Vec2::new(2.5, 0.5), u32::MAX);
    f0(&mut app);
    app.tick_fixed_once();
    let enter = TriggerEvent2D { kind: Enter, sensor, other: group };
    triggers(&app, &[enter]);
    let published = physics(&app).composite_snapshot(group).unwrap().clone();

    app.world.entity_mut(group).insert((SceneLayer(5), CompositeCollider2D { friction: 0.7, restitution: 0.3, collision_mask: 0, ..Default::default() }));
    sync_bodies_and_colliders_2d(&mut app.world);
    let world = physics(&app);
    let same = world.composite_snapshot(group).unwrap();
    assert_eq!((same.generation, &same.handles), (published.generation, &published.handles));
    let collider = &world.collider_set[same.handles[0]];
    close(collider.friction(), 0.7);
    close(collider.restitution(), 0.3);
    let point = Vec2::new(2.5, 0.5);
    assert!(world.intersect_point(point, QueryFilter2D { layer_mask: 1 << GROUP_LAYER, ..Default::default() }).is_empty());
    assert_eq!(world.intersect_point(point, QueryFilter2D { layer_mask: 1 << 5, ..Default::default() }), [group]);
    app.tick_fixed_once();
    triggers(&app, &[TriggerEvent2D { kind: Exit, ..enter }]);

    app.world.get_mut::<CompositeCollider2D>(group).unwrap().collision_mask = u32::MAX;
    app.tick_fixed_once();
    triggers(&app, &[enter]);
    app.world.resource_mut::<PhysicsEvents2D>().clear();
    move_to(&mut app, a, Vec2::new(11.5, 0.5));
    sync_bodies_and_colliders_2d(&mut app.world);
    retired(&app, &published.handles);
    owners(&app, point, &[group]);
    triggers(&app, &[]);
    app.tick_fixed_once();
    triggers(&app, &[]);
}

#[test]
fn co_01_slides_across_the_shared_edge_for_210_steps() {
    let mut app = app([0.0, -9.81]);
    let group = group(&mut app, GROUP_ID, u32::MAX);
    let a = rect(&mut app, group, 101, [0.0, -1.0], [2.0, 0.0]);
    let b = rect(&mut app, group, 102, [2.0, -1.0], [4.0, 0.0]);
    let start = Vec2::new(0.25, 0.15);
    let ball = app.world.spawn((HierarchyOrder(200), SceneRecordId(200), pose(start), RigidBody2D { lock_rotation: true, linear_velocity: [1.0, 0.0], ..Default::default() },
        Collider2D { shape: ColliderShape2D::Ball { radius: 0.15 }, friction: 0.0, restitution: 0.0, ..Default::default() })).id();
    f0(&mut app);
    let rings = topology(&app, group, Some(4.0), 1, 0);
    let ring = &rings[0];
    assert!(ring.len() >= 4);
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        assert!(!((a.x - 2.0).abs() <= TOL && (b.x - 2.0).abs() <= TOL && (a.y - b.y).abs() > TOL), "published a shared-edge segment from {a:?} to {b:?}");
    }
    let original = handles(&app, group);
    assert!(!original.is_empty());
    assert!(handles(&app, a).is_empty() && handles(&app, b).is_empty());
    let generation = physics(&app).composite_snapshot(group).unwrap().generation;
    let initial = sample_physics_2d(&app.world, &[], &[], &[ball]).bodies[0].unwrap();
    point_close(initial.position, start);
    point_close(initial.linear_velocity, Vec2::X);

    let mut enters = 0;
    let mut seam_support = 0;
    let mut x = start.x;
    for step in 1..=210 {
        app.tick_fixed_once();
        let sample = sample_physics_2d(&app.world, &[], &[], &[ball]);
        assert_eq!(sample.fixed_step, step);
        let body = sample.bodies[0].unwrap();
        x = body.position.x;
        assert!((0.12..=0.18).contains(&body.position.y), "step {step}: {body:?}");
        assert!((0.95..=1.05).contains(&body.linear_velocity.x), "step {step}: {body:?}");
        assert!(sample.events.triggers.is_empty());
        for event in sample.events.collisions {
            assert_eq!((event.kind, event.entity_a, event.entity_b), (Enter, group, ball), "step {step}: {event:?}");
            enters += 1;
        }
        for contact in sample.contacts {
            assert_eq!((contact.entity_a, contact.entity_b), (group, ball), "step {step}: {contact:?}");
            assert!(contact.normal_a_to_b.dot(Vec2::Y) >= 0.99, "step {step}, x={x}: {contact:?}");
            if (x - 2.0).abs() <= 0.15 { seam_support += 1; }
        }
    }
    assert!((3.65..=3.85).contains(&x), "step 210: x={x}");
    assert!(seam_support > 0, "no solver contact measured within one ball radius of the seam");
    assert_eq!(enters, 1);
    assert_eq!(handles(&app, group), original, "unchanged topology replaced its handles");
    assert_eq!(physics(&app).composite_snapshot(group).unwrap().generation, generation);
}

#[test]
fn co_02_overlap_queries_and_events_use_group_identity_and_both_masks() {
    for (group_mask, sensor_mask, enabled) in [(1 << SENSOR_LAYER, 1 << GROUP_LAYER, true), (0, 1 << GROUP_LAYER, false), (1 << SENSOR_LAYER, 0, false)] {
        let mut app = app([0.0; 2]);
        let (group, a, b) = overlap(&mut app, group_mask);
        for source in [a, b] { app.world.get_mut::<Collider2D>(source).unwrap().collision_mask = 0; }
        let sensor = sensor(&mut app, Vec2::new(-1.0, 0.5), sensor_mask);
        f0(&mut app);
        topology(&app, group, Some(5.0), 1, 0);

        let filter = QueryFilter2D::default();
        let origin = Vec2::new(-1.0, 0.5);
        let point = Vec2::new(2.5, 0.5);
        let world = physics(&app);
        for filter in [filter, QueryFilter2D { layer_mask: 1 << GROUP_LAYER, ..filter }, QueryFilter2D { exclude_entity: Some(a), ..filter }, QueryFilter2D { exclude_entity: Some(b), ..filter }] {
            assert_eq!(world.intersect_point(point, filter), [group]);
            let hits = world.raycast_all(origin, Vec2::X, 8.0, true, filter);
            assert_eq!(hits.len(), 1);
            check_hit(hits[0], group, 1.0, Vec2::new(0.0, 0.5), Vec2::NEG_X);
        }
        for filter in [QueryFilter2D { layer_mask: 1 << SOURCE_LAYER, ..filter }, QueryFilter2D { exclude_entity: Some(group), ..filter }] {
            assert!(world.intersect_point(point, filter).is_empty());
            assert!(world.raycast_all(origin, Vec2::X, 8.0, true, filter).is_empty());
        }
        let inside = Vec2::new(1.0, 0.5);
        check_hit(world.raycast(inside, Vec2::X, 8.0, false, filter).unwrap(), group, 4.0, Vec2::new(5.0, 0.5), Vec2::X);
        check_hit(world.raycast(inside, Vec2::X, 8.0, true, filter).unwrap(), group, 0.0, inside, Vec2::NEG_X);

        let enter = TriggerEvent2D { kind: Enter, sensor, other: group };
        let exit = TriggerEvent2D { kind: Exit, ..enter };
        let path = [-1.0].into_iter().chain((1..=19).map(|i| i as f32 * 0.25)).chain([6.0, 6.0]);
        for (index, x) in path.enumerate() {
            move_to(&mut app, sensor, Vec2::new(x, 0.5));
            app.tick_fixed_once();
            let sample = sample_physics_2d(&app.world, &[], &[], &[sensor]);
            assert_eq!(sample.fixed_step, index as u64 + 1);
            point_close(sample.bodies[0].unwrap().position, Vec2::new(x, 0.5));
            let expected: &[_] = match (enabled, index) {
                (true, 1) => std::slice::from_ref(&enter),
                (true, 20) => std::slice::from_ref(&exit),
                _ => &[],
            };
            triggers(&app, expected);
        }
    }
}

fn check_concave_queries(app: &mut App, group: Entity, mirrored: bool) {
    let point = |x, y| Vec2::new(if mirrored { 10.0 - x } else { x }, y);
    let filter = QueryFilter2D::default();
    f0(app);
    for step in 0..=1 {
        at_step(app, step);
        topology(app, group, Some(10.0), 1, 0);
        let world = physics(app);
        let origin = point(2.0, 5.0);
        assert!(world.raycast_all(origin, Vec2::NEG_Y, 3.9, true, filter).is_empty());
        check_hit(world.raycast(origin, Vec2::NEG_Y, 6.0, true, filter).unwrap(), group, 4.0, point(2.0, 1.0), Vec2::Y);
        check_hit(world.raycast(point(0.5, 5.0), Vec2::NEG_Y, 6.0, true, filter).unwrap(), group, 1.0, point(0.5, 4.0), Vec2::Y);
        owners(app, point(2.0, 2.0), &[]);
        owners(app, point(0.5, 2.0), &[group]);
        triggers(app, &[]);
        if step == 0 { app.tick_fixed_once(); }
    }
}

#[test]
fn co_03_concave_queries_agree_at_f0_and_f1_with_polygon_winding_and_inherited_mirror() {
    let mut baseline = app([0.0; 2]);
    let baseline_group = group(&mut baseline, GROUP_ID, u32::MAX);
    rect(&mut baseline, baseline_group, 101, [0.0, 0.0], [4.0, 1.0]);
    rect(&mut baseline, baseline_group, 102, [0.0, 1.0], [1.0, 4.0]);
    rect(&mut baseline, baseline_group, 103, [3.0, 1.0], [4.0, 4.0]);
    check_concave_queries(&mut baseline, baseline_group, false);

    for reverse in [false, true] {
        for mirror in [false, true] {
            let mut app = app([0.0; 2]);
            let group = group(&mut app, GROUP_ID, u32::MAX);
            let mut vertices = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [3.0, 4.0], [3.0, 1.0], [1.0, 1.0], [1.0, 4.0], [0.0, 4.0]];
            if reverse { vertices.reverse(); }
            let member = shape(&mut app, group, 101, Vec2::ZERO, ColliderShape2D::Polygon { vertices });
            if mirror {
                let parent = app.world.spawn(LocalTransform::from_trs(Vec3::new(10.0, 0.0, 0.0), Quat::IDENTITY, Vec3::new(-1.0, 1.0, 1.0))).id();
                app.world.entity_mut(member).insert(ParentEntity(parent));
            }
            check_concave_queries(&mut app, group, mirror);
        }
    }
}

#[test]
fn co_04_hole_is_empty_and_its_inner_walls_have_outward_normals() {
    let mut app = app([0.0; 2]);
    let group = group(&mut app, GROUP_ID, u32::MAX);
    rect(&mut app, group, 101, [0.0, 0.0], [4.0, 1.0]);
    rect(&mut app, group, 102, [0.0, 3.0], [4.0, 4.0]);
    rect(&mut app, group, 103, [0.0, 1.0], [1.0, 3.0]);
    rect(&mut app, group, 104, [3.0, 1.0], [4.0, 3.0]);
    let center = Vec2::splat(2.0);
    let sensor = sensor(&mut app, center, u32::MAX);
    f0(&mut app);
    topology(&app, group, Some(12.0), 1, 1);
    owners(&app, center, &[]);
    owners(&app, Vec2::new(1.0, 2.0), &[group]);
    let world = physics(&app);
    let filter = QueryFilter2D::default();
    check_hit(world.raycast(center, Vec2::X, 4.0, true, filter).unwrap(), group, 1.0, Vec2::new(3.0, 2.0), Vec2::NEG_X);
    check_hit(world.raycast(Vec2::new(0.5, 2.0), Vec2::X, 4.0, false, filter).unwrap(), group, 0.5, Vec2::new(1.0, 2.0), Vec2::X);

    app.tick_fixed_once();
    at_step(&app, 1);
    triggers(&app, &[]);
    move_to(&mut app, sensor, Vec2::new(3.25, 2.0));
    app.tick_fixed_once();
    at_step(&app, 2);
    triggers(&app, &[TriggerEvent2D { kind: Enter, sensor, other: group }]);
    app.tick_fixed_once();
    triggers(&app, &[]);
}

#[test]
fn co_05_disconnected_and_point_touching_islands_query_once_per_group() {
    let mut app = app([0.0; 2]);
    let group = group(&mut app, GROUP_ID, u32::MAX);
    rect(&mut app, group, 101, [0.0, 0.0], [1.0, 1.0]);
    let b = rect(&mut app, group, 102, [3.0, 0.0], [4.0, 1.0]);
    f0(&mut app);
    topology(&app, group, Some(2.0), 2, 0);
    let filter = QueryFilter2D::default();
    let hits = physics(&app).raycast_all(Vec2::new(-1.0, 0.5), Vec2::X, 6.0, true, filter);
    assert_eq!(hits.len(), 1);
    check_hit(hits[0], group, 1.0, Vec2::new(0.0, 0.5), Vec2::NEG_X);
    assert!(physics(&app).raycast_all(Vec2::splat(2.0), Vec2::NEG_Y, 4.0, true, filter).is_empty());

    move_to(&mut app, b, Vec2::splat(1.5));
    app.tick_fixed_once();
    at_step(&app, 1);
    let rings = topology(&app, group, Some(2.0), 2, 0);
    for ring in rings { assert!(ring.iter().any(|p| p.distance(Vec2::ONE) <= TOL), "missing point of contact in {ring:?}"); }
    owners(&app, Vec2::ONE, &[group]);
    owners(&app, Vec2::new(0.5, 1.5), &[]);
    owners(&app, Vec2::new(1.5, 0.5), &[]);
}

#[test]
fn co_05_circle_and_both_capsule_axes_bound_the_inscribed_error_and_hit_the_poles() {
    let mut app = app([0.0; 2]);
    let group = group(&mut app, GROUP_ID, u32::MAX);
    let radius = 0.5;
    let fixtures = [(Vec2::ZERO, Vec2::X, 0.0, ColliderShape2D::Ball { radius }),
        (Vec2::new(4.0, 0.0), Vec2::X, 0.75, ColliderShape2D::CapsuleX { half_height: 0.75, radius }),
        (Vec2::new(8.0, 0.0), Vec2::Y, 0.75, ColliderShape2D::CapsuleY { half_height: 0.75, radius })];
    for (index, (center, _, _, collider)) in fixtures.iter().enumerate() {
        shape(&mut app, group, 101 + index as u32, *center, collider.clone());
    }
    f0(&mut app);
    let rings = topology(&app, group, None, 3, 0);
    let filter = QueryFilter2D::default();
    for (center, spine_axis, half_height, _) in fixtures {
        let ring = rings.iter().find(|ring| ring.iter().all(|p| (p.x - center.x).abs() < 2.0)).expect("outline near its analytic shape");
        assert!(ring.len() >= 16);
        let spine_end = spine_axis * half_height;
        let spine = Segment::new(-spine_end, spine_end);
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let local = a - center;
            let projection = spine_axis * local.dot(spine_axis).clamp(-half_height, half_height);
            close(local.distance(projection), radius);
            // The furthest inward point on the chord is the closest point to the analytic spine.
            let inset = radius - distance_segment_segment(&Pose::IDENTITY, &Segment::new(local, b - center), &spine);
            assert!((-1e-5..=0.00101).contains(&inset), "center {center:?}, edge {a:?} to {b:?}: inset {inset}");
        }
        for normal in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            let pole = center + normal * (radius + half_height * spine_axis.dot(normal).abs());
            let hit = physics(&app).raycast(pole + normal, -normal, 1.1, true, filter).unwrap();
            check_hit(hit, group, 1.0, pole, normal);
        }
    }
}

#[test]
fn co_06_moving_a_member_retires_the_generation_and_emits_one_real_exit() {
    let mut app = app([0.0; 2]);
    let (union, a, b) = overlap(&mut app, u32::MAX);
    let other = group(&mut app, 300, u32::MAX);
    rect(&mut app, other, 301, [20.0, 0.0], [21.0, 1.0]);
    let old_point = Vec2::new(0.5, 0.5);
    let new_point = Vec2::new(10.5, 0.5);
    let sensor = sensor(&mut app, old_point, u32::MAX);
    let enter = TriggerEvent2D { kind: Enter, sensor, other: union };
    f0(&mut app);
    owners(&app, old_point, &[union]);
    owners(&app, new_point, &[]);

    app.tick_fixed_once();
    at_step(&app, 1);
    triggers(&app, &[enter]);
    let old = handles(&app, union);
    let unaffected = handles(&app, other);
    let old_generation = physics(&app).composite_snapshot(union).unwrap().generation;
    let other_generation = physics(&app).composite_snapshot(other).unwrap().generation;
    assert!(!unaffected.is_empty());
    move_to(&mut app, a, Vec2::new(11.5, 0.5));
    app.tick_fixed_once();
    at_step(&app, 2);
    owners(&app, old_point, &[]);
    owners(&app, new_point, &[union]);
    owners(&app, Vec2::new(2.5, 0.5), &[union]);
    topology(&app, union, Some(6.0), 2, 0);
    retired(&app, &old);
    assert!(!handles(&app, union).is_empty());
    assert!(physics(&app).composite_snapshot(union).unwrap().generation > old_generation);
    assert_eq!(handles(&app, other), unaffected);
    assert_eq!(physics(&app).composite_snapshot(other).unwrap().generation, other_generation);
    assert!(handles(&app, a).is_empty() && handles(&app, b).is_empty());
    triggers(&app, &[TriggerEvent2D { kind: Exit, ..enter }]);
    app.tick_fixed_once();
    triggers(&app, &[]);
}

#[test]
fn co_06_removing_a_member_preserves_overlap_until_the_last_member_unbinds() {
    let mut app = app([0.0; 2]);
    let (group, a, b) = overlap(&mut app, u32::MAX);
    let covered = Vec2::new(2.5, 0.5);
    let sensor = sensor(&mut app, covered, u32::MAX);
    let enter = TriggerEvent2D { kind: Enter, sensor, other: group };
    f0(&mut app);
    app.tick_fixed_once();
    triggers(&app, &[enter]);

    let old = handles(&app, group);
    assert!(app.world.despawn(a));
    app.tick_fixed_once();
    at_step(&app, 2);
    retired(&app, &old);
    topology(&app, group, Some(3.0), 1, 0);
    owners(&app, covered, &[group]);
    assert!(!handles(&app, group).is_empty());
    assert!(handles(&app, b).is_empty());
    triggers(&app, &[]);

    let old = handles(&app, group);
    app.world.entity_mut(b).remove::<CompositeMember2D>();
    app.tick_fixed_once();
    at_step(&app, 3);
    retired(&app, &old);
    assert!(handles(&app, group).is_empty());
    assert_eq!(handles(&app, b).len(), 1);
    assert_eq!(physics(&app).composite_group_issue(group), Some(CompositeIssue2D::Empty));
    assert_eq!(physics(&app).composite_member_status(b), None);
    owners(&app, covered, &[b]);
    triggers(&app, &[TriggerEvent2D { kind: Enter, sensor, other: b }, TriggerEvent2D { kind: Exit, ..enter }]);
    app.tick_fixed_once();
    triggers(&app, &[]);
}

#[test]
fn co_06_disabled_failed_and_deleted_groups_restore_independent_identity() {
    let mut app = app([0.0; 2]);
    let group = group(&mut app, GROUP_ID, 1 << SENSOR_LAYER);
    let b = rect(&mut app, group, 102, [2.0, 0.0], [5.0, 1.0]);
    let covered = Vec2::new(2.5, 0.5);
    let sensor = sensor(&mut app, covered, u32::MAX);
    let enter_group = TriggerEvent2D { kind: Enter, sensor, other: group };
    let enter_b = TriggerEvent2D { kind: Enter, sensor, other: b };
    let fallback = [enter_b, TriggerEvent2D { kind: Exit, ..enter_group }];
    let recover = [enter_group, TriggerEvent2D { kind: Exit, ..enter_b }];
    f0(&mut app);
    app.tick_fixed_once();
    triggers(&app, &[enter_group]);

    let old = handles(&app, group);
    app.world.get_mut::<CompositeCollider2D>(group).unwrap().enabled = false;
    app.tick_fixed_once();
    at_step(&app, 2);
    retired(&app, &old);
    assert!(handles(&app, group).is_empty());
    assert_eq!(physics(&app).composite_group_issue(group), Some(CompositeIssue2D::DisabledGroup));
    let standalone = handles(&app, b);
    assert_eq!(standalone.len(), 1);
    owners(&app, covered, &[b]);
    triggers(&app, &fallback);

    app.world.get_mut::<CompositeCollider2D>(group).unwrap().enabled = true;
    app.tick_fixed_once();
    at_step(&app, 3);
    retired(&app, &standalone);
    assert!(handles(&app, b).is_empty());
    assert_eq!(physics(&app).composite_member_status(b), Some(CompositeMemberStatus2D::Consumed { group }));
    owners(&app, covered, &[group]);
    triggers(&app, &recover);

    let old = handles(&app, group);
    // The circle is legal on its own, but at r=20 even 256 segments exceed the 0.001 chord budget.
    let far = Vec2::new(100.0, 0.0);
    let too_curved = shape(&mut app, group, 103, far, ColliderShape2D::Ball { radius: 20.0 });
    app.tick_fixed_once();
    at_step(&app, 4);
    retired(&app, &old);
    assert!(handles(&app, group).is_empty());
    let issue = physics(&app).composite_group_issue(group).expect("failure diagnostic");
    assert!(matches!(issue, CompositeIssue2D::BuildFailed(CompositeBuildError2D::CurveLimit { .. })), "expected curvature build failure, got {issue:?}");
    assert_eq!(physics(&app).composite_member_status(b), Some(CompositeMemberStatus2D::Fallback { group: Some(group), issue }));
    let standalone = handles(&app, b);
    assert_eq!(standalone.len(), 1);
    assert_eq!(handles(&app, too_curved).len(), 1);
    owners(&app, covered, &[b]);
    owners(&app, far, &[too_curved]);
    triggers(&app, &fallback);
    app.tick_fixed_once();
    at_step(&app, 5);
    triggers(&app, &[]);
    assert_eq!(handles(&app, b), standalone);
    assert_eq!(physics(&app).composite_group_issue(group), Some(issue));

    assert!(app.world.despawn(too_curved));
    app.tick_fixed_once();
    at_step(&app, 6);
    retired(&app, &standalone);
    topology(&app, group, Some(3.0), 1, 0);
    assert!(handles(&app, b).is_empty());
    owners(&app, covered, &[group]);
    triggers(&app, &recover);

    let old = handles(&app, group);
    assert!(app.world.despawn(group));
    app.tick_fixed_once();
    at_step(&app, 7);
    retired(&app, &old);
    assert!(handles(&app, group).is_empty());
    assert_eq!(handles(&app, b).len(), 1);
    assert_eq!(physics(&app).composite_member_status(b), Some(CompositeMemberStatus2D::Fallback { group: None, issue: CompositeIssue2D::MissingGroup(u64::from(GROUP_ID)) }));
    assert_eq!(app.world.get::<CompositeMember2D>(b).unwrap().group, RuntimeBodyBinding::Missing(u64::from(GROUP_ID)));
    owners(&app, covered, &[b]);
    triggers(&app, &fallback);
    app.tick_fixed_once();
    triggers(&app, &[]);
}

#[test]
fn layer_matrix_updates_composite_and_tilemap_filters_in_place() {
    let mut app = app([0.0; 2]);
    let mask = 1 << SENSOR_LAYER;
    let group = group(&mut app, GROUP_ID, mask);
    rect(&mut app, group, 102, [0.0, 0.0], [1.0, 1.0]);
    let tilemap = app.world.spawn((pose(Vec2::X * 3.0), SceneLayer(GROUP_LAYER), TilemapCollider2D { collision_mask: mask, ..Default::default() },
        ComputedTileColliderChunks2D { chunks: [([0, 0], TileColliderChunk2D { revision: 1,
            shape: TileChunkCollisionShape2D::Rectangles(vec![([0.0; 2], [0.5; 2])]) })].into() })).id();
    f0(&mut app);
    let composite = physics(&app).composite_snapshot(group).unwrap().handles[0];
    let tile = physics(&app).collider_handles(tilemap).next().unwrap();
    for (permit, effective_mask) in [(false, 0), (true, mask)] {
        let mut matrix = crate::PhysicsLayerMatrix::default();
        if !permit {
            matrix.layers_2d[usize::from(GROUP_LAYER)] &= !mask;
            matrix.layers_2d[usize::from(SENSOR_LAYER)] &= !(1 << GROUP_LAYER);
        }
        app.world.insert_resource(matrix);
        sync_bodies_and_colliders_2d(&mut app.world);
        let world = physics(&app);
        assert_eq!(world.composite_snapshot(group).unwrap().handles, [composite]);
        assert_eq!(world.collider_handles(tilemap).collect::<Vec<_>>(), [tile]);
        for handle in [composite, tile] {
            let groups = world.collider_set[handle].collision_groups();
            assert_eq!(groups.memberships.bits(), 1 << GROUP_LAYER);
            assert_eq!(groups.filter.bits(), effective_mask);
        }
    }
    assert_eq!(app.world.get::<CompositeCollider2D>(group).unwrap().collision_mask, mask);
    assert_eq!(app.world.get::<TilemapCollider2D>(tilemap).unwrap().collision_mask, mask);
}

#[test]
fn co_06_same_entity_tilemap_chunk_keeps_its_handle_query_and_trigger_identity() {
    let fixtures = [(TileColliderGeometryMode::MergedRects, TileChunkCollisionShape2D::Rectangles(vec![([4.0, 0.5], [0.5, 0.5])])),
        (TileColliderGeometryMode::OutlinePolylines, TileChunkCollisionShape2D::Polylines(vec![vec![[3.5, 0.0], [4.5, 0.0], [4.5, 1.0], [3.5, 1.0]]]))];
    for (geometry_mode, shape) in fixtures {
        let mut app = app([0.0; 2]);
        let group = group(&mut app, GROUP_ID, u32::MAX);
        let primitive = Vec2::splat(0.5);
        let tilemap = app.world.spawn((HierarchyOrder(101), SceneRecordId(101), LocalTransform::IDENTITY,
            Collider2D { offset: primitive.to_array(), ..Default::default() }, TilemapCollider2D { geometry_mode, ..Default::default() },
            ComputedTileColliderChunks2D { chunks: BTreeMap::from([([0, 0], TileColliderChunk2D { revision: 1, shape })]) })).id();
        let sensor = sensor(&mut app, Vec2::new(3.5, 0.5), u32::MAX);
        let enter_tilemap = TriggerEvent2D { kind: Enter, sensor, other: tilemap };
        let enter_group = TriggerEvent2D { kind: Enter, sensor, other: group };
        f0(&mut app);
        owners(&app, primitive, &[tilemap]);
        let chunk = physics(&app).chunk_collider_handle(tilemap, [0, 0]).unwrap();
        let original = handles(&app, tilemap);
        assert_eq!(original.len(), 2);
        let primitive_handle = original.into_iter().find(|&h| h != chunk).unwrap();

        app.tick_fixed_once();
        triggers(&app, &[enter_tilemap]);
        bind(&mut app, tilemap, group);
        app.tick_fixed_once();
        at_step(&app, 2);
        retired(&app, &[primitive_handle]);
        topology(&app, group, Some(1.0), 1, 0);
        owners(&app, primitive, &[group]);
        assert_eq!(handles(&app, tilemap), [chunk]);
        assert_eq!(physics(&app).chunk_collider_handle(tilemap, [0, 0]), Some(chunk));
        let hit = physics(&app).raycast(Vec2::new(2.0, 0.5), Vec2::X, 4.0, true, QueryFilter2D::default()).unwrap();
        assert_eq!(hit.entity, tilemap);
        assert!(!hit.is_sensor);
        close(hit.toi, 1.5);
        point_close(hit.point, Vec2::new(3.5, 0.5));
        triggers(&app, &[]);

        move_to(&mut app, sensor, primitive);
        app.tick_fixed_once();
        triggers(&app, &[enter_group, TriggerEvent2D { kind: Exit, ..enter_tilemap }]);
        move_to(&mut app, sensor, Vec2::new(3.5, 0.5));
        app.tick_fixed_once();
        triggers(&app, &[enter_tilemap, TriggerEvent2D { kind: Exit, ..enter_group }]);

        let old = handles(&app, group);
        app.world.entity_mut(tilemap).remove::<CompositeMember2D>();
        app.tick_fixed_once();
        retired(&app, &old);
        owners(&app, primitive, &[tilemap]);
        assert_eq!(handles(&app, tilemap).len(), 2);
        assert_eq!(physics(&app).chunk_collider_handle(tilemap, [0, 0]), Some(chunk));
        triggers(&app, &[]);

        app.world.entity_mut(tilemap).remove::<Collider2D>();
        bind(&mut app, tilemap, group);
        app.tick_fixed_once();
        assert_eq!(physics(&app).composite_member_status(tilemap), Some(CompositeMemberStatus2D::Fallback { group: Some(group), issue: CompositeIssue2D::TilemapOnly }));
        assert!(handles(&app, group).is_empty());
        assert_eq!(handles(&app, tilemap), [chunk]);
        triggers(&app, &[]);
    }
}
