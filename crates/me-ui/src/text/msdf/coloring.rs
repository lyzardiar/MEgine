//! Chlumský edge coloring across sharp corners for multi-channel signed distance fields.

use super::contour::{CH_B, CH_G, CH_R, CH_WHITE, Contour, Edge, Shape, Vec2};

/// Angle threshold in radians (~171.89°): `sin(3.0) ≈ 0.1411` (~8.1° tangent deviation).
const CORNER_ANGLE_RAD: f64 = 3.0;

const YELLOW: u8 = CH_R | CH_G;
const CYAN: u8 = CH_G | CH_B;
const MAGENTA: u8 = CH_R | CH_B;
const PALETTE: [u8; 3] = [YELLOW, CYAN, MAGENTA];

#[inline]
fn is_corner(d_in: Vec2, d_out: Vec2, cross_threshold: f64) -> bool {
    d_in.dot(d_out) <= 0.0 || d_in.cross(d_out).abs() > cross_threshold
}

/// Assign RGB channel masks to every edge in every contour.
pub(super) fn color_shape(shape: &mut Shape) {
    let cross_threshold = CORNER_ANGLE_RAD.sin();
    for contour in &mut shape.contours {
        color_contour(contour, cross_threshold);
    }
}

fn color_contour(contour: &mut Contour, cross_threshold: f64) {
    let len = contour.edges.len();
    if len == 0 {
        return;
    }
    if len == 1 {
        contour.edges[0].color = CH_WHITE;
        return;
    }

    let mut corners = Vec::new();
    for i in 0..len {
        let prev = if i == 0 { len - 1 } else { i - 1 };
        let d_in = contour.edges[prev].end_dir();
        let d_out = contour.edges[i].start_dir();
        if is_corner(d_in, d_out, cross_threshold) {
            corners.push(i);
        }
    }

    match corners.len() {
        0 => {
            // Smooth closed contour: color all channels so no artificial seam appears.
            for edge in &mut contour.edges {
                edge.color = CH_WHITE;
            }
        }
        1 => {
            // Teardrop contour (single sharp corner): split into 3 parts (M, W, C).
            let c0 = corners[0];
            if len == 2 {
                // Split the longer edge into two parts so we have 3 edges.
                let other = 1 - c0;
                let (e_a, e_b) = contour.edges[other].split_at(0.5);
                let mut reordered = vec![contour.edges[c0], e_a, e_b];
                reordered[0].color = MAGENTA;
                reordered[1].color = CH_WHITE;
                reordered[2].color = CYAN;
                contour.edges = reordered;
            } else {
                let colors = [MAGENTA, CH_WHITE, CYAN];
                for offset in 0..len {
                    let edge_idx = (c0 + offset) % len;
                    let part = (offset * 3) / len;
                    contour.edges[edge_idx].color = colors[part.min(2)];
                }
            }
        }
        _ => {
            // Two corners on a 2-edge lens: split the second edge to prevent corner conflicts.
            if len == 2 {
                let (e_a, e_b) = contour.edges[1].split_at(0.5);
                let mut first = contour.edges[0];
                first.color = YELLOW;
                let mut e_a = e_a;
                let mut e_b = e_b;
                e_a.color = CYAN;
                e_b.color = MAGENTA;
                contour.edges = vec![first, e_a, e_b];
                return;
            }
            color_multi_corner(&mut contour.edges, &corners);
        }
    }
}

fn color_multi_corner(edges: &mut [Edge], corners: &[usize]) {
    let n = corners.len();
    let len = edges.len();
    let mut group_colors = Vec::with_capacity(n);
    for i in 0..n {
        group_colors.push(PALETTE[i % 3]);
    }
    // Guarantee the wrap-around corner never shares the exact same dual color.
    if n >= 2 && group_colors[n - 1] == group_colors[0] {
        group_colors[n - 1] = PALETTE[1];
    }

    for (g, &start) in corners.iter().enumerate() {
        let color = group_colors[g];
        let end = corners[(g + 1) % n];
        let mut idx = start;
        loop {
            edges[idx].color = color;
            idx = (idx + 1) % len;
            if idx == end {
                break;
            }
        }
    }
}
