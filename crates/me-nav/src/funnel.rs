use me_base::Vec3;

use super::{SurfacePoint, geometry::{cross_xz_y, distance_squared}, route::Portal};

#[derive(Clone, Copy)]
struct Corner {
    point: SurfacePoint,
    portal: isize,
}

fn same_xz(a: Vec3, b: Vec3) -> bool {
    a.x == b.x && a.z == b.z
}

fn horizontal_corners(portals: &[Portal], start: SurfacePoint, end: SurfacePoint) -> Vec<Corner> {
    let start = Corner { point: start, portal: -1 };
    let mut corners = vec![start];
    let mut apex = start;
    let (mut left, mut right) = (apex, apex);
    let mut i = 0;
    while i <= portals.len() {
        let portal = portals.get(i).copied().unwrap_or(Portal { right: end.position, left: end.position, next_poly: end.poly });
        let a = apex.point.position;
        let r = right.point.position;
        let l = left.point.position;
        if cross_xz_y(a, r, portal.right) >= 0.0 {
            if same_xz(a, r) || cross_xz_y(a, l, portal.right) <= 0.0 {
                right = Corner { point: SurfacePoint { poly: portal.next_poly, position: portal.right }, portal: i as isize };
            } else {
                apex = left;
                corners.push(apex);
                (left, right) = (apex, apex);
                i = (apex.portal + 1) as usize;
                continue;
            }
        }
        if cross_xz_y(a, l, portal.left) <= 0.0 {
            if same_xz(a, l) || cross_xz_y(a, r, portal.left) >= 0.0 {
                left = Corner { point: SurfacePoint { poly: portal.next_poly, position: portal.left }, portal: i as isize };
            } else {
                apex = right;
                corners.push(apex);
                (left, right) = (apex, apex);
                i = (apex.portal + 1) as usize;
                continue;
            }
        }
        i += 1;
    }
    corners.push(Corner { point: end, portal: portals.len() as isize });
    corners
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 { a[0] * b[1] - a[1] * b[0] }
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 { a[0] * b[0] + a[1] * b[1] }
fn difference(a: Vec3, b: Vec3) -> [f64; 2] { [f64::from(a.x) - f64::from(b.x), f64::from(a.z) - f64::from(b.z)] }

// Both XZ coordinates and Y lie on the shared edge. For overlapping collinear
// segments, choose the earliest crossing after the preceding portal.
fn crossing(a: Vec3, b: Vec3, portal: Portal, previous_t: f64) -> (f64, SurfacePoint) {
    let path = difference(b, a);
    let edge = difference(portal.right, portal.left);
    let offset = difference(portal.left, a);
    let determinant = cross(path, edge);
    let path_length_squared = dot(path, path);
    let edge_length_squared = dot(edge, edge);
    let (t, s) = if determinant.abs() > 1e-12 * (path_length_squared * edge_length_squared).sqrt() {
        ((cross(offset, edge) / determinant).clamp(previous_t, 1.0), (cross(offset, path) / determinant).clamp(0.0, 1.0))
    } else {
        let t = if path_length_squared == 0.0 {
            previous_t
        } else {
            let left = dot(offset, path) / path_length_squared;
            let right = left + dot(edge, path) / path_length_squared;
            left.min(right).clamp(previous_t, 1.0)
        };
        let delta = [path[0] * t - offset[0], path[1] * t - offset[1]];
        let s = if edge_length_squared == 0.0 { 0.0 } else { (dot(delta, edge) / edge_length_squared).clamp(0.0, 1.0) };
        (t, s)
    };
    let position = Vec3::from_array(std::array::from_fn(|i| {
        let l = f64::from(portal.left[i]);
        (l + s * (f64::from(portal.right[i]) - l)) as f32
    }));
    (t, SurfacePoint { poly: portal.next_poly, position })
}

fn append_height_profile(output: &mut Vec<SurfacePoint>, profile: &[(f64, SurfacePoint)]) {
    let mut pending = vec![(0, profile.len() - 1)];
    while let Some((first, last)) = pending.pop() {
        let (ta, a) = profile[first];
        let (tb, b) = profile[last];
        let mut split = None;
        let mut max_error = 1e-3;
        for i in first + 1..last {
            let (t, point) = profile[i];
            let f = if tb > ta { (t - ta) / (tb - ta) } else { 0.0 };
            let y = f64::from(a.position.y) + f * (f64::from(b.position.y) - f64::from(a.position.y));
            let error = (f64::from(point.position.y) - y).abs();
            if error > max_error {
                max_error = error;
                split = Some(i);
            }
        }
        if let Some(i) = split {
            pending.push((i, last));
            pending.push((first, i));
        } else {
            output.push(b);
        }
    }
}

pub(super) fn pull(portals: &[Portal], start: SurfacePoint, end: SurfacePoint) -> Vec<SurfacePoint> {
    let corners = horizontal_corners(portals, start, end);
    let mut profile = Vec::new();
    let mut points = vec![start];
    for pair in corners.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        profile.clear();
        profile.push((0.0, a.point));
        let mut previous_t = 0.0;
        for i in a.portal + 1..b.portal {
            let sample = crossing(a.point.position, b.point.position, portals[i as usize], previous_t);
            previous_t = sample.0;
            profile.push(sample);
        }
        profile.push((1.0, b.point));
        append_height_profile(&mut points, &profile);
    }
    let distinct = |a: SurfacePoint, b: SurfacePoint| distance_squared(a.position, b.position) > 1e-10;
    let mut result = vec![start];
    for &point in &points[1..points.len() - 1] {
        if distinct(point, *result.last().unwrap()) {
            result.push(point);
        }
    }
    while result.len() > 1 && !distinct(end, *result.last().unwrap()) {
        result.pop();
    }
    result.push(end);
    result
}
