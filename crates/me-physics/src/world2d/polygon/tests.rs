use super::super::{PhysicsRayProbe2D, PhysicsWorld2D, sample_physics_2d};
use super::*;
use crate::{BodyKind, Collider2D, ColliderShape2D, PhysicsEventKind, PhysicsPlugin, PhysicsSettings2D, QueryFilter2D, RigidBody2D,
    SceneLayer, TriggerEvent2D, reset_physics_2d, sync_bodies_and_colliders_2d};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, SceneActive};

const U: [[f32; 2]; 8] = [[0., 0.], [4., 0.], [4., 4.], [3., 4.], [3., 1.], [1., 1.], [1., 4.], [0., 4.]];

fn app(gravity: [f32; 2]) -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    reset_physics_2d(&mut app.world, PhysicsSettings2D { gravity });
    app
}

fn polygon(vertices: &[[f32; 2]]) -> Collider2D {
    Collider2D { shape: ColliderShape2D::Polygon { vertices: vertices.to_vec() }, friction: 0.0, restitution: 0.0, ..Default::default() }
}

fn ball(radius: f32) -> Collider2D {
    Collider2D { shape: ColliderShape2D::Ball { radius }, ..polygon(&[]) }
}

fn pose(x: f32, y: f32) -> LocalTransform { LocalTransform::from_translation(Vec3::new(x, y, 0.0)) }

fn probe(origin: Vec2, direction: Vec2, max_toi: f32, solid: bool) -> PhysicsRayProbe2D {
    PhysicsRayProbe2D { origin, direction, max_toi, solid, filter: QueryFilter2D::default() }
}

fn close(a: f32, b: f32) { assert!((a - b).abs() <= 1e-4, "{a} != {b}"); }

fn close_vec(a: Vec2, b: Vec2) { assert!((a - b).length() <= 1e-4, "{a:?} != {b:?}"); }

fn check_u_queries(app: &mut App, entity: Entity, reflected: bool, dynamic: bool) {
    let point = |x, y| Vec2::new(if reflected { 10.0 - x } else { x }, y);
    let right = if reflected { Vec2::NEG_X } else { Vec2::X };
    let rays = [probe(point(2.0, 5.0), Vec2::NEG_Y, 3.9, true), probe(point(2.0, 5.0), Vec2::NEG_Y, 6.0, true),
        probe(point(0.5, 5.0), Vec2::NEG_Y, 6.0, true), probe(point(0.5, 2.0), right, 6.0, true),
        probe(point(0.5, 2.0), right, 6.0, false)];
    let gap_edge = if reflected { 9.0f32.next_down() } else { 1.0f32.next_up() };
    let points = [point(2.0, 2.0), point(0.5, 2.0), point(1.0, 2.0), Vec2::new(gap_edge, 2.0)].map(|p| (p, QueryFilter2D::default()));
    sync_bodies_and_colliders_2d(&mut app.world);
    for step in 0..=1 {
        let sample = sample_physics_2d(&app.world, &rays, &points, &[entity]);
        assert_eq!(sample.fixed_step, step);
        close(sample.fixed_dt, 1.0 / 60.0);
        assert_eq!(sample.points, [vec![], vec![entity], vec![entity], vec![]]);
        assert!(sample.rays[0].is_empty());
        for (index, (toi, hit_point, normal)) in [(4.0, point(2.0, 1.0), Vec2::Y), (1.0, point(0.5, 4.0), Vec2::Y),
            (0.0, point(0.5, 2.0), -right), (0.5, point(1.0, 2.0), right)].into_iter().enumerate()
        {
            let [hit] = sample.rays[index + 1].as_slice() else { panic!("probe {index}: {:?}", sample.rays[index + 1]); };
            assert_eq!(hit.entity, entity);
            close(hit.toi, toi);
            close_vec(hit.point, hit_point);
            close_vec(hit.normal, normal);
        }
        if dynamic { close(sample.bodies[0].unwrap().mass, 10.0); }
        if step == 0 { app.tick_fixed_once(); }
    }
}

#[test]
fn polygon_pc01_zero_step_outline_rays_point_boundary_and_dynamic_mass() {
    for dynamic in [false, true] {
        let mut app = app([0.0, 0.0]);
        let entity = app.world.spawn(polygon(&U)).id();
        if dynamic { app.world.entity_mut(entity).insert(RigidBody2D::default()); }
        check_u_queries(&mut app, entity, false, dynamic);
    }
}

#[test]
fn polygon_pc02_authored_winding_entity_and_parent_reflection() {
    for reverse in [false, true] {
        for inherit in [false, true] {
            let mut app = app([0.0, 0.0]);
            let mut vertices = U;
            if reverse { vertices.reverse(); }
            let reflected = LocalTransform::from_trs(Vec3::new(10.0, 0.0, 0.0), Quat::IDENTITY, Vec3::new(-1.0, 1.0, 1.0));
            let entity = app.world.spawn(polygon(&vertices)).id();
            if inherit {
                let parent = app.world.spawn(reflected).id();
                app.world.entity_mut(entity).insert(ParentEntity(parent));
            } else {
                app.world.entity_mut(entity).insert(reflected);
            }
            check_u_queries(&mut app, entity, true, false);
            assert_eq!(app.world.get::<Collider2D>(entity).unwrap().shape, polygon(&vertices).shape);
        }
    }
    for attached in [false, true] {
        let mut app = app([0.0, 0.0]);
        let transformed = LocalTransform::from_trs(Vec3::new(10.0, 0.0, 0.0), Quat::IDENTITY, Vec3::new(-2.0, 1.5, 1.0));
        let entity = app.world.spawn((transformed, Collider2D { offset: [1.0, 0.5], ..polygon(&U) })).id();
        if attached { app.world.entity_mut(entity).insert(RigidBody2D::default()); }
        sync_bodies_and_colliders_2d(&mut app.world);
        let report = sample_physics_2d(&app.world, &[probe(Vec2::new(5.0, 8.0), Vec2::NEG_Y, 8.0, true)], &[], &[entity]);
        let [hit] = report.rays[0].as_slice() else { panic!("scaled ray: {:?}", report.rays); };
        assert_eq!(hit.entity, entity);
        close(hit.toi, 5.75);
        close_vec(hit.point, Vec2::new(5.0, 2.25));
        close_vec(hit.normal, Vec2::Y);
        if attached { close(report.bodies[0].unwrap().mass, 30.0); }
    }

    let mut app = app([0.0, 0.0]);
    let parent = app.world.spawn(LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(0.4), Vec3::new(-2.0, 1.5, 1.0))).id();
    let entity = app.world.spawn((ParentEntity(parent), polygon(&U), RigidBody2D { angular_velocity: 2.0, ..Default::default() })).id();
    app.tick_fixed_once();
    let angle = sample_physics_2d(&app.world, &[], &[], &[entity]).bodies[0].unwrap().angle;
    let (world, _) = crate::live_physics_transform_2d(&app.world, entity);
    close_vec(world.x_axis.truncate().truncate().normalize(), Vec2::from_angle(angle));
}

#[test]
fn polygon_pc03_invalid_inputs_deduplicate_diagnostics_and_recover() {
    let mut app = app([0.0, 0.0]);
    let invalid = [
        (vec![[0., 0.], [2., 2.], [0., 2.], [2., 0.]], "intersecting_edges"),
        (vec![[0., 0.], [1., 0.]], "vertex_count"), (vec![[0.; 2]; 65], "vertex_count"),
        (vec![[0., 0.], [1., 0.], [0., f32::NAN]], "non_finite_vertex"),
        (vec![[0., 0.], [1., 0.], [0., 1.], [0., 0.]], "short_edge"),
        (vec![[0., 0.], [4., 0.], [4., 4.], [2., 0.], [0., 4.]], "intersecting_edges"),
        (vec![[0., 0.], [2., 0.], [1., 0.], [1., 2.], [0., 2.]], "intersecting_edges"),
        (vec![[0., 0.], [1., 0.], [0.5, 1e-9]], "area_too_small"),
    ];
    let entity = app.world.spawn(polygon(&U)).id();
    let rays = [probe(Vec2::new(0.25, 5.0), Vec2::NEG_Y, 6.0, true)];
    let points = [(Vec2::new(0.25, 0.25), QueryFilter2D::default())];
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(sample_physics_2d(&app.world, &rays, &points, &[]).points[0], [entity]);
    for (index, (vertices, expected)) in invalid.into_iter().enumerate() {
        app.world.get_mut::<Collider2D>(entity).unwrap().shape = polygon(&vertices).shape;
        for repeat in 0..3 {
            if repeat == 2 { app.tick_fixed_once(); } else { sync_bodies_and_colliders_2d(&mut app.world); }
            let sample = sample_physics_2d(&app.world, &rays, &points, &[]);
            assert!(sample.rays[0].is_empty() && sample.points[0].is_empty());
            let [(owner, diagnostic)] = sample.polygon_diagnostics.as_slice() else { panic!("{:?}", sample.polygon_diagnostics); };
            assert_eq!(*owner, entity);
            assert_eq!(diagnostic.occurrences, index as u64 + 1);
            let PolygonColliderIssue2D::InvalidShape(error) = diagnostic.issue else { panic!("{diagnostic:?}"); };
            assert_eq!(error.code(), expected);
            if index == 0 { assert_eq!(error, PolygonError::IntersectingEdges { edges: [0, 2] }); }
        }
    }
    let mut shape64: Vec<_> = (0..64).map(|i| {
        let a = i as f32 * std::f32::consts::TAU / 64.0;
        [a.cos(), a.sin()]
    }).collect();
    for valid in [vec![[0., 0.], [1., 0.], [0., 1.]], std::mem::take(&mut shape64), vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
        vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]], vec![[0., 0.], [0.5, 0.], [1., 0.], [1., 1.], [0., 1.]]]
    {
        app.world.get_mut::<Collider2D>(entity).unwrap().shape = polygon(&valid).shape;
        sync_bodies_and_colliders_2d(&mut app.world);
        let sample = sample_physics_2d(&app.world, &rays, &points, &[]);
        assert_eq!(sample.rays[0][0].entity, entity);
        assert_eq!(sample.points[0], [entity]);
        assert!(sample.polygon_diagnostics.is_empty());
    }
    app.world.get_mut::<LocalTransform>(entity).unwrap().scale[1] = 0.0;
    sync_bodies_and_colliders_2d(&mut app.world);
    let sample = sample_physics_2d(&app.world, &rays, &points, &[]);
    assert!(sample.rays[0].is_empty());
    assert_eq!(sample.polygon_diagnostics[0].1.issue, PolygonColliderIssue2D::DegenerateTransform);
    app.world.get_mut::<LocalTransform>(entity).unwrap().scale[1] = 1.0;
    sync_bodies_and_colliders_2d(&mut app.world);
    assert_eq!(sample_physics_2d(&app.world, &rays, &points, &[]).rays[0][0].entity, entity);
}

#[test]
fn polygon_pc04_support_stays_flat_over_internal_seam_for_210_steps() {
    let mut app = app([0.0, -9.81]);
    let vertices = [[0., 0.], [2., 0.], [4., 0.], [4., 2.], [3., 2.], [3., 1.], [1., 1.], [1., 2.], [0., 2.]];
    let transform = LocalTransform::from_trs(Vec3::new(4.0, 2.0, 0.0), Quat::from_rotation_z(std::f32::consts::PI), Vec3::ONE);
    let platform = app.world.spawn((transform, polygon(&vertices), HierarchyOrder(0))).id();
    let actor = app.world.spawn((pose(0.25, 2.15), ball(0.15), HierarchyOrder(1),
        RigidBody2D { lock_rotation: true, linear_velocity: [1.0, 0.0], ..Default::default() })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let physics = app.world.resource::<PhysicsWorld2D>();
    let handle = physics.collider_handles(platform).next().unwrap();
    assert_eq!(physics.collider_handles(platform).count(), 1);
    let polygon = &physics.polygon_colliders[&handle];
    let pose = *physics.collider_set[handle].position();
    let seam = Vec2::new(2.0, 2.0);
    let internal_at_seam = polygon.pieces.iter().flat_map(|piece| &piece.edges).filter(|(edge, boundary)| !boundary &&
        [edge.start, edge.end].iter().any(|p| (pose * p.as_vec2()).distance(seam) <= 1e-4)).count();
    assert!(internal_at_seam >= 2);
    for (index, piece) in polygon.pieces.iter().enumerate() {
        for (edge, _) in piece.edges.iter().filter(|(_, boundary)| !boundary) {
            let point = edge.start.midpoint(edge.end);
            assert_eq!(polygon.contact_normal(index as u32, point, edge.normal), None);
        }
    }
    let rays = [probe(Vec2::new(2.0, 1.5), Vec2::Y, 2.0, false)];
    let zero = sample_physics_2d(&app.world, &rays, &[], &[actor]);
    close(zero.rays[0][0].toi, 0.5);
    close_vec(zero.rays[0][0].point, seam);
    close_vec(zero.rays[0][0].normal, Vec2::Y);
    let mut enter_steps = Vec::new();
    let mut final_x = zero.bodies[0].unwrap().position.x;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut min_vx = f32::INFINITY;
    let mut max_vx = f32::NEG_INFINITY;
    let mut min_normal_y = f32::INFINITY;
    for step in 1..=210 {
        app.tick_fixed_once();
        let report = sample_physics_2d(&app.world, &[], &[], &[actor]);
        assert_eq!(report.fixed_step, step);
        let body = report.bodies[0].unwrap();
        final_x = body.position.x;
        min_y = min_y.min(body.position.y);
        max_y = max_y.max(body.position.y);
        min_vx = min_vx.min(body.linear_velocity.x);
        max_vx = max_vx.max(body.linear_velocity.x);
        assert!((2.12..=2.18).contains(&body.position.y), "step {step}: {body:?}");
        assert!((0.95..=1.05).contains(&body.linear_velocity.x), "step {step}: {body:?}");
        assert!(!report.contacts.is_empty(), "step {step}: no support at {body:?}");
        for contact in &report.contacts {
            assert_eq!((contact.entity_a, contact.entity_b), (platform, actor));
            assert!(contact.normal_a_to_b.y >= 0.99, "step {step}: {contact:?}");
            min_normal_y = min_normal_y.min(contact.normal_a_to_b.y);
        }
        for event in report.events.collisions {
            assert_eq!((event.entity_a, event.entity_b, event.kind), (platform, actor, PhysicsEventKind::Enter));
            enter_steps.push(step);
        }
    }
    assert!((3.65..=3.85).contains(&final_x), "final x={final_x}");
    assert_eq!(enter_steps, [1]);
    eprintln!("PC-04 F210 x={final_x:.6}, y=[{min_y:.6}, {max_y:.6}], vx=[{min_vx:.6}, {max_vx:.6}], min_normal_y={min_normal_y:.6}, seam_edge_refs={internal_at_seam}, enters={enter_steps:?}");
}

#[test]
fn polygon_pc05_entity_trigger_transitions_bilateral_filtering_and_disable_exit() {
    for (sensor_mask, mover_mask, disable) in [(1 << 4, 1 << 3, false), (0, 1 << 3, false), (1 << 4, 0, false), (1 << 4, 1 << 3, true)] {
        let mut app = app([0.0, 0.0]);
        let sensor = app.world.spawn((SceneLayer(3), Collider2D { is_sensor: true, collision_mask: sensor_mask, ..polygon(&U) })).id();
        let mover = app.world.spawn((SceneLayer(4), pose(-1.0, 0.5), Collider2D { collision_mask: mover_mask, ..ball(0.2) },
            RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() })).id();
        sync_bodies_and_colliders_2d(&mut app.world);
        let ray = probe(Vec2::new(2.0, 5.0), Vec2::NEG_Y, 6.0, true);
        let enabled_ray = PhysicsRayProbe2D { filter: QueryFilter2D { include_sensors: true, layer_mask: 1 << 3, ..ray.filter }, ..ray };
        let wrong_layer = PhysicsRayProbe2D { filter: QueryFilter2D { layer_mask: 1 << 4, ..enabled_ray.filter }, ..ray };
        let zero = sample_physics_2d(&app.world, &[ray, enabled_ray, wrong_layer], &[], &[]);
        assert!(zero.rays[0].is_empty() && zero.rays[2].is_empty());
        assert_eq!(zero.rays[1].len(), 1);
        assert_eq!(zero.rays[1][0].entity, sensor);
        let mut transitions = Vec::new();
        let mut positions = vec![-1.0];
        positions.extend((0..=35).map(|i| 0.25 + i as f32 * 0.1));
        positions.push(5.0);
        let last = positions.len() as u64;
        for (index, x) in positions.into_iter().enumerate() {
            app.world.get_mut::<LocalTransform>(mover).unwrap().translation[0] = x;
            if disable && index == 10 { app.world.get_mut::<Collider2D>(sensor).unwrap().enabled = false; }
            app.tick_fixed_once();
            let report = sample_physics_2d(&app.world, &[], &[], &[mover]);
            close(report.bodies[0].unwrap().position.x, x);
            assert!(report.events.collisions.is_empty());
            for event in report.events.triggers {
                assert_eq!(event, TriggerEvent2D { kind: event.kind, sensor, other: mover });
                transitions.push((report.fixed_step, event.kind));
            }
        }
        if sensor_mask == 0 || mover_mask == 0 { assert!(transitions.is_empty()); }
        else { assert_eq!(transitions, [(2, PhysicsEventKind::Enter), (if disable { 11 } else { last }, PhysicsEventKind::Exit)]); }
    }
}

#[test]
fn polygon_ccd_hits_the_outer_wall_and_sensor_ancestor_deactivation_emits_exit() {
    let mut app = app([0.0, 0.0]);
    app.world.spawn(polygon(&U));
    let actor = app.world.spawn((pose(-1.0, 2.0), ball(0.15),
        RigidBody2D { ccd_enabled: true, linear_velocity: [240.0, 0.0], ..Default::default() })).id();
    app.tick_fixed_once();
    let sample = sample_physics_2d(&app.world, &[], &[], &[actor]);
    assert!((-0.17..=-0.12).contains(&sample.bodies[0].unwrap().position.x), "{:?}", sample.bodies[0]);

    let parent = app.world.spawn((pose(8.0, 0.0), SceneActive(true))).id();
    let sensor = app.world.spawn((ParentEntity(parent), Collider2D { is_sensor: true, ..polygon(&U) })).id();
    let other = app.world.spawn((pose(8.5, 0.5), RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() }, ball(0.2))).id();
    app.tick_fixed_once();
    assert_eq!(sample_physics_2d(&app.world, &[], &[], &[]).events.triggers, [TriggerEvent2D { kind: PhysicsEventKind::Enter, sensor, other }]);
    app.world.get_mut::<SceneActive>(parent).unwrap().0 = false;
    app.tick_fixed_once();
    assert_eq!(sample_physics_2d(&app.world, &[], &[], &[]).events.triggers, [TriggerEvent2D { kind: PhysicsEventKind::Exit, sensor, other }]);
}

#[test]
fn polygon_sensor_category_changes_and_removal_close_the_previous_entity_pair() {
    use PhysicsEventKind::{Enter, Exit};
    let mut app = app([0.0, 0.0]);
    let platform = app.world.spawn(polygon(&U)).id();
    let other = app.world.spawn((pose(-0.1, 2.0), ball(0.2), RigidBody2D { kind: BodyKind::KinematicPosition, ..Default::default() })).id();
    for (is_sensor, collision, trigger) in [(false, Enter, None), (true, Exit, Some(Enter)), (false, Enter, Some(Exit))] {
        app.world.get_mut::<Collider2D>(platform).unwrap().is_sensor = is_sensor;
        app.tick_fixed_once();
        let events = sample_physics_2d(&app.world, &[], &[], &[]).events;
        assert_eq!(events.collisions.iter().map(|event| event.kind).collect::<Vec<_>>(), [collision]);
        assert_eq!(events.triggers, trigger.map(|kind| TriggerEvent2D { kind, sensor: platform, other }).as_slice());
    }
    app.world.resource_mut::<crate::PhysicsEvents2D>().clear();
    app.world.entity_mut(platform).remove::<Collider2D>();
    sync_bodies_and_colliders_2d(&mut app.world);
    let report = sample_physics_2d(&app.world, &[], &[], &[]);
    assert_eq!(report.fixed_step, 3);
    assert_eq!(report.events.collisions.iter().map(|event| event.kind).collect::<Vec<_>>(), [Exit]);
    assert!(report.events.triggers.is_empty());
    assert!(report.contacts.is_empty());
}

#[test]
fn multi_polygon_compound_queries_mass_collision_and_diagnostics() {
    let left = vec![[0., 0.], [2., 0.], [2., 2.], [0., 2.]];
    let right = vec![[6., 0.], [9., 0.], [9., 2.], [6., 2.]];
    let multi = |paths: Vec<Vec<[f32; 2]>>| Collider2D {
        shape: ColliderShape2D::MultiPolygon { paths },
        friction: 0.0,
        restitution: 0.0,
        ..Default::default()
    };

    // Static disjoint islands: point containment, raycast, and collision support.
    let mut app = app([0.0, -9.81]);
    let islands = app.world.spawn(multi(vec![left.clone(), right.clone()])).id();
    let ball_left = app.world.spawn((pose(1.0, 3.0), ball(0.25), RigidBody2D { lock_rotation: true, ..Default::default() })).id();
    let ball_right = app.world.spawn((pose(7.5, 3.0), ball(0.25), RigidBody2D { lock_rotation: true, ..Default::default() })).id();
    let ball_gap = app.world.spawn((pose(4.0, 3.0), ball(0.25), RigidBody2D { lock_rotation: true, ..Default::default() })).id();
    sync_bodies_and_colliders_2d(&mut app.world);

    let rays = [
        probe(Vec2::new(0.5, 5.0), Vec2::NEG_Y, 10.0, true),
        probe(Vec2::new(4.5, 5.0), Vec2::NEG_Y, 10.0, true),
        probe(Vec2::new(8.5, 5.0), Vec2::NEG_Y, 10.0, true),
        probe(Vec2::new(-2.0, 1.0), Vec2::X, 12.0, true),
    ];
    let points = [
        (Vec2::new(1.0, 1.0), QueryFilter2D::default()),
        (Vec2::new(4.0, 1.0), QueryFilter2D::default()),
        (Vec2::new(7.5, 1.0), QueryFilter2D::default()),
    ];
    let sample = sample_physics_2d(&app.world, &rays, &points, &[]);
    assert_eq!(sample.points, [vec![islands], vec![], vec![islands]]);
    assert_eq!(sample.rays[0][0].entity, islands);
    close(sample.rays[0][0].toi, 3.0);
    assert!(sample.rays[1].is_empty());
    assert_eq!(sample.rays[2][0].entity, islands);
    close(sample.rays[2][0].toi, 3.0);
    // Horizontal ray hits left island first at x = 0.0 (toi = 2.0).
    assert_eq!(sample.rays[3][0].entity, islands);
    close(sample.rays[3][0].toi, 2.0);
    close_vec(sample.rays[3][0].normal, Vec2::NEG_X);

    // Balls over both islands land near y = 2.25 while the gap ball falls below y = 0.0.
    for _ in 0..90 { app.tick_fixed_once(); }
    let bodies = sample_physics_2d(&app.world, &[], &[], &[ball_left, ball_right, ball_gap]).bodies;
    assert!((2.20..=2.30).contains(&bodies[0].unwrap().position.y), "{:?}", bodies[0]);
    assert!((2.20..=2.30).contains(&bodies[1].unwrap().position.y), "{:?}", bodies[1]);
    assert!(bodies[2].unwrap().position.y < -1.0, "{:?}", bodies[2]);

    // Dynamic MultiPolygon mass equals sum of island areas (4 + 6 = 10).
    let mut dyn_app = app_world([0.0, 0.0]);
    let dyn_entity = dyn_app.world.spawn((multi(vec![left.clone(), right.clone()]), RigidBody2D::default())).id();
    sync_bodies_and_colliders_2d(&mut dyn_app.world);
    let report = sample_physics_2d(&dyn_app.world, &[], &[], &[dyn_entity]);
    close(report.bodies[0].unwrap().mass, 10.0);

    // Empty MultiPolygon emits PathCount diagnostic and recovers on valid update.
    dyn_app.world.get_mut::<Collider2D>(dyn_entity).unwrap().shape = ColliderShape2D::MultiPolygon { paths: Vec::new() };
    sync_bodies_and_colliders_2d(&mut dyn_app.world);
    let diag = sample_physics_2d(&dyn_app.world, &[], &[], &[]).polygon_diagnostics;
    assert_eq!(diag.len(), 1);
    assert_eq!(diag[0].1.issue, PolygonColliderIssue2D::InvalidShape(PolygonError::PathCount { count: 0 }));
    dyn_app.world.get_mut::<Collider2D>(dyn_entity).unwrap().shape = ColliderShape2D::MultiPolygon { paths: vec![left, right] };
    sync_bodies_and_colliders_2d(&mut dyn_app.world);
    assert!(sample_physics_2d(&dyn_app.world, &[], &[], &[]).polygon_diagnostics.is_empty());
}

fn app_world(gravity: [f32; 2]) -> App { app(gravity) }
