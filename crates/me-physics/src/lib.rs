//! MEngine v2 Layer-4 Physics crate (`me-physics`), wrapping Rapier 3D & 2D.

pub mod world2d;
pub mod world3d;

pub use world2d::{
    Collider2D, ColliderShape2D, PhysicsHandle2D, PhysicsWorld2D, RigidBody2D,
};
pub use world3d::{
    BodyKind, Collider3D, ColliderShape3D, PhysicsHandle3D, PhysicsRayHit3D, PhysicsWorld3D,
    RigidBody3D,
};

use me_app::{App, Plugin, Stage};
use me_ecs::IntoScheduleConfigs;

pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn name(&self) -> &'static str {
        "me.physics"
    }

    fn build(&self, app: &mut App) {
        app.insert_resource(PhysicsWorld3D::default())
            .insert_resource(PhysicsWorld2D::default())
            .register_type::<RigidBody3D>()
            .add_systems(
                Stage::FixedUpdate,
                (
                    world3d::sync_spawned_bodies_3d,
                    world3d::push_kinematic_transforms_3d,
                    world3d::step_physics_3d_system,
                    world2d::sync_spawned_bodies_2d,
                    world2d::step_physics_2d_system,
                )
                    .chain(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::Vec3;
    use me_ecs::{LocalTransform, WorldTransform};

    #[test]
    fn rapier_3d_box_falls_onto_floor_and_raycast_hits() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);

        // Static floor at y = -0.5 (top surface at y = 0.0)
        app.world.spawn((
            LocalTransform::from_translation(Vec3::new(0.0, -0.5, 0.0)),
            WorldTransform::IDENTITY,
            RigidBody3D {
                kind: BodyKind::Fixed,
                ..Default::default()
            },
            Collider3D {
                shape: ColliderShape3D::Cuboid {
                    half_extents: Vec3::new(20.0, 0.5, 20.0),
                },
                ..Default::default()
            },
        ));

        // Dynamic 1x1x1 box dropped from y = 4.0 (should rest near y = 0.5)
        let box_entity = app
            .world
            .spawn((
                LocalTransform::from_translation(Vec3::new(0.0, 4.0, 0.0)),
                WorldTransform::IDENTITY,
                RigidBody3D::default(),
                Collider3D::default(),
            ))
            .id();

        for _ in 0..120 {
            app.tick(1.0 / 60.0);
        }

        let pos = app.world.get::<LocalTransform>(box_entity).unwrap().translation;
        assert!(
            (pos[1] - 0.5).abs() < 0.15,
            "box should rest on floor near y=0.5, got y={}",
            pos[1]
        );

        let hit = app
            .world
            .resource::<PhysicsWorld3D>()
            .raycast(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y, 10.0)
            .expect("raycast should hit resting box");
        assert_eq!(hit.entity, Some(box_entity));
        assert!((hit.point.y - 1.0).abs() < 0.2);
    }

    #[test]
    fn rapier_2d_body_falls_under_gravity() {
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let e = app
            .world
            .spawn((
                LocalTransform::from_translation(Vec3::new(0.0, 10.0, 0.0)),
                WorldTransform::IDENTITY,
                RigidBody2D::default(),
                Collider2D {
                    shape: ColliderShape2D::Ball { radius: 0.5 },
                    ..Default::default()
                },
            ))
            .id();
        for _ in 0..30 {
            app.tick(1.0 / 60.0);
        }
        let y = app.world.get::<LocalTransform>(e).unwrap().translation[1];
        assert!(y < 9.0, "2D body should fall under gravity, got y={y}");
    }
}
