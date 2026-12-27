
use crate::{Collider3D, ColliderShape3D, MIN_COLLIDER_SIZE_3D};
use me_base::{Mat3, Mat4, Quat, Vec3};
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

/// Locate the ancestor where the effective scale first becomes unusable for this collider.
pub fn degenerate_scale_ancestor_3d(world: &World, entity: Entity) -> Option<Entity> {
    let mut frames = HashMap::new();
    let frame = hierarchy_transform(world, entity, &mut frames);
    if !frame.active || frame.valid_scale() { return None; }
    let mut node = entity;
    while let Some(parent) = world.get::<ParentEntity>(node) {
        if frames.get(&parent.0).is_none_or(|frame| frame.valid_scale()) { break; }
        node = parent.0;
    }
    (node != entity).then_some(node)
}

#[derive(Clone, Copy)]
pub(crate) struct TransformFrame3D {
    pub matrix: Mat4,
    pub rotation: Quat,
    pub signed_scale: Vec3,
    pub active: bool,
    pub depth: usize,
}

impl Default for TransformFrame3D {
    fn default() -> Self { Self { matrix: Mat4::IDENTITY, rotation: Quat::IDENTITY, signed_scale: Vec3::ONE, active: true, depth: 0 } }
}

impl TransformFrame3D {
    pub fn pose(self) -> Pose { Pose::from_parts(self.matrix.w_axis.truncate(), self.rotation) }

    pub fn valid_pose(self) -> bool { self.pose().translation.is_finite() && self.rotation.is_finite() }

    pub fn scale(self) -> Vec3 { self.signed_scale.abs() }

    pub fn valid_scale(self) -> bool {
        let scale = self.scale();
        scale.is_finite() && scale.min_element() >= MIN_COLLIDER_SIZE_3D
    }

    pub fn geometry(self, collider: Collider3D) -> Option<(ColliderShape3D, Vec3)> {
        if !self.valid_pose() || !self.valid_scale() { return None; }
        let scale = self.scale();
        let shape = collider.shape.scaled(scale)?;
        let offset = self.signed_scale * Vec3::from_array(collider.offset);
        self.with_offset(offset).translation.is_finite().then_some((shape, offset))
    }

    pub fn with_offset(self, offset: Vec3) -> Pose {
        let pose = self.pose();
        Pose::from_parts(pose * offset, pose.rotation)
    }
}

fn columns(matrix: Mat4) -> [Vec3; 3] { [matrix.x_axis.truncate(), matrix.y_axis.truncate(), matrix.z_axis.truncate()] }

fn orthogonal_frame(columns: [Vec3; 3], mut signs: Vec3) -> Option<(Quat, Vec3)> {
    let magnitudes = Vec3::from_array(columns.map(|column| column.abs().max_element()));
    if columns.iter().any(|column| !column.is_finite()) || magnitudes.min_element() == 0.0 { return None; }
    let unit = std::array::from_fn::<_, 3, _>(|i| columns[i] / magnitudes[i]);
    let lengths = Vec3::from_array(unit.map(Vec3::length));
    let [mut x, y, z] = std::array::from_fn(|i| unit[i] * (signs[i] / lengths[i]));
    let determinant = x.dot(y.cross(z));
    if determinant == 0.0 { return None; }
    if determinant < 0.0 { x = -x; signs.x = -signs.x; }
    let y = (y - x * x.dot(y)).try_normalize()?;
    let z = x.cross(y).try_normalize()?;
    Some((Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z)).normalize(), signs * magnitudes * lengths))
}

pub(crate) fn hierarchy_transform(world: &World, entity: Entity, cache: &mut HashMap<Entity, TransformFrame3D>) -> TransformFrame3D {
    hierarchy_transform_with_path(world, entity, cache, &mut Vec::new())
}

pub(crate) fn hierarchy_transform_with_path(world: &World, entity: Entity, cache: &mut HashMap<Entity, TransformFrame3D>, path: &mut Vec<Entity>) -> TransformFrame3D {
    debug_assert!(path.is_empty());
    let mut node = entity;
    let mut frame = loop {
        if let Some(&frame) = cache.get(&node) { break frame; }
        if world.get_entity(node).is_err() { break TransformFrame3D::default(); }
        if path.contains(&node) { break TransformFrame3D { active: false, ..Default::default() }; }
        path.push(node);
        let Some(parent) = world.get::<ParentEntity>(node) else { break TransformFrame3D::default(); };
        node = parent.0;
    };
    while let Some(node) = path.pop() {
        if let Some(local) = world.get::<LocalTransform>(node) {
            frame.matrix *= Mat4::from(local.to_affine());
            let signs = Vec3::from_array(local.scale.map(|scale| if scale < 0.0 { -1.0 } else { 1.0 }));
            if frame.signed_scale != Vec3::ZERO && let Some((rotation, scale)) = orthogonal_frame(columns(frame.matrix), signs) {
                frame.rotation = rotation;
                frame.signed_scale = scale;
            } else {
                frame.rotation = (frame.rotation * local.rotation_quat()).normalize();
                frame.signed_scale = Vec3::ZERO;
            }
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
    let inverse = parent.matrix.inverse();
    let position = inverse.transform_point3(pose.translation);
    // Invert the same orthogonalization under nonuniform or mirrored parents.
    let (rotation, _) = orthogonal_frame(Vec3::AXES.map(|axis| inverse.transform_vector3(pose.rotation * axis)), Vec3::ONE)?;
    if !position.is_finite() || !rotation.is_finite() { return None; }
    if (local.translation_vec() - position).length_squared() > POSE_EPSILON * POSE_EPSILON {
        local.translation = position.to_array();
    }
    if rotation_changed(local.rotation_quat(), rotation) {
        local.rotation = rotation.to_array();
    }
    Some(local)
}
