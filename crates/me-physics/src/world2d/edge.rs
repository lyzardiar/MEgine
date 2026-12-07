use super::*;
use crate::{
    edge2d::{EdgeError, map_edge, segment_distance_squared, validate_edge},
    polygon2d::PolygonMapping,
};
use rapier2d::glamx::glam::DVec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeColliderIssue2D {
    InvalidShape(EdgeError),
    DegenerateTransform,
    DynamicBody,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeColliderDiagnostic2D {
    pub issue: EdgeColliderIssue2D,
    pub occurrences: u64,
}

pub(super) struct CachedEdge {
    vertices: Vec<[f32; 2]>,
    mapping: Option<PolygonMapping>,
    dynamic: bool,
    pub result: Result<Arc<EdgeGeometry>, EdgeColliderIssue2D>,
}

pub(crate) struct EdgeGeometry {
    vertices: Vec<Vec2>,
    solver: Vec<Vec2>,
    pub shape: SharedShape,
}

impl EdgeGeometry {
    fn build(vertices: &[[f32; 2]], mapping: Option<PolygonMapping>, dynamic: bool) -> Result<Arc<Self>, EdgeColliderIssue2D> {
        use EdgeColliderIssue2D::*;
        validate_edge(vertices).map_err(InvalidShape)?;
        if dynamic { return Err(DynamicBody); }
        let mapping = mapping.ok_or(DegenerateTransform)?;
        let scaled = map_edge(vertices, mapping).map_err(InvalidShape)?;
        let author: Vec<_> = vertices.iter().map(|&point| Vec2::from_array(point).as_dvec2()).collect();
        let vertices: Vec<_> = scaled.into_iter().map(Vec2::from_array).collect();
        let mut retained: Vec<usize> = Vec::with_capacity(vertices.len());
        for (index, &point) in author.iter().enumerate() {
            while let [.., a, b] = retained.as_slice() {
                let ab = author[*b] - author[*a];
                let bc = point - author[*b];
                if ab.perp_dot(bc) != 0.0 || ab.dot(bc) <= 0.0 { break; }
                retained.pop();
            }
            retained.push(index);
        }
        let solver: Vec<_> = retained.into_iter().map(|index| vertices[index]).collect();
        let shape = SharedShape::polyline(solver.clone(), None);
        Ok(Arc::new(Self { vertices, solver, shape }))
    }

    pub(crate) fn local_segments(&self) -> impl Iterator<Item = (Vec2, Vec2)> + '_ { self.vertices.windows(2).map(|pair| (pair[0], pair[1])) }

    pub(crate) fn world_segments(&self, pose: Pose) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
        self.local_segments().map(move |(a, b)| ((pose * a).as_dvec2(), (pose * b).as_dvec2()))
    }

    pub(super) fn outline_vertices(&self) -> impl Iterator<Item = [f32; 2]> + '_ {
        self.vertices.iter().map(|point| point.to_array())
    }

    pub(crate) fn same_solver(&self, other: &Self) -> bool { self.solver == other.solver }

    pub(crate) fn contains_point(&self, pose: Pose, point: Vec2, tolerance: f64) -> bool {
        self.world_segments(pose).any(|(a, b)| segment_distance_squared(point.as_dvec2(), a, b) <= tolerance * tolerance)
    }

    pub(crate) fn cast_ray(&self, pose: Pose, origin: Vec2, dir: Vec2, max_toi: f32) -> Option<(f32, Vec2)> {
        let origin = origin.as_dvec2();
        let dir = dir.as_dvec2();
        let hits = self.world_segments(pose).filter_map(|(a, b)| {
            let segment = b - a;
            let relative = a - origin;
            let determinant = dir.perp_dot(segment);
            let toi = if determinant == 0.0 {
                if relative.perp_dot(dir) != 0.0 { return None; }
                let ta = relative.dot(dir) / dir.length_squared();
                let tb = (b - origin).dot(dir) / dir.length_squared();
                if ta.max(tb) < 0.0 { return None; }
                ta.min(tb).max(0.0)
            } else {
                let fraction = relative.perp_dot(dir) / determinant;
                if !(0.0..=1.0).contains(&fraction) { return None; }
                relative.perp_dot(segment) / determinant
            };
            if !(0.0..=f64::from(max_toi)).contains(&toi) { return None; }
            let mut normal = segment.perp().normalize();
            let facing = normal.dot(dir);
            if facing > 0.0 || (facing == 0.0 && (normal.x < 0.0 || (normal.x == 0.0 && normal.y < 0.0))) { normal = -normal; }
            Some((toi, normal))
        }).collect::<Vec<_>>();
        let earliest = hits.iter().map(|(toi, _)| *toi).reduce(f64::min)?;
        hits.into_iter().find(|(toi, _)| toi - earliest <= 1e-6).map(|(toi, normal)| (toi as f32, normal.as_vec2()))
    }

    fn feature_is_visible(&self, segment: usize, anchor: Vec2, outward: Vec2) -> bool {
        let [a, b] = self.solver[segment..segment + 2] else { unreachable!() };
        let along = (b - a).normalize();
        let length = (b - a).length();
        let distance = (anchor - a).dot(along);
        // An endpoint feature is exposed only if the contact points away from both adjoining segments.
        if distance <= 1e-5 && segment > 0 {
            let previous = (self.solver[segment - 1] - a).normalize();
            if outward.dot(previous) > 1e-5 { return false; }
            if outward.dot(along) < -1e-5 { return false; }
        }
        if distance >= length - 1e-5 && segment + 2 < self.solver.len() {
            let next = (self.solver[segment + 2] - b).normalize();
            if outward.dot(next) > 1e-5 { return false; }
        }
        true
    }
}

impl PhysicsWorld2D {
    pub fn edge_collider_diagnostic(&self, entity: Entity) -> Option<EdgeColliderDiagnostic2D> {
        let issue = *self.edge_cache.get(&entity)?.result.as_ref().err()?;
        Some(EdgeColliderDiagnostic2D { issue, occurrences: self.edge_diagnostic_counts[&entity] })
    }

    pub(super) fn sync_edge(&mut self, entity: Entity, matrix: Mat4, collider: Option<&Collider2D>, dynamic: bool, log_issues: bool) -> Option<(crate::colliders2d::Geometry, Vec2)> {
        let Some(Collider2D { enabled: true, shape: ColliderShape2D::Edge { vertices }, offset, .. }) = collider else {
            self.edge_cache.remove(&entity);
            return None;
        };
        let mapping = PolygonMapping::from_world(matrix, *offset);
        let cached = self.edge_cache.get(&entity);
        let same_vertices = cached.is_some_and(|cached| cached.vertices.len() == vertices.len()
            && cached.vertices.iter().zip(vertices).all(|(a, b)| a.map(f32::to_bits) == b.map(f32::to_bits)));
        let unchanged = same_vertices && cached.is_some_and(|cached| cached.mapping == mapping && cached.dynamic == dynamic);
        if !unchanged {
            let result = EdgeGeometry::build(vertices, mapping, dynamic);
            if let Err(issue) = result
                && !(same_vertices && cached.is_some_and(|cached| cached.result.as_ref().err() == Some(&issue)))
            {
                *self.edge_diagnostic_counts.entry(entity).or_default() += 1;
                if log_issues { tracing::warn!(?entity, ?issue, "InvalidColliderShape2D"); }
            }
            self.edge_cache.insert(entity, CachedEdge { vertices: vertices.clone(), mapping, dynamic, result });
        }
        let shape = self.edge_cache[&entity].result.as_ref().ok()?;
        Some((crate::colliders2d::Geometry::Edge(Arc::clone(shape)), mapping?.scaled_offset()))
    }
}

pub(super) fn filter_edge_contacts(edges: &HashMap<ColliderHandle, Arc<EdgeGeometry>>, context: &mut ContactModificationContext) {
    let handles = [context.collider1, context.collider2];
    let Some(side) = handles.iter().position(|handle| edges.contains_key(handle)) else { return; };
    let edge = &edges[&handles[side]];
    let pose = *context.colliders[handles[side]].position();
    let Some(manifold) = context.rigid_mut() else { return; };
    let (segment, normal) = if side == 0 { (manifold.manifold.subshape1, *manifold.normal) } else { (manifold.manifold.subshape2, -*manifold.normal) };
    let normal = pose.rotation.inverse() * normal;
    manifold.solver_contacts.retain(|contact| {
        let anchor = if side == 0 { contact.anchor1 } else { contact.anchor2 };
        edge.feature_is_visible(segment as usize, pose.inverse() * anchor, normal)
    });
}

#[cfg(test)]
mod tests;
