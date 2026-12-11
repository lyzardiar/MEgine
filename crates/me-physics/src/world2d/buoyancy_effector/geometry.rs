use rapier2d::glamx::glam::DVec2;
use rapier2d::{parry::shape::Shape, prelude::Pose};

const AREA_EPSILON: f64 = 1e-12;

#[derive(Clone, Copy)]
pub(super) enum ImmersionGeometry {
    Circle(f64),
    Box { half_axes: DVec2, angle: f64 },
}

#[derive(Clone, Copy)]
pub(super) struct ImmersionShape {
    pub center: DVec2,
    pub geometry: ImmersionGeometry,
}

pub(super) struct Immersion {
    pub total_area: f64,
    pub area: f64,
    pub centroid: Option<DVec2>,
}

impl ImmersionShape {
    pub fn from_shape(shape: &dyn Shape, pose: Pose) -> Option<Self> {
        let center = pose.translation.as_dvec2();
        let angle = f64::from(pose.rotation.angle());
        if !center.is_finite() || !angle.is_finite() { return None; }
        let geometry = if let Some(ball) = shape.as_ball() {
            let radius = f64::from(ball.radius);
            if !radius.is_finite() || radius <= 0.0 { return None; }
            ImmersionGeometry::Circle(radius)
        } else {
            let half_axes = shape.as_cuboid()?.half_extents.as_dvec2();
            if !half_axes.is_finite() || half_axes.min_element() <= 0.0 { return None; }
            ImmersionGeometry::Box { half_axes, angle }
        };
        Some(Self { center, geometry })
    }

    pub fn sample(self, height: f64) -> Immersion {
        let depth = height - self.center.y;
        let (total_area, area, relative_centroid) = match self.geometry {
            ImmersionGeometry::Circle(radius) => circle(radius, depth),
            ImmersionGeometry::Box { half_axes, angle } => cuboid(half_axes, angle, depth),
        };
        let area = area.clamp(0.0, total_area);
        if area <= AREA_EPSILON * total_area {
            Immersion { total_area, area: 0.0, centroid: None }
        } else {
            Immersion { total_area, area, centroid: Some(self.center + relative_centroid) }
        }
    }
}

fn circle(radius: f64, depth: f64) -> (f64, f64, DVec2) {
    let squared_radius = radius * radius;
    let total = std::f64::consts::PI * squared_radius;
    if depth <= -radius { return (total, 0.0, DVec2::ZERO); }
    if depth >= radius { return (total, total, DVec2::ZERO); }

    let t = depth / radius;
    let s = ((1.0 - t) * (1.0 + t)).max(0.0).sqrt();
    let theta = s.atan2(-t);
    let segment = if theta < 1e-3 {
        let theta_squared = theta * theta;
        theta * theta_squared * (2.0 / 3.0 + theta_squared * (-2.0 / 15.0 + theta_squared * (4.0 / 315.0)))
    } else {
        theta + t * s
    };
    if segment == 0.0 { return (total, 0.0, DVec2::ZERO); }
    let moment_y = -(2.0 / 3.0) * radius * s * s * s;
    (total, squared_radius * segment, DVec2::new(0.0, moment_y / segment))
}

fn cuboid(half_axes: DVec2, angle: f64, depth: f64) -> (f64, f64, DVec2) {
    let (sin, cos) = angle.sin_cos();
    let top = half_axes.x * sin.abs() + half_axes.y * cos.abs();
    let total = 4.0 * half_axes.x * half_axes.y;
    if depth <= -top { return (total, 0.0, DVec2::ZERO); }
    if depth >= top { return (total, total, DVec2::ZERO); }

    let DVec2 { x: a, y: b } = half_axes;
    let corners = [(-a, -b), (a, -b), (a, b), (-a, b)].map(|(x, y)| DVec2::new(x * cos - y * sin, x * sin + y * cos));
    // Four edges clipped by one line can leave at most two crossings and three inside corners.
    let mut clipped = [DVec2::ZERO; 5];
    let mut count = 0;
    let mut from = corners[3];
    for to in corners {
        let from_inside = from.y <= depth;
        let to_inside = to.y <= depth;
        if from_inside != to_inside && from.y != depth && to.y != depth {
            let t = (depth - from.y) / (to.y - from.y);
            clipped[count] = DVec2::new(from.x + t * (to.x - from.x), depth);
            count += 1;
        }
        if to_inside {
            clipped[count] = to;
            count += 1;
        }
        from = to;
    }
    if count < 3 { return (total, 0.0, DVec2::ZERO); }

    // Sum triangles from the first clipped point to keep small corner segments well conditioned.
    let origin = clipped[0];
    let mut double_area = 0.0;
    let mut centroid = DVec2::ZERO;
    for edge in clipped[1..count].windows(2) {
        let a = edge[0] - origin;
        let b = edge[1] - origin;
        let cross = a.perp_dot(b);
        double_area += cross;
        centroid += (a + b) * cross;
    }
    if double_area <= 0.0 { return (total, 0.0, DVec2::ZERO); }
    (total, 0.5 * double_area, origin + centroid / (3.0 * double_area))
}
