use crate::World2dOrder;
use me_base::{Mat4, Vec2, Vec3};
use me_gpu::{OrderedQuadSource, WorldProjectedTriangle};
use me_vfx::{EmitterTrails2D, ParticleColorKey, sample_color_gradient};
use std::ops::Range;
use std::sync::Arc;

pub(super) struct ParticleRibbons {
    pub(super) triangles: Vec<WorldProjectedTriangle>,
    pub(super) particles: Vec<(u64, Range<usize>)>,
}

impl ParticleRibbons {
    pub(super) fn extract(order: World2dOrder, histories: Option<EmitterTrails2D<'_>>) -> Option<Arc<Self>> {
        let histories = histories?;
        let width = histories.config.width;
        if width <= 0.0 { return None; }
        let mut result = Self { triangles: Vec::new(), particles: Vec::new() };
        let source = OrderedQuadSource { entity_bits: order.entity_bits(), sprite_guid: None, sprite_slice_id: 0, sprite_sort_key: Some(order.key) };
        for particle in histories.particles() {
            let start = result.triangles.len();
            visit_segments(particle.points.map(|point| point.center), width, &histories.config.color_gradient, particle.color, histories.simulation_to_world,
                |[a, b, c, d], colors| {
                    result.triangles.push(WorldProjectedTriangle::particle_ribbon([a, b, c], colors, [0.0, 0.0, 1.0], source, particle.ordinal));
                    result.triangles.push(WorldProjectedTriangle::particle_ribbon([b, d, c], colors, [0.0, 1.0, 1.0], source, particle.ordinal));
                });
            let end = result.triangles.len();
            if start < end { result.particles.push((particle.ordinal, start..end)); }
        }
        (!result.triangles.is_empty()).then(|| Arc::new(result))
    }
}

fn left_normal(a: Vec3, b: Vec3) -> Option<Vec2> {
    if !a.is_finite() || !b.is_finite() { return None; }
    let x = f64::from(b.x) - f64::from(a.x);
    let y = f64::from(b.y) - f64::from(a.y);
    let length = x.hypot(y);
    (length > 0.0).then(|| Vec2::new((-y / length) as f32, (x / length) as f32))
}

fn miter(incoming: Vec2, outgoing: Vec2, half: f32) -> Option<Vec2> {
    if incoming.dot(outgoing) <= -0.9999 { return None; }
    let direction = (incoming + outgoing).normalize();
    Some(direction * (half / direction.dot(outgoing)).min(2.0 * half))
}

fn valid_triangle([a, b, c]: [Vec3; 3]) -> bool {
    let xy = |p: Vec3| (f64::from(p.x) - f64::from(a.x), f64::from(p.y) - f64::from(a.y));
    let (bx, by) = xy(b);
    let (cx, cy) = xy(c);
    bx * cy != by * cx
}

fn visit_segments(points: impl ExactSizeIterator<Item = Vec3>, width: f32, gradient: &[ParticleColorKey], tint: [f32; 4], to_world: Mat4,
    mut submit: impl FnMut([Vec3; 4], [[f32; 4]; 2]),
) {
    let count = points.len();
    if count < 2 || !width.is_finite() || width <= 0.0 || tint[3] <= 0.0 { return; }
    let half = width * 0.5;
    let mut points = points.enumerate().map(|(index, point)| {
        let color = sample_color_gradient(gradient, index as f32 / (count - 1) as f32);
        (point, std::array::from_fn(|channel| color[channel] * tint[channel]))
    }).peekable();
    let (mut start, mut start_color) = points.next().expect("at least two retained points");
    let mut incoming = None;
    let mut normal = points.peek().and_then(|(end, _)| left_normal(start, *end));
    while let Some((end, end_color)) = points.next() {
        let outgoing = points.peek().and_then(|(next, _)| left_normal(end, *next));
        if let Some(axis) = normal && (start_color[3] > 0.0 || end_color[3] > 0.0) {
            let start_offset = incoming.and_then(|prev| miter(prev, axis, half)).unwrap_or(axis * half).extend(0.0);
            let end_offset = outgoing.and_then(|next| miter(axis, next, half)).unwrap_or(axis * half).extend(0.0);
            let [a, b, c, d] = [start + start_offset, start - start_offset, end + end_offset, end - end_offset]
                .map(|point| to_world.transform_point3(point));
            if [a, b, c, d].iter().all(|point| point.is_finite()) && valid_triangle([a, b, c]) && valid_triangle([b, d, c]) {
                submit([a, b, c, d], [start_color, end_color]);
            }
        }
        (start, start_color, incoming, normal) = (end, end_color, normal, outgoing);
    }
}

#[cfg(test)]
mod tests;
