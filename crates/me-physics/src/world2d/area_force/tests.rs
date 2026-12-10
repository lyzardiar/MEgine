use super::*;
use crate::{Collider2D, ColliderShape2D, PhysicsPlugin, PhysicsSettings2D, RigidBody2D, SceneLayer, set_physics_settings_2d, sync_bodies_and_colliders_2d};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, WorldTransform};

#[test]
fn area_force_uses_current_attached_offset_shape_and_layer_31() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    let area = app.world.spawn((Collider2D { is_sensor: true, ..Default::default() }, AreaDirectionalForce2D {
        force_newtons: 60.0, affected_layers: 1 << 31, ..Default::default()
    })).id();
    let body = app.world.spawn((SceneLayer(255), RigidBody2D::default(), Collider2D { offset: [5.0, 0.0], ..Default::default() })).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    app.tick_fixed_once();
    assert_eq!(app.world.resource::<PhysicsWorld2D>().body_velocity(body), Some(Vec2::ZERO));
    let mut collider = app.world.get_mut::<Collider2D>(body).unwrap();
    collider.offset = [0.0; 2];
    collider.shape = ColliderShape2D::Cuboid { half_extents: [0.25, 0.5] };
    collider.density = 2.0;
    app.tick_fixed_once();
    let physics = app.world.resource::<PhysicsWorld2D>();
    assert_eq!(physics.body_area_force_contributions(body), 1);
    assert!((physics.body_velocity(body).unwrap() - Vec2::X).length() <= 1e-6);
    app.world.get_mut::<Collider2D>(area).unwrap().is_sensor = false;
    // Move the target clear of the now-solid collider to avoid solver contact impulses.
    app.world.get_mut::<LocalTransform>(body).unwrap().translation[0] = 4.0;
    app.tick_fixed_once();
    assert_eq!(app.world.resource::<PhysicsWorld2D>().body_area_force_contributions(body), 0);
}

#[test]
fn area_force_deduplicates_multiple_target_shapes_in_either_order() {
    for offsets in [[-0.5, 0.5], [0.5, -0.5]] {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        app.world.spawn((Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [2.0; 2] }, is_sensor: true, ..Default::default() },
            AreaDirectionalForce2D { force_newtons: 60.0, ..Default::default() }));
        let body = app.world.spawn(RigidBody2D::default()).id();
        sync_bodies_and_colliders_2d(&mut app.world);
        app.world.resource_scope(|world, mut physics: me_ecs::Mut<PhysicsWorld2D>| {
            let parent = physics.body_handle(body).unwrap();
            for offset in offsets {
                let collider = ColliderBuilder::cuboid(0.25, 0.5).translation(Vec2::new(offset, 0.0)).build();
                let physics = &mut *physics;
                let handle = physics.collider_set.insert_with_parent(collider, parent, &mut physics.rigid_body_set);
                physics.collider_to_entity.insert(handle, super::super::ColliderOwner { entity: body, group: 1, is_sensor: false, slot: ColliderSlot::Single, particle_enabled: true, sensor_generation: 0 });
            }
            physics.apply_area_forces(world, 1.0 / 60.0);
            assert_eq!(physics.body_area_force_contributions(body), 1);
            assert!((physics.body_velocity(body).unwrap() - Vec2::X).length() <= 1e-6);
        });
    }
}

#[test]
fn area_force_direction_uses_the_mirrored_physics_pose_and_exact_opposites() {
    let area = AreaDirectionalForce2D { direction_degrees: 21.5, ..Default::default() };
    let opposite = AreaDirectionalForce2D { direction_degrees: 201.5, ..area };
    assert_eq!(area.world_direction(0.523), -opposite.world_direction(0.523));
    assert_eq!(AreaDirectionalForce2D::default().world_direction(std::f32::consts::FRAC_PI_2), Vec2::Y);
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    let parent = app.world.spawn(LocalTransform::from_trs(Vec3::ZERO, Quat::from_rotation_z(0.523), Vec3::new(-2.0, 3.0, 1.0))).id();
    let area = AreaDirectionalForce2D { force_newtons: 60.0, ..area };
    let collider = Collider2D { is_sensor: true, offset: [0.125, 0.125], ..Default::default() };
    let sensor = app.world.spawn((ParentEntity(parent), area, collider.clone())).id();
    let (matrix, active) = crate::live_physics_transform_2d(&app.world, sensor);
    assert!(active);
    let local = app.world.get::<LocalTransform>(sensor).unwrap();
    let preview = crate::effective_collider_2d(&collider, local, &WorldTransform { matrix: matrix.to_cols_array() }).unwrap();
    let target = app.world.spawn((LocalTransform::from_translation(preview.center.extend(0.0)), RigidBody2D::default(), Collider2D::default())).id();
    app.tick_fixed_once();
    let velocity = app.world.resource::<PhysicsWorld2D>().body_velocity(target).unwrap();
    assert!((velocity - area.world_direction(preview.angle)).length() <= 1e-6);
}
