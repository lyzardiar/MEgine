//! Authoring fields and second-pass stable body bindings for 3D joints.

use super::{EntityRecord, joints_2d::capture_binding};
use bevy_ecs::prelude::*;
use me_physics::{
    ConfigurableJoint3D, DistanceJoint3D, FixedJoint3D, HingeJoint3D, PrismaticJoint3D, RigidBody3D,
    RuntimeBodyBinding, SerializedBodyBinding, SpringJoint3D,
};
use std::collections::{HashMap, HashSet};

pub use me_physics::{
    SerializedConfigurableJoint3D, SerializedDistanceJoint3D, SerializedFixedJoint3D,
    SerializedHingeJoint3D, SerializedPrismaticJoint3D, SerializedSpringJoint3D,
};

pub(super) fn capture_fixed(joint: FixedJoint3D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedFixedJoint3D {
    SerializedFixedJoint3D { connected_body: capture_binding(joint.connected_body, target_id), ..joint.into() }
}

pub(super) fn capture_hinge(joint: HingeJoint3D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedHingeJoint3D {
    SerializedHingeJoint3D { connected_body: capture_binding(joint.connected_body, target_id), ..joint.into() }
}

pub(super) fn capture_distance(joint: DistanceJoint3D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedDistanceJoint3D {
    SerializedDistanceJoint3D { connected_body: capture_binding(joint.connected_body, target_id), ..joint.into() }
}

pub(super) fn capture_spring(joint: SpringJoint3D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedSpringJoint3D {
    SerializedSpringJoint3D { connected_body: capture_binding(joint.connected_body, target_id), ..joint.into() }
}

pub(super) fn capture_prismatic(joint: PrismaticJoint3D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedPrismaticJoint3D {
    SerializedPrismaticJoint3D { connected_body: capture_binding(joint.connected_body, target_id), ..joint.into() }
}

pub(super) fn capture_configurable(joint: ConfigurableJoint3D, target_id: impl Fn(Entity) -> Option<u64>) -> SerializedConfigurableJoint3D {
    SerializedConfigurableJoint3D { connected_body: capture_binding(joint.connected_body, target_id), ..joint.into() }
}

pub(super) fn has_joint(record: &EntityRecord) -> bool {
    record.fixed_joint_3d.is_some()
        || record.hinge_joint_3d.is_some()
        || record.distance_joint_3d.is_some()
        || record.spring_joint_3d.is_some()
        || record.prismatic_joint_3d.is_some()
        || record.configurable_joint_3d.is_some()
}

pub(super) fn normalize_bindings(records: &mut [EntityRecord]) {
    if !records.iter().any(has_joint) { return; }
    let ids: HashSet<_> = records.iter().map(|record| record.stable_id).collect();
    for record in records {
        for binding in [
            record.fixed_joint_3d.as_mut().map(|joint| &mut joint.connected_body),
            record.hinge_joint_3d.as_mut().map(|joint| &mut joint.connected_body),
            record.distance_joint_3d.as_mut().map(|joint| &mut joint.connected_body),
            record.spring_joint_3d.as_mut().map(|joint| &mut joint.connected_body),
            record.prismatic_joint_3d.as_mut().map(|joint| &mut joint.connected_body),
            record.configurable_joint_3d.as_mut().map(|joint| &mut joint.connected_body),
        ].into_iter().flatten() {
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
    pub(crate) distance: Option<DistanceJoint3D>,
    pub(crate) spring: Option<SpringJoint3D>,
    pub(crate) prismatic: Option<PrismaticJoint3D>,
    pub(crate) configurable: Option<ConfigurableJoint3D>,
}

impl JointComponents3D {
    pub(crate) fn capture(world: &World, entity: Entity) -> Self {
        Self {
            fixed: world.get::<FixedJoint3D>(entity).copied(),
            hinge: world.get::<HingeJoint3D>(entity).copied(),
            distance: world.get::<DistanceJoint3D>(entity).copied(),
            spring: world.get::<SpringJoint3D>(entity).copied(),
            prismatic: world.get::<PrismaticJoint3D>(entity).copied(),
            configurable: world.get::<ConfigurableJoint3D>(entity).copied(),
        }
    }

    pub(super) fn resolve(record: &EntityRecord, binding: impl Fn(SerializedBodyBinding) -> RuntimeBodyBinding) -> Self {
        Self {
            fixed: record.fixed_joint_3d.map(|joint| joint.with_resolved_body(binding(joint.connected_body))),
            hinge: record.hinge_joint_3d.map(|joint| joint.with_resolved_body(binding(joint.connected_body))),
            distance: record.distance_joint_3d.map(|joint| joint.with_resolved_body(binding(joint.connected_body))),
            spring: record.spring_joint_3d.map(|joint| joint.with_resolved_body(binding(joint.connected_body))),
            prismatic: record.prismatic_joint_3d.map(|joint| joint.with_resolved_body(binding(joint.connected_body))),
            configurable: record.configurable_joint_3d.map(|joint| joint.with_resolved_body(binding(joint.connected_body))),
        }
    }

    pub(crate) fn resolve_live(&mut self, world: &mut World) {
        for binding in self.bindings_mut() { *binding = crate::joint_bindings::resolve_live_binding(world, *binding); }
    }

    pub(crate) fn rebind(&mut self, handles: &HashMap<u64, Entity>, ids: &HashMap<u64, Entity>) {
        for binding in self.bindings_mut() { crate::joint_bindings::rebind(binding, handles, ids); }
    }

    fn bindings_mut(&mut self) -> impl Iterator<Item = &mut RuntimeBodyBinding> {
        self.fixed.iter_mut().map(|joint| &mut joint.connected_body)
            .chain(self.hinge.iter_mut().map(|joint| &mut joint.connected_body))
            .chain(self.distance.iter_mut().map(|joint| &mut joint.connected_body))
            .chain(self.spring.iter_mut().map(|joint| &mut joint.connected_body))
            .chain(self.prismatic.iter_mut().map(|joint| &mut joint.connected_body))
            .chain(self.configurable.iter_mut().map(|joint| &mut joint.connected_body))
    }

    pub(crate) fn insert(self, owner: &mut EntityWorldMut<'_>) {
        if self.fixed.is_none()
            && self.hinge.is_none()
            && self.distance.is_none()
            && self.spring.is_none()
            && self.prismatic.is_none()
            && self.configurable.is_none()
        {
            return;
        }
        let had_body = owner.contains::<RigidBody3D>();
        if let Some(joint) = self.fixed { owner.insert(joint); }
        if let Some(joint) = self.hinge { owner.insert(joint); }
        if let Some(joint) = self.distance { owner.insert(joint); }
        if let Some(joint) = self.spring { owner.insert(joint); }
        if let Some(joint) = self.prismatic { owner.insert(joint); }
        if let Some(joint) = self.configurable { owner.insert(joint); }
        if !had_body { owner.remove::<RigidBody3D>(); }
    }
}
