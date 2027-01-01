use crate::components2d::same_dimension;
use crate::composite2d_geometry::CompositeGeometry2D;
use crate::events2d::{ColliderPair, pair_key};
use crate::polygon2d::{PolygonEdge, PolygonError, PolygonMapping, ValidatedPolygon, validate_multi_polygon_parts, validate_polygon};
use me_base::Vec2;
use rapier2d::glamx::glam::DVec2;
use rapier2d::prelude::{Collider, ColliderHandle, ContactModificationContext, Pose, QueryFilter, RigidBodyType, SharedShape};
use std::{collections::{HashMap, HashSet}, sync::Arc};

use super::PhysicsWorld2D;
use me_ecs::Entity;

impl PhysicsWorld2D {
    /// World-space internal edges of the registered polygon, once per incident piece.
    pub fn polygon_internal_edges(&self, entity: Entity) -> Vec<[[f32; 2]; 2]> {
        self.collider_handles(entity).filter_map(|handle| {
            Some((self.polygon_colliders.get(&handle)?, self.collider_set.get(handle)?.position()))
        }).flat_map(|(polygon, pose)| polygon.pieces.iter().flat_map(|piece| &piece.edges)
            .filter(|(_, boundary)| !boundary).map(move |(edge, _)| {
                [edge.start, edge.end].map(|point| (*pose * point.as_vec2()).to_array())
            })).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolygonColliderIssue2D {
    InvalidShape(PolygonError),
    DegenerateTransform,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PolygonColliderDiagnostic2D {
    pub issue: PolygonColliderIssue2D,
    pub occurrences: u64,
}

pub(super) struct CachedPolygon {
    paths: Vec<Vec<[f32; 2]>>,
    scale: Option<Vec2>,
    pub result: Result<Arc<PolygonGeometry>, PolygonColliderIssue2D>,
}

impl CachedPolygon {
    pub fn build(paths: &[Vec<[f32; 2]>], mapping: Option<PolygonMapping>, multi: bool) -> Self {
        let result = (|| {
            let authors = if multi {
                validate_multi_polygon_parts(paths).map_err(PolygonColliderIssue2D::InvalidShape)?
            } else {
                vec![validate_polygon(&paths[0]).map_err(PolygonColliderIssue2D::InvalidShape)?]
            };
            let mapping = mapping.ok_or(PolygonColliderIssue2D::DegenerateTransform)?;
            let solvers: Vec<_> = authors
                .iter()
                .map(|author| mapping.solver_polygon(author).map_err(|_| PolygonColliderIssue2D::DegenerateTransform))
                .collect::<Result<_, _>>()?;
            PolygonGeometry::build_multi(solvers).map(Arc::new).ok_or(PolygonColliderIssue2D::DegenerateTransform)
        })();
        Self { paths: paths.to_vec(), scale: mapping.map(PolygonMapping::signed_scale), result }
    }

    pub fn matches(&self, paths: &[Vec<[f32; 2]>], mapping: Option<PolygonMapping>) -> bool {
        self.same_paths(paths) && (matches!(self.result, Err(PolygonColliderIssue2D::InvalidShape(_))) || match (self.scale, mapping.map(PolygonMapping::signed_scale)) {
            (Some(a), Some(b)) => a.y.is_sign_negative() == b.y.is_sign_negative() && same_dimension(a.x, b.x) && same_dimension(a.y, b.y),
            (None, None) => true,
            _ => false,
        })
    }

    pub fn matches_single(&self, vertices: &[[f32; 2]], mapping: Option<PolygonMapping>) -> bool {
        self.paths.len() == 1 && same_vertex_slice(&self.paths[0], vertices) && (matches!(self.result, Err(PolygonColliderIssue2D::InvalidShape(_))) || match (self.scale, mapping.map(PolygonMapping::signed_scale)) {
            (Some(a), Some(b)) => a.y.is_sign_negative() == b.y.is_sign_negative() && same_dimension(a.x, b.x) && same_dimension(a.y, b.y),
            (None, None) => true,
            _ => false,
        })
    }

    fn same_paths(&self, paths: &[Vec<[f32; 2]>]) -> bool {
        self.paths.len() == paths.len() && self.paths.iter().zip(paths).all(|(a, b)| same_vertex_slice(a, b))
    }
}

fn same_vertex_slice(a: &[[f32; 2]], b: &[[f32; 2]]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.map(f32::to_bits) == y.map(f32::to_bits))
}

#[derive(Clone, Copy)]
struct Edge {
    start: DVec2,
    end: DVec2,
    normal: DVec2,
}

impl Edge {
    fn new(start: DVec2, end: DVec2) -> Self {
        Self { start, end, normal: -(end - start).perp().normalize() }
    }

    fn project(self, point: DVec2) -> DVec2 {
        let delta = self.end - self.start;
        let t = (point - self.start).dot(delta) / delta.length_squared();
        self.start + delta * t.clamp(0.0, 1.0)
    }

    fn distance_squared(self, point: DVec2) -> f64 {
        point.distance_squared(self.project(point))
    }
}

struct SubPolygon {
    outline: Vec<Edge>,
}

impl SubPolygon {
    fn contains(&self, point: DVec2) -> bool {
        let mut inside = false;
        for edge in &self.outline {
            let delta = edge.end - edge.start;
            let tolerance = 16.0 * f64::EPSILON * edge.start.abs().max(edge.end.abs()).max_element();
            if edge.distance_squared(point) <= tolerance * tolerance { return true; }
            if (edge.start.y > point.y) != (edge.end.y > point.y)
                && point.x < edge.start.x + (point.y - edge.start.y) * delta.x / delta.y
            {
                inside = !inside;
            }
        }
        inside
    }

    fn contains_world(&self, pose: Pose, point: Vec2, local: DVec2) -> bool {
        let world_x = (pose.rotation * Vec2::X).as_dvec2().normalize();
        let origin = pose.translation.as_dvec2();
        self.contains(local) || self.outline.iter().any(|edge| {
            // Preserve points on edges rounded to world f32, without widening narrow gaps.
            let edge_point = edge.project(local);
            (origin + world_x * edge_point.x + world_x.perp() * edge_point.y).as_vec2() == point
        })
    }

    fn cast_ray(&self, pose: Pose, origin_world: Vec2, origin: DVec2, direction: Vec2, dir: DVec2, max_toi: f32, solid: bool) -> Option<(f32, Vec2)> {
        let inside = self.contains_world(pose, origin_world, origin);
        if inside && solid { return Some((0.0, -direction)); }
        let mut intersections = Vec::new();
        for edge in &self.outline {
            let delta = edge.end - edge.start;
            let start = edge.start - origin;
            let denominator = dir.perp_dot(delta);
            if denominator == 0.0 {
                if start.perp_dot(dir) == 0.0 {
                    for point in [edge.start, edge.end] {
                        let toi = (point - origin).dot(dir) / dir.length_squared();
                        if toi >= 0.0 { intersections.push((toi, edge.normal)); }
                    }
                }
                continue;
            }
            let toi = start.perp_dot(delta) / denominator;
            let u = start.perp_dot(dir) / denominator;
            if toi >= 0.0 && (0.0..=1.0).contains(&u) { intersections.push((toi, edge.normal)); }
        }
        me_base::sort::sort_by(&mut intersections, |a, b| a.0.total_cmp(&b.0));
        let mut remaining = intersections.as_slice();
        while let Some(&(toi, _)) = remaining.first() {
            if toi > f64::from(max_toi) { break; }
            let t_epsilon = 32.0 * f64::EPSILON * toi.abs();
            let end = remaining.partition_point(|hit| (hit.0 - toi).abs() <= t_epsilon);
            let (group, next) = remaining.split_at(end);
            if !inside || next.first().is_none_or(|hit| !self.contains(origin + dir * (toi + (hit.0 - toi) * 0.5))) {
                let score = |normal: DVec2| normal.dot(dir) * if inside { 1.0 } else { -1.0 };
                let &(_, normal) = group.iter().max_by(|a, b| score(a.1).total_cmp(&score(b.1)))?;
                return Some((toi as f32, pose.rotation * normal.as_vec2()));
            }
            remaining = next;
        }
        None
    }
}

struct Piece {
    sub_index: usize,
    edges: Vec<(Edge, bool)>,
}

pub(crate) struct PolygonGeometry {
    pub shape: SharedShape,
    sub_polygons: Vec<SubPolygon>,
    pieces: Vec<Piece>,
}

impl PolygonGeometry {
    fn build_multi(solvers: Vec<ValidatedPolygon>) -> Option<Self> {
        let mut sub_polygons = Vec::with_capacity(solvers.len());
        let mut pieces = Vec::new();
        let mut shapes = Vec::new();
        for (sub_index, solver) in solvers.into_iter().enumerate() {
            let vertices: Vec<_> = solver.vertices().iter().copied().map(Vec2::from_array).collect();
            let outline = vertices.iter().zip(vertices.iter().cycle().skip(1))
                .map(|(a, b)| Edge::new(a.as_dvec2(), b.as_dvec2())).collect();
            for piece in solver.pieces() {
                let points: Vec<_> = piece.vertex_indices.iter().map(|&index| vertices[index]).collect();
                let edges = points.iter().zip(points.iter().cycle().skip(1)).zip(&piece.edges)
                    .map(|((a, b), edge)| (Edge::new(a.as_dvec2(), b.as_dvec2()), matches!(edge, PolygonEdge::Boundary(_)))).collect();
                // Keep the authored subdivisions of concave pieces so the edge map stays aligned.
                let shape = SharedShape::convex_polyline_unmodified(points)?;
                pieces.push(Piece { sub_index, edges });
                shapes.push((Pose::IDENTITY, shape));
            }
            sub_polygons.push(SubPolygon { outline });
        }
        if shapes.is_empty() { return None; }
        let shape = if shapes.len() == 1 { shapes.pop()?.1 } else { SharedShape::compound(shapes) };
        let mass = shape.mass_properties(1.0);
        (mass.mass().is_finite() && mass.mass() > 0.0 && mass.local_com.is_finite() && mass.principal_inertia().is_finite())
            .then_some(Self { shape, sub_polygons, pieces })
    }

    pub fn contains_point(&self, pose: Pose, point: Vec2) -> bool {
        let local = local_point(pose, point);
        self.sub_polygons.iter().any(|sub| sub.contains_world(pose, point, local))
    }

    pub fn needs_contact_filter(&self) -> bool { self.pieces.len() > 1 }

    pub(super) fn outline_paths(&self) -> Vec<Vec<[f32; 2]>> {
        self.sub_polygons.iter().map(|sub| sub.outline.iter().map(|edge| edge.start.as_vec2().to_array()).collect()).collect()
    }

    pub fn cast_ray(&self, pose: Pose, origin: Vec2, direction: Vec2, max_toi: f32, solid: bool) -> Option<(f32, Vec2)> {
        let local_origin = local_point(pose, origin);
        let dir = local_vector(pose, direction.as_dvec2());
        self.sub_polygons
            .iter()
            .filter_map(|sub| sub.cast_ray(pose, origin, local_origin, direction, dir, max_toi, solid))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    fn contact_normal(&self, piece: u32, point: DVec2, direction: DVec2) -> Option<DVec2> {
        let piece = self.pieces.get(piece as usize)?;
        let outline = &self.sub_polygons.get(piece.sub_index)?.outline;
        let distance = piece.edges.iter().map(|(edge, _)| edge.distance_squared(point)).min_by(f64::total_cmp)?.sqrt();
        let tolerance = 8.0 * f64::from(f32::EPSILON) * point.abs().max_element().max(1.0);
        let supports = |edge: Edge| edge.distance_squared(point).sqrt() <= distance + tolerance && edge.normal.dot(direction) >= 0.9999;
        let face = piece.edges.iter().find_map(|&(edge, boundary)| (boundary && supports(edge)
            && point.distance_squared(edge.start) > tolerance * tolerance && point.distance_squared(edge.end) > tolerance * tolerance).then_some(edge));
        if let Some(edge) = face {
            return Some(edge.normal);
        }
        for (i, following) in outline.iter().enumerate() {
            if point.distance_squared(following.start) > tolerance * tolerance { continue; }
            let previous = outline[(i + outline.len() - 1) % outline.len()];
            let turn = previous.normal.perp_dot(following.normal);
            if turn.abs() < 1e-6 && previous.normal.dot(following.normal) > 0.9999 {
                // An author midpoint shared by neighboring pieces is one flat face.
                return (following.normal.dot(direction) > 0.0).then_some(following.normal);
            }
            if turn > 0.0 && previous.normal.perp_dot(direction) >= -1e-6 && direction.perp_dot(following.normal) >= -1e-6 {
                return Some(direction);
            }
        }
        piece.edges.iter().any(|&(edge, boundary)| boundary && supports(edge)).then_some(direction)
    }
}

fn local_vector(pose: Pose, vector: DVec2) -> DVec2 {
    let x = (pose.rotation * Vec2::X).as_dvec2().normalize();
    DVec2::new(vector.dot(x), x.perp_dot(vector))
}

fn local_point(pose: Pose, point: Vec2) -> DVec2 {
    local_vector(pose, point.as_dvec2() - pose.translation.as_dvec2())
}

pub(crate) fn filter_boundary_contacts(polygons: &HashMap<ColliderHandle, Arc<PolygonGeometry>>, composites: &HashMap<ColliderHandle, CompositeGeometry2D>,
    context: &mut ContactModificationContext,
) {
    let handles = [context.collider1, context.collider2];
    let polygons = handles.map(|handle| polygons.get(&handle).filter(|polygon| polygon.needs_contact_filter()));
    let composites = handles.map(|handle| composites.get(&handle).filter(|geometry| geometry.needs_contact_filter()));
    if (0..2).all(|side| polygons[side].is_none() && composites[side].is_none()) { return; }
    let poses = handles.map(|handle| *context.colliders[handle].position());
    let skin = handles.iter().map(|&handle| context.colliders[handle].contact_skin()).sum::<f32>();
    let Some(manifold) = context.rigid_mut() else { return; };
    let pieces = [manifold.manifold.subshape1, manifold.manifold.subshape2];
    let original = *manifold.normal;
    let mut chosen: Option<Vec2> = None;
    manifold.solver_contacts.retain(|contact| {
        let anchors = [contact.anchor1, contact.anchor2];
        let mut normal = original;
        for side in 0..2 {
            let sign = if side == 0 { 1.0 } else { -1.0 };
            if let Some(polygon) = polygons[side] {
                let local = local_vector(poses[side], (normal * sign).as_dvec2());
                let Some(corrected) = polygon.contact_normal(pieces[side], local_point(poses[side], anchors[side]), local) else { return false };
                if corrected != local { normal = poses[side].rotation * corrected.as_vec2() * sign; }
            } else if let Some(composite) = composites[side] {
                let Some(corrected) = composite.contact_normal(pieces[side], anchors[side], normal * sign) else { return false };
                normal = corrected * sign;
            }
        }
        if let Some(chosen) = chosen {
            chosen.dot(normal) >= 0.9999
        } else {
            chosen = Some(normal);
            true
        }
    });
    if let Some(normal) = chosen.filter(|normal| *normal != original) {
        *manifold.normal = normal;
        for contact in &mut *manifold.solver_contacts {
            contact.dist = (contact.anchor2 - contact.anchor1).dot(normal) - skin;
        }
    }
}

impl PhysicsWorld2D {
    pub(crate) fn has_boundary(&self, handle: ColliderHandle) -> bool {
        self.polygon_colliders.contains_key(&handle) || self.composite_colliders.contains_key(&handle) || self.edge_colliders.contains_key(&handle)
    }

    pub(super) fn final_pose_trigger_pairs(&self) -> HashSet<ColliderPair> {
        let mut pairs = HashSet::new();
        let dispatcher = self.narrow_phase.query_dispatcher();
        let query = self.broad_phase.as_query_pipeline(dispatcher, &self.rigid_body_set, &self.collider_set, QueryFilter::default());
        let body_type = |collider: &Collider| collider.parent().and_then(|handle| self.rigid_body_set.get(handle))
            .map_or(RigidBodyType::Fixed, |body| body.body_type());
        for (&handle, owner) in &self.collider_to_entity {
            if !owner.is_sensor { continue; }
            let collider = &self.collider_set[handle];
            if !collider.is_enabled() { continue; }
            let bounds = collider.compute_aabb();
            if !bounds.mins.is_finite() || !bounds.maxs.is_finite() { continue; }
            let collider_type = body_type(collider);
            for (other_handle, other) in query.intersect_aabb_conservative(bounds) {
                if handle == other_handle || !other.is_enabled()
                    || (collider.parent().is_some() && collider.parent() == other.parent())
                    || !collider.collision_groups().test(other.collision_groups()) { continue; }
                let Some(other_owner) = self.collider_to_entity.get(&other_handle) else { continue; };
                if owner.entity == other_owner.entity { continue; }
                let other_type = body_type(other);
                if collider_type == RigidBodyType::Fixed && other_type == RigidBodyType::Fixed && !(owner.body_enabled && other_owner.body_enabled) { continue; }
                if !collider.active_collision_types().test(collider_type, other_type) && !other.active_collision_types().test(collider_type, other_type) { continue; }
                let pair = pair_key(handle, other_handle);
                if self.ignored_collisions.handles.contains(&pair) { continue; }
                if pair.0 != handle && other.is_sensor() { continue; }
                let intersects = if let Some((edge, edge_collider, probe)) = self.edge_colliders.get(&handle).map(|edge| (edge, collider, other))
                    .or_else(|| self.edge_colliders.get(&other_handle).map(|edge| (edge, other, collider)))
                    && let Some(ball) = probe.shape().as_ball()
                {
                    edge.contains_point(*edge_collider.position(), probe.position().translation, f64::from(ball.radius))
                } else {
                    dispatcher.intersection_test(&collider.position().inv_mul(other.position()), collider.shape(), other.shape())
                        .is_ok_and(|hit| hit.intersecting)
                };
                if intersects {
                    pairs.insert(pair);
                }
            }
        }
        pairs
    }
}

#[cfg(test)]
mod tests;
