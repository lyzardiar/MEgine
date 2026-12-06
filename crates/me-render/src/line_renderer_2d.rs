use glam::DVec2;
use me_base::{Mat4, Vec2, Vec4};
use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, Query, SceneHierarchy, SceneRecordId, WorldTransform};
use me_gpu::{OrderedPrimitive, OrderedQuadSource, ProjectedTriangle};
use serde::{Deserialize, Serialize};

use crate::{World2dDrawKind, World2dOrder, world_sort_key};

#[cfg(test)]
mod tests;

const MIN_DISTANCE_SQUARED: f64 = 1e-10;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct LineRenderer2D {
    pub enabled: bool,
    pub points: Vec<[f32; 2]>,
    pub closed: bool,
    pub width: f32,
    pub color: [f32; 4],
    pub sorting_layer: String,
    pub order_in_layer: i32,
}

impl Default for LineRenderer2D {
    fn default() -> Self {
        Self { enabled: true, points: vec![[-1.0, 0.0], [1.0, 0.0]], closed: false, width: 0.1,
            color: [1.0; 4], sorting_layer: "Default".into(), order_in_layer: 0 }
    }
}

impl LineRenderer2D {
    pub const MAX_POINTS: usize = 1024;

    pub fn validate(&self) -> Result<(), String> {
        if self.points.len() > Self::MAX_POINTS { return Err(format!("points: expected at most {} entries", Self::MAX_POINTS)); }
        for (index, point) in self.points.iter().enumerate() {
            for (axis, value) in ["x", "y"].into_iter().zip(point) {
                if !(-100_000.0..=100_000.0).contains(value) { return Err(format!("points[{index}].{axis}: expected a finite coordinate in [-100000, 100000]")); }
            }
        }
        if !(0.0..=10_000.0).contains(&self.width) { return Err("width: expected a finite value in [0, 10000]".into()); }
        for (channel, value) in ["r", "g", "b", "a"].into_iter().zip(self.color) {
            if !(0.0..=1.0).contains(&value) { return Err(format!("color.{channel}: expected a finite value in [0, 1]")); }
        }
        Ok(())
    }

    /// Build the same world-space stroke used by rendering and preserve author indices in join evidence.
    pub fn geometry(&self) -> Result<LineGeometry2D, String> {
        self.validate()?;
        Ok(self.build_geometry())
    }

    fn build_geometry(&self) -> LineGeometry2D {
        let mut geometry = LineGeometry2D::default();
        if !self.enabled || self.width == 0.0 || self.color[3] == 0.0 { return geometry; }

        let mut points: Vec<(usize, DVec2)> = Vec::with_capacity(self.points.len());
        for (index, point) in self.points.iter().enumerate() {
            let point = DVec2::from_array(point.map(f64::from));
            if points.last().is_none_or(|(_, previous)| apart(*previous, point)) { points.push((index, point)); }
        }
        if self.closed {
            while points.len() > 1 && !apart(points[0].1, points.last().unwrap().1) { points.pop(); }
            if !has_three_distinct_positions(&points) { return geometry; }
        } else if points.len() < 2 {
            return geometry;
        }

        let h = f64::from(self.width) * 0.5;
        let count = points.len();
        let edge_count = if self.closed { count } else { count - 1 };
        // Consecutive retained points (including the seam) are already farther apart than the threshold.
        let edges: Vec<_> = (0..edge_count).map(|i| {
            let delta = points[(i + 1) % count].1 - points[i].1;
            let length = delta.length();
            Edge { tangent: delta / length, length }
        }).collect();
        let joins: Vec<_> = points.into_iter().enumerate().map(|(i, (author_index, point))| {
            if !self.closed && i == 0 { return Join::cap(point, edges[0], h); }
            if !self.closed && i == edge_count { return Join::cap(point, edges[i - 1], h); }
            let incoming = edges[(i + edge_count - 1) % edge_count];
            let join = Join::between(point, incoming, edges[i], h);
            if let Some(vertices) = join.bevel {
                geometry.beveled_joins.push(LineBeveledJoin2D { author_index, vertices: vertices.map(|vertex| vertex.as_vec2()) });
            }
            join
        }).collect();
        geometry.edge_count = edge_count;
        for i in 0..edge_count {
            let end = &joins[(i + 1) % count];
            let [a, b] = joins[i].outgoing;
            let [d, c] = end.incoming;
            // Inner join clamps can make a short segment concave. Use the diagonal inside the outline.
            if orient(a, b, c) >= 0.0 && orient(a, c, d) >= 0.0 {
                geometry.push([a, b, c]);
                geometry.push([a, c, d]);
            } else {
                geometry.push([a, b, d]);
                geometry.push([b, c, d]);
            }
            if let Some(bevel) = end.bevel { geometry.push(bevel); }
        }
        geometry
    }
}

fn apart(a: DVec2, b: DVec2) -> bool { a.distance_squared(b) > MIN_DISTANCE_SQUARED }

fn has_three_distinct_positions(points: &[(usize, DVec2)]) -> bool {
    if points.len() < 3 { return false; }
    if apart(points[0].1, points[2].1) { return true; }
    // Nearness is not transitive. Search for three pairwise separated points, with bounded bitset intersections.
    const WORDS: usize = LineRenderer2D::MAX_POINTS.div_ceil(64);
    let mut separated = vec![[0u64; WORDS]; points.len()];
    for (i, (_, a)) in points.iter().enumerate() {
        for (j, (_, b)) in points.iter().enumerate().skip(i + 1) {
            if apart(*a, *b) { separated[i][j / 64] |= 1 << (j % 64); }
        }
    }
    for (i, later) in separated.iter().enumerate() {
        for j in i + 1..points.len() {
            if later[j / 64] & (1 << (j % 64)) != 0 && later[j / 64..].iter().zip(&separated[j][j / 64..]).any(|(a, b)| a & b != 0) {
                return true;
            }
        }
    }
    false
}

fn orient(a: DVec2, b: DVec2, c: DVec2) -> f64 { (b - a).perp_dot(c - a) }

#[derive(Clone, Debug, Default)]
pub struct LineGeometry2D {
    pub edge_count: usize,
    pub beveled_joins: Vec<LineBeveledJoin2D>,
    pub triangles: Vec<[Vec2; 3]>,
}

impl LineGeometry2D {
    fn push(&mut self, triangle: [DVec2; 3]) {
        let [a, b, c] = triangle.map(|vertex| vertex.as_vec2());
        if [a, b, c].iter().all(|p| p.is_finite()) && orient(a.as_dvec2(), b.as_dvec2(), c.as_dvec2()) != 0.0 { self.triangles.push([a, b, c]); }
    }
}

#[derive(Clone, Debug)]
pub struct LineBeveledJoin2D {
    pub author_index: usize,
    /// Incoming outer, outgoing outer, and shared inner world-space positions.
    pub vertices: [Vec2; 3],
}

#[derive(Clone, Copy)]
struct Edge { tangent: DVec2, length: f64 }

impl Edge {
    fn section(self, point: DVec2, h: f64) -> [DVec2; 2] {
        let offset = h * self.tangent.perp();
        [point + offset, point - offset]
    }
}

struct Join {
    incoming: [DVec2; 2],
    outgoing: [DVec2; 2],
    bevel: Option<[DVec2; 3]>,
}

impl Join {
    fn cap(point: DVec2, edge: Edge, h: f64) -> Self {
        let cap = edge.section(point, h);
        Self { incoming: cap, outgoing: cap, bevel: None }
    }

    fn between(point: DVec2, incoming: Edge, outgoing: Edge, h: f64) -> Self {
        let dot = incoming.tangent.dot(outgoing.tangent);
        let cross = incoming.tangent.perp_dot(outgoing.tangent);
        if dot <= -0.999999 {
            return Self { incoming: incoming.section(point, h), outgoing: outgoing.section(point, h), bevel: None };
        }
        if cross.abs() <= 1e-9 && dot > 0.0 { return Self::cap(point, incoming, h); }

        let normal = incoming.tangent.perp();
        let bisector = (normal + outgoing.tangent.perp()).normalize();
        let miter_length = h / bisector.dot(normal);
        let inner_dir = bisector * cross.signum();
        let max_retraction = |edge: Edge| 0.5 * edge.length / inner_dir.dot(edge.tangent).abs();
        let inner = point + inner_dir * miter_length.min(2.0 * h).min(max_retraction(incoming)).min(max_retraction(outgoing));
        let section = |outer| if cross > 0.0 { [inner, outer] } else { [outer, inner] };
        if miter_length <= 2.0 * h {
            let joined = section(point - inner_dir * miter_length);
            return Self { incoming: joined, outgoing: joined, bevel: None };
        }
        let first = point - normal * (h * cross.signum());
        let second = point - outgoing.tangent.perp() * (h * cross.signum());
        Self { incoming: section(first), outgoing: section(second), bevel: Some([first, second, inner]) }
    }
}

#[derive(Clone, Debug)]
pub struct ExtractedLineRenderer2D {
    pub order: World2dOrder,
    pub scene_record_id: Option<u64>,
    pub z: f32,
    color: [f32; 4],
    pub geometry: LineGeometry2D,
}

impl ExtractedLineRenderer2D {
    pub fn entity(&self) -> Entity { Entity::from_bits(self.order.entity_bits()) }

    pub(crate) fn project(&self, view_proj: Mat4) -> Vec<OrderedPrimitive> {
        let source = OrderedQuadSource { entity_bits: self.order.entity_bits(), sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: Some(self.order.key) };
        self.geometry.triangles.iter().filter_map(|triangle| {
            let clip = triangle.map(|p| view_proj * Vec4::new(p.x, p.y, self.z, 1.0));
            ProjectedTriangle::world_line(clip, self.color, source).map(OrderedPrimitive::Triangle)
        }).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineRenderer2DDiagnostic {
    pub entity: Entity,
    pub scene_record_id: Option<u64>,
    pub message: String,
}

pub(crate) type LineQuery<'w, 's> = Query<'w, 's, (Entity, &'static LineRenderer2D, &'static WorldTransform, Option<&'static HierarchyOrder>, Option<&'static SceneRecordId>)>;

pub(crate) fn extract_lines(out: &mut Vec<ExtractedLineRenderer2D>, diagnostics: &mut Vec<LineRenderer2DDiagnostic>, lines: &LineQuery, hierarchy: &SceneHierarchy,
    display: Option<&me_ecs::transform::RuntimeDisplayTransforms>) {
    out.clear();
    diagnostics.clear();
    for (entity, line, transform, hierarchy_order, record_id) in lines {
        if !line.enabled || !hierarchy.is_active(entity) { continue; }
        let scene_record_id = record_id.map(|id| id.0);
        let z = crate::display_transform(display, entity, transform).translation().z;
        let geometry = line.validate().and_then(|()| if z.is_finite() { Ok(line.build_geometry()) } else { Err("world_z: expected a finite value".into()) });
        match geometry {
            Ok(geometry) if !geometry.triangles.is_empty() => {
                let key = world_sort_key(&line.sorting_layer, line.order_in_layer, z, entity, hierarchy_order);
                out.push(ExtractedLineRenderer2D { order: World2dOrder::new(key, entity, World2dDrawKind::LineRenderer2D), scene_record_id, z, color: line.color, geometry });
            }
            Err(message) if diagnostics.len() < 32 => diagnostics.push(LineRenderer2DDiagnostic { entity, scene_record_id, message }),
            _ => {}
        }
    }
}
