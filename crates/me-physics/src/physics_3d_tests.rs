use super::*;
use me_app::{PhysicsFixedUpdate, Time};
use me_base::{Quat, Vec3};
use me_ecs::{Entity, HierarchyOrder, LocalTransform, ParentEntity, Resource, SceneActive, World, bevy_ecs};

fn app() -> App {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    app
}

fn physics(app: &App) -> &PhysicsWorld3D { app.world.resource() }
fn events(app: &App) -> &PhysicsEvents3D { app.world.resource() }
fn position(app: &App, entity: Entity) -> Vec3 { app.world.get::<LocalTransform>(entity).unwrap().translation_vec() }

fn solid_pair(app: &mut App, floor_mask: u32) -> (Entity, Entity) {
    let floor = app.world.spawn((LocalTransform::from_translation(Vec3::NEG_Y * 0.5), HierarchyOrder(1), SceneLayer(31),
        Collider3D { collision_mask: floor_mask, shape: ColliderShape3D::Cuboid { half_extents: Vec3::new(3.0, 0.5, 3.0) }, ..Default::default() })).id();
    let actor = app.world.spawn((LocalTransform::from_translation(Vec3::Y * 0.7), HierarchyOrder(2), SceneLayer(1),
        RigidBody3D::default(), Collider3D { collision_mask: 1 << 31, ..Default::default() })).id();
    (floor, actor)
}

fn contact_coefficients(app: &App, entity: Entity) -> [f32; 2] {
    let physics = physics(app);
    let handle = physics.collider_handle(entity).unwrap();
    let manifold = physics.narrow_phase.contact_pairs_with(handle).flat_map(|pair| pair.manifolds())
        .find(|manifold| !manifold.data.solver_contacts.is_empty()).expect("active contact manifold");
    [manifold.data.friction, manifold.data.restitution]
}

#[test]
fn physics_3d_layer_31_requires_both_masks_for_solver_and_events() {
    for floor_mask in [1 << 1, 0] {
        let mut app = app();
        let (floor, actor) = solid_pair(&mut app, floor_mask);
        let mut collisions = Vec::new();
        for _ in 0..35 {
            app.tick_fixed_once();
            assert!(events(&app).triggers.is_empty());
            collisions.extend_from_slice(&events(&app).collisions);
        }
        if floor_mask == 0 {
            assert!(position(&app, actor).y < -0.9);
            assert!(collisions.is_empty());
        } else {
            assert!((position(&app, actor).y - 0.5).abs() < 0.08);
            let [contact] = collisions.as_slice() else { panic!("expected one Enter, got {collisions:?}"); };
            assert_eq!((contact.kind, contact.entity_a, contact.entity_b), (PhysicsEventKind::Enter, floor, actor));
            assert!(contact.point.is_finite() && contact.normal_a_to_b.dot(Vec3::Y) > 0.99, "{contact:?}");
        }
        let filter = QueryFilter3D { layer_mask: 1 << 31, ..Default::default() };
        assert_eq!(physics(&app).raycast_filtered(Vec3::Y * 2.0, Vec3::NEG_Y, 5.0, true, filter).unwrap().entity, Some(floor));
    }
}

#[test]
fn physics_3d_mask_and_layer_edits_wake_sleeping_neighbor_and_exit_once() {
    for edit_layer in [false, true] {
        let mut app = app();
        let (floor, actor) = solid_pair(&mut app, 1 << 1);
        for _ in 0..45 { app.tick_fixed_once(); }
        let handle = physics(&app).body_handle(actor).unwrap();
        app.world.resource_mut::<PhysicsWorld3D>().rigid_body_set[handle].sleep();
        let initial_y = position(&app, actor).y;
        if edit_layer { app.world.entity_mut(floor).insert(SceneLayer(30)); }
        else { app.world.get_mut::<Collider3D>(floor).unwrap().collision_mask = 0; }
        app.tick_fixed_once();
        assert!(!physics(&app).rigid_body_set[handle].is_sleeping());
        assert!(position(&app, actor).y < initial_y);
        assert_eq!(events(&app).collisions, [CollisionEvent3D { kind: PhysicsEventKind::Exit, entity_a: floor, entity_b: actor, point: Vec3::ZERO, normal_a_to_b: Vec3::ZERO }]);
        app.tick_fixed_once();
        assert!(events(&app).ordered.is_empty());
    }
}

#[test]
fn layer_matrix_opens_and_closes_solid_contacts() {
    let mut app = app();
    let (floor, actor) = solid_pair(&mut app, 1 << 1);
    let mut matrix = PhysicsLayerMatrix::default();
    matrix.layers_3d[31] &= !(1 << 1);
    matrix.layers_3d[1] &= !(1 << 31);
    let mut entered = 0;
    for _ in 0..45 {
        app.tick_fixed_once();
        entered += events(&app).collisions.iter().filter(|event| event.kind == PhysicsEventKind::Enter && event.entity_a == floor && event.entity_b == actor).count();
    }
    assert_eq!(entered, 1);
    let collider = physics(&app).collider_handle(actor).unwrap();
    let body = physics(&app).body_handle(actor).unwrap();
    app.world.resource_mut::<PhysicsWorld3D>().rigid_body_set[body].sleep();
    let height = position(&app, actor).y;

    app.world.insert_resource(matrix);
    app.tick_fixed_once();
    assert!(position(&app, actor).y < height);
    assert!(matches!(events(&app).collisions.as_slice(), [event] if event.kind == PhysicsEventKind::Exit && event.entity_a == floor && event.entity_b == actor));
    app.world.insert_resource(PhysicsLayerMatrix::default());
    app.tick_fixed_once();
    assert!(matches!(events(&app).collisions.as_slice(), [event] if event.kind == PhysicsEventKind::Enter && event.entity_a == floor && event.entity_b == actor));
    assert_eq!(physics(&app).collider_handle(actor), Some(collider));
}

#[test]
fn physics_3d_reclassification_publishes_old_exit_before_new_enter() {
    let mut app = app();
    let obstacle = app.world.spawn((Collider3D::default(), HierarchyOrder(2))).id();
    let actor = app.world.spawn((RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() }, Collider3D::default(), HierarchyOrder(1))).id();
    app.tick_fixed_once();
    assert!(matches!(events(&app).ordered.as_slice(), [PhysicsEvent3D::Collision(e)] if e.kind == PhysicsEventKind::Enter && e.entity_a == actor));
    let obstacle_handle = physics(&app).collider_handle(obstacle);
    app.world.get_mut::<Collider3D>(obstacle).unwrap().is_sensor = true;
    app.tick_fixed_once();
    assert!(matches!(events(&app).ordered.as_slice(), [PhysicsEvent3D::Collision(old), PhysicsEvent3D::Trigger(new)]
        if old.kind == PhysicsEventKind::Exit && new.kind == PhysicsEventKind::Enter && new.sensor == obstacle && new.other == actor), "{:?}", events(&app).ordered);
    app.world.get_mut::<Collider3D>(obstacle).unwrap().is_sensor = false;
    app.tick_fixed_once();
    assert!(matches!(events(&app).ordered.as_slice(), [PhysicsEvent3D::Trigger(old), PhysicsEvent3D::Collision(new)]
        if old.kind == PhysicsEventKind::Exit && new.kind == PhysicsEventKind::Enter && old.sensor == obstacle && new.entity_a == actor), "{:?}", events(&app).ordered);
    assert_eq!(physics(&app).collider_handle(obstacle), obstacle_handle);
}

#[test]
fn physics_3d_fixed_trigger_hot_toggle_refreshes_existing_pairs() {
    for with_fixed_bodies in [false, true] {
        let mut app = app();
        let sensor = app.world.spawn(Collider3D::default()).id();
        let other = app.world.spawn((LocalTransform::from_translation(Vec3::X * 0.5), Collider3D::default())).id();
        if with_fixed_bodies {
            for entity in [sensor, other] {
                app.world.entity_mut(entity).insert(RigidBody3D { kind: BodyKind::Fixed, ..Default::default() });
            }
        }
        for _ in 0..2 {
            app.tick_fixed_once();
            assert!(events(&app).ordered.is_empty());
        }
        let sensor_handle = physics(&app).collider_handle(sensor).unwrap();
        let other_handle = physics(&app).collider_handle(other).unwrap();
        for (enabled, kind) in [(true, PhysicsEventKind::Enter), (false, PhysicsEventKind::Exit), (true, PhysicsEventKind::Enter), (false, PhysicsEventKind::Exit)] {
            app.world.get_mut::<Collider3D>(sensor).unwrap().is_sensor = enabled;
            app.tick_fixed_once();
            let sim = physics(&app);
            assert_eq!(sim.collider_handle(sensor), Some(sensor_handle));
            assert_eq!(sim.collider_handle(other), Some(other_handle));
            assert_eq!(sim.narrow_phase.intersection_pair(sensor_handle, other_handle) == Some(true), enabled);
            assert_eq!(events(&app).ordered, [PhysicsEvent3D::Trigger(TriggerEvent3D { kind, sensor, other })]);
            app.tick_fixed_once();
            assert!(events(&app).ordered.is_empty());
        }
    }
}

#[test]
fn physics_3d_shape_and_body_swap_preserve_overlap_and_collider_handle() {
    let mut app = app();
    let sensor = app.world.spawn(Collider3D { is_sensor: true, ..Default::default() }).id();
    let actor = app.world.spawn((RigidBody3D { kind: BodyKind::KinematicPosition, ..Default::default() }, Collider3D::default())).id();
    app.tick_fixed_once();
    assert_eq!(events(&app).triggers, [TriggerEvent3D { kind: PhysicsEventKind::Enter, sensor, other: actor }]);
    let old_body = physics(&app).body_handle(actor).unwrap();
    let collider = physics(&app).collider_handle(actor).unwrap();
    app.world.get_mut::<LocalTransform>(actor).unwrap().scale = [1.1, 1.0, 1.0];
    app.world.get_mut::<RigidBody3D>(actor).unwrap().kind = BodyKind::Fixed;
    app.tick_fixed_once();
    let new_body = physics(&app).body_handle(actor).unwrap();
    assert_ne!(new_body, old_body);
    assert_eq!(physics(&app).body_entity(old_body), None);
    assert_eq!(physics(&app).body_entity(new_body), Some(actor));
    assert_eq!(physics(&app).collider_handle(actor), Some(collider));
    assert_eq!(physics(&app).collider_set[collider].parent(), Some(new_body));
    assert!(events(&app).ordered.is_empty());
    app.world.entity_mut(actor).remove::<RigidBody3D>();
    app.tick_fixed_once();
    assert_eq!(physics(&app).body_handle(actor), None);
    assert_eq!(physics(&app).body_entity(new_body), None);
    assert_eq!(physics(&app).collider_set[collider].parent(), None);
    assert_eq!(physics(&app).collider_entity(collider), Some(actor));
    assert!(events(&app).ordered.is_empty());
    app.world.entity_mut(actor).remove::<Collider3D>();
    app.tick_fixed_once();
    assert_eq!(physics(&app).collider_entity(collider), None);
    assert!(physics(&app).collider_set.get(collider).is_none());
    assert_eq!(events(&app).triggers, [TriggerEvent3D { kind: PhysicsEventKind::Exit, sensor, other: actor }]);
}

#[test]
fn physics_3d_inactive_parent_and_despawn_retire_bindings() {
    let mut app = app();
    let sensor = app.world.spawn(Collider3D { is_sensor: true, ..Default::default() }).id();
    let parent = app.world.spawn((SceneActive(true), LocalTransform::IDENTITY)).id();
    let actor = app.world.spawn((ParentEntity(parent), RigidBody3D::default(), Collider3D::default())).id();
    app.tick_fixed_once();
    let body = physics(&app).body_handle(actor).unwrap();
    let collider = physics(&app).collider_handle(actor).unwrap();
    app.world.get_mut::<SceneActive>(parent).unwrap().0 = false;
    app.tick_fixed_once();
    assert_eq!(events(&app).triggers, [TriggerEvent3D { kind: PhysicsEventKind::Exit, sensor, other: actor }]);
    assert_eq!((physics(&app).body_entity(body), physics(&app).collider_entity(collider)), (None, None));
    assert!(physics(&app).raycast(Vec3::Y, Vec3::NEG_Y, 2.0).is_none());
    app.world.get_mut::<SceneActive>(parent).unwrap().0 = true;
    app.tick_fixed_once();
    assert_eq!(events(&app).triggers.len(), 1);
    app.world.despawn(actor);
    app.tick_fixed_once();
    assert_eq!(events(&app).triggers, [TriggerEvent3D { kind: PhysicsEventKind::Exit, sensor, other: actor }]);
    let actor = app.world.spawn(Collider3D::default()).id();
    app.tick_fixed_once();
    assert_eq!(events(&app).triggers.len(), 1);
    app.world.despawn(actor);
    app.world.despawn(sensor);
    app.tick_fixed_once();
    assert!(events(&app).ordered.is_empty());
    assert_eq!(physics(&app).collider_count(), 0);
}

#[derive(Resource)]
struct Pulse(Entity, u32);

fn pulse(world: &mut World) {
    let (entity, step) = {
        let mut pulse = world.resource_mut::<Pulse>();
        pulse.1 += 1;
        (pulse.0, pulse.1)
    };
    world.get_mut::<LocalTransform>(entity).unwrap().translation[0] = if step == 2 { 4.0 } else { 0.0 };
}

#[test]
fn physics_3d_three_substeps_preserve_causality_and_zero_step_clears_frame() {
    let mut app = app();
    let sensor = app.world.spawn(Collider3D { is_sensor: true, ..Default::default() }).id();
    let actor = app.world.spawn((LocalTransform::from_translation(Vec3::X * 4.0), RigidBody3D { kind: BodyKind::Fixed, ..Default::default() }, Collider3D::default())).id();
    app.insert_resource(Pulse(actor, 0));
    app.add_systems(Stage::FixedUpdate, pulse.before(PhysicsFixedUpdate));
    sync_bodies_and_colliders_3d(&mut app.world);
    let old_handles = (physics(&app).body_handle(actor), physics(&app).collider_handle(actor));
    let dt = app.world.resource::<Time>().fixed_dt;
    app.tick((3.0 * dt).next_up());
    assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 3);
    assert_eq!((physics(&app).rigid_body_count(), physics(&app).collider_count()), (1, 2));
    assert_eq!((physics(&app).body_handle(actor), physics(&app).collider_handle(actor)), old_handles);
    assert_eq!(events(&app).triggers, [PhysicsEventKind::Enter, PhysicsEventKind::Exit, PhysicsEventKind::Enter].map(|kind| TriggerEvent3D { kind, sensor, other: actor }));
    assert_eq!(events(&app).ordered, events(&app).triggers.iter().copied().map(PhysicsEvent3D::Trigger).collect::<Vec<_>>());
    app.tick(0.0);
    assert_eq!(app.world.resource::<Time>().fixed_steps_this_frame, 0);
    assert!(events(&app).ordered.is_empty());
}

#[test]
fn physics_3d_f0_ray_filters_point_query_and_stable_ties() {
    let mut app = app();
    let sensor = app.world.spawn((Collider3D { is_sensor: true, collision_mask: 0, ..Default::default() }, HierarchyOrder(0), SceneLayer(40))).id();
    let first = app.world.spawn((Collider3D::default(), HierarchyOrder(3))).id();
    let second = app.world.spawn((Collider3D::default(), HierarchyOrder(2), LocalTransform::from_translation(Vec3::X * 0.0000005))).id();
    sync_bodies_and_colliders_3d(&mut app.world);
    assert_eq!(app.world.resource::<Time>().frame_count, 0);
    assert!(events(&app).ordered.is_empty());
    let phys = physics(&app);
    let inside = phys.raycast(Vec3::ZERO, Vec3::X, 5.0).unwrap();
    assert_eq!((inside.entity, inside.toi, inside.point, inside.normal), (Some(second), 0.0, Vec3::ZERO, Vec3::NEG_X));
    let all = QueryFilter3D { include_sensors: true, ..Default::default() };
    assert_eq!(phys.intersect_point(Vec3::ZERO, all), [sensor, second, first]);
    let exits = phys.raycast_all(Vec3::ZERO, Vec3::X, 5.0, false, all);
    assert_eq!(exits.iter().map(|hit| hit.entity.unwrap()).collect::<Vec<_>>(), [sensor, second, first]);
    assert!(exits.iter().all(|hit| (hit.toi - 0.5).abs() < 1e-6 && hit.normal.x > 0.99));
    assert_eq!(app.world.get::<SceneLayer>(sensor).unwrap().0, 40);
    let filter = QueryFilter3D { layer_mask: 1 << 31, include_sensors: true, include_solids: false, exclude_entity: None };
    assert_eq!(phys.raycast_filtered(Vec3::NEG_X * 2.0, Vec3::X, 3.0, true, filter).unwrap().entity, Some(sensor));
    assert!(phys.raycast_filtered(Vec3::NEG_X * 2.0, Vec3::X, 3.0, true, QueryFilter3D { exclude_entity: Some(sensor), ..filter }).is_none());
    assert!(phys.raycast(Vec3::ZERO, Vec3::ZERO, 1.0).is_none());
    assert!(phys.intersect_point(Vec3::NAN, all).is_empty());
    app.world.despawn(second);
    sync_bodies_and_colliders_3d(&mut app.world);
    assert_eq!(physics(&app).intersect_point(Vec3::ZERO, all), [sensor, first]);
}


#[test]
fn physics_3d_combine_updates_existing_contacts_and_restores_average() {
    use crate::PhysicsCombineRule3D::{Average, Max, Min, Multiply};
    let mut app = app();
    let (floor, actor) = solid_pair(&mut app, u32::MAX);
    app.world.entity_mut(floor).insert((
        ColliderMaterial3D { path: "assets/floor.physmat.ron".into(), resolved: Some(PhysicsMaterial3D { dynamic_friction: 0.6, static_friction: 0.6, bounciness: 0.2 }) },
        PhysicsCombine3D { friction: Max, restitution: Multiply },
    ));
    app.world.entity_mut(actor).insert((
        ColliderMaterial3D { path: "assets/actor.physmat.ron".into(), resolved: Some(PhysicsMaterial3D { dynamic_friction: 0.4, static_friction: 0.4, bounciness: 0.5 }) },
        PhysicsCombine3D { friction: Min, restitution: Average },
    ));
    for _ in 0..60 { app.tick_fixed_once(); }
    let floor_handle = physics(&app).collider_handle(floor).unwrap();
    let [friction, restitution] = contact_coefficients(&app, floor);
    assert!((friction - 0.6).abs() < 1e-6 && (restitution - 0.1).abs() < 1e-6);

    app.world.entity_mut(floor).remove::<PhysicsCombine3D>();
    app.tick_fixed_once();
    assert_eq!(physics(&app).collider_handle(floor), Some(floor_handle));
    let [friction, restitution] = contact_coefficients(&app, floor);
    assert!((friction - 0.4).abs() < 1e-6 && (restitution - 0.35).abs() < 1e-6);

    app.world.entity_mut(actor).remove::<PhysicsCombine3D>();
    app.tick_fixed_once();
    let [friction, _] = contact_coefficients(&app, floor);
    assert!((friction - 0.5).abs() < 1e-6);
}

#[test]
fn physics_3d_static_friction_grips_resting_contacts_and_releases_sliding_contacts() {
    let mut app = app();
    let (floor, actor) = solid_pair(&mut app, u32::MAX);
    app.world.get_mut::<Collider3D>(actor).unwrap().friction = 0.0;
    app.world.get_mut::<RigidBody3D>(actor).unwrap().lock_rotation = [true; 3];
    let surface = PhysicsMaterial3D { static_friction: 0.8, dynamic_friction: 0.0, bounciness: 0.0 };
    app.world.entity_mut(floor).insert(ColliderMaterial3D { path: "assets/floor.physmat.ron".into(), resolved: Some(surface) });
    for _ in 0..45 { app.tick_fixed_once(); }

    let set_velocity = |app: &mut App, speed: f32| app.world.resource_mut::<PhysicsWorld3D>().set_body_velocity(actor, Vec3::X * speed);
    set_velocity(&mut app, 0.005);
    app.tick_fixed_once();
    assert_eq!(contact_coefficients(&app, floor)[0], 0.4);
    assert!(physics(&app).body_velocity(actor).unwrap().x.abs() < 0.002);

    set_velocity(&mut app, 1.0);
    app.tick_fixed_once();
    assert_eq!(contact_coefficients(&app, floor)[0], 0.0);
    assert!(physics(&app).body_velocity(actor).unwrap().x > 0.95);

    set_velocity(&mut app, 0.0);
    let floor_handle = physics(&app).collider_handle(floor).unwrap();
    app.world.get_mut::<ColliderMaterial3D>(floor).unwrap().resolved = Some(PhysicsMaterial3D { static_friction: 0.2, ..surface });
    app.world.entity_mut(floor).insert(PhysicsCombine3D { friction: PhysicsCombineRule3D::Max, ..Default::default() });
    app.tick_fixed_once();
    assert_eq!(contact_coefficients(&app, floor)[0], 0.2);

    app.world.entity_mut(floor).remove::<ColliderMaterial3D>();
    app.tick_fixed_once();
    assert_eq!(physics(&app).collider_handle(floor), Some(floor_handle));
    assert_eq!(contact_coefficients(&app, floor)[0], 0.6);
    assert!(physics(&app).collider_set[floor_handle].active_hooks().is_empty());
}

#[test]
fn physics_3d_snapshot_refreshes_order_membership_and_collider_inputs() {
    let mut app = app();
    let disabled = Collider3D { enabled: false, ..Default::default() };
    let first = app.world.spawn((disabled, HierarchyOrder(1), SceneLayer(2), ColliderMaterial3D::default())).id();
    let second = app.world.spawn((disabled, HierarchyOrder(2), SceneLayer(2), ColliderMaterial3D::default())).id();
    app.tick_fixed_once();
    assert_eq!(physics(&app).collider_count(), 0);

    app.world.get_mut::<HierarchyOrder>(first).unwrap().0 = 3;
    for entity in [first, second] { app.world.get_mut::<Collider3D>(entity).unwrap().enabled = true; }
    app.tick_fixed_once();
    let first_handle = physics(&app).collider_handle(first).unwrap();
    let second_handle = physics(&app).collider_handle(second).unwrap();
    assert!(second_handle.into_raw_parts() < first_handle.into_raw_parts());

    app.world.get_mut::<SceneLayer>(first).unwrap().0 = 31;
    app.world.get_mut::<Collider3D>(first).unwrap().collision_mask = 1 << 4;
    app.world.get_mut::<ColliderMaterial3D>(first).unwrap().resolved =
        Some(PhysicsMaterial3D { dynamic_friction: 0.25, static_friction: 0.5, bounciness: 0.75 });
    app.tick_fixed_once();
    {
        let phys = physics(&app);
        assert_eq!(phys.collider_handle(first), Some(first_handle));
        let collider = &phys.collider_set[first_handle];
        assert_eq!(collider.collision_groups(), super::colliders3d::collision_groups(31, 1 << 4));
        assert_eq!((collider.friction(), collider.restitution()), (0.25, 0.75));
    }

    app.world.entity_mut(second).remove::<Collider3D>();
    app.tick_fixed_once();
    assert_eq!(physics(&app).collider_entity(second_handle), None);
    app.world.entity_mut(second).insert(Collider3D::default());
    app.tick_fixed_once();
    assert_eq!(physics(&app).collider_count(), 2);
    assert_eq!(physics(&app).collider_handle(first), Some(first_handle));
    assert_ne!(physics(&app).collider_handle(second), Some(second_handle));
}

#[test]
fn physics_3d_hierarchy_scale_offset_and_degenerate_recovery() {
    let mut app = app();
    let parent = app.world.spawn(LocalTransform::from_trs(Vec3::Y, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(-2.0, 3.0, 4.0))).id();
    let collider = Collider3D { shape: ColliderShape3D::CapsuleX { half_height: 0.5, radius: 0.25 }, offset: [1.0, 0.0, 0.0], ..Default::default() };
    let child = app.world.spawn((ParentEntity(parent), collider)).id();
    sync_bodies_and_colliders_3d(&mut app.world);
    let geom = effective_collider_3d(&app.world, child, &collider).unwrap();
    let ColliderShape3D::CapsuleX { half_height, radius } = geom.shape else { panic!("expected an X-axis capsule"); };
    assert!((half_height - 1.0).abs() < 1e-6 && (radius - 1.0).abs() < 1e-6);
    assert!(geom.center.distance(Vec3::NEG_Y) < 1e-6);
    assert_eq!(physics(&app).intersect_point(geom.center, QueryFilter3D::default()), [child]);
    let old = physics(&app).collider_handle(child).unwrap();
    app.world.get_mut::<LocalTransform>(parent).unwrap().scale[1] = 0.0;
    sync_bodies_and_colliders_3d(&mut app.world);
    assert!(effective_collider_3d(&app.world, child, &collider).is_none());
    assert_eq!(physics(&app).collider_entity(old), None);
    assert!(physics(&app).intersect_point(geom.center, QueryFilter3D::default()).is_empty());
    app.world.get_mut::<LocalTransform>(parent).unwrap().scale[1] = 3.0;
    sync_bodies_and_colliders_3d(&mut app.world);
    assert_ne!(physics(&app).collider_handle(child), Some(old));
    assert_eq!(physics(&app).intersect_point(geom.center, QueryFilter3D::default()), [child]);
}

#[test]
fn physics_3d_kinematic_velocity_and_external_pose_precedence() {
    let mut app = app();
    let body = RigidBody3D { kind: BodyKind::KinematicPosition, linear_velocity: [6.0, 0.0, 0.0], angular_velocity: [0.0, 0.0, 3.0], ..Default::default() };
    let actor = app.world.spawn((body, Collider3D::default())).id();
    app.tick_fixed_once();
    assert!((position(&app, actor).x - 0.1).abs() < 1e-5);
    assert!(app.world.get::<LocalTransform>(actor).unwrap().rotation_quat().angle_between(Quat::from_rotation_z(0.05)) < 0.001);
    app.world.get_mut::<LocalTransform>(actor).unwrap().translation[0] = 5.0;
    app.tick_fixed_once();
    assert!((position(&app, actor).x - 5.0).abs() < 1e-6);
    app.tick_fixed_once();
    assert!((position(&app, actor).x - 5.1).abs() < 1e-5);
}

#[test]
fn physics_3d_nested_dynamic_writeback_uses_updated_parent_and_keeps_scale() {
    let mut app = app();
    set_physics_settings_3d(&mut app.world, PhysicsSettings3D { gravity: [0.0; 3] });
    let moving = RigidBody3D { linear_velocity: [6.0, 0.0, 0.0], ..Default::default() };
    let parent = app.world.spawn((moving, LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(2.0, 3.0, 4.0)))).id();
    let child_local = LocalTransform::from_trs(Vec3::X * 2.0, Quat::IDENTITY, Vec3::new(1.5, 2.0, 0.5));
    let child = app.world.spawn((moving, ParentEntity(parent), child_local)).id();
    app.tick_fixed_once();
    assert!((position(&app, parent).x - 0.1).abs() < 1e-6);
    assert!(position(&app, child).distance(child_local.translation_vec()) < 1e-6);
    assert_eq!(app.world.get::<LocalTransform>(child).unwrap().scale, child_local.scale);
}

#[test]
fn physics_3d_writeback_updates_depth_after_reparenting_a_non_physics_ancestor() {
    let mut app = app();
    set_physics_settings_3d(&mut app.world, PhysicsSettings3D { gravity: [0.0; 3] });
    let moving = RigidBody3D { linear_velocity: [6.0, 0.0, 0.0], ..Default::default() };
    let root = app.world.spawn(LocalTransform::IDENTITY).id();
    let anchor = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(root))).id();
    let parent = app.world.spawn((moving, LocalTransform::IDENTITY, ParentEntity(anchor))).id();
    let bridge = app.world.spawn(LocalTransform::IDENTITY).id();
    let child = app.world.spawn((moving, LocalTransform::from_translation(Vec3::X * 2.0), ParentEntity(bridge))).id();
    app.tick_fixed_once();
    assert!((position(&app, child).x - 2.1).abs() < 1e-5);

    app.world.entity_mut(bridge).insert(ParentEntity(parent));
    app.tick_fixed_once();
    assert!((position(&app, parent).x - 0.2).abs() < 1e-5);
    assert!((position(&app, child).x - 2.1).abs() < 1e-5);
    let phys = physics(&app);
    assert!((phys.rigid_body_set[phys.body_handle(child).unwrap()].position().translation.x - 2.3).abs() < 1e-5);
}

#[test]
fn physics_3d_reset_keeps_scene_settings_and_drops_runtime_state() {
    let mut app = app();
    let settings = PhysicsSettings3D { gravity: [2.0, f32::NAN, 4.0] };
    set_physics_settings_3d(&mut app.world, settings);
    let sensor = app.world.spawn(Collider3D { is_sensor: true, ..Default::default() }).id();
    let _actor = app.world.spawn(Collider3D::default()).id();
    app.tick_fixed_once();
    assert_eq!(events(&app).triggers.len(), 1);
    assert_eq!(physics(&app).gravity, Vec3::new(2.0, -9.81, 4.0));
    reset_physics_3d(&mut app.world, settings);
    assert!(app.world.resource::<PhysicsSettings3D>().gravity[1].is_nan());
    assert_eq!(physics(&app).gravity, Vec3::new(2.0, -9.81, 4.0));
    assert_eq!(physics(&app).collider_handle(sensor), None);
    assert_eq!((physics(&app).rigid_body_count(), physics(&app).collider_count()), (0, 0));
    assert!(events(&app).ordered.is_empty());
    sync_bodies_and_colliders_3d(&mut app.world);
    assert_eq!(physics(&app).collider_count(), 2);
    assert!(events(&app).ordered.is_empty());
    app.tick_fixed_once();
    assert_eq!(events(&app).triggers.len(), 1);
}
