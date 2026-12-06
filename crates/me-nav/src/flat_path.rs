use std::collections::BTreeMap;

use me_base::Vec3;

use super::{NavMesh3D, SurfacePoint, geometry::cross_xz_y};

const SURFACE_EPSILON: f32 = 1e-5;

pub(super) fn straighten(mesh: &NavMesh3D, points: &mut Vec<SurfacePoint>) {
    if points.len() < 3 || points.iter().any(|point| (point.position.y - points[0].position.y).abs() > SURFACE_EPSILON) {
        return;
    }
    let mut kept = 1;
    for i in 1..points.len() {
        let next = points[i];
        // The midpoint corridor may turn at an internal partition on flat ground.
        while kept >= 2 && visible(mesh, points[kept - 2], next) {
            kept -= 1;
        }
        points[kept] = next;
        kept += 1;
    }
    points.truncate(kept);
}

pub(super) fn align_boundary_approach(mesh: &NavMesh3D, points: &mut Vec<SurfacePoint>, goal: Vec3) {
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
    let Some((0.0, exit)) = clip_flat_polygon(mesh, end.poly, end.position, probe, 0.0) else { return };
    let entry = SurfacePoint { poly: end.poly, position: end.position.lerp(probe, exit as f32) };
    // Keep the normal approach inside the boundary polygon and require a walkable connection from the path.
    if entry.position.distance(end.position) > SURFACE_EPSILON
        && (entry.position - from.position).dot(direction) <= SURFACE_EPSILON
        && visible(mesh, from, entry) {
        points.insert(points.len() - 1, entry);
    }
}

fn visible(mesh: &NavMesh3D, from: SurfacePoint, to: SurfacePoint) -> bool {
    let interval = |id| clip_flat_polygon(mesh, id, from.position, to.position, SURFACE_EPSILON);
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

fn clip_flat_polygon(mesh: &NavMesh3D, id: u32, from: Vec3, to: Vec3, epsilon: f32) -> Option<(f64, f64)> {
    let vertices = &mesh.polygons()[id as usize].vertex_indices;
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for (i, &vertex) in vertices.iter().enumerate() {
        let a = mesh.vertex(vertex);
        if (a.y - from.y).abs() > SURFACE_EPSILON { return None; }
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
