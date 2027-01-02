use crate::{Collider2D, ColliderShape2D, MIN_COLLIDER_SIZE_2D, components2d::finite_or};
use me_base::{Mat4, Quat, Vec2, Vec3};
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, World, WorldTransform};
use rapier2d::prelude::{Pose, Vector};
use std::collections::HashMap;

const POSE_EPSILON: f32 = 1e-7;

#[derive(Clone, Debug, PartialEq)]
pub struct EffectiveCollider2D {
    pub shape: ColliderShape2D,
    pub center: Vec2,
    pub angle: f32,
}

/// Computes the same world geometry used by simulation, queries, and editor gizmos.
pub fn effective_collider_2d(collider: &Collider2D, local: &LocalTransform, world: &WorldTransform) -> Option<EffectiveCollider2D> {
    let matrix = world.to_mat4();
    let frame = TransformFrame::new(matrix, local);
    let (shape, offset) = frame.geometry(collider, matrix)?;
    let pose = frame.with_offset(offset);
    Some(EffectiveCollider2D { shape, center: pose.translation, angle: pose.rotation.angle() })
}

#[derive(Clone, Copy)]
pub(crate) struct TransformFrame {
    pub pose: Pose,
    pub world_z: f32,
    pub scale: Vec2,
    pub signed_scale: Vec2,
}

impl TransformFrame {
    pub fn new(matrix: Mat4, _local: &LocalTransform) -> Self {
        let x = Vec2::new(matrix.x_axis.x, matrix.x_axis.y);
        let y = Vec2::new(matrix.y_axis.x, matrix.y_axis.y);
        let scale = Vec2::new(x.length(), y.length());
        // The pose follows the world X axis. The XY determinant captures any
        // remaining reflection, including mirrored ancestors.
        let det = x.as_dvec2().perp_dot(y.as_dvec2());
        let signed_scale = Vec2::new(scale.x, if det < 0.0 { -scale.y } else { scale.y });
        Self {
            pose: Pose::new(Vector::new(matrix.w_axis.x, matrix.w_axis.y), x.y.atan2(x.x)),
            world_z: matrix.w_axis.z,
            scale,
            signed_scale,
        }
    }

    pub fn valid_scale(self) -> bool {
        self.scale.is_finite() && self.scale.min_element() >= MIN_COLLIDER_SIZE_2D
    }

    pub fn valid_pose(self) -> bool {
        self.pose.translation.is_finite() && self.pose.rotation.angle().is_finite()
    }

    pub fn scaled_offset(self, offset: [f32; 2]) -> Vec2 {
        self.signed_scale * Vec2::from_array(offset.map(|v| finite_or(v, 0.0)))
    }

    pub fn geometry(self, collider: &Collider2D, matrix: Mat4) -> Option<(ColliderShape2D, Vec2)> {
        if !collider.enabled || !self.valid_scale() || !self.valid_pose() {
            return None;
        }
        let (shape, offset) = if let ColliderShape2D::Polygon { vertices } = &collider.shape {
            let mapping = crate::polygon2d::PolygonMapping::from_world(matrix, collider.offset)?;
            let author = crate::polygon2d::validate_polygon(vertices).ok()?;
            mapping.solver_polygon(&author).ok()?;
            let vertices = vertices.iter().map(|&vertex| (Vec2::from_array(vertex) * mapping.signed_scale()).to_array()).collect();
            (ColliderShape2D::Polygon { vertices }, mapping.scaled_offset())
        } else if let ColliderShape2D::MultiPolygon { paths } = &collider.shape {
            let mapping = crate::polygon2d::PolygonMapping::from_world(matrix, collider.offset)?;
            let authors = crate::polygon2d::validate_multi_polygon_parts(paths).ok()?;
            for author in &authors {
                mapping.solver_polygon(author).ok()?;
            }
            let signed_scale = mapping.signed_scale();
            let paths = paths.iter()
                .map(|path| path.iter().map(|&vertex| (Vec2::from_array(vertex) * signed_scale).to_array()).collect())
                .collect();
            (ColliderShape2D::MultiPolygon { paths }, mapping.scaled_offset())
        } else if let ColliderShape2D::Edge { vertices } = &collider.shape {
            let mapping = crate::polygon2d::PolygonMapping::from_world(matrix, collider.offset)?;
            crate::edge2d::validate_edge(vertices).ok()?;
            (ColliderShape2D::Edge { vertices: crate::edge2d::map_edge(vertices, mapping).ok()? }, mapping.scaled_offset())
        } else {
            (collider.shape.scaled(self.scale)?, self.scaled_offset(collider.offset))
        };
        (offset.is_finite() && self.with_offset(offset).translation.is_finite()).then_some((shape, offset))
    }

    pub fn with_offset(self, offset: Vec2) -> Pose {
        Pose::from_parts(self.pose * offset, self.pose.rotation)
    }

    pub fn tilemap_frame(mut self, matrix: Mat4) -> Self {
        // Kept as a thin pass-through now that TransformFrame::new derives Y reflection
        // from the world XY determinant.
        let x = matrix.x_axis.truncate().truncate().as_dvec2();
        let y = matrix.y_axis.truncate().truncate().as_dvec2();
        self.signed_scale = Vec2::new(self.scale.x, self.scale.y.copysign(x.perp_dot(y) as f32));
        self
    }
}

pub(crate) fn pose_changed(a: Pose, b: Pose) -> bool {
    (a.translation - b.translation).length_squared() > POSE_EPSILON * POSE_EPSILON
        || angles_differ(a, b)
}

fn angles_differ(a: Pose, b: Pose) -> bool {
    (a.rotation.inverse() * b.rotation).angle().abs() > POSE_EPSILON
}

#[derive(Clone, Copy)]
pub(crate) struct HierarchyTransform {
    pub matrix: Mat4,
    pub active: bool,
    pub complete: bool,
    pub depth: usize,
}

impl Default for HierarchyTransform {
    fn default() -> Self {
        Self { matrix: Mat4::IDENTITY, active: true, complete: true, depth: 0 }
    }
}

// PostUpdate runs once per frame. Resolve from the live locals for each fixed step so
// external edits and the previous substep's writeback are visible throughout the hierarchy.
pub(crate) fn hierarchy_transform(world: &World, entity: Entity, cache: &mut HashMap<Entity, HierarchyTransform>) -> HierarchyTransform {
    let mut path = Vec::new();
    hierarchy_transform_with_path(world, entity, cache, &mut path)
}

pub(crate) fn hierarchy_transform_with_path(
    world: &World,
    entity: Entity,
    cache: &mut HashMap<Entity, HierarchyTransform>,
    path: &mut Vec<Entity>,
) -> HierarchyTransform {
    path.clear();
    let mut next = entity;
    let mut resolved = loop {
        if let Some(&known) = cache.get(&next) {
            break known;
        }
        if world.get_entity(next).is_err() {
            break HierarchyTransform { complete: false, ..Default::default() };
        }
        if path.contains(&next) {
            break HierarchyTransform { active: false, complete: false, ..Default::default() };
        }
        path.push(next);
        let Some(parent) = world.get::<ParentEntity>(next) else { break HierarchyTransform::default() };
        next = parent.0;
    };
    while let Some(node) = path.pop() {
        if let Some(local) = world.get::<LocalTransform>(node) {
            resolved.matrix *= Mat4::from(local.to_affine());
        }
        resolved.active &= world.get::<SceneActive>(node).is_none_or(|active| active.0);
        resolved.depth += 1;
        cache.insert(node, resolved);
    }
    resolved
}

/// Resolve live locals and ancestor activation exactly as the fixed-step pipeline does.
pub fn live_physics_transform_2d(world: &World, entity: Entity) -> (Mat4, bool) {
    let resolved = hierarchy_transform(world, entity, &mut HashMap::new());
    (resolved.matrix, resolved.active)
}

pub(crate) fn local_from_pose(mut local: LocalTransform, pose: Pose, frame: TransformFrame, parent: Option<Mat4>, polygon: bool) -> Option<LocalTransform> {
    if !pose_changed(frame.pose, pose) {
        return None;
    }
    let mut angle = pose.rotation.angle();
    let mut position = pose.translation;
    if let Some(parent) = parent {
        let inverse = parent.inverse();
        if !inverse.is_finite() {
            return None;
        }
        position = inverse.transform_point3(Vec3::new(position.x, position.y, frame.world_z)).truncate();
        angle -= parent.x_axis.y.atan2(parent.x_axis.x);
        if polygon {
            // Match the world X axis through mirrored or non-uniform parent scales.
            let x = parent.x_axis.truncate().truncate().as_dvec2();
            let y = parent.y_axis.truncate().truncate().as_dvec2();
            let det = x.perp_dot(y);
            if det != 0.0 {
                let direction = (pose.rotation * Vec2::X).as_dvec2();
                angle = (x.perp_dot(direction) * det.signum()).atan2(direction.perp_dot(y) * det.signum()) as f32;
            }
        }
    }
    if local.scale[0] < 0.0 {
        angle -= std::f32::consts::PI;
    }
    if !position.is_finite() || !angle.is_finite() {
        return None;
    }
    local.translation[0] = position.x;
    local.translation[1] = position.y;
    if angles_differ(frame.pose, pose) {
        local.rotation = Quat::from_rotation_z(angle).to_array();
    }
    Some(local)
}
