//! Extended authoring components for 2D Distance, Spring, and Prismatic joints.

use crate::RigidBody2D;
use crate::joint_binding::{JointSpringModel, RuntimeBodyBinding};
use me_ecs::{Component, LocalTransform, WorldTransform, bevy_ecs};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct JointLinearLimits2D {
    pub min_distance: f32,
    pub max_distance: f32,
}

impl Default for JointLinearLimits2D {
    fn default() -> Self {
        Self {
            min_distance: -1.0,
            max_distance: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct JointLinearMotor2D {
    /// Target linear speed of A relative to B along the slide axis, in world units per second.
    pub target_speed: f32,
    pub max_force: f32,
}

impl Default for JointLinearMotor2D {
    fn default() -> Self {
        Self {
            target_speed: 0.0,
            max_force: 1000.0,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[require(RigidBody2D, LocalTransform, WorldTransform)]
#[serde(default)]
pub struct DistanceJoint2D {
    pub enabled: bool,
    pub connected_body: RuntimeBodyBinding,
    pub collide_connected: bool,
    /// Defaults to `false` so anchors stay at each body's origin and auto-distance captures separation.
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    pub auto_configure_distance: bool,
    pub distance: f32,
    /// When `true`, acts as a rope that prevents stretching beyond `distance` while allowing slack.
    pub max_distance_only: bool,
}

impl Default for DistanceJoint2D {
    fn default() -> Self {
        Self {
            enabled: true,
            connected_body: RuntimeBodyBinding::Unassigned,
            collide_connected: false,
            auto_configure_connected_anchor: false,
            local_anchor_a: [0.0; 2],
            local_anchor_b: [0.0; 2],
            auto_configure_distance: true,
            distance: 1.0,
            max_distance_only: false,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[require(RigidBody2D, LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SpringJoint2D {
    pub enabled: bool,
    pub connected_body: RuntimeBodyBinding,
    pub collide_connected: bool,
    /// Defaults to `false` so anchors stay at each body's origin and auto-distance captures rest length.
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    pub auto_configure_distance: bool,
    pub rest_length: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub spring_model: JointSpringModel,
}

impl Default for SpringJoint2D {
    fn default() -> Self {
        Self {
            enabled: true,
            connected_body: RuntimeBodyBinding::Unassigned,
            collide_connected: false,
            auto_configure_connected_anchor: false,
            local_anchor_a: [0.0; 2],
            local_anchor_b: [0.0; 2],
            auto_configure_distance: true,
            rest_length: 1.0,
            stiffness: 100.0,
            damping: 10.0,
            spring_model: JointSpringModel::ForceBased,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[require(RigidBody2D, LocalTransform, WorldTransform)]
#[serde(default)]
pub struct PrismaticJoint2D {
    pub enabled: bool,
    pub connected_body: RuntimeBodyBinding,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    /// Slide axis in host body A's local space.
    pub local_axis: [f32; 2],
    /// Target rotation of A relative to B, in counterclockwise degrees.
    pub reference_angle_deg: f32,
    pub use_limits: bool,
    pub limits: JointLinearLimits2D,
    pub use_motor: bool,
    pub motor: JointLinearMotor2D,
}

impl Default for PrismaticJoint2D {
    fn default() -> Self {
        Self {
            enabled: true,
            connected_body: RuntimeBodyBinding::Unassigned,
            collide_connected: false,
            auto_configure_connected_anchor: true,
            local_anchor_a: [0.0; 2],
            local_anchor_b: [0.0; 2],
            local_axis: [1.0, 0.0],
            reference_angle_deg: 0.0,
            use_limits: false,
            limits: JointLinearLimits2D::default(),
            use_motor: false,
            motor: JointLinearMotor2D::default(),
        }
    }
}
