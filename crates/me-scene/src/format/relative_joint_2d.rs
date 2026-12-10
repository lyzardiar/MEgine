//! Archive relative joint authoring settings and resolve stable IDs after allocation.

use super::EntityRecord;
use bevy_ecs::prelude::*;
use me_physics::{RelativeBodyBinding2D, RelativeJoint2D};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub(crate) const BINDING_FIELD: &str = "relative_joint_2d.connected_body";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelativeJointNumericField {
    LinearOffset,
    AngularOffset,
    MaxForce,
    MaxTorque,
    CorrectionFactor,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum SerializedRelativeBodyBinding2D {
    #[default]
    World,
    Entity(u64),
    Missing(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct SerializedRelativeJoint2D {
    pub enabled: bool,
    pub connected_body: SerializedRelativeBodyBinding2D,
    pub auto_configure_offset: bool,
    pub linear_offset: [f32; 2],
    pub angular_offset_deg: f32,
    pub max_force: f32,
    pub max_torque: f32,
    pub correction_factor: f32,
    pub collide_connected: bool,
}

impl Default for SerializedRelativeJoint2D {
    fn default() -> Self { Self::from_joint(RelativeJoint2D::default(), SerializedRelativeBodyBinding2D::World) }
}

impl SerializedRelativeJoint2D {
    fn from_joint(joint: RelativeJoint2D, connected_body: SerializedRelativeBodyBinding2D) -> Self {
        Self { enabled: joint.enabled, connected_body, auto_configure_offset: joint.auto_configure_offset,
            linear_offset: joint.linear_offset, angular_offset_deg: joint.angular_offset_deg, max_force: joint.max_force,
            max_torque: joint.max_torque, correction_factor: joint.correction_factor, collide_connected: joint.collide_connected }
    }

    fn to_joint(self, connected_body: RelativeBodyBinding2D) -> RelativeJoint2D {
        RelativeJoint2D { enabled: self.enabled, connected_body, auto_configure_offset: self.auto_configure_offset,
            linear_offset: self.linear_offset, angular_offset_deg: self.angular_offset_deg, max_force: self.max_force,
            max_torque: self.max_torque, correction_factor: self.correction_factor, collide_connected: self.collide_connected }
    }

    pub(super) fn capture(joint: RelativeJoint2D, target_id: impl Fn(Entity) -> Option<u64>) -> Self {
        let binding = match joint.connected_body {
            RelativeBodyBinding2D::World => SerializedRelativeBodyBinding2D::World,
            RelativeBodyBinding2D::Missing(id) => SerializedRelativeBodyBinding2D::Missing(id),
            RelativeBodyBinding2D::Entity { entity, stable_id } => target_id(entity)
                .map_or(SerializedRelativeBodyBinding2D::Missing(stable_id), SerializedRelativeBodyBinding2D::Entity),
        };
        Self::from_joint(joint.normalized(), binding)
    }

    pub(super) fn resolve(self, target: impl FnOnce(u64) -> RelativeBodyBinding2D) -> RelativeJoint2D {
        let binding = match self.connected_body {
            SerializedRelativeBodyBinding2D::World => RelativeBodyBinding2D::World,
            SerializedRelativeBodyBinding2D::Missing(id) => RelativeBodyBinding2D::Missing(id),
            SerializedRelativeBodyBinding2D::Entity(id) => target(id),
        };
        self.to_joint(binding).normalized()
    }

    pub(crate) fn normalized(self) -> Self {
        Self::from_joint(self.to_joint(RelativeBodyBinding2D::World).normalized(), self.connected_body)
    }

    fn numeric_bits(self) -> [u32; 6] {
        [self.linear_offset[0], self.linear_offset[1], self.angular_offset_deg, self.max_force, self.max_torque, self.correction_factor].map(f32::to_bits)
    }
}

pub(super) fn needs_record_normalization(records: &[EntityRecord]) -> bool {
    let joints = || records.iter().filter_map(|record| record.relative_joint_2d);
    if joints().any(|joint| joint.numeric_bits() != joint.normalized().numeric_bits()) { return true; }
    use SerializedRelativeBodyBinding2D::Entity;
    let mut targets = joints().filter_map(|joint| match joint.connected_body {
        Entity(id) => Some(id),
        _ => None,
    }).peekable();
    if targets.peek().is_none() { return false; }
    let ids: HashSet<_> = records.iter().map(|record| record.stable_id).collect();
    targets.any(|id| !ids.contains(&id))
}

pub(super) fn normalize_records(records: &mut [EntityRecord]) -> HashMap<u64, Vec<RelativeJointNumericField>> {
    use RelativeJointNumericField::*;
    const FIELDS: [RelativeJointNumericField; 6] = [LinearOffset, LinearOffset, AngularOffset, MaxForce, MaxTorque, CorrectionFactor];
    let mut adjustments = HashMap::new();
    if !records.iter().any(|record| record.relative_joint_2d.is_some()) { return adjustments; }
    let ids: HashSet<_> = records.iter().map(|record| record.stable_id).collect();
    for record in records {
        let Some(joint) = &mut record.relative_joint_2d else { continue; };
        let normalized = joint.normalized();
        let before = joint.numeric_bits();
        let after = normalized.numeric_bits();
        if before != after {
            let mut fields: Vec<_> = FIELDS.into_iter().zip(before.into_iter().zip(after))
                .filter_map(|(field, (before, after))| (before != after).then_some(field)).collect();
            fields.dedup();
            adjustments.insert(record.snapshot_record_id.unwrap_or(record.stable_id), fields);
            tracing::warn!(entity_id = record.stable_id, "normalized invalid Relative Joint 2D archive values");
        }
        *joint = normalized;
        if let SerializedRelativeBodyBinding2D::Entity(id) = joint.connected_body && !ids.contains(&id) {
            joint.connected_body = SerializedRelativeBodyBinding2D::Missing(id);
        }
    }
    adjustments
}
