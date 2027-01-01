//! Pure-math Ramer-Douglas-Peucker polyline simplification for 2D contours.

use glam::DVec2;

fn distance_to_segment(point: DVec2, start: DVec2, end: DVec2) -> f64 {
    let chord = end - start;
    let len2 = chord.length_squared();
    let relative = point - start;
    if len2 == 0.0 {
        return relative.length();
    }
    (relative - chord * (relative.dot(chord) / len2).clamp(0.0, 1.0)).length()
}

fn signed_area_twice(points: &[DVec2]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let pivot = points[0];
    points[1..].windows(2).map(|edge| (edge[0] - pivot).perp_dot(edge[1] - pivot)).sum()
}

fn rdp_open_indices(points: &[DVec2], start: usize, end: usize, tolerance: f64, keep: &mut [bool]) {
    let mut stack = vec![(start, end)];
    while let Some((lo, hi)) = stack.pop() {
        if hi <= lo + 1 {
            continue;
        }
        let a = points[lo];
        let b = points[hi];
        let mut max_dist = -1.0;
        let mut split = lo;
        for (i, &p) in points.iter().enumerate().take(hi).skip(lo + 1) {
            let d = distance_to_segment(p, a, b);
            if d > max_dist {
                max_dist = d;
                split = i;
            }
        }
        if max_dist > tolerance {
            keep[split] = true;
            stack.push((lo, split));
            stack.push((split, hi));
        }
    }
}

fn rdp_pass(points: &[DVec2], tolerance: f64, closed: bool) -> Vec<usize> {
    let n = points.len();
    let mut keep = vec![false; n];
    if !closed {
        keep[0] = true;
        keep[n - 1] = true;
        rdp_open_indices(points, 0, n - 1, tolerance, &mut keep);
        return (0..n).filter(|&i| keep[i]).collect();
    }

    // Anchor at vertex 0 and the vertex farthest from it so both halves split cleanly.
    let anchor = points[0];
    let split = (1..n)
        .max_by(|&a, &b| points[a].distance_squared(anchor).total_cmp(&points[b].distance_squared(anchor)))
        .unwrap_or(1);
    keep[0] = true;
    keep[split] = true;
    rdp_open_indices(points, 0, split, tolerance, &mut keep);

    // Wrap the second half around back to index 0.
    let mut wrapped: Vec<DVec2> = Vec::with_capacity(n - split + 1);
    wrapped.extend_from_slice(&points[split..n]);
    wrapped.push(points[0]);
    let mut keep_wrap = vec![false; wrapped.len()];
    keep_wrap[0] = true;
    keep_wrap[wrapped.len() - 1] = true;
    rdp_open_indices(&wrapped, 0, wrapped.len() - 1, tolerance, &mut keep_wrap);
    for (offset, &flag) in keep_wrap.iter().enumerate().take(n - split).skip(1) {
        if flag {
            keep[split + offset] = true;
        }
    }

    let mut indices: Vec<usize> = (0..n).filter(|&i| keep[i]).collect();
    if indices.len() < 3 {
        if let Some(best) = (0..n)
            .filter(|i| !keep[*i])
            .max_by(|&a, &b| {
                distance_to_segment(points[a], points[0], points[split])
                    .total_cmp(&distance_to_segment(points[b], points[0], points[split]))
            })
        {
            keep[best] = true;
            indices = (0..n).filter(|&i| keep[i]).collect();
        }
    }
    indices
}

fn removal_error(points: &[DVec2], pos: usize, closed: bool) -> f64 {
    let n = points.len();
    let prev = if pos == 0 { n - 1 } else { pos - 1 };
    let next = (pos + 1) % n;
    let _ = closed;
    distance_to_segment(points[pos], points[prev], points[next])
}

/// Simplifies a 2D open or closed polyline with iterative Ramer-Douglas-Peucker.
///
/// If the tolerance pass still produces more than `max_vertices`, removes the
/// lowest-error interior vertices one by one until `len <= max_vertices` while
/// preserving at least 3 vertices for closed contours (and original winding sign
/// whenever possible) or at least 2 vertices for open polylines.
pub fn simplify_polyline_rdp_2d(points: &[[f32; 2]], tolerance: f32, max_vertices: usize, closed: bool) -> Vec<[f32; 2]> {
    let min_vertices = if closed { 3 } else { 2 };
    if points.len() <= min_vertices || points.iter().any(|p| !p[0].is_finite() || !p[1].is_finite()) {
        return points.to_vec();
    }
    let target_max = max_vertices.max(min_vertices);
    let tol = if tolerance.is_finite() && tolerance > 0.0 { f64::from(tolerance) } else { 0.0 };
    let coords: Vec<DVec2> = points.iter().map(|p| DVec2::new(f64::from(p[0]), f64::from(p[1]))).collect();
    let original_sign = if closed { signed_area_twice(&coords).signum() } else { 0.0 };

    let mut kept_indices = if tol > 0.0 {
        rdp_pass(&coords, tol, closed)
    } else {
        (0..coords.len()).collect()
    };

    if kept_indices.len() > target_max {
        let mut working: Vec<DVec2> = kept_indices.iter().map(|&i| coords[i]).collect();
        while kept_indices.len() > target_max {
            let n = kept_indices.len();
            let range = if closed { 0..n } else { 1..n - 1 };
            let mut best_preserving: Option<(usize, f64)> = None;
            let mut best_any: Option<(usize, f64)> = None;
            for i in range {
                let err = removal_error(&working, i, closed);
                if best_any.is_none_or(|(_, best)| err < best) {
                    best_any = Some((i, err));
                }
                if closed && original_sign != 0.0 {
                    let prev = if i == 0 { n - 1 } else { i - 1 };
                    let next = (i + 1) % n;
                    let delta_area2 = (working[i] - working[prev]).perp_dot(working[next] - working[prev]);
                    let current_area2 = signed_area_twice(&working);
                    let next_area2 = current_area2 - delta_area2;
                    if next_area2.signum() == original_sign && next_area2.abs() > 0.0 {
                        if best_preserving.is_none_or(|(_, best)| err < best) {
                            best_preserving = Some((i, err));
                        }
                    }
                }
            }
            let Some((drop_idx, _)) = best_preserving.or(best_any) else { break };
            kept_indices.remove(drop_idx);
            working.remove(drop_idx);
        }
    }

    kept_indices.into_iter().map(|i| points[i]).collect()
}
