use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive};

use crate::NavMeshObstacle3D;

use super::{AgentState, NavAgent3D, NavAgentRuntime3D, NavAreaFilter3D, NavMeshRegistry3D, NavObstacle3D, NavPathStatus3D, NavQueryOptions3D, link_tests::{begin, mesh, scene},
    end_navigation_play, nav_agent_area_filter_3d, remove_nav_obstacle_3d, set_agent_destination_3d, set_nav_agent_area_filter_3d, set_nav_obstacle_3d, set_navmesh_polygon_area_3d};

fn agent(app: &mut App, position: Vec3) -> Entity {
    app.world.spawn((NavAgent3D { speed: 2.0, ..Default::default() }, LocalTransform { translation: position.to_array(), ..Default::default() })).id()
}

fn position(app: &App, agent: Entity) -> Vec3 {
    Vec3::from_array(app.world.get::<LocalTransform>(agent).unwrap().translation)
}

fn runtime(app: &App, agent: Entity) -> &NavAgentRuntime3D {
    app.world.get::<NavAgentRuntime3D>(agent).unwrap()
}

#[test]
fn obstacle_add_move_and_remove_replan_the_same_destination() {
    let mesh = mesh([(0.0, 0.0)]);
    let mut app = scene(mesh.clone());
    let start = Vec3::new(0.5, 0.0, 0.0);
    let goal = Vec3::new(3.5, 0.0, 0.0);
    let entity = agent(&mut app, start);
    begin(&mut app);
    set_agent_destination_3d(&mut app.world, entity, goal, Default::default());
    assert_eq!(runtime(&app, entity).waypoints, [start, goal]);

    let wall = NavObstacle3D { min: Vec3::new(1.7, 0.0, -3.0), max: Vec3::new(2.3, 1.0, 3.0) };
    assert!(set_nav_obstacle_3d(&mut app.world, 17, wall));
    assert!(!set_nav_obstacle_3d(&mut app.world, 17, wall));
    assert!(!set_nav_obstacle_3d(&mut app.world, 17, NavObstacle3D { min: wall.max, max: wall.min }));
    assert_eq!(app.world.resource::<NavMeshRegistry3D>().find_path(start, goal, Default::default()).status, NavPathStatus3D::Unreachable);
    app.tick_fixed_once();
    assert_eq!(runtime(&app, entity).last_path_status, Some(NavPathStatus3D::Unreachable));
    assert_eq!(position(&app, entity), start);

    let moved = NavObstacle3D { min: wall.min.with_z(-0.15), max: wall.max.with_z(0.45) };
    assert!(set_nav_obstacle_3d(&mut app.world, 17, moved));
    app.tick_fixed_once();
    assert_eq!(runtime(&app, entity).last_path_status, Some(NavPathStatus3D::Complete));
    assert!(runtime(&app, entity).waypoints.len() > 2);
    assert!(position(&app, entity).x > start.x);
    let mut min_z = 0.0_f32;
    for _ in 0..180 {
        let before = position(&app, entity);
        app.tick_fixed_once();
        let after = position(&app, entity);
        assert!(!moved.blocks_segment(before, after, mesh.baked().settings));
        min_z = min_z.min(after.z);
        if runtime(&app, entity).state == AgentState::Arrived { break; }
    }
    assert!(min_z < -0.65);
    assert_eq!(runtime(&app, entity).state, AgentState::Arrived);

    assert!(remove_nav_obstacle_3d(&mut app.world, 17));
    assert!(!remove_nav_obstacle_3d(&mut app.world, 17));
    assert_eq!(app.world.resource::<NavMeshRegistry3D>().find_path(start, goal, Default::default()).waypoints, [start, goal]);
}

#[test]
fn area_filter_and_polygon_changes_replan_an_existing_destination() {
    let mut app = scene(mesh([(0.0, 0.0)]));
    let start = Vec3::new(0.5, 0.0, 0.0);
    let goal = Vec3::new(3.5, 0.0, 0.0);
    let entity = agent(&mut app, start);
    let filter = NavAreaFilter3D::new(1);
    assert!(!set_nav_agent_area_filter_3d(&mut app.world, entity, filter));
    begin(&mut app);
    let options = NavQueryOptions3D { query_extents: [0.01; 3], ..Default::default() };
    assert!(set_navmesh_polygon_area_3d(&mut app.world, 0, 7));
    set_agent_destination_3d(&mut app.world, entity, goal, options);
    assert_eq!(runtime(&app, entity).last_path_status, Some(NavPathStatus3D::Complete));
    assert!(set_nav_agent_area_filter_3d(&mut app.world, entity, filter));
    app.tick_fixed_once();
    assert_eq!(runtime(&app, entity).last_path_status, Some(NavPathStatus3D::InvalidStart));
    assert_eq!(runtime(&app, entity).destination, Some(goal));
    assert_eq!(position(&app, entity), start);
    assert!(set_navmesh_polygon_area_3d(&mut app.world, 0, 0));
    app.tick_fixed_once();
    assert_eq!(runtime(&app, entity).last_path_status, Some(NavPathStatus3D::Complete));
    assert_eq!(nav_agent_area_filter_3d(&app.world, entity), Some(filter));
    end_navigation_play(&mut app.world);
    assert_eq!(nav_agent_area_filter_3d(&app.world, entity), Some(NavAreaFilter3D::DEFAULT));
}

#[test]
fn fixed_step_agents_use_reciprocal_avoidance() {
    let mut app = scene(mesh([(0.0, 0.0)]));
    let start = Vec3::new(0.35, 0.0, 0.0);
    let end = Vec3::new(3.65, 0.0, 0.0);
    let a = agent(&mut app, start);
    let b = agent(&mut app, end);
    begin(&mut app);
    set_agent_destination_3d(&mut app.world, a, end, Default::default());
    set_agent_destination_3d(&mut app.world, b, start, Default::default());
    let mut min_distance = f32::INFINITY;
    for _ in 0..420 {
        app.tick_fixed_once();
        min_distance = min_distance.min(position(&app, a).distance(position(&app, b)));
    }
    assert!(min_distance >= 0.98, "minimum separation {min_distance}");
    assert_eq!(runtime(&app, a).state, AgentState::Arrived);
    assert_eq!(runtime(&app, b).state, AgentState::Arrived);
}

#[test]
fn authored_door_replans_the_existing_goal_at_play_start_and_on_fixed_steps() {
    let mut app = scene(mesh([(0.0, 0.0)]));
    let start = Vec3::new(0.5, 0.0, 0.0);
    let goal = Vec3::new(3.5, 0.0, 0.0);
    let agent = agent(&mut app, start);
    let parent = app.world.spawn((SceneActive(true), LocalTransform::default())).id();
    let obstacle = NavMeshObstacle3D { center: [2.0, 0.5, 0.0], size: [0.6, 1.0, 6.0], enabled: true, ..Default::default() };
    let door = app.world.spawn((obstacle, ParentEntity(parent))).id();
    begin(&mut app);
    set_agent_destination_3d(&mut app.world, agent, goal, Default::default());
    assert_eq!(runtime(&app, agent).last_path_status, Some(NavPathStatus3D::Unreachable));
    app.world.entity_mut(door).insert(NavMeshObstacle3D { enabled: false, ..obstacle });
    app.tick_fixed_once();
    assert_eq!(runtime(&app, agent).last_path_status, Some(NavPathStatus3D::Complete));
    app.world.entity_mut(door).insert(obstacle);
    app.tick_fixed_once();
    assert_eq!(runtime(&app, agent).last_path_status, Some(NavPathStatus3D::Unreachable));
    app.world.get_mut::<LocalTransform>(parent).unwrap().translation[2] = 10.0;
    app.tick_fixed_once();
    assert_eq!(runtime(&app, agent).last_path_status, Some(NavPathStatus3D::Complete));
    app.world.get_mut::<LocalTransform>(parent).unwrap().translation[2] = 0.0;
    app.tick_fixed_once();
    assert_eq!(runtime(&app, agent).last_path_status, Some(NavPathStatus3D::Unreachable));
    assert!(app.world.despawn(door));
    app.tick_fixed_once();
    assert_eq!(runtime(&app, agent).last_path_status, Some(NavPathStatus3D::Complete));
    assert_eq!(runtime(&app, agent).destination, Some(goal));
}

fn obstacle_snapshot(app: &App) -> (u64, Vec<NavObstacle3D>) {
    let snapshot = &app.world.resource::<NavMeshRegistry3D>().obstacles.snapshot;
    (snapshot.revision, snapshot.bounds.to_vec())
}

#[test]
fn authored_overlay_batches_live_aabbs_and_keeps_manual_ids_independent() {
    let mut app = scene(mesh([(0.0, 0.0)]));
    let parent_transform = LocalTransform::from_trs(Vec3::new(4.0, 2.0, 8.0), Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), Vec3::new(-2.0, 1.0, 3.0));
    let parent = app.world.spawn((parent_transform, SceneActive(true))).id();
    let box_shape = NavMeshObstacle3D { center: [1.0, 0.0, 0.0], size: [2.0, 2.0, 4.0], ..Default::default() };
    let obstacle = app.world.spawn((box_shape, ParentEntity(parent))).id();
    let second = app.world.spawn((NavMeshObstacle3D::default(), ParentEntity(parent))).id();
    let manual = NavObstacle3D { min: Vec3::splat(-100.0), max: Vec3::splat(-99.0) };
    assert!(set_nav_obstacle_3d(&mut app.world, obstacle.to_bits(), manual));
    begin(&mut app);
    let (revision, bounds) = obstacle_snapshot(&app);
    assert_eq!(bounds.len(), 3);
    assert_eq!(bounds[0], manual);
    assert!(bounds[1..].iter().any(|bounds| bounds.min.distance(Vec3::new(-2.0, 1.0, 8.0)) < 1e-4
        && bounds.max.distance(Vec3::new(10.0, 3.0, 12.0)) < 1e-4));
    app.tick_fixed_once();
    assert_eq!(obstacle_snapshot(&app), (revision, bounds));
    app.world.entity_mut(parent).insert(SceneActive(false));
    app.tick_fixed_once();
    assert_eq!(obstacle_snapshot(&app), (revision + 1, vec![manual]));
    app.world.entity_mut(parent).insert(SceneActive(true));
    app.world.get_mut::<LocalTransform>(parent).unwrap().scale[0] = 0.0;
    app.tick_fixed_once();
    assert_eq!(obstacle_snapshot(&app), (revision + 1, vec![manual]));
    app.world.entity_mut(parent).insert(parent_transform);
    app.world.entity_mut(second).insert(NavMeshObstacle3D { size: [f32::NAN, 1.0, 1.0], ..Default::default() });
    app.tick_fixed_once();
    assert_eq!(obstacle_snapshot(&app).0, revision + 2);
    assert_eq!(obstacle_snapshot(&app).1.len(), 2);
    assert!(remove_nav_obstacle_3d(&mut app.world, obstacle.to_bits()));
    assert_eq!(obstacle_snapshot(&app).1.len(), 1);
    assert!(set_nav_obstacle_3d(&mut app.world, obstacle.to_bits(), manual));
    super::registry::end_navigation_play(&mut app.world);
    assert_eq!(obstacle_snapshot(&app), (revision + 5, vec![manual]));
}

#[test]
fn authored_carve_box_and_cylinder_modify_mesh_replan_agent_and_restore_exactly() {
    use crate::NavObstacleShape3D;

    let legacy: NavMeshObstacle3D = ron::from_str("(enabled: true, center: (0.0, 0.0, 0.0), size: (1.0, 2.0, 3.0))").unwrap();
    assert!(!legacy.carve);
    assert_eq!(legacy.shape, NavObstacleShape3D::Box);

    let base = mesh([(0.0, 0.0)]);
    let mut app = scene(base.clone());
    let start = Vec3::new(0.4, 0.0, 0.0);
    let goal = Vec3::new(3.6, 0.0, 0.0);
    let mover = agent(&mut app, start);
    begin(&mut app);
    set_agent_destination_3d(&mut app.world, mover, goal, Default::default());
    assert_eq!(runtime(&app, mover).waypoints, [start, goal]);

    let obs_transform = LocalTransform::from_trs(Vec3::new(2.0, 0.5, 0.0), Quat::from_rotation_y(std::f32::consts::FRAC_PI_4), Vec3::ONE);
    let obs = app.world.spawn((
        obs_transform,
        NavMeshObstacle3D { enabled: true, carve: true, shape: NavObstacleShape3D::Box, center: [0.0; 3], size: [0.4, 1.0, 0.4] },
    )).id();
    app.tick_fixed_once();

    let published = app.world.resource::<super::registry::PublishedNavigation3D>();
    assert!(published.obstacles.bounds.is_empty(), "carved obstacle must not duplicate into AABB bounds");
    let carved = published.mesh.as_ref().unwrap();
    assert!(carved.polygons().len() > base.polygons().len());
    assert!(carved.project_point(Vec3::new(2.0, 0.0, 0.0), [0.1, 1.0, 0.1]).is_none());
    assert_eq!(carved.find_path(start, goal, Default::default()).status, NavPathStatus3D::Complete);
    assert!(carved.find_path(start, goal, Default::default()).waypoints.len() > 2);
    assert_eq!(runtime(&app, mover).last_path_status, Some(NavPathStatus3D::Complete));
    assert!(runtime(&app, mover).waypoints.len() > 2);

    // Switch to Cylinder carving and confirm the mesh updates without AABB fallback.
    app.world.entity_mut(obs).insert(NavMeshObstacle3D {
        enabled: true, carve: true, shape: NavObstacleShape3D::Cylinder, center: [0.0; 3], size: [0.4, 1.0, 0.4],
    });
    app.tick_fixed_once();
    let published = app.world.resource::<super::registry::PublishedNavigation3D>();
    let cyl_mesh = published.mesh.as_ref().unwrap();
    assert!(cyl_mesh.project_point(Vec3::new(2.0, 0.0, 0.0), [0.1, 1.0, 0.1]).is_none());
    assert!(runtime(&app, mover).waypoints.len() > 2);

    // Despawn restores the exact original baked mesh and straight path.
    assert!(app.world.despawn(obs));
    app.tick_fixed_once();
    let published = app.world.resource::<super::registry::PublishedNavigation3D>();
    assert_eq!(published.mesh.as_ref().unwrap().baked(), base.baked());
    assert_eq!(runtime(&app, mover).waypoints.len(), 2);
    assert_eq!(runtime(&app, mover).waypoints.last().copied(), Some(goal));
}
