//! Outline extraction, cubic-to-quadratic subdivision, and exact signed distance math.

use super::distance::{signed_dist_linear, signed_dist_quadratic};
#[cfg(test)]
use super::distance::{linear_crossing, quadratic_crossing};
use ttf_parser::OutlineBuilder;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    #[inline]
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    #[inline]
    pub fn cross(self, other: Self) -> f64 {
        self.x * other.y - self.y * other.x
    }

    #[inline]
    pub fn len_sq(self) -> f64 {
        self.dot(self)
    }

    #[inline]
    pub fn len(self) -> f64 {
        self.len_sq().sqrt()
    }

    #[inline]
    pub fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }

    #[inline]
    pub fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }

    #[inline]
    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s)
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f64) -> Self {
        Self::new(self.x + (other.x - self.x) * t, self.y + (other.y - self.y) * t)
    }

    #[inline]
    pub fn normalized(self) -> Self {
        let len = self.len();
        if len > 1e-12 {
            self.scale(1.0 / len)
        } else {
            Self::new(0.0, 0.0)
        }
    }
}

/// Signed distance with perpendicularity tie-breaker (`positive` = inside, `negative` = outside).
#[derive(Clone, Copy, Debug)]
pub(super) struct SignedDistance {
    pub distance: f64,
    pub dot: f64,
}

impl SignedDistance {
    pub const INFINITE: Self = Self { distance: f64::NEG_INFINITY, dot: 1.0 };

    #[inline]
    pub fn is_closer_than(self, other: Self) -> bool {
        let a = self.distance.abs();
        let b = other.distance.abs();
        a < b || (a == b && self.dot < other.dot)
    }
}

pub(super) const CH_R: u8 = 0b001;
pub(super) const CH_G: u8 = 0b010;
pub(super) const CH_B: u8 = 0b100;
pub(super) const CH_WHITE: u8 = CH_R | CH_G | CH_B;

#[derive(Clone, Copy, Debug)]
pub(super) enum EdgeKind {
    Linear { p0: Vec2, p1: Vec2 },
    Quadratic { p0: Vec2, p1: Vec2, p2: Vec2 },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub kind: EdgeKind,
    pub color: u8,
}

impl Edge {
    pub fn linear(p0: Vec2, p1: Vec2) -> Option<Self> {
        if p1.sub(p0).len_sq() < 1e-12 {
            return None;
        }
        Some(Self { kind: EdgeKind::Linear { p0, p1 }, color: CH_WHITE })
    }

    pub fn quadratic(p0: Vec2, p1: Vec2, p2: Vec2) -> Option<Self> {
        let ab = p1.sub(p0);
        let bc = p2.sub(p1);
        if ab.len_sq() < 1e-12 && bc.len_sq() < 1e-12 {
            return None;
        }
        if ab.len_sq() < 1e-12 || bc.len_sq() < 1e-12 {
            return Self::linear(p0, p2);
        }
        let cross = ab.cross(bc).abs();
        let scale = (ab.len() * bc.len()).max(1e-12);
        if cross <= 1e-6 * scale && ab.dot(bc) >= 0.0 {
            return Self::linear(p0, p2);
        }
        Some(Self { kind: EdgeKind::Quadratic { p0, p1, p2 }, color: CH_WHITE })
    }

    #[inline]
    pub fn start(&self) -> Vec2 {
        match self.kind {
            EdgeKind::Linear { p0, .. } | EdgeKind::Quadratic { p0, .. } => p0,
        }
    }

    #[inline]
    pub fn end(&self) -> Vec2 {
        match self.kind {
            EdgeKind::Linear { p1, .. } | EdgeKind::Quadratic { p2: p1, .. } => p1,
        }
    }

    #[inline]
    pub fn start_dir(&self) -> Vec2 {
        match self.kind {
            EdgeKind::Linear { p0, p1 } => p1.sub(p0).normalized(),
            EdgeKind::Quadratic { p0, p1, p2 } => {
                let d = p1.sub(p0);
                if d.len_sq() > 1e-12 { d.normalized() } else { p2.sub(p0).normalized() }
            }
        }
    }

    #[inline]
    pub fn end_dir(&self) -> Vec2 {
        match self.kind {
            EdgeKind::Linear { p0, p1 } => p1.sub(p0).normalized(),
            EdgeKind::Quadratic { p0, p1, p2 } => {
                let d = p2.sub(p1);
                if d.len_sq() > 1e-12 { d.normalized() } else { p2.sub(p0).normalized() }
            }
        }
    }

    pub fn reverse(&mut self) {
        self.kind = match self.kind {
            EdgeKind::Linear { p0, p1 } => EdgeKind::Linear { p0: p1, p1: p0 },
            EdgeKind::Quadratic { p0, p1, p2 } => EdgeKind::Quadratic { p0: p2, p1, p2: p0 },
        };
    }

    /// Split this edge at parameter `t` in `(0, 1)`.
    pub fn split_at(&self, t: f64) -> (Self, Self) {
        match self.kind {
            EdgeKind::Linear { p0, p1 } => {
                let m = p0.lerp(p1, t);
                (
                    Self { kind: EdgeKind::Linear { p0, p1: m }, color: self.color },
                    Self { kind: EdgeKind::Linear { p0: m, p1 }, color: self.color },
                )
            }
            EdgeKind::Quadratic { p0, p1, p2 } => {
                let a = p0.lerp(p1, t);
                let b = p1.lerp(p2, t);
                let m = a.lerp(b, t);
                (
                    Self { kind: EdgeKind::Quadratic { p0, p1: a, p2: m }, color: self.color },
                    Self { kind: EdgeKind::Quadratic { p0: m, p1: b, p2 }, color: self.color },
                )
            }
        }
    }

    /// Exact signed distance from `origin` to this segment plus unclamped parameter `t`.
    pub fn signed_distance(&self, origin: Vec2) -> (SignedDistance, f64) {
        match self.kind {
            EdgeKind::Linear { p0, p1 } => signed_dist_linear(p0, p1, origin),
            EdgeKind::Quadratic { p0, p1, p2 } => signed_dist_quadratic(p0, p1, p2, origin),
        }
    }

    /// Convert true signed distance into pseudo-distance beyond segment endpoints.
    pub fn to_pseudo_distance(&self, dist: SignedDistance, origin: Vec2, param: f64) -> f64 {
        if param < 0.0 {
            let dir = self.start_dir();
            let aq = origin.sub(self.start());
            if aq.dot(dir) < 0.0 {
                let pd = dir.cross(aq);
                if pd.abs() < dist.distance.abs() {
                    return pd;
                }
            }
        } else if param > 1.0 {
            let dir = self.end_dir();
            let bq = origin.sub(self.end());
            if bq.dot(dir) > 0.0 {
                let pd = dir.cross(bq);
                if pd.abs() < dist.distance.abs() {
                    return pd;
                }
            }
        }
        dist.distance
    }

    /// Signed area contribution (shoelace integral) for contour winding orientation.
    pub fn signed_area_2x(&self) -> f64 {
        match self.kind {
            EdgeKind::Linear { p0, p1 } => p0.x * p1.y - p1.x * p0.y,
            EdgeKind::Quadratic { p0, p1, p2 } => {
                // Exact Green's theorem integral for quadratic Bézier (twice area).
                let c0 = p0.x * p1.y - p1.x * p0.y;
                let c1 = p0.x * p2.y - p2.x * p0.y;
                let c2 = p1.x * p2.y - p2.x * p1.y;
                (2.0 * c0 + c1 + 2.0 * c2) / 3.0
            }
        }
    }

    /// Accumulate exact horizontal ray crossings for ray `(origin.x, origin.y) -> (+inf, origin.y)`.
    #[cfg(test)]
    pub fn winding_contribution(&self, origin: Vec2) -> i32 {
        match self.kind {
            EdgeKind::Linear { p0, p1 } => linear_crossing(p0, p1, origin),
            EdgeKind::Quadratic { p0, p1, p2 } => quadratic_crossing(p0, p1, p2, origin),
        }
    }

    pub fn bounds(&self) -> (Vec2, Vec2) {
        let (p0, p1) = (self.start(), self.end());
        let mut min = Vec2::new(p0.x.min(p1.x), p0.y.min(p1.y));
        let mut max = Vec2::new(p0.x.max(p1.x), p0.y.max(p1.y));
        if let EdgeKind::Quadratic { p1: c, .. } = self.kind {
            min.x = min.x.min(c.x);
            min.y = min.y.min(c.y);
            max.x = max.x.max(c.x);
            max.y = max.y.max(c.y);
        }
        (min, max)
    }
}

#[inline]
pub(super) fn aabb_dist_sq(p: Vec2, min: Vec2, max: Vec2) -> f64 {
    let dx = if p.x < min.x {
        min.x - p.x
    } else if p.x > max.x {
        p.x - max.x
    } else {
        0.0
    };
    let dy = if p.y < min.y {
        min.y - p.y
    } else if p.y > max.y {
        p.y - max.y
    } else {
        0.0
    };
    dx * dx + dy * dy
}

#[derive(Clone, Debug, Default)]
pub(super) struct Contour {
    pub edges: Vec<Edge>,
}

impl Contour {
    pub fn signed_area_2x(&self) -> f64 {
        self.edges.iter().map(Edge::signed_area_2x).sum()
    }

    pub fn bounds(&self) -> Option<(Vec2, Vec2)> {
        let mut min = Vec2::new(f64::INFINITY, f64::INFINITY);
        let mut max = Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut any = false;
        for edge in &self.edges {
            let (e_min, e_max) = edge.bounds();
            min.x = min.x.min(e_min.x);
            min.y = min.y.min(e_min.y);
            max.x = max.x.max(e_max.x);
            max.y = max.y.max(e_max.y);
            any = true;
        }
        any.then_some((min, max))
    }

    pub fn reverse(&mut self) {
        self.edges.reverse();
        for edge in &mut self.edges {
            edge.reverse();
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Shape {
    pub contours: Vec<Contour>,
}

impl Shape {
    pub fn is_empty(&self) -> bool {
        self.contours.is_empty()
    }

    /// Normalize outer contour orientation to CCW (positive area) in Y-up space,
    /// handling both TrueType (CW outer) and OpenType/CFF (CCW outer).
    pub fn normalize_orientation(&mut self) {
        let total_area: f64 = self.contours.iter().map(Contour::signed_area_2x).sum();
        if total_area < 0.0 {
            for contour in &mut self.contours {
                contour.reverse();
            }
        }
    }

    pub fn bounds(&self) -> Option<(Vec2, Vec2)> {
        let mut min = Vec2::new(f64::INFINITY, f64::INFINITY);
        let mut max = Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut any = false;
        for contour in &self.contours {
            for edge in &contour.edges {
                let (e_min, e_max) = edge.bounds();
                min.x = min.x.min(e_min.x);
                min.y = min.y.min(e_min.y);
                max.x = max.x.max(e_max.x);
                max.y = max.y.max(e_max.y);
                any = true;
            }
        }
        any.then_some((min, max))
    }

    #[cfg(test)]
    pub fn winding_number(&self, origin: Vec2) -> i32 {
        let mut w = 0;
        for contour in &self.contours {
            for edge in &contour.edges {
                w += edge.winding_contribution(origin);
            }
        }
        w
    }
}

pub(super) struct ShapeBuilder {
    scale: f64,
    cubic_tol: f64,
    current: Contour,
    cursor: Vec2,
    start: Vec2,
    has_contour: bool,
    pub shape: Shape,
}

impl ShapeBuilder {
    pub fn new(scale: f64, cubic_tol: f64) -> Self {
        Self {
            scale,
            cubic_tol,
            current: Contour::default(),
            cursor: Vec2::new(0.0, 0.0),
            start: Vec2::new(0.0, 0.0),
            has_contour: false,
            shape: Shape::default(),
        }
    }

    #[inline]
    fn pt(&self, x: f32, y: f32) -> Vec2 {
        Vec2::new(f64::from(x) * self.scale, f64::from(y) * self.scale)
    }

    fn finish_contour(&mut self) {
        if !self.has_contour {
            return;
        }
        if self.cursor.sub(self.start).len_sq() >= 1e-10
            && let Some(edge) = Edge::linear(self.cursor, self.start)
        {
            self.current.edges.push(edge);
        }
        if !self.current.edges.is_empty() {
            self.shape.contours.push(std::mem::take(&mut self.current));
        } else {
            self.current.edges.clear();
        }
        self.has_contour = false;
    }

    fn push_cubic(&mut self, p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, depth: u8) {
        // Error bound between cubic and its midpoint-optimal quadratic approximation.
        let err_vec = p0.sub(p1.scale(3.0)).add(p2.scale(3.0)).sub(p3);
        if depth >= 5 || err_vec.len() * 0.25 <= self.cubic_tol {
            let q1 = p1.add(p2).scale(3.0).sub(p0.add(p3)).scale(0.25);
            if let Some(edge) = Edge::quadratic(p0, q1, p3) {
                self.current.edges.push(edge);
            }
            return;
        }
        // de Casteljau subdivision at t = 0.5.
        let p01 = p0.lerp(p1, 0.5);
        let p12 = p1.lerp(p2, 0.5);
        let p23 = p2.lerp(p3, 0.5);
        let p012 = p01.lerp(p12, 0.5);
        let p123 = p12.lerp(p23, 0.5);
        let mid = p012.lerp(p123, 0.5);
        self.push_cubic(p0, p01, p012, mid, depth + 1);
        self.push_cubic(mid, p123, p23, p3, depth + 1);
    }

    pub fn build(mut self) -> Shape {
        self.finish_contour();
        self.shape.normalize_orientation();
        self.shape
    }
}

impl OutlineBuilder for ShapeBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.finish_contour();
        let p = self.pt(x, y);
        self.cursor = p;
        self.start = p;
        self.has_contour = true;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        if let Some(edge) = Edge::linear(self.cursor, p) {
            self.current.edges.push(edge);
        }
        self.cursor = p;
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let p1 = self.pt(x1, y1);
        let p2 = self.pt(x, y);
        if let Some(edge) = Edge::quadratic(self.cursor, p1, p2) {
            self.current.edges.push(edge);
        }
        self.cursor = p2;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let p1 = self.pt(x1, y1);
        let p2 = self.pt(x2, y2);
        let p3 = self.pt(x, y);
        self.push_cubic(self.cursor, p1, p2, p3, 0);
        self.cursor = p3;
    }

    fn close(&mut self) {
        self.finish_contour();
    }
}
