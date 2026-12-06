use me_base::Vec2;
use rapier2d::glamx::glam::DVec2;

pub const MIN_EDGE_VERTICES: usize = 2;
pub const MAX_EDGE_VERTICES: usize = 64;
pub(crate) const POINT_TOLERANCE: f32 = 1e-5;

pub fn default_edge_vertices() -> Vec<[f32; 2]> { vec![[-0.5, 0.0], [0.5, 0.0]] }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeError {
    PointCount(usize),
    NonFinite(usize),
    ShortSegment(usize),
    DuplicatePoint(usize, usize),
    AdjacentOverlap(usize, usize),
    NonAdjacentIntersection(usize, usize),
}

impl std::fmt::Display for EdgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PointCount(count) => write!(f, "Expected 2 to 64 points, found {count}"),
            Self::NonFinite(point) => write!(f, "Point {point} is not finite"),
            Self::ShortSegment(segment) => write!(f, "Segment {segment} is too short"),
            Self::DuplicatePoint(a, b) => write!(f, "Points {a} and {b} coincide"),
            Self::AdjacentOverlap(a, b) => write!(f, "Segments {a} and {b} fold back and overlap"),
            Self::NonAdjacentIntersection(a, b) => write!(f, "Segments {a} and {b} intersect"),
        }
    }
}

impl std::error::Error for EdgeError {}

pub fn validate_edge(vertices: &[[f32; 2]]) -> Result<(), EdgeError> {
    validate(vertices, f64::from(1e-4_f32))
}

pub(crate) fn validate_solver_edge(vertices: &[[f32; 2]]) -> Result<(), EdgeError> {
    validate(vertices, f64::from(f32::from_bits(1)))
}

/// Applies the same signed mapping as Polygon and checks the rounded solver and world points.
pub fn map_edge(vertices: &[[f32; 2]], mapping: crate::polygon2d::PolygonMapping) -> Result<Vec<[f32; 2]>, EdgeError> {
    let world: Vec<_> = vertices.iter().enumerate().map(|(index, &point)| {
        mapping.author_to_world(point).map(|p| p.to_array()).ok_or(EdgeError::NonFinite(index))
    }).collect::<Result<_, _>>()?;
    validate_solver_edge(&world)?;
    let scaled: Vec<_> = vertices.iter().map(|&point| (Vec2::from_array(point) * mapping.signed_scale()).to_array()).collect();
    validate_solver_edge(&scaled)?;
    Ok(scaled)
}

fn validate(vertices: &[[f32; 2]], min_length: f64) -> Result<(), EdgeError> {
    if !(MIN_EDGE_VERTICES..=MAX_EDGE_VERTICES).contains(&vertices.len()) { return Err(EdgeError::PointCount(vertices.len())); }
    let points: Vec<_> = vertices.iter().map(|&point| Vec2::from_array(point).as_dvec2()).collect();
    if let Some(index) = points.iter().position(|point| !point.is_finite()) { return Err(EdgeError::NonFinite(index)); }
    let minimum = min_length * min_length;
    for (index, pair) in points.windows(2).enumerate() {
        if pair[0].distance_squared(pair[1]) < minimum { return Err(EdgeError::ShortSegment(index)); }
    }
    for (a, point) in points.iter().enumerate() {
        for (b, other) in points.iter().enumerate().skip(a + 2) {
            if point.distance_squared(*other) < minimum { return Err(EdgeError::DuplicatePoint(a, b)); }
        }
    }
    for (index, triple) in points.windows(3).enumerate() {
        let a = triple[1] - triple[0];
        let b = triple[2] - triple[1];
        if a.perp_dot(b) == 0.0 && a.dot(b) < 0.0 { return Err(EdgeError::AdjacentOverlap(index, index + 1)); }
    }
    for (a, first) in points.windows(2).enumerate() {
        for (b, second) in points.windows(2).enumerate().skip(a + 2) {
            if segments_intersect(first[0], first[1], second[0], second[1]) { return Err(EdgeError::NonAdjacentIntersection(a, b)); }
        }
    }
    Ok(())
}

fn segments_intersect(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    if a.min(b).cmpgt(c.max(d)).any() || c.min(d).cmpgt(a.max(b)).any() { return false; }
    let abc = (b - a).perp_dot(c - a);
    let abd = (b - a).perp_dot(d - a);
    let cda = (d - c).perp_dot(a - c);
    let cdb = (d - c).perp_dot(b - c);
    abc * abd <= 0.0 && cda * cdb <= 0.0
}

pub(crate) fn segment_distance_squared(point: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let fraction = ((point - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    (point - a - ab * fraction).length_squared()
}
