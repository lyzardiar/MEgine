use super::ColliderDistance2D;
use me_base::Vec2;
use rapier2d::glamx::glam::DVec2;
use robust::{Coord, orient2d};
use std::cmp::Ordering;

// The filled shape is a convex core dilated by a disk. Keep translation
// separate so small cores and their relative motion survive large world offsets.
pub(super) struct DistanceShape {
    origin: DVec2,
    vertices: Vec<DVec2>,
    radius: f64,
}

impl DistanceShape {
    pub(super) fn new(origin: DVec2, vertices: Vec<DVec2>, radius: f64) -> Option<Self> {
        (origin.is_finite() && radius.is_finite() && radius >= 0.0 && !vertices.is_empty() && vertices.iter().all(|p| p.is_finite()))
            .then_some(Self { origin, vertices, radius })
    }
}

#[derive(Clone, Copy)]
struct HullVertex {
    point: DVec2,
    a: DVec2,
    b: DVec2,
}

pub(super) fn distance(a: &DistanceShape, b: &DistanceShape) -> ColliderDistance2D {
    let hull = difference_hull(a, b);
    let target = a.origin - b.origin;
    let inside = hull.len() >= 3 && hull_edges(&hull).all(|(start, end)| turn(start.point, end.point, target) >= 0.0);
    let nearest = nearest_feature(&hull, target, inside);
    let core_distance = if inside { -nearest.length } else { nearest.length };
    // Subtract the larger radius first to retain the smaller radius when the
    // core gap is exactly the size of the larger radius.
    let distance = (core_distance - a.radius.max(b.radius)) - a.radius.min(b.radius);
    let (core_a, core_b) = nearest.witnesses();
    let point_a = a.origin + (core_a - nearest.normal * a.radius);
    let point_b = b.origin + (core_b + nearest.normal * b.radius);
    let limit = f64::from(f32::MAX);
    if !distance.is_finite() || distance.abs() > limit || !point_a.is_finite() || point_a.abs().max_element() > limit || !point_b.is_finite() || point_b.abs().max_element() > limit {
        return ColliderDistance2D::default();
    }
    let as_vec2 = |p: DVec2| Vec2::new(p.x as f32, p.y as f32);
    let rounded = distance as f32;
    let output_distance = if distance == 0.0 { 0.0 } else if rounded == 0.0 { f32::from_bits(1).copysign(rounded) } else { rounded };
    ColliderDistance2D {
        is_valid: true,
        is_overlapped: distance < 0.0,
        point_a: as_vec2(point_a),
        point_b: as_vec2(if distance == 0.0 { point_a } else { point_b }),
        normal: as_vec2(nearest.normal),
        distance: output_distance,
    }
}

fn lex(a: DVec2, b: DVec2) -> Ordering {
    a.x.partial_cmp(&b.x).unwrap().then_with(|| a.y.partial_cmp(&b.y).unwrap())
}

fn turn(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    let coord = |p: DVec2| Coord { x: p.x, y: p.y };
    orient2d(coord(a), coord(b), coord(c))
}

fn difference_hull(a: &DistanceShape, b: &DistanceShape) -> Vec<HullVertex> {
    let mut points: Vec<_> = a.vertices.iter().flat_map(|&a| b.vertices.iter().map(move |&b| HullVertex { point: b - a, a, b })).collect();
    me_base::sort::sort_unstable_by(&mut points, |a, b| lex(a.point, b.point).then_with(|| lex(a.a, b.a)).then_with(|| lex(a.b, b.b)));
    points.dedup_by_key(|v| v.point);
    if points.len() <= 2 { return points; }
    let mut hull = Vec::with_capacity(points.len());
    append_hull_chain(&mut hull, points.iter().copied());
    hull.pop();
    append_hull_chain(&mut hull, points.into_iter().rev());
    hull.pop();
    hull
}

fn append_hull_chain(hull: &mut Vec<HullVertex>, points: impl Iterator<Item = HullVertex>) {
    let start = hull.len();
    for p in points {
        while hull.len() >= start + 2 {
            if turn(hull[hull.len() - 2].point, hull[hull.len() - 1].point, p.point) > 0.0 { break; }
            hull.pop();
        }
        hull.push(p);
    }
}

fn hull_edges(hull: &[HullVertex]) -> impl Iterator<Item = (HullVertex, HullVertex)> + '_ {
    hull.iter().copied().zip(hull.iter().copied().cycle().skip(1))
}

struct NearestFeature {
    length: f64,
    normal: DVec2,
    start: HullVertex,
    end: HullVertex,
    t: f64,
}

impl NearestFeature {
    fn vertex(vertex: HullVertex, target: DVec2, inside: bool, zero_normal: DVec2) -> Self {
        let delta = vertex.point - target;
        let length = delta.length();
        let normal = if length == 0.0 { zero_normal } else { delta / if inside { length } else { -length } };
        Self { length, normal, start: vertex, end: vertex, t: 0.0 }
    }

    fn witnesses(&self) -> (DVec2, DVec2) {
        if self.t == 0.0 { return (self.start.a, self.start.b); }

        // Both support faces can contribute to a single hull edge. Split its
        // tangential displacement so that the witness on A is lexically first.
        let span_a = (self.end.a - self.start.a).length();
        let span_b = (self.end.b - self.start.b).length();
        let shift = self.t * (span_a + span_b);
        let shift_a = if lex(self.end.a, self.start.a).is_lt() { shift.min(span_a) } else { (shift - span_b).max(0.0) };
        let fraction_a = if span_a == 0.0 { 0.0 } else { (shift_a / span_a).clamp(0.0, 1.0) };
        let fraction_b = if span_b == 0.0 { 0.0 } else { ((shift - shift_a) / span_b).clamp(0.0, 1.0) };
        (self.start.a.lerp(self.end.a, fraction_a), self.start.b.lerp(self.end.b, fraction_b))
    }
}

fn nearest_feature(hull: &[HullVertex], target: DVec2, inside: bool) -> NearestFeature {
    if hull.len() == 1 { return NearestFeature::vertex(hull[0], target, inside, DVec2::X); }
    // At a vertex coinciding with the target, +X is lexically first if it
    // supports the hull. Otherwise the two edges bound the normal cone.
    let supports_x = hull.iter().all(|v| v.point.x <= target.x);
    hull_edges(hull).map(|(start, end)| {
        let edge = end.point - start.point;
        let edge_length = edge.length();
        let normal = DVec2::new(edge.y, -edge.x) / edge_length;
        let t = edge.dot(target - start.point) / edge.length_squared();
        if t <= 0.0 || t >= 1.0 {
            let vertex = if t <= 0.0 { start } else { end };
            NearestFeature::vertex(vertex, target, inside, if supports_x { DVec2::X } else { normal })
        } else {
            let length = turn(start.point, end.point, target).abs() / edge_length;
            NearestFeature { length, normal, start, end, t }
        }
    }).min_by(|a, b| a.length.total_cmp(&b.length).then_with(|| lex(b.normal, a.normal))).unwrap()
}
