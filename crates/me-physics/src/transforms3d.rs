
use crate::{Collider3D, ColliderShape3D, MIN_COLLIDER_SIZE_3D};
use me_base::{Mat4, Quat, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, World};
use rapier3d::prelude::Pose;
use std::collections::HashMap;

const POSE_EPSILON: f32 = 1e-7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectiveCollider3D {
    pub shape: ColliderShape3D,
    pub center: Vec3,
    pub rotation: Quat,
}

/// The live world geometry shared by simulation and editor outlines.
pub fn effective_collider_3d(world: &World, entity: Entity, collider: &Collider3D) -> Option<EffectiveCollider3D> {
    let frame = hierarchy_transform(world, entity, &mut HashMap::new());
    if !frame.active || !collider.enabled { return None; }
    let (shape, offset) = frame.geometry(collider.sanitized())?;
    let pose = frame.with_offset(offset);
    Some(EffectiveCollider3D { shape, center: pose.translation, rotation: pose.rotation })
}

#[derive(Clone, Copy)]
pub(crate) struct TransformFrame3D {
    pub matrix: Mat4,
    pub rotation: Quat,
    pub active: bool,
    pub depth: usize,
}

impl Default for TransformFrame3D {
    fn default() -> Self { Self { matrix: Mat4::IDENTITY, rotation: Quat::IDENTITY, active: true, depth: 0 } }
}

impl TransformFrame3D {
    pub fn pose(self) -> Pose { Pose::from_parts(self.matrix.w_axis.truncate(), self.rotation) }

    pub fn valid_pose(self) -> bool { self.pose().translation.is_finite() && self.rotation.is_finite() }

    pub fn scale(self) -> Vec3 {
        Vec3::new(self.matrix.x_axis.truncate().length(), self.matrix.y_axis.truncate().length(), self.matrix.z_axis.truncate().length())
    }

    pub fn valid_scale(self) -> bool {
        let scale = self.scale();
        scale.is_finite() && scale.min_element() >= MIN_COLLIDER_SIZE_3D
    }

    pub fn geometry(self, collider: Collider3D) -> Option<(ColliderShape3D, Vec3)> {
        if !self.valid_pose() || !self.valid_scale() { return None; }
        let scale = self.scale();
        let shape = collider.shape.scaled(scale)?;
        let axes = [self.matrix.x_axis.truncate(), self.matrix.y_axis.truncate(), self.matrix.z_axis.truncate()];
        let signed_scale = Vec3::from_array(std::array::from_fn(|i| scale[i].copysign(axes[i].dot(self.rotation * Vec3::AXES[i]))));
        let offset = signed_scale * Vec3::from_array(collider.offset);
        self.with_offset(offset).translation.is_finite().then_some((shape, offset))
    }

    pub fn with_offset(self, offset: Vec3) -> Pose {
        let pose = self.pose();
        Pose::from_parts(pose * offset, pose.rotation)
    }
}

pub(crate) fn hierarchy_transform(world: &World, entity: Entity, cache: &mut HashMap<Entity, TransformFrame3D>) -> TransformFrame3D {
    let mut path = Vec::new();
    let mut node = entity;
    let mut frame = loop {
        if let Some(&frame) = cache.get(&node) { break frame; }
        if world.get_entity(node).is_err() { break TransformFrame3D::default(); }
        if path.contains(&node) { break TransformFrame3D { active: false, ..Default::default() }; }
        path.push(node);
        let Some(parent) = world.get::<ParentEntity>(node) else { break TransformFrame3D::default(); };
        node = parent.0;
    };
    for node in path.into_iter().rev() {
        if let Some(local) = world.get::<LocalTransform>(node) {
            frame.matrix *= Mat4::from(local.to_affine());
            frame.rotation = (frame.rotation * local.rotation_quat()).normalize();
        }
        frame.active &= world.get::<SceneActive>(node).is_none_or(|active| active.0);
        frame.depth += 1;
        cache.insert(node, frame);
    }
    frame
}

pub(crate) fn pose_changed(a: Pose, b: Pose) -> bool {
    (a.translation - b.translation).length_squared() > POSE_EPSILON * POSE_EPSILON || rotation_changed(a.rotation, b.rotation)
}

fn rotation_changed(a: Quat, b: Quat) -> bool {
    let sign = if a.dot(b) < 0.0 { -1.0 } else { 1.0 };
    (a - b * sign).length_squared() > POSE_EPSILON * POSE_EPSILON * 0.25
}

pub(crate) fn local_from_pose(mut local: LocalTransform, pose: Pose, frame: TransformFrame3D, parent: TransformFrame3D) -> Option<LocalTransform> {
    if !pose_changed(frame.pose(), pose) { return None; }
    let position = parent.matrix.inverse().transform_point3(pose.translation);
    let rotation = (parent.rotation.conjugate() * pose.rotation).normalize();
    if !position.is_finite() || !rotation.is_finite() { return None; }
    if (local.translation_vec() - position).length_squared() > POSE_EPSILON * POSE_EPSILON {
        local.translation = position.to_array();
    }
    if rotation_changed(local.rotation_quat(), rotation) {
        local.rotation = rotation.to_array();
    }
    Some(local)
}
