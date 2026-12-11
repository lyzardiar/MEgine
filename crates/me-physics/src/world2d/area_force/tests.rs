use super::*;
use crate::{Collider2D, ColliderShape2D, PhysicsPlugin, PhysicsSettings2D, RigidBody2D, SceneLayer, set_physics_settings_2d, sync_bodies_and_colliders_2d};
use me_app::App;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, ParentEntity, SceneRecordId, WorldTransform};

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
fn area_force_deduplicates_only_after_one_fragment_passes_all_filters() {
    const AREA: u32 = 1 << 1;
    const LEFT: u32 = 1 << 2;
    const RIGHT: u32 = 1 << 3;
    for (affected_layers, sensor_mask, fragment_masks, count) in [
        (LEFT | RIGHT, LEFT | RIGHT, [AREA, AREA], 1),
        (LEFT, LEFT | RIGHT, [AREA, AREA], 1),
        (LEFT | RIGHT, LEFT | RIGHT, [0, AREA], 1),
        (LEFT, RIGHT, [AREA, AREA], 0),
        (LEFT, LEFT | RIGHT, [0, AREA], 0),
    ] {
        for order in [[0, 1], [1, 0]] {
            let mut app = App::new();
            app.add_plugin(PhysicsPlugin);
            set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
            app.world.spawn((SceneLayer(1), Collider2D { shape: ColliderShape2D::Cuboid { half_extents: [2.0; 2] }, is_sensor: true,
                collision_mask: sensor_mask, ..Default::default() }, AreaDirectionalForce2D { direction_degrees: 90.0, force_newtons: 180.0, affected_layers, ..Default::default() }));
            let target = app.world.spawn(RigidBody2D { lock_rotation: true, can_sleep: false, ..Default::default() }).id();
            sync_bodies_and_colliders_2d(&mut app.world);
            let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
            let parent = physics.body_handle(target).unwrap();
            for i in order {
                let group = [LEFT, RIGHT][i];
                let collider = ColliderBuilder::cuboid(0.25, 0.5).density(3.0).translation(Vec2::new([-0.5, 0.5][i], 0.0))
                    .collision_groups(InteractionGroups::new(Group::from_bits_retain(group), Group::from_bits_retain(fragment_masks[i]), InteractionTestMode::And)).build();
                insert_fragment(&mut physics, parent, target, group, collider);
            }
            app.tick_fixed_once();
            let physics = app.world.resource::<PhysicsWorld2D>();
            let body = &physics.rigid_body_set[parent];
            let velocity = Vec2::Y * count as f32;
            assert_eq!(physics.body_area_force_contributions(target), count);
            assert!((body.mass() - 3.0).abs() <= 1e-5);
            assert!((body.linvel() - velocity).abs().max_element() <= 1e-4);
            assert!((body.center_of_mass() - velocity / 60.0).abs().max_element() <= 1e-4);
        }
    }
}

fn insert_fragment(physics: &mut PhysicsWorld2D, parent: RigidBodyHandle, entity: Entity, group: u32, collider: Collider) {
    let handle = physics.collider_set.insert_with_parent(collider, parent, &mut physics.rigid_body_set);
    physics.collider_to_entity.insert(handle, super::super::ColliderOwner { entity, group, is_sensor: false, slot: ColliderSlot::Single, particle_enabled: true, sensor_generation: 0 });
}

#[test]
fn area_force_rejects_a_solid_fragment_on_the_sensors_own_body() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    let area = app.world.spawn((SceneLayer(1), RigidBody2D::default(), Collider2D { is_sensor: true, collision_mask: 1 << 2, ..Default::default() },
        AreaDirectionalForce2D { force_newtons: 60.0, affected_layers: 1 << 2, ..Default::default() })).id();
    let fragment = app.world.spawn_empty().id();
    let solid = Collider2D { collision_mask: 1 << 1, ..Default::default() };
    let standalone = app.world.spawn((SceneLayer(2), solid.clone())).id();
    let target = app.world.spawn((SceneLayer(2), RigidBody2D::default(), solid)).id();
    sync_bodies_and_colliders_2d(&mut app.world);
    let mut physics = app.world.resource_mut::<PhysicsWorld2D>();
    let parent = physics.body_handle(area).unwrap();
    let collider = ColliderBuilder::cuboid(0.25, 0.25).collision_groups(InteractionGroups::new(Group::GROUP_3, Group::GROUP_2, InteractionTestMode::And)).build();
    insert_fragment(&mut physics, parent, fragment, 1 << 2, collider);
    app.tick_fixed_once();
    let physics = app.world.resource::<PhysicsWorld2D>();
    assert_eq!(physics.body_area_force_contributions(area), 0);
    assert_eq!(physics.body_velocity(area), Some(Vec2::ZERO));
    assert_eq!(physics.body_area_force_contributions(standalone), 0);
    assert_eq!(physics.body_area_force_contributions(target), 1);
}

#[test]
fn area_force_resamples_the_new_owner_after_body_and_collider_slot_reuse() {
    let mut app = App::new();
    app.add_plugin(PhysicsPlugin);
    set_physics_settings_2d(&mut app.world, PhysicsSettings2D { gravity: [0.0; 2] });
    app.world.spawn((SceneLayer(1), Collider2D { is_sensor: true, collision_mask: (1 << 2) | (1 << 3), ..Default::default() },
        AreaDirectionalForce2D { direction_degrees: 90.0, force_newtons: 60.0, affected_layers: 1 << 2, ..Default::default() }));
    let solid = Collider2D { collision_mask: 1 << 1, ..Default::default() };
    let old = app.world.spawn((SceneRecordId(3), SceneLayer(2), RigidBody2D::default(), solid.clone())).id();
    app.tick_fixed_once();
    let physics = app.world.resource::<PhysicsWorld2D>();
    assert_eq!(physics.body_area_force_contributions(old), 1);
    let old_body = physics.body_handle(old).unwrap();
    let old_collider = physics.collider_handles(old).next().unwrap();
    assert_eq!(physics.body_entity(old_body), Some(old));
    assert_eq!(physics.collider_entity(old_collider), Some(old));
    assert_eq!(app.world.get::<SceneRecordId>(old).unwrap().0, 3);
    let pose = *app.world.get::<LocalTransform>(old).unwrap();
    assert!(app.world.despawn(old));
    let new = app.world.spawn((SceneRecordId(5), SceneLayer(3), pose, RigidBody2D::default(), solid)).id();
    app.tick_fixed_once();
    let physics = app.world.resource::<PhysicsWorld2D>();
    let body = physics.body_handle(new).unwrap();
    let collider = physics.collider_handles(new).next().unwrap();
    assert_eq!(body.into_raw_parts().0, old_body.into_raw_parts().0);
    assert_ne!(body.into_raw_parts().1, old_body.into_raw_parts().1);
    assert_eq!(collider.into_raw_parts().0, old_collider.into_raw_parts().0);
    assert_ne!(collider.into_raw_parts().1, old_collider.into_raw_parts().1);
    assert!(physics.rigid_body_set.get(old_body).is_none());
    assert!(!physics.collider_handle_is_live(old_collider));
    assert_eq!(physics.body_entity(old_body), None);
    assert_eq!(physics.collider_entity(old_collider), None);
    assert_eq!(physics.body_entity(body), Some(new));
    assert_eq!(physics.collider_entity(collider), Some(new));
    assert_eq!(app.world.get::<SceneRecordId>(new).unwrap().0, 5);
    assert_eq!(physics.body_area_force_contributions(old), 0);
    assert_eq!(physics.body_area_force_contributions(new), 0);
    assert_eq!(physics.body_velocity(new), Some(Vec2::ZERO));
    assert_eq!(physics.rigid_body_set[body].translation(), Vec2::new(pose.translation[0], pose.translation[1]));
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
