//! Pure-Rust 3D collider primitive snapshots shared by XPBD and runtime physics.

use me_base::{Quat, Vec3};
use me_ecs::Entity;

/// Simplified analytic primitive shape extracted from a physics collider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColliderPrimitiveShape3D {
    Ball { radius: f32 },
    Cuboid { half_extents: [f32; 3] },
    CapsuleX { half_height: f32, radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
    CapsuleZ { half_height: f32, radius: f32 },
}

/// World-space snapshot of a single solid collider primitive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColliderPrimitive3D {
    pub entity: Entity,
    pub position: Vec3,
    pub rotation: Quat,
    pub shape: ColliderPrimitiveShape3D,
}
