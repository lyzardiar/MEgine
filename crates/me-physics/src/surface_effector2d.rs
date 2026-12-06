use crate::components2d::{MIN_COLLIDER_SIZE_2D, finite_or};
use me_base::Vec2;
use me_ecs::{Component, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Contact-driven conveyor settings for a solid static 2D collider.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SurfaceEffector2D {
    pub enabled: bool,
    /// Signed world units per second along the transformed local +X axis.
    pub speed: f32,
    /// Layer membership bits of dynamic colliders eligible for conveyance.
    pub affect_layers: u32,
}

impl Default for SurfaceEffector2D {
    fn default() -> Self { Self { enabled: true, speed: 0.0, affect_layers: u32::MAX } }
}

impl SurfaceEffector2D {
    pub fn normalized(self) -> Self { Self { speed: finite_or(self.speed, 0.0).clamp(-1000.0, 1000.0), ..self } }
}

/// Unit direction of the platform's transformed local +X in the simulation plane.
pub fn effective_surface_effector_direction_2d(world: &WorldTransform) -> Option<Vec2> {
    let matrix = world.to_mat4();
    if !matrix.is_finite() { return None; }
    let x = matrix.x_axis.truncate().truncate();
    let y = matrix.y_axis.truncate().truncate();
    let scale = Vec2::new(x.length(), y.length());
    if !scale.is_finite() || scale.min_element() < MIN_COLLIDER_SIZE_2D { return None; }
    let direction = x / scale.x;
    (direction.perp_dot(y / scale.y).abs() > f32::EPSILON).then_some(direction)
}
