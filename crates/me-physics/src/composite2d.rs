use crate::RuntimeBodyBinding;
use me_ecs::{Component, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// Author configuration for a standalone static union. The entity's layer supplies membership.
#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct CompositeCollider2D {
    pub enabled: bool,
    pub friction: f32,
    pub restitution: f32,
    pub collision_mask: u32,
}

impl Default for CompositeCollider2D {
    fn default() -> Self { Self { enabled: true, friction: 0.5, restitution: 0.1, collision_mask: u32::MAX } }
}

/// An explicit reference to a composite group in the same scene.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompositeMember2D {
    pub group: RuntimeBodyBinding,
}
