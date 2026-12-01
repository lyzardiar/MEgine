//! Authoring fields and second-pass stable body bindings for 3D joints.

use super::{EntityRecord, joints_2d::capture_binding};
use bevy_ecs::prelude::*;
use me_physics::{FixedJoint3D, HingeJoint3D, RigidBody3D, RuntimeBodyBinding, SerializedBodyBinding};
use std::collections::{HashMap, HashSet};

pub use me_physics::{SerializedFixedJoint3D, SerializedHingeJoint3D};

pub(super) fn capture_fixed(joint: FixedJoint3D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedFixedJoint3D {
    SerializedFixedJoint3D { connected_body: capture_binding(joint.connected_body, target_id), ..joint.into() }
}

pub(super) fn capture_hinge(joint: HingeJoint3D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedHingeJoint3D {
    SerializedHingeJoint3D { connected_body: capture_binding(joint.connected_body, target_id), ..joint.into() }
}

pub(super) fn has_joint(record: &EntityRecord) -> bool { record.fixed_joint_3d.is_some() || record.hinge_joint_3d.is_some() }

pub(super) fn normalize_bindings(records: &mut [EntityRecord]) {
    if !records.iter().any(has_joint) { return; }
    let ids: HashSet<_> = records.iter().map(|record| record.stable_id).collect();
    for record in records {
        for binding in [record.fixed_joint_3d.as_mut().map(|joint| &mut joint.connected_body),
            record.hinge_joint_3d.as_mut().map(|joint| &mut joint.connected_body)].into_iter().flatten() {
            if let SerializedBodyBinding::Entity(id) = *binding && !ids.contains(&id) {
                *binding = SerializedBodyBinding::Missing(id);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct JointComponents3D {
    pub(crate) fixed: Option<FixedJoint3D>,
    pub(crate) hinge: Option<HingeJoint3D>,
}

impl JointComponents3D {
    pub(crate) fn capture(world: &World, entity: Entity) -> Self {
        Self { fixed: world.get::<FixedJoint3D>(entity).copied(), hinge: world.get::<HingeJoint3D>(entity).copied() }
    }

    pub(super) fn resolve(record: &EntityRecord, binding: impl Fn(SerializedBodyBinding) -> RuntimeBodyBinding) -> Self {
        Self { fixed: record.fixed_joint_3d.map(|joint| joint.with_resolved_body(binding(joint.connected_body))),
            hinge: record.hinge_joint_3d.map(|joint| joint.with_resolved_body(binding(joint.connected_body))) }
    }

    pub(crate) fn resolve_live(&mut self, world: &mut World) {
        for binding in self.bindings_mut() { *binding = crate::joint_bindings::resolve_live_binding(world, *binding); }
    }

    pub(crate) fn rebind(&mut self, handles: &HashMap<u64, Entity>, ids: &HashMap<u64, Entity>) {
        for binding in self.bindings_mut() { crate::joint_bindings::rebind(binding, handles, ids); }
    }

    fn bindings_mut(&mut self) -> impl Iterator<Item = &mut RuntimeBodyBinding> {
        self.fixed.iter_mut().map(|joint| &mut joint.connected_body).chain(self.hinge.iter_mut().map(|joint| &mut joint.connected_body))
    }

    pub(crate) fn insert(self, owner: &mut EntityWorldMut<'_>) {
        if self.fixed.is_none() && self.hinge.is_none() { return; }
        let had_body = owner.contains::<RigidBody3D>();
        if let Some(joint) = self.fixed { owner.insert(joint); }
        if let Some(joint) = self.hinge { owner.insert(joint); }
        if !had_body { owner.remove::<RigidBody3D>(); }
    }
}
