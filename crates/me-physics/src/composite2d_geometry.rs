//! World-space union geometry for static Composite Collider 2D.

use crate::{ColliderShape2D, EffectiveCollider2D};
use me_base::Vec2;
use rapier2d::{glamx::glam::DVec2, prelude::{Pose, SharedShape}};
use std::{collections::BTreeMap, fmt};

mod fill;
mod union;
use union::pairs;

const MAX_SOURCES: usize = 64;
const MAX_INPUT_EDGES: usize = 8192;
const MAX_CURVE_SEGMENTS: usize = 256;
const CURVE_ERROR: f64 = 0.001;

#[derive(Clone, Debug, PartialEq)]
pub struct CompositeRing2D {
    pub vertices: Vec<[f32; 2]>,
    pub is_hole: bool,
    pub island: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompositeBuildError2D {
    NoSources,
    SourceLimit { count: usize },
    EdgeLimit { count: usize },
    InvalidSource { source: usize },
    CurveLimit { source: usize },
    GridRange { source: usize },
    QuantizedSourceTopology { source: usize },
    EmptyUnion,
    BoundaryTopology,
    RuntimeTopology,
    Decomposition,
    AreaMismatch,
    SolverShape,
}

impl CompositeBuildError2D {
    pub const fn code(self) -> &'static str {
        match self {
            Self::NoSources => "no_sources",
            Self::SourceLimit { .. } => "source_limit",
            Self::EdgeLimit { .. } => "edge_limit",
            Self::InvalidSource { .. } => "invalid_source",
            Self::CurveLimit { .. } => "curve_limit",
            Self::GridRange { .. } => "grid_range",
            Self::QuantizedSourceTopology { .. } => "quantized_source_topology",
            Self::EmptyUnion => "empty_union",
            Self::BoundaryTopology => "boundary_topology",
            Self::RuntimeTopology => "runtime_topology",
            Self::Decomposition => "decomposition",
            Self::AreaMismatch => "area_mismatch",
            Self::SolverShape => "solver_shape",
        }
    }
}

impl fmt::Display for CompositeBuildError2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::SourceLimit { count } => write!(f, "{count} composite sources exceed {MAX_SOURCES}"),
            Self::EdgeLimit { count } => write!(f, "{count} composite input edges exceed {MAX_INPUT_EDGES}"),
            Self::InvalidSource { source } => write!(f, "invalid effective composite source {source}"),
            Self::CurveLimit { source } => write!(f, "composite source {source} exceeds {MAX_CURVE_SEGMENTS} curve segments"),
            Self::GridRange { source } => write!(f, "composite source {source} is outside the representable input grid"),
            Self::QuantizedSourceTopology { source } => write!(f, "quantization invalidates composite source {source}"),
            issue => f.write_str(issue.code()),
        }
    }
}

impl std::error::Error for CompositeBuildError2D {}
type Error = CompositeBuildError2D;

pub struct CompositeGeometry2D {
    rings: Vec<CompositeRing2D>,
    area: f64,
    outline: Vec<BoundaryEdge>,
    pieces: Vec<Vec<PieceEdge>>,
    shape: SharedShape,
}

impl CompositeGeometry2D {
    /// Takes effective world shapes in stable source order. Polygon vertices already include signed scale.
    /// The returned solver shape, ring vertices and contact anchors all use world XY at identity pose.
    pub fn build(sources: &[EffectiveCollider2D]) -> Result<Self, Error> {
        if sources.is_empty() { return Err(Error::NoSources); }
        if sources.len() > MAX_SOURCES { return Err(Error::SourceLimit { count: sources.len() }); }
        // Whole world units translate by an even number of grid cells, preserving ties-to-even.
        let origin = sources.iter().filter(|source| source.center.is_finite()).map(|source| source.center.as_dvec2())
            .reduce(DVec2::min).unwrap_or(DVec2::ZERO).round();
        let mut input = Vec::with_capacity(sources.len());
        let mut count = 0;
        for (i, source) in sources.iter().enumerate() {
            for points in effective_outlines(source, i, origin)? {
                count += points.len();
                if count > MAX_INPUT_EDGES { return Err(Error::EdgeLimit { count }); }
                input.push(points);
            }
        }
        let (exact, rings) = union::outlines(input)?;
        let (points, rings) = fill::runtime_rings(&exact, rings, origin)?;
        let (area, pieces) = fill::decompose(&points, &rings)?;

        let mut outline = Vec::new();
        let mut boundary = BTreeMap::new();
        for ring in &rings {
            let start = outline.len();
            let count = ring.indices.len();
            for (index, (a, b)) in pairs(&ring.indices).enumerate() {
                boundary.insert((a, b), start + index);
                outline.push(BoundaryEdge { edge: Edge::new(points[a], points[b]), previous: start + (index + count - 1) % count, next: start + (index + 1) % count });
            }
        }
        let mut shapes = Vec::with_capacity(pieces.len());
        let mut piece_edges = Vec::with_capacity(pieces.len());
        for piece in &pieces {
            let shape = SharedShape::convex_polyline_unmodified(piece.iter().map(|&id| points[id]).collect()).ok_or(Error::SolverShape)?;
            shapes.push((Pose::IDENTITY, shape));
            piece_edges.push(pairs(piece).map(|(a, b)| PieceEdge { edge: Edge::new(points[a], points[b]), boundary: boundary.get(&(a, b)).copied() }).collect());
        }
        let shape = if shapes.len() == 1 { shapes.pop().unwrap().1 } else { SharedShape::compound(shapes) };
        let mass = shape.mass_properties(1.0);
        if !mass.mass().is_finite() || mass.mass() <= 0.0 || !mass.local_com.is_finite() || !mass.principal_inertia().is_finite() {
            return Err(Error::SolverShape);
        }
        let rings = rings.into_iter().map(|ring| CompositeRing2D {
            vertices: ring.indices.into_iter().map(|id| points[id].to_array()).collect(), is_hole: ring.is_hole, island: ring.island,
        }).collect();
        Ok(Self { rings, area, outline, pieces: piece_edges, shape })
    }

    pub fn rings(&self) -> &[CompositeRing2D] { &self.rings }
    pub fn area(&self) -> f64 { self.area }
    pub fn shape(&self) -> &SharedShape { &self.shape }
    pub fn needs_contact_filter(&self) -> bool { self.pieces.len() > 1 }

    pub fn contains_point(&self, point: Vec2) -> bool {
        point.is_finite() && (self.contains(point.as_dvec2()) || self.outline.iter().any(|edge| edge.edge.project(point.as_dvec2()).as_vec2() == point))
    }

    fn contains(&self, point: DVec2) -> bool {
        let mut inside = false;
        for &BoundaryEdge { edge, .. } in &self.outline {
            let side = fill::orientation(edge.start, edge.end, point);
            if side == 0.0 && point.cmpge(edge.start.min(edge.end)).all() && point.cmple(edge.start.max(edge.end)).all() { return true; }
            if (edge.start.y > point.y) != (edge.end.y > point.y) && (side > 0.0) == (edge.end.y > edge.start.y) { inside = !inside; }
        }
        inside
    }

    /// Direction is the caller's ray direction. A unit vector gives distance in world units.
    pub fn cast_ray(&self, origin: Vec2, direction: Vec2, max_toi: f32, solid: bool) -> Option<(f32, Vec2)> {
        if !origin.is_finite() || !direction.is_finite() || direction == Vec2::ZERO || max_toi.is_nan() || max_toi < 0.0 { return None; }
        let inside = self.contains_point(origin);
        if inside && solid { return Some((0.0, -direction)); }
        let (origin, dir) = (origin.as_dvec2(), direction.as_dvec2());
        let mut hits = Vec::new();
        for &BoundaryEdge { edge, .. } in &self.outline {
            let delta = edge.end - edge.start;
            let offset = edge.start - origin;
            let denominator = dir.perp_dot(delta);
            if denominator == 0.0 {
                if offset.perp_dot(dir) == 0.0 {
                    hits.extend([edge.start, edge.end].map(|p| ((p - origin).dot(dir) / dir.length_squared(), edge.normal)).into_iter().filter(|&(t, _)| t >= 0.0));
                }
            } else {
                let toi = offset.perp_dot(delta) / denominator;
                let u = offset.perp_dot(dir) / denominator;
                if toi >= 0.0 && (0.0..=1.0).contains(&u) { hits.push((toi, edge.normal)); }
            }
        }
        me_base::sort::sort_by(&mut hits, |a, b| a.0.total_cmp(&b.0));
        let mut remaining = hits.as_slice();
        while let Some(&(toi, _)) = remaining.first() {
            if toi > f64::from(max_toi) || toi > f64::from(f32::MAX) { break; }
            let end = remaining.partition_point(|&(t, _)| (t - toi).abs() <= 32.0 * f64::EPSILON * toi.abs());
            let (group, next) = remaining.split_at(end);
            if !inside || next.first().is_none_or(|&(t, _)| !self.contains(origin + dir * (toi + (t - toi) * 0.5))) {
                let score = |normal: DVec2| normal.dot(dir) * if inside { 1.0 } else { -1.0 };
                let &(_, normal) = group.iter().max_by(|a, b| score(a.1).total_cmp(&score(b.1)))?;
                return Some((toi as f32, normal.as_vec2()));
            }
            remaining = next;
        }
        None
    }

    /// `piece` is Rapier's manifold subshape index. `direction` points away from this collider.
    /// `None` discards support from the interior decomposition edges.
    pub fn contact_normal(&self, piece: u32, point: Vec2, direction: Vec2) -> Option<Vec2> {
        if !point.is_finite() { return None; }
        let edges = self.pieces.get(piece as usize)?;
        let (point, direction) = (point.as_dvec2(), direction.as_dvec2().try_normalize()?);
        let distance = edges.iter().map(|edge| edge.edge.distance(point)).min_by(f64::total_cmp)?;
        let shortest = edges.iter().map(|edge| (edge.edge.end - edge.edge.start).length()).min_by(f64::total_cmp)?;
        let tolerance = (8.0 * f64::from(f32::EPSILON) * point.abs().max_element().max(1.0)).min(shortest * 0.125);
        for candidate in edges {
            let Some(index) = candidate.boundary else { continue; };
            let edge = candidate.edge;
            if edge.distance(point) > distance + tolerance { continue; }
            let vertex = if point.distance(edge.start) <= tolerance { Some((self.outline[index].previous, index)) }
                else if point.distance(edge.end) <= tolerance { Some((index, self.outline[index].next)) } else { None };
            if let Some((before, after)) = vertex {
                let a = self.outline[before].edge.normal;
                let b = self.outline[after].edge.normal;
                let turn = a.perp_dot(b);
                if turn.abs() < 1e-6 && a.dot(b) > 0.9999 {
                    return (b.dot(direction) > 0.0).then_some(b.as_vec2());
                }
                if turn > 0.0 && a.perp_dot(direction) >= -1e-6 && direction.perp_dot(b) >= -1e-6 {
                    return Some(direction.as_vec2());
                }
            }
            if edge.normal.dot(direction) >= 0.9999 { return Some(edge.normal.as_vec2()); }
        }
        None
    }
}

#[derive(Clone, Copy)]
struct Edge {
    start: DVec2,
    end: DVec2,
    normal: DVec2,
}

impl Edge {
    fn new(start: Vec2, end: Vec2) -> Self {
        let (start, end) = (start.as_dvec2(), end.as_dvec2());
        Self { start, end, normal: -(end - start).perp().normalize() }
    }

    fn project(self, point: DVec2) -> DVec2 {
        let delta = self.end - self.start;
        self.start + delta * ((point - self.start).dot(delta) / delta.length_squared()).clamp(0.0, 1.0)
    }

    fn distance(self, point: DVec2) -> f64 { point.distance(self.project(point)) }
}

#[derive(Clone, Copy)]
struct BoundaryEdge { edge: Edge, previous: usize, next: usize }
struct PieceEdge { edge: Edge, boundary: Option<usize> }

fn curve_segments(radius: f64) -> Option<usize> {
    (16..=MAX_CURVE_SEGMENTS).step_by(4).find(|&n| 2.0 * radius * (std::f64::consts::PI / (2 * n) as f64).sin().powi(2) <= CURVE_ERROR)
}

fn unit_circle(i: usize, n: usize) -> DVec2 {
    let quadrant = n / 4;
    let (sin, cos) = (std::f64::consts::FRAC_PI_2 * (i % quadrant) as f64 / quadrant as f64).sin_cos();
    match (i / quadrant) % 4 {
        0 => DVec2::new(cos, sin),
        1 => DVec2::new(-sin, cos),
        2 => DVec2::new(-cos, -sin),
        _ => DVec2::new(sin, -cos),
    }
}

fn effective_outlines(source: &EffectiveCollider2D, index: usize, origin: DVec2) -> Result<Vec<Vec<union::GridPoint>>, Error> {
    let invalid = Error::InvalidSource { source: index };
    if !source.angle.is_finite() || !source.center.is_finite() { return Err(invalid); }
    let curve = |radius: f32, half_height: f32, axis: DVec2| {
        if !radius.is_finite() || radius <= 0.0 || !half_height.is_finite() || half_height < 0.0 { return Err(invalid); }
        let (radius, half_height) = (f64::from(radius), f64::from(half_height));
        let n = curve_segments(radius).ok_or(Error::CurveLimit { source: index })?;
        if half_height == 0.0 { return Ok((0..n).map(|i| unit_circle(i, n) * radius).collect()); }
        let mut points = Vec::with_capacity(n + 2);
        for direction in [1.0, -1.0] {
            points.extend((0..=n / 2).map(|i| {
                let u = unit_circle(i + 3 * (n / 4), n);
                direction * (axis * (half_height + u.x * radius) + axis.perp() * (u.y * radius))
            }));
        }
        Ok(points)
    };
    let locals: Vec<Vec<_>> = match &source.shape {
        ColliderShape2D::Cuboid { half_extents: [x, y] } if *x > 0.0 && *y > 0.0 && x.is_finite() && y.is_finite() => {
            vec![[[-*x, -*y], [*x, -*y], [*x, *y], [-*x, *y]].map(|p| DVec2::from_array(p.map(f64::from))).to_vec()]
        }
        ColliderShape2D::Ball { radius } => vec![curve(*radius, 0.0, DVec2::X)?],
        ColliderShape2D::CapsuleX { half_height, radius } => vec![curve(*radius, *half_height, DVec2::X)?],
        ColliderShape2D::CapsuleY { half_height, radius } => vec![curve(*radius, *half_height, DVec2::Y)?],
        ColliderShape2D::Polygon { vertices } if (3..=crate::polygon2d::MAX_POLYGON_VERTICES).contains(&vertices.len()) => {
            vec![vertices.iter().map(|p| DVec2::from_array(p.map(f64::from))).collect()]
        }
        ColliderShape2D::MultiPolygon { paths }
            if (1..=crate::polygon2d::MAX_MULTIPOLYGON_PATHS).contains(&paths.len())
                && paths.iter().all(|p| (3..=crate::polygon2d::MAX_POLYGON_VERTICES).contains(&p.len())) =>
        {
            paths.iter().map(|path| path.iter().map(|p| DVec2::from_array(p.map(f64::from))).collect()).collect()
        }
        _ => return Err(invalid),
    };
    let axis = match source.shape {
        ColliderShape2D::Ball { .. } | ColliderShape2D::CapsuleX { half_height: 0.0, .. } | ColliderShape2D::CapsuleY { half_height: 0.0, .. } => DVec2::X,
        _ => (Pose::new(Vec2::ZERO, source.angle).rotation * Vec2::X).as_dvec2().normalize(),
    };
    let center = source.center.as_dvec2() - origin;
    locals.into_iter().map(|local| {
        local.into_iter().map(|point| {
            if !point.is_finite() { return Err(invalid); }
            let point = center + axis * point.x + axis.perp() * point.y;
            union::quantize(point.to_array()).ok_or(Error::GridRange { source: index })
        }).collect()
    }).collect()
}

#[cfg(test)]
mod tests;
