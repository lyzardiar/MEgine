//! Unit tests for multi-agent-type navigation surfaces, registries, obstacles, and pathfinding.

use super::*;
use me_app::App;
use me_base::Vec3;
use me_ecs::{LocalTransform, SceneRecordId};
use me_nav::{BakedNavMesh3D, NavPoly3D};
use std::sync::Arc;

fn quad_mesh(x_offset: f32, settings: NavBakeSettings3D) -> Arc<NavMesh3D> {
    let mut baked = BakedNavMesh3D::empty(settings);
    let lo = Vec3::new(x_offset, 0.0, -2.0);
    let hi = Vec3::new(x_offset + 4.0, 0.0, 2.0);
    baked.vertices.extend([
        lo.to_array(),
        [x_offset, 0.0, 2.0],
        hi.to_array(),
        [x_offset + 4.0, 0.0, -2.0],
    ]);
    baked.polygons.push(NavPoly3D {
        vertex_indices: vec![0, 1, 2, 3],
        neighbors: vec![None; 4],
        island_id: 0,
        area_m2: 16.0,
        aabb_min: lo.to_array(),
        aabb_max: hi.to_array(),
    });
    baked.triangles.extend([[0, 1, 2], [0, 2, 3]]);
    baked.triangle_poly_ids.extend([0, 0]);
    baked.bounds_min = lo.to_array();
    baked.bounds_max = hi.to_array();
    baked.island_count = 1;
    Arc::new(NavMesh3D::from_baked(baked))
}

fn giant_settings() -> NavBakeSettings3D {
    NavBakeSettings3D {
        agent_radius: 1.5,
        agent_height: 4.0,
        max_slope_deg: 30.0,
        max_step_height: 0.8,
        cell_size: 0.4,
        cell_height: 0.2,
        ..Default::default()
    }
}

#[test]
fn distinct_agent_types_coexist_without_multiple_surface_warning() {
    let mut app = App::new();
    app.add_plugin(NavigationPlugin3D);

    let s_humanoid = app.world.spawn((
        SceneRecordId(1),
        NavMeshSurface3D { agent_type_id: 0, ..Default::default() },
    )).id();
    let s_giant = app.world.spawn((
        SceneRecordId(2),
        NavMeshSurface3D { agent_type_id: 1, settings: giant_settings(), ..Default::default() },
    )).id();

    let grouped = registry::active_surfaces(&mut app.world);
    assert_eq!(grouped.len(), 2);
    assert_eq!(grouped[&0], (Some((s_humanoid, NavMeshSurface3D { agent_type_id: 0, ..Default::default() })), false));
    assert_eq!(grouped[&1], (Some((s_giant, NavMeshSurface3D { agent_type_id: 1, settings: giant_settings(), ..Default::default() })), false));

    let mut registry = NavMeshRegistry3D::default();
    registry.status = NavMeshAssetStatus3D::Ready;
    registry.active_surface = Some(s_humanoid);
    registry.loaded_mesh = Some(quad_mesh(0.0, NavBakeSettings3D::default()));
    let mut giant_slot = NavMeshSlot3D::default();
    giant_slot.status = NavMeshAssetStatus3D::Ready;
    giant_slot.active_surface = Some(s_giant);
    giant_slot.loaded_mesh = Some(quad_mesh(20.0, giant_settings()));
    registry.slots.insert(1, giant_slot);
    app.world.insert_resource(registry);

    begin_navigation_play(&mut app.world, std::path::Path::new(""), false);
    let registry = app.world.resource::<NavMeshRegistry3D>();
    assert!(!registry.has_multiple_surfaces(0));
    assert!(!registry.has_multiple_surfaces(1));

    let published = registry::published_navigation(&app.world);
    assert!(published.for_agent_type(0).is_some());
    assert!(published.for_agent_type(1).is_some());
    assert!(published.for_agent_type(2).is_none());
    end_navigation_play(&mut app.world);
}

#[test]
fn duplicate_surfaces_with_same_agent_type_report_multiple_warning_only_for_that_type() {
    let mut app = App::new();
    app.add_plugin(NavigationPlugin3D);

    app.world.spawn((SceneRecordId(1), NavMeshSurface3D { agent_type_id: 0, ..Default::default() }));
    app.world.spawn((SceneRecordId(2), NavMeshSurface3D { agent_type_id: 1, ..Default::default() }));
    app.world.spawn((SceneRecordId(3), NavMeshSurface3D { agent_type_id: 1, ..Default::default() }));

    let grouped = registry::active_surfaces(&mut app.world);
    assert!(!grouped[&0].1, "single Humanoid surface must not trigger conflict");
    assert!(grouped[&1].1, "two Giant surfaces must trigger conflict");

    registry::update_registry_slot(&mut app.world, 0, None, None, false);
    registry::update_registry_slot(&mut app.world, 1, None, None, false);
    let registry = app.world.resource::<NavMeshRegistry3D>();
    assert!(!registry.has_multiple_surfaces(0));
    assert!(registry.has_multiple_surfaces(1));
}

#[test]
fn agents_pathfind_only_within_their_own_agent_type_slot() {
    let mut app = App::new();
    app.add_plugin(NavigationPlugin3D);

    let s_humanoid = app.world.spawn((SceneRecordId(1), NavMeshSurface3D { agent_type_id: 0, ..Default::default() })).id();
    let s_giant = app.world.spawn((SceneRecordId(2), NavMeshSurface3D { agent_type_id: 1, settings: giant_settings(), ..Default::default() })).id();

    let mut registry = NavMeshRegistry3D::default();
    registry.status = NavMeshAssetStatus3D::Ready;
    registry.active_surface = Some(s_humanoid);
    registry.loaded_mesh = Some(quad_mesh(0.0, NavBakeSettings3D::default()));
    let mut giant_slot = NavMeshSlot3D::default();
    giant_slot.status = NavMeshAssetStatus3D::Ready;
    giant_slot.active_surface = Some(s_giant);
    giant_slot.loaded_mesh = Some(quad_mesh(20.0, giant_settings()));
    registry.slots.insert(1, giant_slot);
    app.world.insert_resource(registry);

    let humanoid = app.world.spawn((
        NavAgent3D { agent_type_id: 0, speed: 2.0, ..Default::default() },
        LocalTransform { translation: [0.5, 0.0, 0.0], ..Default::default() },
    )).id();
    let giant = app.world.spawn((
        NavAgent3D { agent_type_id: 1, speed: 2.0, ..Default::default() },
        LocalTransform { translation: [20.5, 0.0, 0.0], ..Default::default() },
    )).id();
    let orphan = app.world.spawn((
        NavAgent3D { agent_type_id: 7, speed: 2.0, ..Default::default() },
        LocalTransform { translation: [0.5, 0.0, 0.0], ..Default::default() },
    )).id();

    begin_navigation_play(&mut app.world, std::path::Path::new(""), false);

    // Each agent succeeds on its own mesh and fails on the other type's mesh.
    set_agent_destination_3d(&mut app.world, humanoid, Vec3::new(3.5, 0.0, 0.0), Default::default());
    assert_eq!(app.world.get::<NavAgentRuntime3D>(humanoid).unwrap().last_path_status, Some(NavPathStatus3D::Complete));
    set_agent_destination_3d(&mut app.world, humanoid, Vec3::new(23.5, 0.0, 0.0), Default::default());
    assert_eq!(app.world.get::<NavAgentRuntime3D>(humanoid).unwrap().last_path_status, Some(NavPathStatus3D::InvalidTarget));

    set_agent_destination_3d(&mut app.world, giant, Vec3::new(23.5, 0.0, 0.0), Default::default());
    assert_eq!(app.world.get::<NavAgentRuntime3D>(giant).unwrap().last_path_status, Some(NavPathStatus3D::Complete));
    set_agent_destination_3d(&mut app.world, giant, Vec3::new(3.5, 0.0, 0.0), Default::default());
    assert_eq!(app.world.get::<NavAgentRuntime3D>(giant).unwrap().last_path_status, Some(NavPathStatus3D::InvalidTarget));

    // Unknown agent type must not fall back to slot 0 or slot 1.
    set_agent_destination_3d(&mut app.world, orphan, Vec3::new(3.5, 0.0, 0.0), Default::default());
    assert_eq!(app.world.get::<NavAgentRuntime3D>(orphan).unwrap().last_path_status, Some(NavPathStatus3D::NavMeshUnavailable));

    // Registry typed lookup matches the same isolation guarantees.
    let reg = app.world.resource::<NavMeshRegistry3D>();
    assert_eq!(reg.find_path_for_agent_type(0, Vec3::new(0.5, 0.0, 0.0), Vec3::new(3.5, 0.0, 0.0), Default::default()).status, NavPathStatus3D::Complete);
    assert_eq!(reg.find_path_for_agent_type(1, Vec3::new(20.5, 0.0, 0.0), Vec3::new(23.5, 0.0, 0.0), Default::default()).status, NavPathStatus3D::Complete);
    assert_eq!(reg.find_path_for_agent_type(1, Vec3::new(0.5, 0.0, 0.0), Vec3::new(3.5, 0.0, 0.0), Default::default()).status, NavPathStatus3D::InvalidStart);
    assert_eq!(reg.find_path_for_agent_type(7, Vec3::new(0.5, 0.0, 0.0), Vec3::new(3.5, 0.0, 0.0), Default::default()).status, NavPathStatus3D::NavMeshUnavailable);

    // Dynamic obstacle propagates to all active slots without overwriting carved meshes.
    let wall = NavObstacle3D { min: Vec3::new(21.7, 0.0, -3.0), max: Vec3::new(22.3, 1.0, 3.0) };
    assert!(set_nav_obstacle_3d(&mut app.world, 99, wall));
    let reg = app.world.resource::<NavMeshRegistry3D>();
    assert_eq!(reg.find_path_for_agent_type(0, Vec3::new(0.5, 0.0, 0.0), Vec3::new(3.5, 0.0, 0.0), Default::default()).status, NavPathStatus3D::Complete);
    assert_eq!(reg.find_path_for_agent_type(1, Vec3::new(20.5, 0.0, 0.0), Vec3::new(23.5, 0.0, 0.0), Default::default()).status, NavPathStatus3D::Unreachable);

    end_navigation_play(&mut app.world);
}

#[test]
fn resolve_surface_bake_settings_uses_project_settings_with_safe_fallback() {
    let mut project = me_project::nav_settings::ProjectNavigationSettings::default();
    let giant = giant_settings();
    let giant_id = project.add_agent_type("Giant".into(), giant).unwrap();
    let surface_giant = NavMeshSurface3D { agent_type_id: giant_id, ..Default::default() };
    let surface_unknown = NavMeshSurface3D { agent_type_id: 99, ..Default::default() };

    assert_eq!(resolve_surface_bake_settings_3d(&surface_giant, Some(&project)), giant);
    assert_eq!(resolve_surface_bake_settings_3d(&surface_unknown, Some(&project)), NavBakeSettings3D::default());
    assert_eq!(resolve_surface_bake_settings_3d(&surface_giant, None), NavBakeSettings3D::default());
}
