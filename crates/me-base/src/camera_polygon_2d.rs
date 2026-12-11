//! Camera viewport confinement against a strictly convex world-XY contour.

use glam::DVec2;
use std::fmt;

pub const MAX_POLYGON_VERTICES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolygonError {
    VertexCount(usize),
    NonFinite { vertex: usize, axis: usize },
    Duplicate { first: usize, second: usize },
    ShortEdge(usize),
    IntersectingEdges { first: usize, second: usize, count: usize },
    ZeroArea,
    Collinear(usize),
    Backtracking(usize),
    Concave(usize),
}

impl PolygonError {
    /// Author indices for locating the problem. Edge indices refer to their first vertex.
    pub fn vertices(self, count: usize) -> Vec<usize> {
        match self {
            Self::VertexCount(_) | Self::ZeroArea => vec![],
            Self::NonFinite { vertex, .. } => vec![vertex],
            Self::Duplicate { first, second } => vec![first, second],
            Self::ShortEdge(edge) => vec![edge, (edge + 1) % count],
            Self::IntersectingEdges { first, second, .. } => vec![first, (first + 1) % count, second, (second + 1) % count],
            Self::Collinear(vertex) | Self::Backtracking(vertex) | Self::Concave(vertex) =>
                vec![vertex, (vertex + count - 1) % count, (vertex + 1) % count],
        }
    }
}

impl fmt::Display for PolygonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::VertexCount(n) => write!(f, "Add 3 to 64 vertices or use Set From Current View ({n} vertices)"),
            Self::NonFinite { vertex, axis } => write!(f, "Vertex #{} {} needs a finite coordinate", vertex + 1, ["X", "Y"][axis]),
            Self::Duplicate { first, second } => write!(f, "Vertices #{} and #{} coincide", first + 1, second + 1),
            Self::ShortEdge(edge) => write!(f, "Edge starting at #{} is too short", edge + 1),
            Self::IntersectingEdges { first, second, count } => write!(f, "Edges #{}–#{} and #{}–#{} intersect", first + 1, (first + 1) % count + 1, second + 1, (second + 1) % count + 1),
            Self::ZeroArea => write!(f, "Polygon area is zero"),
            Self::Collinear(vertex) => write!(f, "Vertex #{} is collinear with its neighbors", vertex + 1),
            Self::Backtracking(vertex) => write!(f, "Edges fold back at vertex #{}", vertex + 1),
            Self::Concave(vertex) => write!(f, "Vertex #{} forms a concave corner", vertex + 1),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PolygonViewport2D {
    pub half: [f64; 2],
    pub right: [f64; 2],
    pub up: [f64; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct PolygonSolution {
    pub center: [f64; 2],
    pub max_overflow: f64,
    pub too_large: bool,
}

#[derive(Clone, Copy, Debug)]
struct Edge {
    normal: DVec2,
    bound: f64,
}

#[derive(Debug)]
pub struct ConvexPolygon2D {
    origin: DVec2,
    vertices: Vec<DVec2>,
    edges: Vec<Edge>,
    centroid: DVec2,
    scale: f64,
}

impl ConvexPolygon2D {
    pub fn new(authored: &[[f32; 2]]) -> Result<Self, PolygonError> {
        let count = authored.len();
        if !(3..=MAX_POLYGON_VERTICES).contains(&count) { return Err(PolygonError::VertexCount(count)); }
        for (vertex, point) in authored.iter().enumerate() {
            if let Some(axis) = point.iter().position(|value| !value.is_finite()) {
                return Err(PolygonError::NonFinite { vertex, axis });
            }
        }
        let to_point = |point: [f32; 2]| DVec2::new(f64::from(point[0]), f64::from(point[1]));
        let origin = to_point(authored[0]);
        let mut vertices: Vec<_> = authored.iter().map(|&point| to_point(point) - origin).collect();
        let scale = vertices.iter().fold(DVec2::ZERO, |min, &point| min.min(point));
        let scale = (vertices.iter().fold(DVec2::ZERO, |max, &point| max.max(point)) - scale).max_element();
        let length_tol = scale * 1e-12;
        let area_tol = length_tol * scale;
        let next = |index| (index + 1) % count;
        for first in 0..count {
            for second in first + 1..count {
                if vertices[first] == vertices[second] { return Err(PolygonError::Duplicate { first, second }); }
            }
            if vertices[first].distance(vertices[next(first)]) <= length_tol { return Err(PolygonError::ShortEdge(first)); }
        }
        for first in 0..count {
            for second in first + 2..count {
                if next(second) != first && segments_intersect(vertices[first], vertices[next(first)], vertices[second], vertices[next(second)], length_tol, area_tol) {
                    return Err(PolygonError::IntersectingEdges { first, second, count });
                }
            }
        }
        let mut area = 0.0;
        let mut centroid = DVec2::ZERO;
        for index in 0..count {
            let (a, b) = (vertices[index], vertices[next(index)]);
            let cross = a.perp_dot(b);
            area += cross;
            centroid += (a + b) * cross;
        }
        if area.abs() <= area_tol { return Err(PolygonError::ZeroArea); }
        for vertex in 0..count {
            let before = vertices[vertex] - vertices[(vertex + count - 1) % count];
            let after = vertices[next(vertex)] - vertices[vertex];
            let turn = before.perp_dot(after);
            if turn.abs() <= area_tol {
                return Err(if before.dot(after) < 0.0 { PolygonError::Backtracking(vertex) } else { PolygonError::Collinear(vertex) });
            }
            if turn.signum() != area.signum() { return Err(PolygonError::Concave(vertex)); }
        }
        // Keep the author indices for validation and normalize only the geometry used by the solver.
        if area < 0.0 { vertices.reverse(); }
        let edges = (0..count).map(|index| {
            let a = vertices[index];
            let normal = -(vertices[next(index)] - a).perp().normalize();
            Edge { normal, bound: normal.dot(a) }
        }).collect();
        Ok(Self { origin, vertices, edges, centroid: centroid / (3.0 * area), scale })
    }

    pub fn solve(&self, view: PolygonViewport2D, center: [f64; 2]) -> PolygonSolution {
        let right = DVec2::from_array(view.right) * view.half[0];
        let up = DVec2::from_array(view.up) * view.half[1];
        let candidate = DVec2::from_array(center) - self.origin;
        let insets: Vec<_> = self.edges.iter().map(|edge| edge.normal.dot(right).abs() + edge.normal.dot(up).abs()).collect();
        let tolerance = 32.0 * f64::EPSILON * self.scale.max(view.half[0]).max(view.half[1]);
        let overflow = |point: DVec2| self.edges.iter().zip(&insets)
            .map(|(edge, inset)| edge.normal.dot(point) - edge.bound + inset).fold(0.0, f64::max);
        let solution = |point: DVec2, too_large| PolygonSolution {
            center: (point + self.origin).to_array(), max_overflow: overflow(point), too_large,
        };
        if overflow(candidate) <= tolerance { return solution(candidate, false); }
        let feasible = self.clip(&insets, tolerance);
        if !feasible.is_empty() { return solution(project(candidate, &feasible), false); }

        // The centroid is a finite witness at the upper bound. Bisection finds the first
        // feasible expansion; projecting that same centroid supplies the deterministic tie-break.
        let mut low = 0.0;
        let mut high = overflow(self.centroid);
        let mut best = vec![self.centroid];
        for _ in 0..64 {
            let mid = low + (high - low) * 0.5;
            if mid == low || mid == high { break; }
            let feasible = self.clip(&insets, mid);
            if feasible.is_empty() { low = mid; }
            else { high = mid; best = feasible; }
        }
        let point = if overflow(self.centroid) <= high { self.centroid } else { project(self.centroid, &best) };
        solution(point, true)
    }

    fn clip(&self, insets: &[f64], expansion: f64) -> Vec<DVec2> {
        // Bound the relaxed feasible set by expanding the original contour around its
        // centroid until every enclosing half-plane contains the corresponding relaxed one.
        let scale = self.edges.iter().zip(insets).fold(1.0_f64, |scale, (edge, inset)| {
            let distance = edge.bound - edge.normal.dot(self.centroid);
            scale.max(1.0 + (expansion - inset) / distance)
        });
        let mut ring: Vec<_> = self.vertices.iter().map(|&point| self.centroid + (point - self.centroid) * scale).collect();
        let mut next = Vec::with_capacity(ring.len() + 1);
        for (edge, inset) in self.edges.iter().zip(insets) {
            let bound = edge.bound + (expansion - inset);
            let Some(&last) = ring.last() else { break; };
            let mut a = last;
            let mut da = edge.normal.dot(a) - bound;
            for &b in &ring {
                let db = edge.normal.dot(b) - bound;
                if (da <= 0.0) != (db <= 0.0) { next.push(a.lerp(b, da / (da - db))); }
                if db <= 0.0 { next.push(b); }
                a = b;
                da = db;
            }
            std::mem::swap(&mut ring, &mut next);
            next.clear();
        }
        ring
    }
}

fn project(point: DVec2, ring: &[DVec2]) -> DVec2 {
    let mut best = ring[0];
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let edge = b - a;
        let length = edge.length_squared();
        if length == 0.0 { continue; }
        let nearest = a + edge * ((point - a).dot(edge) / length).clamp(0.0, 1.0);
        if point.distance_squared(nearest) < point.distance_squared(best) { best = nearest; }
    }
    best
}

fn segments_intersect(a: DVec2, b: DVec2, c: DVec2, d: DVec2, length_tol: f64, area_tol: f64) -> bool {
    let orient = |a: DVec2, b: DVec2, p: DVec2| {
        let area = (b - a).perp_dot(p - a);
        if area.abs() <= area_tol { 0.0 } else { area.signum() }
    };
    let touches = |a: DVec2, b: DVec2, p: DVec2| {
        (p - a.min(b)).min_element() >= -length_tol && (p - a.max(b)).max_element() <= length_tol
    };
    let [abc, abd, cda, cdb] = [orient(a,b,c), orient(a,b,d), orient(c,d,a), orient(c,d,b)];
    (abc * abd < 0.0 && cda * cdb < 0.0)
        || (abc == 0.0 && touches(a, b, c)) || (abd == 0.0 && touches(a, b, d))
        || (cda == 0.0 && touches(c, d, a)) || (cdb == 0.0 && touches(c, d, b))
}

#[cfg(test)]
#[path = "camera_polygon_2d_tests.rs"]
mod tests;
