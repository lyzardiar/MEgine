use super::*;
use me_base::{Quat, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform};

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app
}

fn physics(app: &App) -> &PhysicsWorld3D {
    app.world.resource()
}

fn position(app: &App, entity: Entity) -> Vec3 {
    app.world.get::<LocalTransform>(entity).unwrap().translation_vec()
}

fn ball(radius: f32) -> ColliderShape3D {
    ColliderShape3D::Ball { radius }
}

#[test]
fn shape_cast_and_overlap_3d_use_world_units_and_stable_filters_at_f0() {
    let mut app = app();
    let far = app.world.spawn((Collider3D { shape: ball(0.5), ..Default::default() }, LocalTransform::from_translation(Vec3::X * 6.0))).id();
    let solid = app
        .world
        .spawn((Collider3D { shape: ball(0.5), ..Default::default() }, LocalTransform::from_translation(Vec3::X * 4.0), SceneLayer(2), HierarchyOrder(4)))
        .id();
    let sensor = app
        .world
        .spawn((
            Collider3D { shape: ball(0.5), is_sensor: true, ..Default::default() },
            LocalTransform::from_translation(Vec3::X * 4.0),
            SceneLayer(2),
            HierarchyOrder(1),
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);
    let physics = physics(&app);
    let filter = QueryFilter3D { include_sensors: true, ..Default::default() };
    let hits = physics.shape_cast_all(ball(0.5), Vec3::ZERO, Quat::IDENTITY, Vec3::X * 7.0, 5.0, filter);
    assert_eq!(hits.iter().map(|hit| hit.entity).collect::<Vec<_>>(), [sensor, solid, far]);
    assert_eq!(hits.iter().map(|hit| hit.is_sensor).collect::<Vec<_>>(), [true, false, false]);
    assert!((hits[0].distance - 3.0).abs() < 1e-5);
    assert!(hits[0].center.abs_diff_eq(Vec3::X * 3.0, 1e-5));
    assert!(hits[0].point.abs_diff_eq(Vec3::X * 3.5, 1e-5));
    assert!(hits[0].normal.abs_diff_eq(Vec3::NEG_X, 1e-5));
    assert_eq!(physics.shape_cast(ball(0.5), Vec3::ZERO, Quat::IDENTITY, Vec3::X, 3.0, QueryFilter3D::default()).unwrap().entity, solid);
    assert_eq!(physics.shape_cast(ball(0.5), Vec3::X * 4.0, Quat::IDENTITY, Vec3::X, 0.0, filter).unwrap().distance, 0.0);
    assert!(physics.shape_cast(ball(0.5), Vec3::ZERO, Quat::IDENTITY, Vec3::ZERO, 5.0, filter).is_none());
    let probe = ColliderShape3D::Cuboid { half_extents: Vec3::new(0.1, 0.1, 1.0) };
    let center = Vec3::X * 5.25;
    let filter = QueryFilter3D { layer_mask: 1 << 2, exclude_entity: Some(solid), ..filter };
    assert!(physics.overlap_shape(probe, center, Quat::IDENTITY, filter).is_empty());
    assert_eq!(
        physics.overlap_shape(probe, center, Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), filter),
        [PhysicsOverlapHit3D { entity: sensor, is_sensor: true }]
    );
    assert!(physics.overlap_shape(probe, center, Quat::from_array([0.0; 4]), filter).is_empty());
}

#[test]
fn complex_colliders_3d_cook_query_and_refresh_geometry_with_stable_handles() {
    let mut app = app();
    let mesh = app
        .world
        .spawn((
            Collider3D::default(),
            ColliderGeometry3D::TriMesh { vertices: vec![[-1.0, 0.0, -1.0], [1.0, 0.0, -1.0], [0.0, 0.0, 1.0]], indices: vec![[0, 1, 2]] },
            LocalTransform::from_trs(Vec3::ZERO, Quat::IDENTITY, Vec3::new(-2.0, 1.0, 1.0)),
        ))
        .id();
    let hull = app
        .world
        .spawn((
            Collider3D::default(),
            ColliderGeometry3D::ConvexHull { points: vec![[0.0, -1.0, -1.0], [0.0, 1.0, -1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]] },
            LocalTransform::from_translation(Vec3::X * 4.0),
        ))
        .id();
    let compound = app
        .world
        .spawn((
            Collider3D::default(),
            ColliderGeometry3D::Compound {
                parts: [-2.0, 2.0]
                    .map(|x| CompoundColliderPart3D { shape: ball(0.4), translation: [x, 0.0, 0.0], rotation: Quat::IDENTITY.to_array() })
                    .to_vec(),
            },
            LocalTransform::from_translation(Vec3::X * 10.0),
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);
    let down = |app: &App, x| physics(app).raycast(Vec3::new(x, 2.0, 0.0), Vec3::NEG_Y, 3.0);
    let across = |app: &App| physics(app).raycast(Vec3::X * 2.0, Vec3::X, 5.0);
    let mesh_hit = down(&app, 0.6).unwrap();
    assert_eq!(mesh_hit.entity, Some(mesh));
    assert!((mesh_hit.toi - 2.0).abs() < 1e-5);
    let hit = physics(&app).shape_cast(ball(0.25), Vec3::Y * 2.0, Quat::IDENTITY, Vec3::NEG_Y, 3.0, QueryFilter3D::default()).unwrap();
    assert_eq!(hit.entity, mesh);
    assert!((hit.distance - 1.75).abs() < 1e-4);
    assert_eq!(physics(&app).overlap_shape(ball(0.25), Vec3::Y * 0.1, Quat::IDENTITY, QueryFilter3D::default())[0].entity, mesh);
    assert_eq!(across(&app).unwrap().entity, Some(hull));
    assert_eq!(down(&app, 8.0).unwrap().entity, Some(compound));
    assert_eq!(down(&app, 12.0).unwrap().entity, Some(compound));
    assert!(down(&app, 10.0).is_none());

    let handle = physics(&app).collider_handle(hull).unwrap();
    let mut geometry = app.world.get_mut::<ColliderGeometry3D>(hull).unwrap();
    let ColliderGeometry3D::ConvexHull { points } = &mut *geometry else {
        unreachable!();
    };
    for point in points {
        point[0] += 2.0;
    }
    app.world.increment_change_tick();
    sync_bodies_and_colliders_3d(&mut app.world);
    assert_eq!(physics(&app).collider_handle(hull), Some(handle));
    assert!((across(&app).unwrap().toi - 4.0).abs() < 1e-5);

    app.world.entity_mut(mesh).insert(ColliderGeometry3D::TriMesh { vertices: vec![[0.0; 3]], indices: vec![[0, 1, 2]] });
    app.world.entity_mut(compound).remove::<ColliderGeometry3D>();
    sync_bodies_and_colliders_3d(&mut app.world);
    assert!(physics(&app).collider_handle(mesh).is_none());
    assert!(down(&app, 0.6).is_none());
    assert!(down(&app, 8.0).is_none());
    assert_eq!(down(&app, 10.0).unwrap().entity, Some(compound));
}

#[test]
fn character_3d_accumulates_move_and_slides_against_solid_only() {
    let mut app = app();
    app.world.spawn((
        Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(8.0, 0.25, 8.0) }, ..Default::default() },
        LocalTransform::from_translation(Vec3::NEG_Y * 0.25),
    ));
    let wall = Collider3D { shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(0.25, 3.0, 8.0) }, ..Default::default() };
    app.world.spawn((wall, LocalTransform::from_translation(Vec3::X * 2.0)));
    app.world.spawn((Collider3D { is_sensor: true, ..wall }, LocalTransform::from_translation(Vec3::X)));
    app.world.spawn((Collider3D { collision_mask: 0, ..wall }, LocalTransform::from_translation(Vec3::X * 0.75)));
    let start = Vec3::Y * 1.03;
    let actor = app
        .world
        .spawn((
            CharacterController3D::default(),
            RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() },
            Collider3D { shape: ColliderShape3D::CapsuleY { half_height: 0.5, radius: 0.5 }, ..Default::default() },
            LocalTransform::from_translation(start),
        ))
        .id();
    assert!(move_character_3d(&mut app.world, actor, Vec3::new(5.0, -0.2, 1.0)));
    assert!(move_character_3d(&mut app.world, actor, Vec3::Z * 0.5));
    app.tick_fixed_once();
    let pose = position(&app, actor);
    let movement = physics(&app).character_movement(actor).unwrap();
    assert!((1.20..1.27).contains(&pose.x), "{pose:?}");
    assert!((1.0..1.04).contains(&pose.y), "{pose:?}");
    assert!((pose.z - 1.5).abs() < 0.02, "{pose:?}");
    assert!(movement.grounded);
    assert!(movement.translation.abs_diff_eq(pose - start, 1e-5));

    app.tick_fixed_once();
    let idle = physics(&app).character_movement(actor).unwrap();
    assert!(idle.translation.length() < 1e-5);
    assert!(idle.grounded);
    assert!(!move_character_3d(&mut app.world, actor, Vec3::splat(f32::NAN)));
}

#[test]
fn character_3d_external_pose_wins_and_disabled_controller_drops_result() {
    let mut app = app();
    let actor = app
        .world
        .spawn((
            Collider3D::default(),
            CharacterController3D::default(),
            RigidBody3D { kind: BodyKind::KinematicPosition, linear_velocity: [6.0, 0.0, 0.0], ..Default::default() },
        ))
        .id();
    sync_bodies_and_colliders_3d(&mut app.world);
    assert!(move_character_3d(&mut app.world, actor, Vec3::Z));
    app.world.get_mut::<LocalTransform>(actor).unwrap().translation = [5.0, 0.0, 0.0];
    app.tick_fixed_once();
    assert!(position(&app, actor).abs_diff_eq(Vec3::X * 5.0, 1e-6));
    assert_eq!(physics(&app).character_movement(actor), None);
    app.tick_fixed_once();
    assert!(position(&app, actor).abs_diff_eq(Vec3::X * 5.1, 1e-5));
    assert!(physics(&app).character_movement(actor).is_some());
    assert!(move_character_3d(&mut app.world, actor, Vec3::Z));
    app.world.get_mut::<CharacterController3D>(actor).unwrap().enabled = false;
    sync_bodies_and_colliders_3d(&mut app.world);
    assert_eq!(physics(&app).character_movement(actor), None);
    assert!(!move_character_3d(&mut app.world, actor, Vec3::Z));
    app.tick_fixed_once();
    assert!(position(&app, actor).abs_diff_eq(Vec3::X * 5.2, 1e-5));
}
