//! Shared authoring validation, deterministic decomposition, and planar mapping.

use crate::MIN_COLLIDER_SIZE_2D;
use me_base::{Mat4, Vec2};
use std::collections::BTreeMap;

pub const MIN_POLYGON_VERTICES: usize = 3;
pub const MAX_POLYGON_VERTICES: usize = 64;
pub const MAX_MULTIPOLYGON_PATHS: usize = 16;
pub const DEFAULT_POLYGON_VERTICES: [[f32; 2]; 4] = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolygonError {
    PathCount { count: usize },
    VertexCount { count: usize },
    NonFiniteVertex { vertex: usize },
    ShortEdge { edge: usize },
    DuplicateVertices { vertices: [usize; 2] },
    IntersectingEdges { edges: [usize; 2] },
    AreaTooSmall,
    DecompositionFailed,
}

impl PolygonError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::PathCount { .. } => "path_count",
            Self::VertexCount { .. } => "vertex_count",
            Self::NonFiniteVertex { .. } => "non_finite_vertex",
            Self::ShortEdge { .. } => "short_edge",
            Self::DuplicateVertices { .. } => "duplicate_vertices",
            Self::IntersectingEdges { .. } => "intersecting_edges",
            Self::AreaTooSmall => "area_too_small",
            Self::DecompositionFailed => "decomposition_failed",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValidatedPolygon {
    /// Full counterclockwise boundary, starting at the lexicographically smallest XY.
    vertices: Vec<[f32; 2]>,
    /// Author indices for the full boundary's vertices and forward edges.
    author_vertices: Vec<usize>,
    author_edges: Vec<usize>,
    pieces: Vec<PolygonPiece>,
}

impl ValidatedPolygon {
    pub fn vertices(&self) -> &[[f32; 2]] { &self.vertices }
    pub fn author_vertices(&self) -> &[usize] { &self.author_vertices }
    pub fn author_edges(&self) -> &[usize] { &self.author_edges }
    pub fn pieces(&self) -> &[PolygonPiece] { &self.pieces }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PolygonPiece {
    /// Counterclockwise indices into the normalized boundary.
    pub vertex_indices: Vec<usize>,
    /// One entry per directed edge, including the closing edge.
    pub edges: Vec<PolygonEdge>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PolygonEdge {
    /// Author edge indices in traversal order. Convex pieces can span collinear author edges.
    Boundary(Vec<usize>),
    Internal,
}

/// Validates in author order and builds a separate normalized solve outline.
pub fn validate_polygon(vertices: &[[f32; 2]]) -> Result<ValidatedPolygon, PolygonError> {
    validate(vertices, f64::from(MIN_COLLIDER_SIZE_2D), 1e-8)
}

/// Validates a multi-contour polygon: requires `1..=MAX_MULTIPOLYGON_PATHS` valid paths.
pub fn validate_multi_polygon(paths: &[Vec<[f32; 2]>]) -> Result<(), PolygonError> {
    if !(1..=MAX_MULTIPOLYGON_PATHS).contains(&paths.len()) {
        return Err(PolygonError::PathCount { count: paths.len() });
    }
    for path in paths {
        validate_polygon(path)?;
    }
    Ok(())
}

pub(crate) fn validate_multi_polygon_parts(paths: &[Vec<[f32; 2]>]) -> Result<Vec<ValidatedPolygon>, PolygonError> {
    if !(1..=MAX_MULTIPOLYGON_PATHS).contains(&paths.len()) {
        return Err(PolygonError::PathCount { count: paths.len() });
    }
    paths.iter().map(|path| validate_polygon(path)).collect()
}

/// Validates and decomposes every path in a multi-polygon, offsetting each path's
/// `vertex_indices` by the cumulative normalized vertex count of preceding paths.
pub fn decompose_multi_polygon(paths: &[Vec<[f32; 2]>]) -> Result<Vec<PolygonPiece>, PolygonError> {
    let parts = validate_multi_polygon_parts(paths)?;
    let mut all_pieces = Vec::new();
    let mut vertex_offset = 0usize;
    for part in parts {
        for piece in part.pieces {
            all_pieces.push(PolygonPiece {
                vertex_indices: piece.vertex_indices.into_iter().map(|idx| idx + vertex_offset).collect(),
                edges: piece.edges,
            });
        }
        vertex_offset += part.vertices.len();
    }
    Ok(all_pieces)
}

type Point = [f64; 2];

fn validate(vertices: &[[f32; 2]], min_edge: f64, min_area: f64) -> Result<ValidatedPolygon, PolygonError> {
    let n = vertices.len();
    if !(MIN_POLYGON_VERTICES..=MAX_POLYGON_VERTICES).contains(&n) { return Err(PolygonError::VertexCount { count: n }); }
    let mut points = Vec::with_capacity(n);
    for (vertex, point) in vertices.iter().enumerate() {
        if !point.iter().all(|v| v.is_finite()) { return Err(PolygonError::NonFiniteVertex { vertex }); }
        points.push(point.map(f64::from));
    }
    let short = |a, b| {
        let [x, y] = sub(points[a], points[b]);
        let length_sq = x * x + y * y;
        length_sq == 0.0 || length_sq < min_edge * min_edge
    };
    for i in 0..n {
        if short(i, (i + 1) % n) { return Err(PolygonError::ShortEdge { edge: i }); }
    }
    for i in 0..n {
        for j in i + 1..n {
            if j != i + 1 && (j + 1) % n != i && short(i, j) {
                return Err(PolygonError::DuplicateVertices { vertices: [i, j] });
            }
        }
    }
    for i in 0..n {
        for j in i + 1..n {
            if edges_conflict(&points, [i, (i + 1) % n], [j, (j + 1) % n]) {
                return Err(PolygonError::IntersectingEdges { edges: [i, j] });
            }
        }
    }

    let mut author_vertices: Vec<_> = (0..n).collect();
    let area = area_twice(&points, &author_vertices);
    if area == 0.0 || area.abs() < 2.0 * min_area { return Err(PolygonError::AreaTooSmall); }
    let ccw = area > 0.0;
    if !ccw { author_vertices.reverse(); }
    let first = (0..n).min_by(|&i, &j| points[author_vertices[i]].partial_cmp(&points[author_vertices[j]]).unwrap()).unwrap();
    author_vertices.rotate_left(first);
    let author_edges = (0..n).map(|i| author_vertices[if ccw { i } else { (i + 1) % n }]).collect::<Vec<_>>();
    let points: Vec<_> = author_vertices.iter().map(|&i| points[i]).collect();
    let vertices = author_vertices.iter().map(|&i| vertices[i]).collect();
    let pieces = decompose(&points, &author_edges, area.abs()).ok_or(PolygonError::DecompositionFailed)?;
    Ok(ValidatedPolygon { vertices, author_vertices, author_edges, pieces })
}

fn sub(a: Point, b: Point) -> Point { [a[0] - b[0], a[1] - b[1]] }

fn cross(a: Point, b: Point, c: Point) -> f64 {
    let [x, y] = sub(b, a);
    let [u, v] = sub(c, a);
    x * v - y * u
}

fn area_twice(points: &[Point], indices: &[usize]) -> f64 {
    indices[1..].windows(2).map(|pair| cross(points[indices[0]], points[pair[0]], points[pair[1]])).sum()
}

fn on_segment(a: Point, b: Point, p: Point) -> bool {
    (0..2).all(|i| (a[i].min(b[i])..=a[i].max(b[i])).contains(&p[i]))
}

fn edges_conflict(points: &[Point], [a, b]: [usize; 2], [c, d]: [usize; 2]) -> bool {
    if let Some(shared) = [a, b].into_iter().find(|v| *v == c || *v == d) {
        let s = points[shared];
        let p = points[if a == shared { b } else { a }];
        let q = points[if c == shared { d } else { c }];
        return cross(s, p, q) == 0.0 && (on_segment(s, p, q) || on_segment(s, q, p));
    }
    let (a, b, c, d) = (points[a], points[b], points[c], points[d]);
    let (ac, ad, ca, cb) = (cross(a, b, c), cross(a, b, d), cross(c, d, a), cross(c, d, b));
    let opposite = |x, y| (x < 0.0 && y > 0.0) || (x > 0.0 && y < 0.0);
    (opposite(ac, ad) && opposite(ca, cb)) || (ac == 0.0 && on_segment(a, b, c)) || (ad == 0.0 && on_segment(a, b, d))
        || (ca == 0.0 && on_segment(c, d, a)) || (cb == 0.0 && on_segment(c, d, b))
}

fn edges(indices: &[usize]) -> impl Iterator<Item = (usize, usize)> + '_ {
    indices.iter().copied().zip(indices.iter().copied().cycle().skip(1))
}

fn decompose(points: &[Point], author_edges: &[usize], area: f64) -> Option<Vec<PolygonPiece>> {
    let n = points.len();
    let turns: Vec<_> = (0..n).map(|i| cross(points[(i + n - 1) % n], points[i], points[(i + 1) % n])).collect();
    let convex = turns.iter().all(|&turn| turn >= 0.0);
    let pieces = if convex {
        vec![(0..n).filter(|&i| turns[i] > 0.0).collect()]
    } else {
        triangulate(points)?
    };
    // Ear checks keep each cut inside the remaining outline, leaving disjoint
    // interiors. Check the resulting directed topology and area before publication.
    let mut interior = BTreeMap::<(usize, usize), [usize; 2]>::new();
    let mut covered = vec![false; n];
    let mut total_area = 0.0;
    let mut result = Vec::with_capacity(pieces.len());
    for vertex_indices in pieces {
        if vertex_indices.len() < 3 { return None; }
        let piece_area = area_twice(points, &vertex_indices);
        if piece_area <= 0.0 { return None; }
        total_area += piece_area;
        let mut piece_edges = Vec::with_capacity(vertex_indices.len());
        for (a, b) in edges(&vertex_indices) {
            if convex || (a + 1) % n == b {
                let mut author_run = Vec::new();
                let mut i = a;
                while i != b {
                    if std::mem::replace(&mut covered[i], true) { return None; }
                    author_run.push(author_edges[i]);
                    i = (i + 1) % n;
                }
                piece_edges.push(PolygonEdge::Boundary(author_run));
            } else {
                interior.entry((a.min(b), a.max(b))).or_default()[usize::from(a > b)] += 1;
                piece_edges.push(PolygonEdge::Internal);
            }
        }
        result.push(PolygonPiece { vertex_indices, edges: piece_edges });
    }
    (covered.into_iter().all(|edge| edge) && interior.values().all(|counts| *counts == [1, 1])
        && (total_area - area).abs() <= 1e-10 * (total_area + area)).then_some(result)
}

fn triangulate(points: &[Point]) -> Option<Vec<Vec<usize>>> {
    let mut remaining: Vec<_> = (0..points.len()).collect();
    let mut pieces = Vec::with_capacity(points.len() - 2);
    while remaining.len() > 3 {
        let n = remaining.len();
        let (ear, triangle) = (0..n).find_map(|i| {
            let [a, b, c] = [remaining[(i + n - 1) % n], remaining[i], remaining[(i + 1) % n]];
            let p = points[a];
            let q = points[b];
            let r = points[c];
            if cross(p, q, r) <= 0.0 { return None; }
            if remaining.iter().copied().filter(|v| ![a, b, c].contains(v)).any(|v| {
                let s = points[v];
                cross(p, q, s) >= 0.0 && cross(q, r, s) >= 0.0 && cross(r, p, s) >= 0.0
            }) { return None; }
            if edges(&remaining).any(|(u, v)| edges_conflict(points, [a, c], [u, v])) { return None; }
            // A non-crossing diagonal between the neighbors of a convex empty ear
            // lies inside: locally it is on the interior side of both ear edges.
            Some((i, vec![a, b, c]))
        })?;
        pieces.push(triangle);
        remaining.remove(ear);
    }
    pieces.push(remaining);
    Some(pieces)
}

/// The shared 2D approximation of an entity world transform and collider offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolygonMapping {
    translation: Vec2,
    x_axis: Point,
    angle: f32,
    signed_scale: Vec2,
    offset: Vec2,
    scaled_offset: Vec2,
}

impl PolygonMapping {
    pub fn from_world(world: Mat4, offset: [f32; 2]) -> Option<Self> {
        let offset = Vec2::from_array(offset);
        if !world.is_finite() || !offset.is_finite() { return None; }
        let x = world.x_axis.truncate().truncate().as_dvec2();
        let y = world.y_axis.truncate().truncate().as_dvec2();
        let (sx, sy) = (x.length(), y.length());
        if sx < f64::from(MIN_COLLIDER_SIZE_2D) || sy < f64::from(MIN_COLLIDER_SIZE_2D) { return None; }
        let x_axis = x / sx;
        let det = x_axis.perp_dot(y / sy);
        if det.abs() < 1e-4 { return None; }
        let signed_scale = Vec2::new(sx as f32, (sy * det.signum()) as f32);
        let scaled_offset = signed_scale * offset;
        if !signed_scale.is_finite() || !scaled_offset.is_finite() { return None; }
        let mapping = Self {
            translation: world.w_axis.truncate().truncate(), x_axis: x_axis.to_array(),
            angle: x.y.atan2(x.x) as f32, signed_scale, offset, scaled_offset,
        };
        mapping.author_to_world([0.0; 2]).map(|_| mapping)
    }

    pub fn translation(self) -> Vec2 { self.translation }
    pub fn angle(self) -> f32 { self.angle }
    pub fn signed_scale(self) -> Vec2 { self.signed_scale }
    /// Collider center offset in the pose's unrotated solve frame.
    pub fn scaled_offset(self) -> Vec2 { self.scaled_offset }

    pub fn author_to_world(self, vertex: [f32; 2]) -> Option<Vec2> {
        let [x, y] = ((Vec2::from_array(vertex).as_dvec2() + self.offset.as_dvec2()) * self.signed_scale.as_dvec2()).to_array();
        let [cos, sin] = self.x_axis;
        let p = self.translation.as_dvec2();
        let point = Vec2::new((p.x + (cos * x - sin * y)) as f32, (p.y + (sin * x + cos * y)) as f32);
        point.is_finite().then_some(point)
    }

    pub fn world_to_author(self, point: Vec2) -> Option<[f32; 2]> {
        let [x, y] = (point.as_dvec2() - self.translation.as_dvec2()).to_array();
        let [cos, sin] = self.x_axis;
        let offset = self.offset.as_dvec2();
        let result = Vec2::new(((cos * x + sin * y) / f64::from(self.signed_scale.x) - offset.x) as f32,
            ((-sin * x + cos * y) / f64::from(self.signed_scale.y) - offset.y) as f32);
        result.is_finite().then(|| result.to_array())
    }

    /// Applies the signed scale and renormalizes solver geometry after f32 rounding.
    /// Pieces are relative to the collider center. Use `scaled_offset` for its pose.
    pub fn solver_polygon(self, polygon: &ValidatedPolygon) -> Result<ValidatedPolygon, PolygonError> {
        let mut vertices = vec![[0.0; 2]; polygon.vertices.len()];
        for (&vertex, &author) in polygon.vertices.iter().zip(&polygon.author_vertices) {
            vertices[author] = (Vec2::from_array(vertex) * self.signed_scale).to_array();
        }
        validate(&vertices, 0.0, f64::from(f32::from_bits(1)))
    }
}

#[cfg(test)]
mod tests;
