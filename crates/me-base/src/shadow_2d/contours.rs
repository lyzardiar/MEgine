//! Connected hard-shadow outlines with holes and a solid tessellation.

use super::{MIN_EDGE, ShadowProjection2D, append_clipped, edges, extruded_edge, in_bounds, inside_triangle, orient, push_triangle, triangle_bounds};
use glam::{DVec2, Vec2};

pub struct ShadowContours2D {
    pub(super) rings: Vec<Vec<DVec2>>,
    pub(super) interior: Vec<[DVec2; 3]>,
}

impl ShadowContours2D {
    /// Rings enclose solid on their left (outer CCW, holes CW). Triangles tessellate only the solid.
    pub fn new(rings: Vec<Vec<Vec2>>, interior: Vec<[Vec2; 3]>) -> Self {
        let rings = rings.into_iter().filter(|ring| ring.len() >= 3 && ring.iter().all(|v| v.is_finite()))
            .map(|ring| ring.into_iter().map(|v| v.as_dvec2()).collect()).collect();
        let interior = interior.into_iter().filter_map(|triangle| {
            let [a, b, c] = triangle.map(|v| v.as_dvec2());
            if !a.is_finite() || !b.is_finite() || !c.is_finite() { return None; }
            let turn = orient(a, b, c);
            (turn != 0.0).then_some(if turn > 0.0 { [a, b, c] } else { [a, c, b] })
        }).collect();
        Self { rings, interior }
    }

    pub fn project(&self, light: Vec2, outer_radius: f32, self_shadows: bool) -> ShadowProjection2D {
        if !light.is_finite() || !outer_radius.is_finite() || f64::from(outer_radius) <= MIN_EDGE { return ShadowProjection2D::None; }
        let light = light.as_dvec2();
        let radius = f64::from(outer_radius);
        let intersects = |[min, max]: [DVec2; 2]| light.distance_squared(light.clamp(min, max)) < radius * radius;
        let interior: Vec<_> = self.interior.iter().copied().filter(|&triangle| intersects(triangle_bounds(triangle))).collect();
        let boundary = || self.rings.iter().flat_map(|ring| edges(ring));
        if self_shadows && interior.iter().any(|&t| inside_triangle(light, t))
            && !boundary().any(|(a, b)| orient(a, b, light) == 0.0 && in_bounds(a, b, light))
        {
            return ShadowProjection2D::FullyOccluded;
        }
        let mut output = Vec::new();
        for (a, b) in boundary().filter(|(a, b)| intersects([a.min(*b), a.max(*b)])) {
            for triangle in extruded_edge(a, b, light, 2.5 * radius + a.distance(b)).into_iter().flatten() {
                if self_shadows { push_triangle(&mut output, triangle); }
                else { append_clipped(&mut output, triangle, &interior); }
            }
        }
        if self_shadows {
            for triangle in interior { push_triangle(&mut output, triangle); }
        }
        if output.is_empty() { ShadowProjection2D::None } else { ShadowProjection2D::Triangles(output) }
    }
}
