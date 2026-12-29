use me_base::Vec3;
use me_ecs::{Component, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Collision-aware translation for an enabled kinematic-position body with a solid convex collider.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct CharacterController3D {
    pub enabled: bool,
    pub up: [f32; 3],
    pub skin_width: f32,
    pub slide: bool,
    pub slope_limit_degrees: f32,
    /// Maximum height of an automatic step in world units. Zero disables automatic stepping.
    pub step_height: f32,
    pub step_min_width: f32,
    /// Ground snap distance in world units. Zero disables ground snap.
    pub snap_to_ground: f32,
}

impl Default for CharacterController3D {
    fn default() -> Self {
        Self {
            enabled: true,
            up: Vec3::Y.to_array(),
            skin_width: 0.01,
            slide: true,
            slope_limit_degrees: 45.0,
            step_height: 0.0,
            step_min_width: 0.1,
            snap_to_ground: 0.15,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterMovement3D {
    /// Translation applied by the controller during the last fixed step.
    pub translation: Vec3,
    pub grounded: bool,
    pub sliding_down_slope: bool,
}
