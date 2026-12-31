use std::{path::Path, sync::Arc};

use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, SceneActive, SceneRecordId, World};
use me_nav::{BakedNavMesh3D, NavPoly3D};

use super::{NavLinkDirection3D::{EndToStart, StartToEnd}, NavMeshLinkStatus3D::*, NavPathStatus3D::*, registry::{begin_navigation_play, end_navigation_play, refresh_play_navmesh}, *};

const S: Vec3 = Vec3::new(2.0, 0.0, 0.0);
const T: Vec3 = Vec3::new(10.0, 0.0, 0.0);
const U: Vec3 = Vec3::new(18.0, 0.0, 0.0);

fn point(x: f32, z: f32) -> Vec3 { Vec3::new(x, 0.0, z) }

pub(super) fn mesh(rows: impl IntoIterator<Item = (f32, f32)>) -> Arc<NavMesh3D> {
    let mut baked = BakedNavMesh3D::empty(NavBakeSettings3D::default());
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for (x, y) in rows {
        let first = baked.vertices.len() as u32;
        let id = baked.polygons.len() as u32;
        let lo = Vec3::new(x, y, -2.0);
        let hi = Vec3::new(x + 4.0, y, 2.0);
        baked.vertices.extend([lo.to_array(), [x, y, 2.0], hi.to_array(), [x + 4.0, y, -2.0]]);
        baked.polygons.push(NavPoly3D { vertex_indices: (first..first + 4).collect(), neighbors: vec![None; 4], island_id: id,
            area_m2: 16.0, aabb_min: lo.to_array(), aabb_max: hi.to_array() });
        baked.triangles.extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
        baked.triangle_poly_ids.extend([id, id]);
        min = min.min(lo);
        max = max.max(hi);
    }
    baked.bounds_min = min.to_array();
    baked.bounds_max = max.to_array();
    baked.island_count = baked.polygons.len() as u32;
    Arc::new(NavMesh3D::from_baked(baked))
}

pub(super) fn scene(mesh: Arc<NavMesh3D>) -> App {
    let mut app = App::new();
    app.add_plugin(NavigationPlugin3D);
    let surface = app.world.spawn((SceneRecordId(1), NavMeshSurface3D::default())).id();
    let mut registry = NavMeshRegistry3D::default();
    registry.status = NavMeshAssetStatus3D::Ready;
    registry.loaded_mesh = Some(mesh);
    registry.active_surface = Some(surface);
    app.world.insert_resource(registry);
    app
}

fn link(world: &mut World, id: u64, start: Vec3, end: Vec3, bidirectional: bool) -> Entity {
    world.spawn((SceneRecordId(id), NavMeshLink3D { start: start.to_array(), end: end.to_array(), bidirectional, ..Default::default() })).id()
}

fn flat() -> App { scene(mesh([(0.0, 0.0), (8.0, 0.0), (16.0, 0.0)])) }
fn l30(world: &mut World, bidirectional: bool) -> Entity { link(world, 30, point(4.0, 0.0), point(8.0, 0.0), bidirectional) }
fn l20(world: &mut World) -> Entity { link(world, 20, point(4.0, 1.0), point(8.0, 1.0), false) }
pub(super) fn begin(app: &mut App) { begin_navigation_play(&mut app.world, Path::new(""), false); }

fn query(app: &App, start: Vec3, goal: Vec3, allow_partial: bool) -> NavPathResult3D {
    app.world.resource::<NavMeshRegistry3D>().find_path(start, goal, NavQueryOptions3D { allow_partial, ..Default::default() })
}

fn span(link_id: u64, direction: NavLinkDirection3D, entry_index: usize) -> NavLinkSpan3D {
    NavLinkSpan3D { link_id, direction, entry_index, exit_index: entry_index + 1 }
}

fn assert_path(path: NavPathResult3D, status: NavPathStatus3D, start: u32, end: Option<u32>, points: &[Vec3], spans: &[NavLinkSpan3D]) {
    assert_eq!((path.status, path.start_poly, path.end_poly), (status, Some(start), end));
    assert_eq!(path.link_spans, spans);
    assert_eq!(path.waypoints.len(), points.len());
    for (actual, expected) in path.waypoints.iter().zip(points) { assert!((*actual - *expected).abs().max_element() <= 1e-5, "{actual:?} != {expected:?}"); }
}

#[test]
fn nl3_01_one_way_and_no_outgoing_compatibility() {
    let mut app = flat();
    l30(&mut app.world, false);
    begin(&mut app);
    assert_path(query(&app, S, T, false), Complete, 0, Some(1), &[S, point(4.0, 0.0), point(8.0, 0.0), T], &[span(30, StartToEnd, 1)]);
    assert_path(query(&app, T, S, false), Unreachable, 1, None, &[], &[]);
    assert_path(query(&app, T, S, true), Partial, 1, Some(1), &[T, point(8.0, 0.0)], &[]);
    assert_path(query(&app, T, point(9.0, 0.0), false), Complete, 1, Some(1), &[T, point(9.0, 0.0)], &[]);
}

#[test]
fn nl3_02_bidirectional_and_chained() {
    let mut app = flat();
    l30(&mut app.world, true);
    link(&mut app.world, 40, point(12.0, 0.0), point(16.0, 0.0), false);
    begin(&mut app);
    assert_path(query(&app, T, S, false), Complete, 1, Some(0), &[T, point(8.0, 0.0), point(4.0, 0.0), S], &[span(30, EndToStart, 1)]);
    assert_path(query(&app, S, U, false), Complete, 0, Some(2), &[S, point(4.0, 0.0), point(8.0, 0.0), point(12.0, 0.0), point(16.0, 0.0), U],
        &[span(30, StartToEnd, 1), span(40, StartToEnd, 3)]);
    assert_path(query(&app, U, S, false), Unreachable, 2, None, &[], &[]);
}

#[test]
fn area_filter_uses_ground_costs_for_links_after_carving() {
    let mut app = flat();
    l30(&mut app.world, false);
    link(&mut app.world, 20, point(2.0, 1.0), point(8.0, 1.0), false);
    begin(&mut app);
    assert!(set_navmesh_polygon_area_3d(&mut app.world, 0, 7));
    assert_eq!(query(&app, S, T, false).link_spans[0].link_id, 30);

    let mut filter = NavAreaFilter3D::default();
    assert!(filter.set_area_cost(7, 4.0));
    let shape = NavCarveShape3D::Box { center: [0.6, 0.5, -1.2], half_extents: [0.1, 0.5, 0.1], yaw_radians: 0.0 };
    assert!(set_nav_carve_obstacle_3d(&mut app.world, 99, shape));
    let registry = app.world.resource::<NavMeshRegistry3D>();
    assert!(registry.obstacles.snapshot.carved_mesh.is_some());
    let options = NavQueryOptions3D { query_extents: [0.01; 3], ..Default::default() };
    let path = registry.find_path_filtered(S, T, options, &filter);
    assert_eq!(path.status, Complete);
    assert_eq!(path.link_spans[0].link_id, 20);
    assert_eq!(registry.find_path_filtered(S, T, options, &NavAreaFilter3D::new(1)).status, InvalidStart);

    assert!(set_navmesh_polygon_area_3d(&mut app.world, 0, 0));
    assert_eq!(query(&app, S, T, false).link_spans[0].link_id, 30);
}

#[test]
fn nl3_03_stable_keys_cost_and_same_island_shortcut() {
    for reverse in [false, true] {
        let mut app = flat();
        let entries = if reverse { [(20, 1.0), (10, -1.0)] } else { [(10, -1.0), (20, 1.0)] };
        let entities = entries.map(|(id, z)| link(&mut app.world, id, point(4.0, z), point(8.0, z), false));
        for (order, entity) in entities.into_iter().enumerate() { app.world.entity_mut(entity).insert(HierarchyOrder(1 - order as u32)); }
        begin(&mut app);
        assert_path(query(&app, S, T, false), Complete, 0, Some(1), &[S, point(4.0, -1.0), point(8.0, -1.0), T], &[span(10, StartToEnd, 1)]);
        app.world.get_mut::<NavMeshLink3D>(entities[usize::from(!reverse)]).unwrap().cost_multiplier = 0.5;
        refresh_play_navmesh(&mut app.world);
        assert_path(query(&app, S, T, false), Complete, 0, Some(1), &[S, point(4.0, 1.0), point(8.0, 1.0), T], &[span(20, StartToEnd, 1)]);
    }

    let mut app = scene(mesh([(0.0, 0.0), (0.0, 1.0)]));
    let join = Vec3::new(2.0, 1.0, 0.0);
    let a = link(&mut app.world, 11, Vec3::ZERO, join, false);
    let b = link(&mut app.world, 12, join, point(4.0, 0.0), false);
    for entity in [a, b] { app.world.get_mut::<NavMeshLink3D>(entity).unwrap().cost_multiplier = 0.01; }
    begin(&mut app);
    assert_path(query(&app, Vec3::ZERO, point(4.0, 0.0), false), Complete, 0, Some(0), &[Vec3::ZERO, join, point(4.0, 0.0)],
        &[span(11, StartToEnd, 0), span(12, StartToEnd, 1)]);

    let mut app = scene(mesh([(0.0, 0.0), (8.0, 1.0), (8.0, -1.0), (16.0, 0.0)]));
    for (id, y, last) in [(20, -1.0, 30), (10, 1.0, 40)] {
        let middle = Vec3::new(10.0, y, 0.0);
        link(&mut app.world, id, S, middle, false);
        link(&mut app.world, last, middle, U, false);
    }
    begin(&mut app);
    assert_path(query(&app, S, U, false), Complete, 0, Some(3), &[S, Vec3::new(10.0, 1.0, 0.0), U], &[span(10, StartToEnd, 0), span(40, StartToEnd, 1)]);
}

#[test]
fn nl3_04_projection_status_priority_and_draft() {
    let mut app = flat();
    let e = l30(&mut app.world, false);
    let original = *app.world.get::<NavMeshLink3D>(e).unwrap();
    begin(&mut app);
    let base_revision = app.world.resource::<NavMeshRegistry3D>().revision;
    let at_edge = NavMeshLink3D { start: [4.25, 0.50, 0.0], ..original };
    let draft = resolve_navmesh_link_3d(&app.world, e, Some(at_edge)).unwrap();
    assert_eq!(draft.status, Ready);
    assert_eq!(draft.start_projection.unwrap().position, point(4.0, 0.0));
    assert_eq!(published_navmesh_link_diagnostic_3d(&app.world, e).unwrap().start_world, Some(point(4.0, 0.0)));
    app.world.entity_mut(e).insert(at_edge);
    refresh_play_navmesh(&mut app.world);
    assert_eq!(app.world.resource::<NavMeshRegistry3D>().revision, base_revision);
    assert_path(query(&app, S, T, false), Complete, 0, Some(1), &[S, point(4.0, 0.0), point(8.0, 0.0), T], &[span(30, StartToEnd, 1)]);
    for (value, status) in [
        (NavMeshLink3D { start: [4.2501, 0.50, 0.0], ..original }, InvalidStartEndpoint),
        (NavMeshLink3D { end: [8.0, 0.5001, 0.0], ..original }, InvalidEndEndpoint),
        (NavMeshLink3D { end: [3.0, 0.0, 0.0], ..original }, SameIsland),
        (NavMeshLink3D { cost_multiplier: f32::NAN, start: [f32::NAN; 3], ..original }, InvalidCost),
    ] {
        app.world.entity_mut(e).insert(value);
        refresh_play_navmesh(&mut app.world);
        let diagnostic = published_navmesh_link_diagnostic_3d(&app.world, e).unwrap();
        assert_eq!(diagnostic.status, status);
        if status == InvalidEndEndpoint { assert!(diagnostic.start_projection.is_some() && diagnostic.end_projection.is_none()); }
        assert_path(query(&app, S, T, false), Unreachable, 0, None, &[], &[]);
    }
    let parent = app.world.spawn((SceneActive(false), LocalTransform::from_trs(point(8.0, 0.0),
        Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), Vec3::new(2.0, 1.0, 1.0)))).id();
    app.world.entity_mut(e).insert((ParentEntity(parent), NavMeshLink3D { start: [0.0, 0.0, -4.0], end: [0.0; 3], ..original }));
    refresh_play_navmesh(&mut app.world);
    assert_eq!(published_navmesh_link_diagnostic_3d(&app.world, e).unwrap().status, Inactive);
    app.world.entity_mut(parent).insert(SceneActive(true));
    app.world.resource_mut::<NavMeshRegistry3D>().status = NavMeshAssetStatus3D::StaleGeometry;
    refresh_play_navmesh(&mut app.world);
    let recovered = published_navmesh_link_diagnostic_3d(&app.world, e).unwrap();
    assert_eq!(recovered.status, Ready);
    assert!(recovered.start_world.unwrap().distance(point(4.0, 0.0)) <= 1e-5);
    assert_eq!(recovered.end_world, Some(point(8.0, 0.0)));
    assert_eq!(query(&app, S, T, false).link_spans, [span(30, StartToEnd, 1)]);

    let mut app = scene(mesh([(0.0, 0.0), (0.0, 8e-6)]));
    let e = link(&mut app.world, 30, Vec3::new(2.0, -0.5, 0.0), Vec3::new(2.0, 0.500004, 0.0), false);
    begin(&mut app);
    let short = published_navmesh_link_diagnostic_3d(&app.world, e).unwrap();
    assert_eq!(short.status, DegenerateSpan);
    assert_eq!(short.start_projection.unwrap().poly_id, 0);
    assert_eq!(short.end_projection.unwrap().poly_id, 1);
}

#[test]
fn nl3_05_layer_tie_and_query_envelope() {
    let mut app = scene(mesh([(0.0, 0.0), (8.0, 0.0), (16.0, 0.0), (0.0, 0.5)]));
    let e = l30(&mut app.world, false);
    app.world.get_mut::<NavMeshLink3D>(e).unwrap().start[1] = 0.25;
    begin(&mut app);
    let diagnostic = published_navmesh_link_diagnostic_3d(&app.world, e).unwrap();
    assert_eq!(diagnostic.start_projection, Some(NavProjection3D { poly_id: 0, island_id: 0, position: point(4.0, 0.0) }));
    assert_path(query(&app, S, T, false), Complete, 0, Some(1), &[S, point(4.0, 0.0), point(8.0, 0.0), T], &[span(30, StartToEnd, 1)]);
    let result = app.world.resource::<NavMeshRegistry3D>().find_path(Vec3::new(2.0, 0.5, 0.0), T,
        NavQueryOptions3D { query_extents: [2.0, 0.1, 2.0], ..Default::default() });
    assert_path(result, Unreachable, 3, None, &[], &[]);

    // Split the BVH vertically so the lower branch visits competing poly 3 before poly 0.
    app.world.resource_mut::<NavMeshRegistry3D>().loaded_mesh = Some(mesh([(0.0, 0.0), (8.0, 0.0), (16.0, 0.0), (0.0, -0.5),
        (0.0, -100.0), (0.0, -80.0), (0.0, -60.0), (0.0, 60.0), (0.0, 80.0)]));
    app.world.get_mut::<NavMeshLink3D>(e).unwrap().start[1] = -0.25;
    refresh_play_navmesh(&mut app.world);
    assert_eq!(published_navmesh_link_diagnostic_3d(&app.world, e).unwrap().start_projection, diagnostic.start_projection);
}

#[test]
fn nl3_06_directed_partial_uses_all_reachable_islands() {
    let mut app = flat();
    l30(&mut app.world, false);
    begin(&mut app);
    assert_path(query(&app, S, U, true), Partial, 0, Some(1), &[S, point(4.0, 0.0), point(8.0, 0.0), point(12.0, 0.0)], &[span(30, StartToEnd, 1)]);
    assert_path(query(&app, S, U, false), Unreachable, 0, None, &[], &[]);
}

fn agent(app: &mut App, x: f32) -> Entity {
    app.world.spawn((NavAgent3D { speed: 60.0, base_offset: 0.25, stopping_distance: 0.0, auto_braking: false, ..Default::default() },
        LocalTransform { translation: [x, 0.25, 0.0], ..Default::default() })).id()
}

fn target(app: &mut App, entity: Entity, goal: Vec3) { set_agent_destination_3d(&mut app.world, entity, goal, NavQueryOptions3D::default()); }

fn runtime(app: &App, entity: Entity) -> &NavAgentRuntime3D { app.world.get::<NavAgentRuntime3D>(entity).unwrap() }

fn frame(app: &App, entity: Entity, name: &str, step: u32, x: f32, poly: Option<u32>) {
    let position = app.world.get::<LocalTransform>(entity).unwrap().translation;
    let runtime = runtime(app, entity);
    eprintln!("{name} F{step} pos={position:?} v={:?} poly={:?} path={:?} revision={}", runtime.velocity.to_array(), runtime.current_poly, runtime.last_path_status, runtime.observed_revision);
    for (actual, expected) in position.into_iter().zip([x, 0.25, 0.0]) { assert!((actual - expected).abs() <= 1e-5, "{name} F{step} {position:?}"); }
    assert_eq!(runtime.current_poly, poly);
}

#[test]
fn nl3_07_crossing_steps_both_directions_cost_and_pause() {
    for (reverse, multiplier) in [(false, 1.0), (true, 1.0), (false, 0.5)] {
        let mut app = flat();
        let e = l30(&mut app.world, true);
        app.world.get_mut::<NavMeshLink3D>(e).unwrap().cost_multiplier = multiplier;
        let (start, dest, delta, first, last) = if reverse { (8.0, S, -1.0, 1, 0) } else { (4.0, T, 1.0, 0, 1) };
        let a = agent(&mut app, start);
        begin(&mut app);
        target(&mut app, a, dest);
        for step in 1..=5 {
            app.tick_fixed_once();
            let poly = match step { 1 => Some(first), 5 => Some(last), _ => None };
            frame(&app, a, "NL3-07", step, start + (step - 1) as f32 * delta, poly);
            if step >= 2 { assert!((runtime(&app, a).velocity.x - 60.0 * delta).abs() <= 1e-3); }
        }
        app.tick_fixed_once();
        let x = app.world.get::<LocalTransform>(a).unwrap().translation[0];
        assert!((x - (start + 4.0 * delta)) * delta > 0.0);
    }
    let mut app = flat();
    l30(&mut app.world, false);
    let a = agent(&mut app, 4.0);
    begin(&mut app);
    target(&mut app, a, point(8.0, 0.0));
    app.tick_fixed_once();
    app.tick_fixed_once();
    app.world.get_mut::<NavAgent3D>(a).unwrap().speed = 0.0;
    app.tick_fixed_once();
    frame(&app, a, "NL3-07 pause", 3, 5.0, None);
    assert_eq!(runtime(&app, a).velocity, Vec3::ZERO);
    app.world.get_mut::<NavAgent3D>(a).unwrap().speed = 60.0;
    for _ in 0..3 { app.tick_fixed_once(); }
    frame(&app, a, "NL3-07 arrival", 6, 8.0, Some(1));
    assert_eq!(runtime(&app, a).state, AgentState::Arrived);
}

#[test]
fn nl3_08_invalidate_before_entry_and_resume_on_revision() {
    for alternate in [false, true] {
        let mut app = flat();
        let original = l30(&mut app.world, false);
        if alternate { l20(&mut app.world); }
        let a = agent(&mut app, S.x);
        begin(&mut app);
        target(&mut app, a, T);
        assert_eq!(runtime(&app, a).link_spans, [span(30, StartToEnd, 1)]);
        app.tick_fixed_once();
        let before = app.world.get::<LocalTransform>(a).unwrap().translation[0];
        app.world.get_mut::<NavMeshLink3D>(original).unwrap().end[1] = 0.5001;
        app.tick_fixed_once();
        frame(&app, a, "NL3-08", 2, before, alternate.then_some(0));
        assert_eq!(runtime(&app, a).velocity, Vec3::ZERO);
        if alternate {
            let path = runtime(&app, a);
            assert_eq!(path.link_spans, [span(20, StartToEnd, 1)]);
            assert_eq!(&path.waypoints[1..], &[point(4.0, 1.0), point(8.0, 1.0), T]);
        } else {
            assert_eq!(runtime(&app, a).last_path_status, Some(Unreachable));
            let revision = runtime(&app, a).observed_revision;
            app.tick_fixed_once();
            frame(&app, a, "NL3-08 wait", 3, before, None);
            assert_eq!(runtime(&app, a).observed_revision, revision);
            app.world.get_mut::<NavMeshLink3D>(original).unwrap().end[1] = 0.0;
            app.tick_fixed_once();
            frame(&app, a, "NL3-08 restore", 4, before, Some(0));
        }
        app.tick_fixed_once();
        assert!(app.world.get::<LocalTransform>(a).unwrap().translation[0] > before);
    }
}

#[test]
fn nl3_09_backtrack_and_mesh_recovery() {
    for fault in [None, Some(true), Some(false)] {
        let mut app = flat();
        let original_mesh = app.world.resource::<NavMeshRegistry3D>().loaded_mesh.clone();
        let original = l30(&mut app.world, false);
        let to_enable = l20(&mut app.world);
        app.world.get_mut::<NavMeshLink3D>(to_enable).unwrap().enabled = false;
        let a = agent(&mut app, 4.0);
        begin(&mut app);
        target(&mut app, a, T);
        for _ in 0..3 { app.tick_fixed_once(); }
        frame(&app, a, "NL3-09", 3, 6.0, None);
        app.world.get_mut::<NavMeshLink3D>(original).unwrap().enabled = false;
        app.world.get_mut::<NavMeshLink3D>(to_enable).unwrap().enabled = true;
        if fault.is_some() { app.world.resource_mut::<NavMeshRegistry3D>().loaded_mesh = None; }
        app.tick_fixed_once();
        frame(&app, a, "NL3-09 invalidation", 4, 6.0, None);
        assert_eq!(runtime(&app, a).velocity, Vec3::ZERO);
        if let Some(recover) = fault {
            for step in 4..=6 {
                if step != 4 { app.tick_fixed_once(); }
                frame(&app, a, "NL3-09 missing", step, 6.0, None);
                assert_eq!(runtime(&app, a).last_path_status, Some(NavMeshUnavailable));
                assert_eq!(runtime(&app, a).velocity, Vec3::ZERO);
            }
            app.world.resource_mut::<NavMeshRegistry3D>().loaded_mesh = if recover { original_mesh } else { Some(mesh([(8.0, 0.0), (16.0, 0.0)])) };
            app.tick_fixed_once();
            frame(&app, a, "NL3-09 recheck", 7, 6.0, None);
            assert_eq!(runtime(&app, a).velocity, Vec3::ZERO);
            if !recover {
                assert_eq!(runtime(&app, a).last_path_status, Some(InvalidStart));
                target(&mut app, a, U);
                app.tick_fixed_once();
                frame(&app, a, "NL3-09 invalid original entry", 8, 6.0, None);
                assert_eq!(runtime(&app, a).last_path_status, Some(InvalidStart));
                continue;
            }
        }
        let step = if fault.is_some() { 8 } else { 5 };
        app.tick_fixed_once();
        frame(&app, a, "NL3-09 return", step, 5.0, None);
        app.tick_fixed_once();
        frame(&app, a, "NL3-09 return", step + 1, 4.0, Some(0));
        let path = runtime(&app, a);
        assert_eq!(path.last_path_status, Some(Complete));
        assert_eq!(path.waypoints, [point(4.0, 0.0), point(4.0, 1.0), point(8.0, 1.0), T]);
        assert_eq!(path.link_spans, [span(20, StartToEnd, 1)]);
    }
}

#[test]
fn nl3_09_stop_and_latest_target_keep_airborne_checkpoint() {
    let mut app = flat();
    let e = l30(&mut app.world, false);
    let a = agent(&mut app, 4.0);
    begin(&mut app);
    target(&mut app, a, T);
    for _ in 0..2 { app.tick_fixed_once(); }
    app.world.get_mut::<NavMeshLink3D>(e).unwrap().cost_multiplier = 0.5;
    target(&mut app, a, U);
    target(&mut app, a, point(9.0, 0.0));
    for step in 3..=5 {
        app.tick_fixed_once();
        frame(&app, a, "NL3-09 reprice", step, (step + 3) as f32, (step == 5).then_some(1));
    }
    let landed = runtime(&app, a);
    assert_eq!(landed.destination, Some(point(9.0, 0.0)));
    assert_eq!(landed.waypoints, [point(8.0, 0.0), point(9.0, 0.0)]);
    assert_eq!(landed.current_speed, 0.0);

    let mut app = flat();
    l30(&mut app.world, false);
    let a = agent(&mut app, 4.0);
    begin(&mut app);
    target(&mut app, a, T);
    for _ in 0..3 { app.tick_fixed_once(); }
    stop_nav_agent_3d(&mut app.world, a);
    app.tick_fixed_once();
    frame(&app, a, "NL3-09 stopped", 4, 6.0, None);
    assert_eq!(runtime(&app, a).destination, None);
    target(&mut app, a, S);
    for (step, x, poly) in [(5, 6.0, None), (6, 5.0, None), (7, 4.0, Some(0))] {
        app.tick_fixed_once();
        frame(&app, a, "NL3-09 retarget after stop", step, x, poly);
    }
    assert_eq!(runtime(&app, a).waypoints, [point(4.0, 0.0), S]);
    end_navigation_play(&mut app.world);
    assert!(app.world.get::<NavAgentRuntime3D>(a).is_none());
}

#[test]
fn nl3_11_safe_prefix_and_complete_spans() {
    let mut app = scene(mesh((0..255).map(|i| (8.0 * i as f32, 0.0))));
    for i in 0..254 {
        let x = 8.0 * i as f32;
        link(&mut app.world, 1000 + i, point(x + 4.0, 0.0), point(x + 8.0, 0.0), false);
    }
    begin(&mut app);
    let path = query(&app, S, point(2034.0, 0.0), false);
    assert_eq!((path.status, path.start_poly, path.end_poly), (Partial, Some(0), Some(127)));
    assert_eq!(path.waypoints.len(), 256);
    assert_eq!(path.waypoints[255], point(1020.0, 0.0));
    assert_eq!(path.link_spans.len(), 127);
    for (i, actual) in path.link_spans.into_iter().enumerate() {
        assert_eq!(actual, span(1000 + i as u64, StartToEnd, 2 * i + 1));
        assert_eq!(path.waypoints[actual.entry_index], point(8.0 * i as f32 + 4.0, 0.0));
        assert_eq!(path.waypoints[actual.exit_index], point(8.0 * i as f32 + 8.0, 0.0));
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn nl3_script_keeps_full_id_and_shares_the_fixed_snapshot() {
    use bevy_ecs::schedule::IntoScheduleConfigs;
    use me_app::Stage;
    use me_script::{LoadedScriptModule, ScriptComponents, ScriptHost, ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader};

    struct Source;
    impl ScriptSourceLoader for Source {
        fn load(&self, _: Option<me_base::AssetGuid>, path: &str) -> Result<LoadedScriptModule, me_script::ScriptError> {
            Ok(LoadedScriptModule { module_specifier: path.into(), source_map_v3: None, content_blake3: [1; 32], executable_js: r#"
                export default {
                    onFixedUpdate(ctx) {
                        const path = ctx.findPath3D([2, 0, 0], [10, 0, 0]);
                        const ground = ctx.findPath3D([2, 0, 0], [3, 0, 0]);
                        if ('linkSpans' in ground) throw Error('ground payload');
                        if (ctx.time.frame === 1) {
                            const [span] = path.linkSpans;
                            if (path.status !== 'Complete' || span.linkId !== '18446744073709551615' || span.direction !== 'StartToEnd' ||
                                span.entryIndex !== 1 || span.exitIndex !== 2 || !Object.isFrozen(span) || !Object.isFrozen(path.linkSpans)) throw Error('link payload');
                            ctx.setDestination([10, 0, 0]);
                        }
                        if (ctx.time.frame === 2 && (path.status !== 'Unreachable' || 'linkSpans' in path)) throw Error('publication');
                    }
                };
            "#.into() })
        }
    }

    let mut app = flat();
    app.add_plugin(ScriptPlugin);
    let e = link(&mut app.world, u64::MAX, point(4.0, 0.0), point(8.0, 0.0), false);
    let a = agent(&mut app, S.x);
    app.world.entity_mut(a).insert(ScriptComponents::from_slots(vec![ScriptSlot { slot_id: 1, script_path: "assets/agent.js".into(), ..Default::default() }], 2));
    let mut options = ScriptSessionOptions::editor(Path::new(""), None).with_adapter(crate::SceneScriptHost);
    options.loader = Some(Arc::new(Source));
    me_script::begin_play_session(&mut app.world, options).unwrap();
    app.add_systems(Stage::FixedUpdate, (move |world: &mut World| {
        if world.resource::<me_app::Time>().frame_count == 1 { world.get_mut::<NavMeshLink3D>(e).unwrap().enabled = false; }
    }).after(me_script::ScriptFixedUpdate).before(NavAgentFixedUpdate));
    app.tick_fixed_once();
    assert_eq!(runtime(&app, a).link_spans, [span(u64::MAX, StartToEnd, 1)]);
    assert_eq!(published_navmesh_link_diagnostic_3d(&app.world, e).unwrap().status, Ready);
    assert_eq!(resolve_navmesh_link_3d(&app.world, e, None).unwrap().status, Inactive);
    assert!(runtime(&app, a).velocity.x > 0.0);
    app.tick_fixed_once();
    assert_eq!(runtime(&app, a).last_path_status, Some(Unreachable));
    assert_eq!(runtime(&app, a).velocity, Vec3::ZERO);
    assert_eq!(published_navmesh_link_diagnostic_3d(&app.world, e).unwrap().status, Inactive);
    let logs = app.world.non_send_mut::<ScriptHost>().drain_logs();
    assert!(logs.iter().all(|log| log.fault_kind.is_none()), "{logs:?}");
}
