//! Top-down unit geometry for Canvas Image fill.

use crate::Vec2;

pub const FILL_EPSILON: f32 = 1.0e-6;
pub const MAX_UNIT_POLYGON_VERTICES: usize = 5;
pub const MAX_FILL_POLYGONS: usize = 4;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[repr(u8)]
pub enum ImageFillMethod {
    Horizontal = 0,
    Vertical = 1,
    Radial90 = 2,
    Radial180 = 3,
    #[default]
    Radial360 = 4,
}

impl ImageFillMethod {
    pub const fn origin_labels(self) -> &'static [&'static str] {
        match self {
            Self::Horizontal => &["Left", "Right"],
            Self::Vertical => &["Bottom", "Top"],
            Self::Radial90 => &["BottomLeft", "TopLeft", "TopRight", "BottomRight"],
            Self::Radial180 => &["Bottom", "Left", "Top", "Right"],
            Self::Radial360 => &["Bottom", "Right", "Top", "Left"],
        }
    }

    pub const fn origin_count(self) -> u8 { self.origin_labels().len() as u8 }

    pub const fn sanitize_origin(self, origin: u8) -> u8 {
        let last = self.origin_count() - 1;
        if origin > last { last } else { origin }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct ImageFillConfig {
    pub method: ImageFillMethod,
    pub origin: u8,
    pub amount: f32,
    pub clockwise: bool,
}

impl Default for ImageFillConfig {
    fn default() -> Self { Self::DEFAULT }
}

impl ImageFillConfig {
    pub const DEFAULT: Self = Self { method: ImageFillMethod::Radial360, origin: 0, amount: 1.0, clockwise: true };

    pub fn is_default(&self) -> bool { *self == Self::DEFAULT }

    pub const fn normalized(self) -> Self {
        Self { origin: self.method.sanitize_origin(self.origin), amount: normalize_fill_amount(self.amount), ..self }
    }

    pub fn build_geometry(self) -> ImageFillGeometry {
        build_image_fill(self.method, self.origin, self.amount, self.clockwise)
    }
}

pub const fn normalize_fill_amount(amount: f32) -> f32 {
    if amount.is_nan() || amount <= FILL_EPSILON { 0.0 }
    else if amount >= 1.0 - FILL_EPSILON { 1.0 }
    else { amount }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UnitPolygon {
    points: [Vec2; MAX_UNIT_POLYGON_VERTICES],
    len: u8,
}

impl UnitPolygon {
    fn new<const N: usize>(corners: [Vec2; N]) -> Self {
        let mut polygon = Self { len: N as u8, ..Self::default() };
        polygon.points[..N].copy_from_slice(&corners);
        polygon
    }

    pub fn as_slice(&self) -> &[Vec2] { &self.points[..usize::from(self.len)] }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UnitPolygonList {
    polygons: [UnitPolygon; MAX_FILL_POLYGONS],
    len: u8,
}

impl UnitPolygonList {
    pub fn as_slice(&self) -> &[UnitPolygon] { &self.polygons[..usize::from(self.len)] }

    pub fn iter(&self) -> std::slice::Iter<'_, UnitPolygon> { self.as_slice().iter() }

    fn push(&mut self, polygon: UnitPolygon) {
        self.polygons[usize::from(self.len)] = polygon;
        self.len += 1;
    }
}

impl<'a> IntoIterator for &'a UnitPolygonList {
    type Item = &'a UnitPolygon;
    type IntoIter = std::slice::Iter<'a, UnitPolygon>;

    fn into_iter(self) -> Self::IntoIter { self.iter() }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ImageFillGeometry {
    Empty,
    Full,
    /// Left, top, right and bottom in the original unit frame.
    Bar([f32; 4]),
    Radial(UnitPolygonList),
}

const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
// Clockwise around the square, starting at bottom-left. The pivot index uses the same corner order.
const QUARTERS: [([f32; 4], usize); 4] = [
    ([0.0, 0.5, 0.5, 1.0], 2),
    ([0.0, 0.0, 0.5, 0.5], 3),
    ([0.5, 0.0, 1.0, 0.5], 0),
    ([0.5, 0.5, 1.0, 1.0], 1),
];
const HALVES: [([f32; 4], usize); 4] = [
    ([0.0, 0.0, 0.5, 1.0], 3),
    ([0.0, 0.0, 1.0, 0.5], 0),
    ([0.5, 0.0, 1.0, 1.0], 1),
    ([0.0, 0.5, 1.0, 1.0], 2),
];

pub fn build_image_fill(method: ImageFillMethod, origin: u8, amount: f32, clockwise: bool) -> ImageFillGeometry {
    let amount = normalize_fill_amount(amount);
    if amount == 0.0 { return ImageFillGeometry::Empty; }
    if amount == 1.0 { return ImageFillGeometry::Full; }
    let origin = usize::from(method.sanitize_origin(origin));

    let mut pieces = UnitPolygonList::default();
    let mut sector = |(rect, pivot), progress| {
        if let Some(polygon) = clip_quadrant(rect, pivot, progress, clockwise) { pieces.push(polygon); }
    };
    match method {
        ImageFillMethod::Horizontal => return ImageFillGeometry::Bar(if origin == 0 { [0.0, 0.0, amount, 1.0] } else { [1.0 - amount, 0.0, 1.0, 1.0] }),
        ImageFillMethod::Vertical => return ImageFillGeometry::Bar(if origin == 0 { [0.0, 1.0 - amount, 1.0, 1.0] } else { [0.0, 0.0, 1.0, amount] }),
        ImageFillMethod::Radial90 => sector((WHOLE, origin), amount),
        ImageFillMethod::Radial180 => {
            let (first, second) = if clockwise { (origin, (origin + 2) & 3) } else { ((origin + 2) & 3, origin) };
            let mut second_sector = HALVES[second];
            let mut first_sector = HALVES[first];
            // Both halves share the origin-side midpoint.
            if clockwise { second_sector.1 = (second_sector.1 + 3) & 3; }
            else { first_sector.1 = (first_sector.1 + 3) & 3; }
            sector(first_sector, 2.0 * amount);
            sector(second_sector, 2.0 * amount - 1.0);
        }
        ImageFillMethod::Radial360 => {
            for step in 0..4 {
                let quarter = if clockwise { (4 - origin + step) & 3 } else { (7 - origin - step) & 3 };
                sector(QUARTERS[quarter], 4.0 * amount - step as f32);
            }
        }
    }
    ImageFillGeometry::Radial(pieces)
}

fn clip_quadrant([u0, v0, u1, v1]: [f32; 4], pivot: usize, progress: f32, clockwise: bool) -> Option<UnitPolygon> {
    if progress <= FILL_EPSILON { return None; }
    let ring = [Vec2::new(u0, v1), Vec2::new(u0, v0), Vec2::new(u1, v0), Vec2::new(u1, v1)];
    let [c0, c1, c2, c3] = std::array::from_fn(|offset| ring[(pivot + offset) & 3]);
    if progress >= 1.0 - FILL_EPSILON { return Some(UnitPolygon::new([c0, c1, c2, c3])); }
    if (progress - 0.5).abs() <= FILL_EPSILON {
        return Some(if clockwise { UnitPolygon::new([c0, c1, c2]) } else { UnitPolygon::new([c0, c2, c3]) });
    }
    let (sin, cos) = (progress * std::f32::consts::FRAC_PI_2).sin_cos();
    Some(if sin < cos {
        let t = sin / cos;
        if clockwise { UnitPolygon::new([c0, c1, c1.lerp(c2, t)]) } else { UnitPolygon::new([c0, c3.lerp(c2, t), c3]) }
    } else {
        let t = cos / sin;
        if clockwise { UnitPolygon::new([c0, c1, c2, c3.lerp(c2, t)]) } else { UnitPolygon::new([c0, c1.lerp(c2, t), c2, c3]) }
    })
}

#[cfg(test)]
mod tests;
