//! Conforming edge splitting and strict-convex decomposition for carved patches.

use std::collections::BTreeSet;

use crate::MAX_VERTS_PER_POLY;
use super::{
    super::clip::{MIN_POLY_AREA, Point3, cross_xz, signed_area_xz},
    VertexTable,
};

const SPLIT_XZ_EPS: f64 = 1e-4;
const SPLIT_Y_EPS: f64 = 2e-4;
const SPLIT_T_MIN: f64 = 1e-5;

pub(super) fn edge_split_vertices(a: u32, b: u32, candidates: &BTreeSet<u32>, vtable: &VertexTable) -> Vec<(f64, u32)> {
    let pa = vtable.point(a);
    let pb = vtable.point(b);
    let dx = pb[0] - pa[0];
    let dz = pb[2] - pa[2];
    let len_sq = dx * dx + dz * dz;
    if len_sq <= SPLIT_XZ_EPS * SPLIT_XZ_EPS {
        return Vec::new();
    }
    let len = len_sq.sqrt();
    let mut hits = Vec::new();
    for &w in candidates {
        if w == a || w == b {
            continue;
        }
        let pw = vtable.point(w);
        let t = ((pw[0] - pa[0]) * dx + (pw[2] - pa[2]) * dz) / len_sq;
        if t <= SPLIT_T_MIN || t >= 1.0 - SPLIT_T_MIN {
            continue;
        }
        let perp = (cross_xz([pa[0], pa[2]], [pb[0], pb[2]], [pw[0], pw[2]]) / len).abs();
        if perp > SPLIT_XZ_EPS {
            continue;
        }
        let y_expected = pa[1] + (pb[1] - pa[1]) * t;
        if (pw[1] - y_expected).abs() > SPLIT_Y_EPS {
            continue;
        }
        hits.push((t, w));
    }
    hits.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    hits
}

pub(super) fn conform_and_split(polys: &[(usize, Vec<u32>)], verts: &BTreeSet<u32>, vtable: &VertexTable) -> Vec<(usize, Vec<u32>)> {
    let mut out = Vec::new();
    let mut queue = Vec::new();
    for (source, poly) in polys {
        let mut expanded = Vec::with_capacity(poly.len());
        for i in 0..poly.len() {
            let a = poly[i];
            let b = poly[(i + 1) % poly.len()];
            expanded.push(a);
            for (_, w) in edge_split_vertices(a, b, verts, vtable) {
                expanded.push(w);
            }
        }
        queue.push((*source, expanded));
    }
    while let Some((source, poly)) = queue.pop() {
        let pts: Vec<Point3> = poly.iter().map(|&id| vtable.point(id)).collect();
        if poly.len() < 3 || signed_area_xz(&pts) <= MIN_POLY_AREA {
            continue;
        }
        if let Some((i, j)) = find_non_strict_split(&pts) {
            let (left, right) = split_diagonal(&poly, i, j);
            queue.push((source, right));
            queue.push((source, left));
            continue;
        }
        if poly.len() > MAX_VERTS_PER_POLY {
            let (left, right) = split_diagonal(&poly, 0, MAX_VERTS_PER_POLY - 1);
            queue.push((source, right));
            queue.push((source, left));
            continue;
        }
        out.push((source, poly));
    }
    out
}

fn find_non_strict_split(pts: &[Point3]) -> Option<(usize, usize)> {
    let n = pts.len();
    for i in 0..n {
        let prev = pts[(i + n - 1) % n];
        let cur = pts[i];
        let next = pts[(i + 1) % n];
        if cross_xz([prev[0], prev[2]], [cur[0], cur[2]], [next[0], next[2]]) <= 0.0 {
            let p2 = [prev[0], prev[2]];
            let n2 = [next[0], next[2]];
            let best = (0..n)
                .filter(|&j| j != i && j != (i + 1) % n && j != (i + n - 1) % n)
                .map(|j| (cross_xz(p2, n2, [pts[j][0], pts[j][2]]).abs(), j))
                .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
            if let Some((_, j)) = best {
                return Some((i, j));
            }
        }
    }
    None
}

fn split_diagonal(poly: &[u32], i: usize, j: usize) -> (Vec<u32>, Vec<u32>) {
    let n = poly.len();
    let mut left = Vec::new();
    let mut k = i;
    loop {
        left.push(poly[k]);
        if k == j {
            break;
        }
        k = (k + 1) % n;
    }
    let mut right = Vec::new();
    let mut k = j;
    loop {
        right.push(poly[k]);
        if k == i {
            break;
        }
        k = (k + 1) % n;
    }
    (left, right)
}
