//! Archive authoring values and resolve joint references only after allocation.

use super::EntityRecord;
use bevy_ecs::prelude::*;
use me_physics::{FixedJoint2D, HingeJoint2D, JointAngleLimits2D, JointMotor2D, RelativeJoint2D, RigidBody2D, RuntimeBodyBinding, SerializedBodyBinding};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedFixedJoint2D {
    pub enabled: bool,
    pub connected_body: SerializedBodyBinding,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    pub reference_angle_deg: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedHingeJoint2D {
    pub enabled: bool,
    pub connected_body: SerializedBodyBinding,
    pub collide_connected: bool,
    pub auto_configure_connected_anchor: bool,
    pub local_anchor_a: [f32; 2],
    pub local_anchor_b: [f32; 2],
    pub reference_angle_deg: f32,
    pub use_limits: bool,
    pub limits: JointAngleLimits2D,
    pub use_motor: bool,
    pub motor: JointMotor2D,
}

impl Default for SerializedFixedJoint2D {
    fn default() -> Self { Self::capture(FixedJoint2D::default(), |_| None) }
}

impl Default for SerializedHingeJoint2D {
    fn default() -> Self { Self::capture(HingeJoint2D::default(), |_| None) }
}

pub(super) fn capture_binding(binding: RuntimeBodyBinding, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedBodyBinding {
    match binding {
        RuntimeBodyBinding::Unassigned => SerializedBodyBinding::Unassigned,
        RuntimeBodyBinding::Missing(id) => SerializedBodyBinding::Missing(id),
        RuntimeBodyBinding::Entity { entity, stable_id } => target_id(entity).map_or(SerializedBodyBinding::Missing(stable_id), SerializedBodyBinding::Entity),
    }
}

impl SerializedFixedJoint2D {
    pub(super) fn capture(joint: FixedJoint2D, target_id: impl Fn(Entity) -> Option<u64>) -> Self {
        Self { enabled: joint.enabled, connected_body: capture_binding(joint.connected_body, target_id),
            collide_connected: joint.collide_connected, auto_configure_connected_anchor: joint.auto_configure_connected_anchor,
            local_anchor_a: joint.local_anchor_a, local_anchor_b: joint.local_anchor_b, reference_angle_deg: joint.reference_angle_deg }
    }

    fn resolve(&self, resolve_binding: &impl Fn(SerializedBodyBinding) -> RuntimeBodyBinding) -> FixedJoint2D {
        FixedJoint2D { enabled: self.enabled, connected_body: resolve_binding(self.connected_body),
            collide_connected: self.collide_connected, auto_configure_connected_anchor: self.auto_configure_connected_anchor,
            local_anchor_a: self.local_anchor_a, local_anchor_b: self.local_anchor_b, reference_angle_deg: self.reference_angle_deg }
    }
}

impl SerializedHingeJoint2D {
    pub(super) fn capture(joint: HingeJoint2D, target_id: impl Fn(Entity) -> Option<u64>) -> Self {
        Self { enabled: joint.enabled, connected_body: capture_binding(joint.connected_body, target_id),
            collide_connected: joint.collide_connected, auto_configure_connected_anchor: joint.auto_configure_connected_anchor,
            local_anchor_a: joint.local_anchor_a, local_anchor_b: joint.local_anchor_b, reference_angle_deg: joint.reference_angle_deg,
            use_limits: joint.use_limits, limits: joint.limits, use_motor: joint.use_motor, motor: joint.motor }
    }

    fn resolve(&self, resolve_binding: &impl Fn(SerializedBodyBinding) -> RuntimeBodyBinding) -> HingeJoint2D {
        HingeJoint2D { enabled: self.enabled, connected_body: resolve_binding(self.connected_body),
            collide_connected: self.collide_connected, auto_configure_connected_anchor: self.auto_configure_connected_anchor,
            local_anchor_a: self.local_anchor_a, local_anchor_b: self.local_anchor_b, reference_angle_deg: self.reference_angle_deg,
            use_limits: self.use_limits, limits: self.limits, use_motor: self.use_motor, motor: self.motor }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct JointComponents {
    pub(crate) fixed: Option<FixedJoint2D>,
    pub(crate) hinge: Option<HingeJoint2D>,
    pub(crate) relative: Option<RelativeJoint2D>,
    pub(crate) wheel: Option<me_physics::WheelJoint2D>,
}

impl JointComponents {
    pub(crate) fn capture(world: &World, entity: Entity) -> Self {
        Self { fixed: world.get::<FixedJoint2D>(entity).copied(), hinge: world.get::<HingeJoint2D>(entity).copied(),
            relative: world.get::<RelativeJoint2D>(entity).copied(), wheel: world.get::<me_physics::WheelJoint2D>(entity).copied() }
    }

    pub(super) fn resolve(record: &EntityRecord, resolve_binding: impl Fn(SerializedBodyBinding) -> RuntimeBodyBinding) -> Self {
        Self { fixed: record.fixed_joint_2d.as_ref().map(|joint| joint.resolve(&resolve_binding)),
            hinge: record.hinge_joint_2d.as_ref().map(|joint| joint.resolve(&resolve_binding)),
            relative: record.relative_joint_2d.map(|joint| joint.resolve(|id| {
                crate::joint_bindings::relative_from_body(resolve_binding(SerializedBodyBinding::Entity(id)))
            })), wheel: record.wheel_joint_2d.map(|joint| joint.resolve(&resolve_binding)) }
    }

    pub(crate) fn resolve_live(&mut self, world: &mut World) {
        if let Some(joint) = &mut self.wheel { joint.connected_body = crate::joint_bindings::resolve_live_binding(world, joint.connected_body); }
        if let Some(joint) = &mut self.fixed { joint.connected_body = crate::joint_bindings::resolve_live_binding(world, joint.connected_body); }
        if let Some(joint) = &mut self.hinge { joint.connected_body = crate::joint_bindings::resolve_live_binding(world, joint.connected_body); }
        if let Some(joint) = &mut self.relative {
            use crate::joint_bindings::{relative_as_body, relative_from_body, resolve_live_binding};
            joint.connected_body = relative_from_body(resolve_live_binding(world, relative_as_body(joint.connected_body)));
        }
    }

    pub(crate) fn insert(self, owner: &mut EntityWorldMut<'_>) {
        if let Some(joint) = self.wheel { owner.insert(joint); }
        if let Some(joint) = self.relative { owner.insert(joint); }
        if self.fixed.is_none() && self.hinge.is_none() { return; }
        let had_body = owner.contains::<RigidBody2D>();
        if let Some(joint) = self.fixed { owner.insert(joint); }
        if let Some(joint) = self.hinge { owner.insert(joint); }
        // Required components are added on insertion. An authored missing host body must stay missing.
        if !had_body { owner.remove::<RigidBody2D>(); }
    }
}
