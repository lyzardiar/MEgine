//! Shared local-XY geometry for closed and open SpriteShape2D contours.

mod sampling;
mod simplify;
mod stroke;
#[cfg(test)]
mod tests;

use glam::DVec2;

pub use sampling::{SampledSplineSpan2D, SplineSegment2D, effective_tangents_2d, sample_spline_segments_2d, spline_segment_2d};
pub use simplify::simplify_polyline_rdp_2d;
pub use stroke::{CornerJoin2D, CornerJoinMode2D, CornerPatch2D, StrokeEdge2D, StrokeRails2D};

pub const MIN_OPEN_SPLINE_CONTROL_POINTS: usize = 2;
pub const MIN_SPLINE_CONTROL_POINTS: usize = 3;
pub const MAX_SPLINE_CONTROL_POINTS: usize = 64;
pub const MAX_BEZIER_SUBDIVISION_DEPTH: u8 = 5;
pub const MAX_SAMPLED_POLYLINE_VERTICES: usize = 512;
pub const TANGENT_LINEAR_EPSILON: f64 = 1.0e-5;
pub const MIN_SPLINE_EDGE: f64 = 1.0e-5;
pub const MIN_SPLINE_AREA: f64 = 1.0e-6;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SplineEndCapMode2D {
    #[default]
    None,
    Square,
    Bevel,
}

impl SplineEndCapMode2D {
    pub fn is_none(&self) -> bool {
        *self == Self::None
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SplineTangentMode {
    #[default]
    Linear,
    Continuous,
    Broken,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct SplineControlPoint2D {
    pub position: [f32; 2],
    pub mode: SplineTangentMode,
    pub left_tangent: [f32; 2],
    pub right_tangent: [f32; 2],
    #[serde(default = "default_one_f32")]
    pub edge_scale: f32,
}

pub fn default_one_f32() -> f32 { 1.0 }

impl Default for SplineControlPoint2D {
    fn default() -> Self {
        Self { position: [0.0; 2], mode: SplineTangentMode::Linear, left_tangent: [0.0; 2], right_tangent: [0.0; 2], edge_scale: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplineShapeParams2D {
    pub spline_detail_tolerance: f32,
    pub edge_width: f32,
    pub edge_offset: f32,
    pub miter_limit: f32,
    pub is_closed: bool,
    pub end_cap_mode: SplineEndCapMode2D,
    pub end_cap_length: f32,
}

impl Default for SplineShapeParams2D {
    fn default() -> Self {
        Self {
            spline_detail_tolerance: 0.01,
            edge_width: 0.25,
            edge_offset: 0.0,
            miter_limit: 2.0,
            is_closed: true,
            end_cap_mode: SplineEndCapMode2D::None,
            end_cap_length: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SplineParamField {
    Position(usize),
    LeftTangent(usize),
    RightTangent(usize),
    EdgeScale(usize),
    SplineDetailTolerance,
    FillColor,
    FillPixelsPerUnitScale,
    FillUvOffset,
    EdgeColor,
    EdgeWidth,
    EdgeOffset,
    MiterLimit,
    EndCapLength,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum SplineShapeError {
    #[error("invalid spline control point count: {0}")]
    ControlPointCount(usize),
    #[error("spline field {0:?} is not finite")]
    NonFiniteValue(SplineParamField),
    #[error("spline field {0:?} is outside its valid parameter range")]
    OutOfRangeParameter(SplineParamField),
    #[error("spline contour is degenerate after micro-edge deduplication or has |area| <= 1e-6")]
    DegenerateContour,
    #[error("spline control segment {first_segment} intersects segment {second_segment}")]
    SelfIntersecting { first_segment: usize, second_segment: usize },
    #[error("spline world transform must be finite, invertible, and keep local XY parallel to world XY")]
    InvalidTransform,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplineRingVertex2D {
    pub position: DVec2,
    pub edge_scale: f64,
    /// Original control segment containing this vertex's outgoing ring edge.
    pub segment_index: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedSplineShape2D {
    pub is_closed: bool,
    /// CCW ring anchored to control point zero (with implicit closure when `is_closed`).
    pub ring: Vec<SplineRingVertex2D>,
    pub area: f64,
    pub fill_triangles: Vec<[usize; 3]>,
    /// Cumulative lengths at ring vertices (followed by total loop length when `is_closed`).
    pub arc_lengths: Vec<f64>,
    /// One join per ring vertex.
    pub corner_joins: Vec<CornerJoin2D>,
    /// One strip per outgoing ring edge (`ring.len()` when closed, `ring.len() - 1` when open).
    pub stroke_edges: Vec<StrokeEdge2D>,
}

/// Checks authored numeric parameters before sampling the contour.
pub fn validate_spline_shape_params_2d(points: &[SplineControlPoint2D], params: SplineShapeParams2D) -> Result<(), SplineShapeError> {
    sampling::validate_sampling_inputs(points, params.spline_detail_tolerance, params.is_closed)?;
    validate_range(params.edge_width, params.edge_width > 0.0 && params.edge_width <= 64.0, SplineParamField::EdgeWidth)?;
    validate_range(params.edge_offset, (-1.0..=1.0).contains(&params.edge_offset), SplineParamField::EdgeOffset)?;
    validate_range(params.miter_limit, (1.0..=8.0).contains(&params.miter_limit), SplineParamField::MiterLimit)?;
    validate_range(params.end_cap_length, (0.0..=16.0).contains(&params.end_cap_length), SplineParamField::EndCapLength)
}

pub fn prepare_spline_shape_2d(points: &[SplineControlPoint2D], params: SplineShapeParams2D) -> Result<PreparedSplineShape2D, SplineShapeError> {
    validate_spline_shape_params_2d(points, params)?;
    let tangents: Vec<_> = points.iter().map(effective_tangents_2d).collect();
    let samples = sampling::sample_segments(points, &tangents, f64::from(params.spline_detail_tolerance), params.is_closed);
    if !params.is_closed {
        let ring = dedup_open_ring(&samples);
        if ring.len() < 2 {
            return Err(SplineShapeError::DegenerateContour);
        }
        let total_length: f64 = ring.windows(2).map(|pair| pair[0].position.distance(pair[1].position)).sum();
        if total_length <= MIN_SPLINE_EDGE {
            return Err(SplineShapeError::DegenerateContour);
        }
        if let Some((error, _)) = first_open_intersection(&ring) {
            return Err(error);
        }
        let (arc_lengths, corner_joins, stroke_edges) = stroke::build_open_stroke(&ring, params);
        return Ok(PreparedSplineShape2D {
            is_closed: false,
            ring,
            area: 0.0,
            fill_triangles: Vec::new(),
            arc_lengths,
            corner_joins,
            stroke_edges,
        });
    }
    let mut ring = dedup_ring(&samples);
    if ring.len() < 3 {
        return Err(SplineShapeError::DegenerateContour);
    }
    if let Some((error, _)) = first_intersection(&ring) { return Err(error); }
    let pivot = ring[0].position;
    let area2: f64 = ring[1..].windows(2).map(|edge| orient(pivot, edge[0].position, edge[1].position)).sum();
    if area2.abs() <= 2.0 * MIN_SPLINE_AREA {
        return Err(SplineShapeError::DegenerateContour);
    }
    if area2 < 0.0 {
        let reversed_segments: Vec<_> = ring.iter().rev().map(|vertex| vertex.segment_index).collect();
        ring[1..].reverse();
        for (vertex, segment_index) in ring.iter_mut().zip(reversed_segments) {
            vertex.segment_index = segment_index;
        }
    }
    let fill_triangles = triangulate(&ring)?;
    let (arc_lengths, corner_joins, stroke_edges) = stroke::build_stroke(&ring, params);
    Ok(PreparedSplineShape2D { is_closed: true, ring, area: area2.abs() * 0.5, fill_triangles, arc_lengths, corner_joins, stroke_edges })
}

fn validate_range(value: f32, in_range: bool, field: SplineParamField) -> Result<(), SplineShapeError> {
    if !value.is_finite() {
        return Err(SplineShapeError::NonFiniteValue(field));
    }
    if !in_range {
        return Err(SplineShapeError::OutOfRangeParameter(field));
    }
    Ok(())
}

fn dedup_ring(samples: &[SampledSplineSpan2D]) -> Vec<SplineRingVertex2D> {
    let mut ring: Vec<SplineRingVertex2D> = Vec::with_capacity(samples.len());
    for sample in samples {
        if let Some(last) = ring.last_mut().filter(|last| last.position.distance(sample.start) <= MIN_SPLINE_EDGE) {
            last.segment_index = sample.segment_index;
        } else {
            ring.push(SplineRingVertex2D { position: sample.start, edge_scale: sample.start_edge_scale, segment_index: sample.segment_index });
        }
    }
    while ring.len() > 1 && ring[ring.len() - 1].position.distance(ring[0].position) <= MIN_SPLINE_EDGE {
        ring.pop();
    }
    ring
}

fn dedup_open_ring(samples: &[SampledSplineSpan2D]) -> Vec<SplineRingVertex2D> {
    let mut ring: Vec<SplineRingVertex2D> = Vec::with_capacity(samples.len() + 1);
    for sample in samples {
        if let Some(last) = ring.last_mut().filter(|last| last.position.distance(sample.start) <= MIN_SPLINE_EDGE) {
            last.segment_index = sample.segment_index;
        } else {
            ring.push(SplineRingVertex2D { position: sample.start, edge_scale: sample.start_edge_scale, segment_index: sample.segment_index });
        }
    }
    if let Some(last_sample) = samples.last() {
        if let Some(last) = ring.last_mut().filter(|last| last.position.distance(last_sample.end) <= MIN_SPLINE_EDGE) {
            last.edge_scale = last_sample.end_edge_scale;
            last.segment_index = last_sample.segment_index;
        } else {
            ring.push(SplineRingVertex2D {
                position: last_sample.end,
                edge_scale: last_sample.end_edge_scale,
                segment_index: last_sample.segment_index,
            });
        }
    }
    ring
}

fn first_open_intersection(ring: &[SplineRingVertex2D]) -> Option<(SplineShapeError, DVec2)> {
    let edge_count = ring.len().saturating_sub(1);
    if edge_count < 2 {
        return None;
    }
    let error = |a: usize, b: usize| {
        let (a, b) = (ring[a].segment_index, ring[b].segment_index);
        SplineShapeError::SelfIntersecting { first_segment: a.min(b), second_segment: a.max(b) }
    };
    for a in 0..edge_count - 1 {
        let (p, q, r) = (ring[a].position, ring[a + 1].position, ring[a + 2].position);
        if orient(p, q, r) == 0.0 && (p - q).dot(r - q) > 0.0 {
            return Some((error(a, a + 1), q));
        }
    }
    for a in 0..edge_count {
        let (p, q) = (ring[a].position, ring[a + 1].position);
        for b in a + 2..edge_count {
            let (r, s) = (ring[b].position, ring[b + 1].position);
            if edges_intersect(p, q, r, s) {
                let delta = q - p;
                let other = s - r;
                let denominator = delta.perp_dot(other);
                let crossing = if denominator == 0.0 {
                    let length2 = delta.length_squared();
                    p + delta * ((r - p).dot(delta).min((s - p).dot(delta)) / length2).clamp(0.0, 1.0)
                } else {
                    p + delta * ((r - p).perp_dot(other) / denominator).clamp(0.0, 1.0)
                };
                return Some((error(a, b), crossing));
            }
        }
    }
    None
}

/// Locates the first rejected crossing using the same deduplicated edges as contour validation.
pub fn spline_crossing_point_2d(samples: &[SampledSplineSpan2D]) -> Option<DVec2> {
    first_intersection(&dedup_ring(samples)).map(|(_, point)| point)
}

fn first_intersection(ring: &[SplineRingVertex2D]) -> Option<(SplineShapeError, DVec2)> {
    let count = ring.len();
    let point = |i: usize| ring[i % count].position;
    let error = |a: usize, b: usize| {
        let (a, b) = (ring[a].segment_index, ring[b].segment_index);
        SplineShapeError::SelfIntersecting { first_segment: a.min(b), second_segment: a.max(b) }
    };
    for a in 0..count {
        let (p, q, r) = (point(a), point(a + 1), point(a + 2));
        if orient(p, q, r) == 0.0 && (p - q).dot(r - q) > 0.0 {
            return Some((error(a, (a + 1) % count), q));
        }
    }
    for a in 0..count {
        let (p, q) = (point(a), point(a + 1));
        for b in a + 2..if a == 0 { count - 1 } else { count } {
            let (r, s) = (point(b), point(b + 1));
            if edges_intersect(p, q, r, s) {
                let delta = q - p;
                let other = s - r;
                let denominator = delta.perp_dot(other);
                let crossing = if denominator == 0.0 {
                    // For overlapping collinear edges, mark the first shared point along p → q.
                    let length2 = delta.length_squared();
                    p + delta * ((r - p).dot(delta).min((s - p).dot(delta)) / length2).clamp(0.0, 1.0)
                } else {
                    p + delta * ((r - p).perp_dot(other) / denominator).clamp(0.0, 1.0)
                };
                return Some((error(a, b), crossing));
            }
        }
    }
    None
}

fn orient(a: DVec2, b: DVec2, c: DVec2) -> f64 { (b - a).perp_dot(c - a) }

fn edges_intersect(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    if a.min(b).cmpgt(c.max(d)).any() || c.min(d).cmpgt(a.max(b)).any() {
        return false;
    }
    let in_bounds = |p: DVec2, q: DVec2, r: DVec2| r.cmpge(p.min(q)).all() && r.cmple(p.max(q)).all();
    let [ac, ad, ca, cb] = [orient(a, b, c), orient(a, b, d), orient(c, d, a), orient(c, d, b)];
    ac * ad < 0.0 && ca * cb < 0.0 || (ac == 0.0 && in_bounds(a, b, c)) || (ad == 0.0 && in_bounds(a, b, d))
        || (ca == 0.0 && in_bounds(c, d, a)) || (cb == 0.0 && in_bounds(c, d, b))
}

fn triangulate(ring: &[SplineRingVertex2D]) -> Result<Vec<[usize; 3]>, SplineShapeError> {
    let point = |i: usize| ring[i].position;
    let mut polygon: Vec<_> = (0..ring.len()).collect();
    let mut triangles = Vec::with_capacity(ring.len() - 2);
    while polygon.len() > 3 {
        let count = polygon.len();
        let (i, indices) = (0..count).find_map(|i| {
            let indices = [polygon[(i + count - 1) % count], polygon[i], polygon[(i + 1) % count]];
            let [a, b, c] = indices.map(point);
            let blocked = |&v: &usize| {
                let p = point(v);
                !indices.contains(&v) && orient(a, b, p) >= 0.0 && orient(b, c, p) >= 0.0 && orient(c, a, p) >= 0.0
            };
            (orient(a, b, c) > 0.0 && !polygon.iter().any(blocked)).then_some((i, indices))
        }).ok_or(SplineShapeError::DegenerateContour)?;
        triangles.push(indices);
        polygon.remove(i);
    }
    let last = [polygon[0], polygon[1], polygon[2]];
    let [a, b, c] = last.map(point);
    if orient(a, b, c) <= 0.0 {
        return Err(SplineShapeError::DegenerateContour);
    }
    triangles.push(last);
    Ok(triangles)
}
