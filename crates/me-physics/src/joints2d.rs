//! Authoring components and stable entity references for 2D joints.

use crate::RigidBody2D;
use me_ecs::{Component, Entity, LocalTransform, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum SerializedBodyBinding {
    #[default]
    Unassigned,
    Entity(u64),
    Missing(u64),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(from = "SerializedBodyBinding", into = "SerializedBodyBinding")]
pub enum RuntimeBodyBinding {
    #[default]
    Unassigned,
    Entity { entity: Entity, stable_id: u64 },
    Missing(u64),
}

impl From<RuntimeBodyBinding> for SerializedBodyBinding {
    fn from(binding: RuntimeBodyBinding) -> Self {
        match binding {
            RuntimeBodyBinding::Unassigned => Self::Unassigned,
            RuntimeBodyBinding::Entity { stable_id, .. } => Self::Entity(stable_id),
            RuntimeBodyBinding::Missing(stable_id) => Self::Missing(stable_id),
        }
    }
}

impl From<SerializedBodyBinding> for RuntimeBodyBinding {
    /// A scene loader resolves stable IDs to live entities after all entities have been spawned.
    fn from(binding: SerializedBodyBinding) -> Self {
        match binding {
            SerializedBodyBinding::Unassigned => Self::Unassigned,
            SerializedBodyBinding::Entity(id) | SerializedBodyBinding::Missing(id) => Self::Missing(id),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum JointKind2D {
    Fixed,
    Hinge,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[require(RigidBody2D, LocalTransform, WorldTransform)]
#[serde(default)]
pub struct FixedJoint2D {
    pub enabled: bool,
    pub connected_body: RuntimeBodyBinding,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    /// The target world rotation of A relative to B, in counterclockwise degrees.
    pub reference_angle_deg: f32,
}

impl Default for FixedJoint2D {
    fn default() -> Self {
        Self {
            enabled: true,
            connected_body: RuntimeBodyBinding::Unassigned,
            collide_connected: false,
            auto_configure_connected_anchor: true,
            local_anchor_a: [0.0; 2],
            local_anchor_b: [0.0; 2],
            reference_angle_deg: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct JointAngleLimits2D {
    pub min_angle_deg: f32,
    pub max_angle_deg: f32,
}

impl Default for JointAngleLimits2D {
    fn default() -> Self { Self { min_angle_deg: -45.0, max_angle_deg: 45.0 } }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct JointMotor2D {
    /// Target angular speed of A relative to B, in counterclockwise degrees per second.
    pub target_speed_deg: f32,
    pub max_torque: f32,
}

impl Default for JointMotor2D {
    fn default() -> Self { Self { target_speed_deg: 0.0, max_torque: 1000.0 } }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[require(RigidBody2D, LocalTransform, WorldTransform)]
#[serde(default)]
pub struct HingeJoint2D {
    pub enabled: bool,
    pub connected_body: RuntimeBodyBinding,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    /// Zero-angle offset of A relative to B, in counterclockwise degrees.
    pub reference_angle_deg: f32,
    pub use_limits: bool,
    pub limits: JointAngleLimits2D,
    pub use_motor: bool,
    pub motor: JointMotor2D,
}

impl Default for HingeJoint2D {
    fn default() -> Self {
        let fixed = FixedJoint2D::default();
        Self {
            enabled: fixed.enabled,
            connected_body: fixed.connected_body,
            collide_connected: fixed.collide_connected,
            auto_configure_connected_anchor: fixed.auto_configure_connected_anchor,
            local_anchor_a: fixed.local_anchor_a,
            local_anchor_b: fixed.local_anchor_b,
            reference_angle_deg: fixed.reference_angle_deg,
            use_limits: false,
            limits: JointAngleLimits2D::default(),
            use_motor: false,
            motor: JointMotor2D::default(),
        }
    }
}
