use me_base::spline_shape_2d::{PreparedSplineShape2D, StrokeRails2D};
use glam::DVec2;

use crate::sprite_shape_2d::{EdgeUvMode, MAX_EDGE_PERIODS, MAX_EDGE_SUB_TRIANGLES, MAX_FILL_GRID_CELLS, MAX_FILL_SUB_TRIANGLES};

#[derive(Clone, Copy, Debug)]
pub(super) struct Vertex {
    pub position: DVec2,
    pub corner: [f32; 2],
}

pub(super) type Triangle = [Vertex; 3];

pub(super) fn fill_mesh(shape: &PreparedSplineShape2D, tile: Option<DVec2>, phase: DVec2) -> (Vec<Triangle>, bool) {
    if !shape.is_closed || shape.fill_triangles.is_empty() {
        return (Vec::new(), false);
    }
    let triangles = || shape.fill_triangles.iter().map(|indices| indices.map(|i| shape.ring[i].position));
    let Some(tile) = tile else {
        return (triangles().map(|points| points.map(|position| Vertex { position, corner: [0.0; 2] })).collect(), false);
    };
    let [lo, hi] = bounds(shape.ring.iter().map(|point| point.position));
    let origin = DVec2::new(-phase.x, phase.y) * tile;
    match clip_fill(triangles(), lo, hi, origin, tile) {
        Some(mesh) => (mesh, false),
        None => (triangles().map(|points| points.map(|p| fill_vertex(p, lo, hi - lo))).collect(), true),
    }
}

fn bounds(points: impl Iterator<Item = DVec2>) -> [DVec2; 2] {
    points.fold([DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)],
        |[lo, hi], p| [lo.min(p), hi.max(p)])
}

fn cells(lo: f64, hi: f64, origin: f64, size: f64) -> Option<std::ops::RangeInclusive<i64>> {
    let first = ((lo - origin) / size).floor();
    let last = ((hi - origin) / size).ceil() - 1.0;
    // Keep integer grid boundaries exactly representable and bound conversion and iteration.
    if !first.is_finite() || !last.is_finite() || first.abs().max(last.abs()) >= (1_u64 << 52) as f64 { return None; }
    Some(first as i64..=last.max(first) as i64)
}

fn fill_vertex(position: DVec2, origin: DVec2, size: DVec2) -> Vertex {
    let uv = (position - origin) / size;
    Vertex { position, corner: [uv.x.clamp(0.0, 1.0) as f32, (1.0 - uv.y).clamp(0.0, 1.0) as f32] }
}

fn clip_fill(triangles: impl Iterator<Item = [DVec2; 3]>, lo: DVec2, hi: DVec2, origin: DVec2, tile: DVec2) -> Option<Vec<Triangle>> {
    let xs = cells(lo.x, hi.x, origin.x, tile.x)?;
    let ys = cells(lo.y, hi.y, origin.y, tile.y)?;
    let span = |range: &std::ops::RangeInclusive<i64>| range.end() - range.start() + 1;
    if span(&xs).checked_mul(span(&ys))? > MAX_FILL_GRID_CELLS as i64 { return None; }
    let mut out = Vec::new();
    for triangle in triangles {
        let [lo, hi] = bounds(triangle.into_iter());
        for x in cells(lo.x, hi.x, origin.x, tile.x)? {
            let x0 = (x as f64).mul_add(tile.x, origin.x);
            let x1 = ((x + 1) as f64).mul_add(tile.x, origin.x);
            let column = clip_band(&triangle, 0, x0, x1);
            if column.len() < 3 { continue; }
            let [lo, hi] = bounds(column.iter().copied());
            for y in cells(lo.y, hi.y, origin.y, tile.y)? {
                let y0 = (y as f64).mul_add(tile.y, origin.y);
                let y1 = ((y + 1) as f64).mul_add(tile.y, origin.y);
                let cell = clip_band(&column, 1, y0, y1);
                for edge in cell.get(1..).unwrap_or_default().windows(2) {
                    let p = [cell[0], edge[0], edge[1]];
                    if area2(p) <= 2.0e-12 { continue; }
                    if out.len() == MAX_FILL_SUB_TRIANGLES { return None; }
                    out.push(p.map(|p| fill_vertex(p, DVec2::new(x0, y0), tile)));
                }
            }
        }
    }
    Some(out)
}

fn clip_band(input: &[DVec2], axis: usize, lo: f64, hi: f64) -> Vec<DVec2> {
    let below = clip_plane(input, axis, lo, true);
    clip_plane(&below, axis, hi, false)
}

fn clip_plane(input: &[DVec2], axis: usize, bound: f64, keep_above: bool) -> Vec<DVec2> {
    let inside = |p: DVec2| if keep_above { p[axis] >= bound } else { p[axis] <= bound };
    let Some(&last) = input.last() else { return Vec::new(); };
    let mut prev = last;
    let mut out = Vec::with_capacity(input.len() + 1);
    for &next in input {
        if inside(prev) != inside(next) {
            let (a, b) = if prev[axis] < next[axis] { (prev, next) } else { (next, prev) };
            let t = (bound - a[axis]) / (b[axis] - a[axis]);
            let mut cut = if t == 0.0 { a } else if t == 1.0 { b } else { a + (b - a) * t };
            cut[axis] = bound;
            if out.last() != Some(&cut) { out.push(cut); }
        }
        if inside(next) && out.last() != Some(&next) { out.push(next); }
        prev = next;
    }
    if out.len() > 1 && out.first() == out.last() { out.pop(); }
    out
}

fn area2([a, b, c]: [DVec2; 3]) -> f64 { (b - a).perp_dot(c - a) }

pub(super) fn edge_mesh(shape: &PreparedSplineShape2D, tile: f64, mode: EdgeUvMode) -> (Vec<Triangle>, bool) {
    if shape.stroke_edges.is_empty() { return (Vec::new(), false); }
    let Some(&length) = shape.arc_lengths.get(shape.stroke_edges.len()) else { return (Vec::new(), false); };
    if length <= 0.0 || !length.is_finite() { return (Vec::new(), false); }
    let physical = length / tile;
    let max = MAX_EDGE_PERIODS as f64;
    let mut periods = match mode {
        EdgeUvMode::SeamlessStretch => physical.round().clamp(1.0, max),
        EdgeUvMode::ContinuousArcLength => physical.min(max),
    };
    let mut limited = mode == EdgeUvMode::ContinuousArcLength && physical > max;
    if (periods - periods.round()).abs() <= periods * f64::from(f32::EPSILON) { periods = periods.round(); }
    loop {
        if let Some(mesh) = build_edge(shape, periods, length) { return (mesh, limited); }
        // Each additional period cuts at most one strip per ring. Leave room for every
        // unsplit strip and both patches at each corner (plus open start/end caps),
        // while retaining integral closure.
        let cap_reserve = if shape.is_closed { 0 } else { 2 };
        let safe_periods = (MAX_EDGE_SUB_TRIANGLES / 2).saturating_sub(2 * shape.stroke_edges.len() + cap_reserve);
        periods = safe_periods as f64;
        limited = true;
    }
}

fn build_edge(shape: &PreparedSplineShape2D, total: f64, length: f64) -> Option<Vec<Triangle>> {
    let mut out = Vec::new();
    let count = shape.stroke_edges.len();
    let max_arc_index = shape.arc_lengths.len().saturating_sub(1);
    let arc_u = |index: usize| {
        if index >= count { total } else { shape.arc_lengths[index.min(max_arc_index)] / length * total }
    };
    if !shape.is_closed
        && let Some(patches) = shape.corner_joins.first().and_then(|join| join.patches)
    {
        for patch in patches {
            out.push(std::array::from_fn(|i| Vertex { position: patch.positions[i], corner: [0.0, patch.v[i]] }));
        }
        if out.len() > MAX_EDGE_SUB_TRIANGLES { return None; }
    }
    for (index, edge) in shape.stroke_edges.iter().enumerate() {
        let (start, end) = (arc_u(index), arc_u(index + 1));
        let mut a = start;
        let mut incoming_u = 0.0;
        for cut in ((start + 1.0e-6).floor() as u32 + 1)..=((end - 1.0e-6).ceil().max(1.0) as u32 - 1) {
            let b = f64::from(cut);
            if b < end { append_strip(&mut out, a, b, start, end, edge.start, edge.end); a = b; }
        }
        if end > a { incoming_u = append_strip(&mut out, a, end, start, end, edge.start, edge.end); }
        let next = index + 1;
        if shape.is_closed {
            if let Some(patches) = shape.corner_joins[next % count].patches {
                let outgoing_start = if next == count { 0.0 } else { end };
                let outgoing_end = arc_u(if next == count { 1 } else { next + 1 });
                let first_cut = (outgoing_start + 1.0e-6).floor() + 1.0;
                let outgoing_u = tile_uv(outgoing_start, outgoing_end.min(first_cut))[0];
                for (patch, u) in patches.into_iter().zip([incoming_u, outgoing_u]) {
                    out.push(std::array::from_fn(|i| Vertex { position: patch.positions[i], corner: [u, patch.v[i]] }));
                }
            }
        } else if let Some(patches) = shape.corner_joins.get(next).and_then(|join| join.patches) {
            let outgoing_u = if next < count {
                let outgoing_start = end;
                let outgoing_end = arc_u(next + 1);
                let first_cut = (outgoing_start + 1.0e-6).floor() + 1.0;
                tile_uv(outgoing_start, outgoing_end.min(first_cut))[0]
            } else {
                incoming_u
            };
            for (patch, u) in patches.into_iter().zip([incoming_u, outgoing_u]) {
                out.push(std::array::from_fn(|i| Vertex { position: patch.positions[i], corner: [u, patch.v[i]] }));
            }
        }
        if out.len() > MAX_EDGE_SUB_TRIANGLES { return None; }
    }
    Some(out)
}

fn tile_uv(a: f64, b: f64) -> [f32; 2] {
    let period = (a + (b - a) * 0.5).floor();
    [a, b].map(|u| (u - period).clamp(0.0, 1.0) as f32)
}

fn append_strip(out: &mut Vec<Triangle>, a: f64, b: f64, start: f64, end: f64, from: StrokeRails2D, to: StrokeRails2D) -> f32 {
    let rails = |u| {
        if u == start { return from; }
        if u == end { return to; }
        let t = (u - start) / (end - start);
        StrokeRails2D { outer: from.outer.lerp(to.outer, t), inner: from.inner.lerp(to.inner, t) }
    };
    let [u0, u1] = tile_uv(a, b);
    let (p, q) = (rails(a), rails(b));
    let vertices = [
        Vertex { position: p.outer, corner: [u0, 0.0] },
        Vertex { position: q.outer, corner: [u1, 0.0] },
        Vertex { position: q.inner, corner: [u1, 1.0] },
        Vertex { position: p.inner, corner: [u0, 1.0] },
    ];
    let make = |indices: [usize; 3]| indices.map(|i| vertices[i]);
    let first = [make([0, 1, 2]), make([0, 2, 3])];
    let second = [make([0, 1, 3]), make([1, 2, 3])];
    let area = |triangle: Triangle| area2(triangle.map(|v| v.position));
    let min = |[a, b]: [Triangle; 2]| area(a).min(area(b));
    let triangles = if min(first) >= min(second) { first } else { second };
    out.extend(triangles.into_iter().filter(|&triangle| area(triangle) > 2.0e-12));
    u1
}
