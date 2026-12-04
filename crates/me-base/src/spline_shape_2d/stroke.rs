use glam::DVec2;

use super::{SplineRingVertex2D, SplineShapeParams2D, orient};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CornerJoinMode2D {
    ExactMiter,
    InnerClampedMiter,
    Bevel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeRails2D {
    pub inner: DVec2,
    pub outer: DVec2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CornerPatch2D {
    pub positions: [DVec2; 3],
    /// 0.0 for outer rail, 1.0 for inner rail.
    pub v: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CornerJoin2D {
    pub mode: CornerJoinMode2D,
    pub incoming: StrokeRails2D,
    pub outgoing: StrokeRails2D,
    /// Patches ordered by incoming then outgoing side, with matching positions and V values.
    pub patches: Option<[CornerPatch2D; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeEdge2D {
    pub start: StrokeRails2D,
    pub end: StrokeRails2D,
    /// CCW triples into `[start.outer, end.outer, end.inner, start.inner]`.
    pub triangles: [Option<[usize; 3]>; 2],
}

#[derive(Clone, Copy)]
struct Edge {
    delta: DVec2,
    length: f64,
    tangent: DVec2,
    normal: DVec2,
}

pub(super) fn build_stroke(ring: &[SplineRingVertex2D], params: SplineShapeParams2D) -> (Vec<f64>, Vec<CornerJoin2D>, Vec<StrokeEdge2D>) {
    let count = ring.len();
    let mut arc_lengths = Vec::with_capacity(count + 1);
    let mut distance = 0.0;
    arc_lengths.push(distance);
    let edges: Vec<_> = (0..count).map(|i| {
        let delta = ring[(i + 1) % count].position - ring[i].position;
        let length = delta.length();
        let tangent = delta / length;
        distance += length;
        arc_lengths.push(distance);
        Edge { delta, length, tangent, normal: DVec2::new(tangent.y, -tangent.x) }
    }).collect();
    let joins: Vec<_> = (0..count).map(|i| corner_join(ring[i], edges[(i + count - 1) % count], edges[i], params)).collect();
    let strips = (0..count).map(|i| {
        let start = joins[i].outgoing;
        let end = joins[(i + 1) % count].incoming;
        StrokeEdge2D { start, end, triangles: strip_triangles(start, end) }
    }).collect();
    (arc_lengths, joins, strips)
}

fn corner_join(vertex: SplineRingVertex2D, incoming: Edge, outgoing: Edge, params: SplineShapeParams2D) -> CornerJoin2D {
    let q = vertex.position;
    let half_width = 0.5 * f64::from(params.edge_width) * vertex.edge_scale;
    let offset = f64::from(params.edge_offset);
    let (inside, outside) = ((offset - 1.0) * half_width, (offset + 1.0) * half_width);
    let cosine = incoming.tangent.dot(outgoing.tangent).clamp(-1.0, 1.0);
    let sine = incoming.delta.perp_dot(outgoing.delta) / (incoming.length * outgoing.length);
    if sine.abs() <= 1.0e-9 && cosine > 0.0 {
        let rails = StrokeRails2D { inner: q + inside * outgoing.normal, outer: q + outside * outgoing.normal };
        return CornerJoin2D { mode: CornerJoinMode2D::ExactMiter, incoming: rails, outgoing: rails, patches: None };
    }

    let sum = incoming.normal + outgoing.normal;
    let sum_length = sum.length();
    // The sum can round to zero for nearly antiparallel tangents. Use the limiting direction.
    let (bisector, inv_miter) = if sum_length > 0.0 {
        (sum / sum_length, (0.5 * sum_length).min(1.0))
    } else {
        (incoming.tangent * sine.signum(), 0.5 * sine.abs())
    };
    let sin_half = if cosine >= 0.0 { sine.abs() / (2.0 * inv_miter) } else { ((1.0 - cosine) * 0.5).sqrt() };
    let convex = sine > 0.0;
    let (expanded, compressed) = if convex { (outside, inside) } else { (inside, outside) };
    // Scale the setback by 1/miter so clamping remains finite at an almost-flat foldback.
    let scaled_setback = compressed.abs() * sin_half;
    let half_length = 0.5 * incoming.length.min(outgoing.length);
    let limit = f64::from(params.miter_limit);
    let miter = 1.0 / inv_miter;
    let compressed_miter = miter.min(half_length / scaled_setback.max(1.0e-15 * inv_miter)).min(limit);
    let pivot = q + (compressed * compressed_miter) * bisector;
    let rails = |expanded| if convex {
        StrokeRails2D { inner: pivot, outer: expanded }
    } else {
        StrokeRails2D { inner: expanded, outer: pivot }
    };

    if miter <= limit {
        let mode = if scaled_setback <= half_length * inv_miter { CornerJoinMode2D::ExactMiter } else { CornerJoinMode2D::InnerClampedMiter };
        let rail = rails(q + (expanded * miter) * bisector);
        return CornerJoin2D { mode, incoming: rail, outgoing: rail, patches: None };
    }
    let a = q + expanded * incoming.normal;
    let b = q + expanded * outgoing.normal;
    let mid = (a + b) * 0.5;
    let patch = |a, b| {
        if convex {
            CornerPatch2D { positions: [pivot, a, b], v: [1.0, 0.0, 0.0] }
        } else {
            CornerPatch2D { positions: [pivot, b, a], v: [0.0, 1.0, 1.0] }
        }
    };
    let patches = (expanded.abs() > 1.0e-12).then(|| [patch(a, mid), patch(mid, b)]);
    CornerJoin2D { mode: CornerJoinMode2D::Bevel, incoming: rails(a), outgoing: rails(b), patches }
}

fn strip_triangles(start: StrokeRails2D, end: StrokeRails2D) -> [Option<[usize; 3]>; 2] {
    let quad = [start.outer, end.outer, end.inner, start.inner];
    let diagonal_a = [[0, 1, 2], [0, 2, 3]];
    let diagonal_b = [[0, 1, 3], [1, 2, 3]];
    let area = |indices: [usize; 3]| {
        let [a, b, c] = indices.map(|i| quad[i]);
        0.5 * orient(a, b, c)
    };
    let score = |[a, b]: [[usize; 3]; 2]| area(a).min(area(b));
    let indices = if score(diagonal_a) >= score(diagonal_b) { diagonal_a } else { diagonal_b };
    indices.map(|triangle| (area(triangle) > 1.0e-12).then_some(triangle))
}
