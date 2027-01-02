//! Wave 12 helpers on `PhysicsWorld3D` for vehicles, cloth, and soft bodies.

use super::*;
use crate::{ColliderPrimitive3D, ColliderPrimitiveShape3D};

impl PhysicsWorld3D {
    /// Current world-space pose of a registered rigid body.
    pub fn body_pose(&self, entity: Entity) -> Option<(Vec3, Quat)> {
        let body = self.rigid_body_set.get(self.body_handle(entity)?)?;
        let pose = body.position();
        Some((pose.translation, pose.rotation))
    }

    /// Total mass (in kg) of a registered rigid body.
    pub fn body_mass(&self, entity: Entity) -> Option<f32> {
        let body = self.rigid_body_set.get(self.body_handle(entity)?)?;
        let mass = body.mass();
        (mass.is_finite() && mass > 0.0).then_some(mass)
    }

    /// World-space linear velocity of a rigid body at `world_point`.
    pub fn body_velocity_at_point(&self, entity: Entity, world_point: Vec3) -> Option<Vec3> {
        if !world_point.is_finite() {
            return None;
        }
        let body = self.rigid_body_set.get(self.body_handle(entity)?)?;
        let vel = body.velocity_at_point(world_point);
        vel.is_finite().then_some(vel)
    }

    /// Apply a world-space impulse at `world_point` on a dynamic rigid body.
    pub fn apply_impulse_at_point(&mut self, entity: Entity, impulse: Vec3, world_point: Vec3) -> bool {
        if !impulse.is_finite() || !world_point.is_finite() || impulse == Vec3::ZERO {
            return false;
        }
        let Some(body) = self.body_handle(entity).and_then(|handle| self.rigid_body_set.get_mut(handle)) else {
            return false;
        };
        if !body.is_dynamic() {
            return false;
        }
        body.apply_impulse_at_point(impulse, world_point, true);
        true
    }

    /// Snapshot all active non-sensor ball, cuboid, and capsule colliders for XPBD projection.
    pub fn collider_primitives_snapshot(&self, exclude_entity: Option<Entity>) -> Vec<ColliderPrimitive3D> {
        let mut out = Vec::with_capacity(self.entity_to_collider.len());
        for (&entity, binding) in &self.entity_to_collider {
            if exclude_entity == Some(entity) {
                continue;
            }
            let Some(collider) = self.collider_set.get(binding.handle) else {
                continue;
            };
            if !collider.is_enabled() || collider.is_sensor() {
                continue;
            }
            let pose = *collider.position();
            let shape = collider.shape();
            let (position, primitive) = if let Some(ball) = shape.as_ball() {
                (pose.translation, ColliderPrimitiveShape3D::Ball { radius: ball.radius })
            } else if let Some(cuboid) = shape.as_cuboid() {
                (
                    pose.translation,
                    ColliderPrimitiveShape3D::Cuboid {
                        half_extents: cuboid.half_extents.to_array(),
                    },
                )
            } else if let Some(capsule) = shape.as_capsule() {
                let delta = capsule.segment.b - capsule.segment.a;
                let center = (capsule.segment.a + capsule.segment.b) * 0.5;
                let half_height = delta.length() * 0.5;
                let abs = delta.abs();
                let prim = if abs.x >= abs.y && abs.x >= abs.z {
                    ColliderPrimitiveShape3D::CapsuleX {
                        half_height,
                        radius: capsule.radius,
                    }
                } else if abs.y >= abs.z {
                    ColliderPrimitiveShape3D::CapsuleY {
                        half_height,
                        radius: capsule.radius,
                    }
                } else {
                    ColliderPrimitiveShape3D::CapsuleZ {
                        half_height,
                        radius: capsule.radius,
                    }
                };
                (pose.translation + pose.rotation * center, prim)
            } else {
                continue;
            };
            if !position.is_finite() || !pose.rotation.is_finite() {
                continue;
            }
            out.push(ColliderPrimitive3D {
                entity,
                position,
                rotation: pose.rotation,
                shape: primitive,
            });
        }
        out
    }

    pub(super) fn step_vehicles_3d(&mut self, world: &mut World, dt: f32) {
        if !crate::has_live_component::<crate::Vehicle3D>(world) {
            return;
        }
        if self.queries_dirty {
            self.refresh_queries();
        }
        crate::vehicle3d_solver::step_vehicles_3d(self, world, dt);
    }
}
