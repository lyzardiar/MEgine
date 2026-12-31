use std::collections::BTreeMap;

use me_base::Vec3;

use super::{NavAreaFilter3D, NavMesh3D, SurfacePoint, geometry::cross_xz_y};

const SURFACE_EPSILON: f32 = 1e-5;

pub(super) fn straighten(mesh: &NavMesh3D, points: &mut Vec<SurfacePoint>, clear: impl Fn(Vec3, Vec3) -> bool) {
    if points.len() < 3 || points.iter().any(|point| (point.position.y - points[0].position.y).abs() > SURFACE_EPSILON) {
        return;
    }
    let mut kept = 1;
    for i in 1..points.len() {
        let next = points[i];
        // The midpoint corridor may turn at an internal partition on flat ground.
        while kept >= 2 && clear(points[kept - 2].position, next.position) && visible(mesh, points[kept - 2], next) {
            kept -= 1;
        }
        points[kept] = next;
        kept += 1;
    }
    points.truncate(kept);
}

pub(super) fn align_boundary_approach(mesh: &NavMesh3D, points: &mut Vec<SurfacePoint>, goal: Vec3, clear: impl Fn(Vec3, Vec3) -> bool) {
    let [.., from, end] = points.as_slice() else { return };
    let (from, end) = (*from, *end);
    let inward = end.position - goal;
    let direction = Vec3::new(inward.x, 0.0, inward.z).normalize_or_zero();
    if direction == Vec3::ZERO || inward.y.abs() > SURFACE_EPSILON
        || (from.position.y - end.position.y).abs() > SURFACE_EPSILON
        || (from.position - end.position).cross(direction).length() <= SURFACE_EPSILON {
        return;
    }
    let poly = &mesh.polygons()[end.poly as usize];
    let span = Vec3::from_array(poly.aabb_max) - Vec3::from_array(poly.aabb_min);
    let probe = end.position + direction * span.length();
    let Some((0.0, exit)) = clip_polygon(mesh, end.poly, end.position, probe, 0.0, true) else { return };
    let entry = SurfacePoint { poly: end.poly, position: end.position.lerp(probe, exit as f32) };
    // Keep the normal approach inside the boundary polygon and require a walkable connection from the path.
    if entry.position.distance(end.position) > SURFACE_EPSILON
        && (entry.position - from.position).dot(direction) <= SURFACE_EPSILON
        && clear(from.position, entry.position) && clear(entry.position, end.position)
        && visible(mesh, from, entry) {
        points.insert(points.len() - 1, entry);
    }
}

fn visible(mesh: &NavMesh3D, from: SurfacePoint, to: SurfacePoint) -> bool {
    connected_segment(mesh, from, to, true, &NavAreaFilter3D::DEFAULT)
}

impl NavMesh3D {
    /// Samples an XZ displacement only when its entire segment stays on connected ground.
    pub fn sample_surface_step(&self, from: Vec3, to: Vec3, current_poly: Option<u32>) -> Option<(u32, f32)> {
        self.sample_surface_step_filtered(from, to, current_poly, &NavAreaFilter3D::DEFAULT)
    }

    pub fn sample_surface_step_filtered(&self, from: Vec3, to: Vec3, current_poly: Option<u32>, filter: &NavAreaFilter3D) -> Option<(u32, f32)> {
        let (start_poly, start_y) = self.sample_surface_height_filtered(from, current_poly, filter)?;
        let (end_poly, end_y) = self.sample_surface_height_filtered(to, Some(start_poly), filter)?;
        let start = SurfacePoint { poly: start_poly, position: from.with_y(start_y) };
        let end = SurfacePoint { poly: end_poly, position: to.with_y(end_y) };
        connected_segment(self, start, end, false, filter).then_some((end_poly, end_y))
    }
}

fn connected_segment(mesh: &NavMesh3D, from: SurfacePoint, to: SurfacePoint, require_flat: bool, filter: &NavAreaFilter3D) -> bool {
    let interval = |id| if mesh.allows_poly(id, filter) { clip_polygon(mesh, id, from.position, to.position, SURFACE_EPSILON, require_flat) } else { None };
    let Some((0.0, exit)) = interval(from.poly) else { return false };
    let mut pending = vec![(from.poly, 0.0_f64, exit)];
    let mut earliest = BTreeMap::from([(from.poly, 0.0)]);
    while let Some((id, entry, exit)) = pending.pop() {
        if entry > earliest[&id] { continue; }
        if id == to.poly && exit == 1.0 { return true; }
        for &neighbor in mesh.polygons()[id as usize].neighbors.iter().flatten() {
            let Some((low, high)) = interval(neighbor) else { continue };
            // Convex neighbors can exchange the segment only on their shared edge.
            let next = entry.max(low);
            if next > exit.min(high) || earliest.get(&neighbor).is_some_and(|&old| old <= next) {
                continue;
            }
            earliest.insert(neighbor, next);
            pending.push((neighbor, next, high));
        }
    }
    false
}

fn clip_polygon(mesh: &NavMesh3D, id: u32, from: Vec3, to: Vec3, epsilon: f32, require_flat: bool) -> Option<(f64, f64)> {
    let vertices = &mesh.polygons()[id as usize].vertex_indices;
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for (i, &vertex) in vertices.iter().enumerate() {
        let a = mesh.vertex(vertex);
        if require_flat && (a.y - from.y).abs() > SURFACE_EPSILON { return None; }
        let b = mesh.vertex(vertices[(i + 1) % vertices.len()]);
        // Scale the tolerance by edge length to absorb f32 vertex rounding at corners.
        let tolerance = f64::from(epsilon) * f64::from((b - a).length());
        let start = cross_xz_y(a, b, from) + tolerance;
        let end = cross_xz_y(a, b, to) + tolerance;
        if start < 0.0 && end < 0.0 { return None; }
        if start < 0.0 { low = low.max(start / (start - end)); }
        if end < 0.0 { high = high.min(start / (start - end)); }
        if low > high { return None; }
    }
    Some((low, high))
}
