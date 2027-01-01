//! MTSDF rasterization, lightweight Chlumský median clash correction, and Rgba8Unorm packing.

use super::contour::{CH_B, CH_G, CH_R, Shape, SignedDistance, Vec2};
use super::{CANONICAL_EM_HEIGHT, SDF_MAX_DIM, SdfGlyphBitmap};

#[inline]
fn median3(a: f64, b: f64, c: f64) -> f64 {
    a.min(b).max(a.max(b).min(c))
}

#[derive(Clone, Copy)]
struct ChannelWinner {
    dist: SignedDistance,
    origin_param: f64,
    edge_idx: (usize, usize),
}

impl Default for ChannelWinner {
    fn default() -> Self {
        Self {
            dist: SignedDistance::INFINITE,
            origin_param: 0.0,
            edge_idx: (usize::MAX, usize::MAX),
        }
    }
}

#[cfg(test)]
pub(super) fn render_mtsdf(shape: &Shape, synthetic_bold: bool) -> Option<SdfGlyphBitmap> {
    render_mtsdf_with_config(shape, synthetic_bold, CANONICAL_EM_HEIGHT, super::SDF_PX_RANGE)
}

pub(super) fn render_mtsdf_with_config(
    shape: &Shape,
    synthetic_bold: bool,
    em_height: f32,
    px_range_f32: f32,
) -> Option<SdfGlyphBitmap> {
    let (min_b, max_b) = shape.bounds()?;
    if !min_b.x.is_finite() || !min_b.y.is_finite() || !max_b.x.is_finite() || !max_b.y.is_finite() {
        return None;
    }

    let px_range = f64::from(px_range_f32);
    let pad = px_range.ceil().max(2.0);
    let left_px = min_b.x.floor() - pad;
    let right_px = max_b.x.ceil() + pad;
    let bottom_px = min_b.y.floor() - pad;
    let top_px = max_b.y.ceil() + pad;

    let width = (right_px - left_px).round().max(1.0) as u32;
    let height = (top_px - bottom_px).round().max(1.0) as u32;
    if width > SDF_MAX_DIM || height > SDF_MAX_DIM {
        return None;
    }

    // Small positive dilation in canonical texels for static faces lacking a `wght` axis.
    let bold_offset = if synthetic_bold {
        1.15 * (f64::from(em_height) / f64::from(CANONICAL_EM_HEIGHT))
    } else {
        0.0
    };
    let contour_is_outer: Vec<bool> = shape.contours.iter().map(|c| c.signed_area_2x() >= 0.0).collect();
    let total = (width * height) as usize;
    let mut field = vec![[0.0f64; 4]; total];

    for py in 0..height {
        let sy = top_px - (f64::from(py) + 0.5);
        for px in 0..width {
            let sx = left_px + (f64::from(px) + 0.5);
            let origin = Vec2::new(sx, sy);

            let eval_pseudo = |w: ChannelWinner| -> f64 {
                if w.edge_idx.0 == usize::MAX {
                    return f64::NEG_INFINITY;
                }
                let edge = &shape.contours[w.edge_idx.0].edges[w.edge_idx.1];
                edge.to_pseudo_distance(w.dist, origin, w.origin_param)
            };

            let inside = shape.winding_number(origin) != 0;
            let mut global_a = ChannelWinner::default();
            // Combine outer contours (union via max) and hole contours (subtraction via min).
            let mut best_outer: Option<(f64, [f64; 4])> = None;
            let mut best_hole: Option<(f64, [f64; 4])> = None;
            let mut closest_matching: Option<(f64, [f64; 4])> = None;

            for (ci, contour) in shape.contours.iter().enumerate() {
                let mut r = ChannelWinner::default();
                let mut g = ChannelWinner::default();
                let mut b = ChannelWinner::default();
                let mut a = ChannelWinner::default();

                for (ei, edge) in contour.edges.iter().enumerate() {
                    let (dist, param) = edge.signed_distance(origin);
                    let winner = ChannelWinner { dist, origin_param: param, edge_idx: (ci, ei) };
                    if dist.is_closer_than(a.dist) {
                        a = winner;
                    }
                    if edge.color & CH_R != 0 && dist.is_closer_than(r.dist) {
                        r = winner;
                    }
                    if edge.color & CH_G != 0 && dist.is_closer_than(g.dist) {
                        g = winner;
                    }
                    if edge.color & CH_B != 0 && dist.is_closer_than(b.dist) {
                        b = winner;
                    }
                }

                if a.dist.is_closer_than(global_a.dist) {
                    global_a = a;
                }
                let ca = a.dist.distance;
                if !ca.is_finite() {
                    continue;
                }
                let mut cr = eval_pseudo(r);
                let mut cg = eval_pseudo(g);
                let mut cb = eval_pseudo(b);
                if !cr.is_finite() { cr = ca; }
                if !cg.is_finite() { cg = ca; }
                if !cb.is_finite() { cb = ca; }
                let c_med = median3(cr, cg, cb);
                let sample = [cr, cg, cb, ca];

                if (c_med >= 0.0) == inside {
                    let abs_d = ca.abs();
                    if closest_matching.is_none_or(|(best, _)| abs_d < best) {
                        closest_matching = Some((abs_d, sample));
                    }
                }
                if contour_is_outer[ci] {
                    if best_outer.is_none_or(|(best, _)| c_med > best) {
                        best_outer = Some((c_med, sample));
                    }
                } else if best_hole.is_none_or(|(best, _)| c_med < best) {
                    best_hole = Some((c_med, sample));
                }
            }

            let combined = match (best_outer, best_hole) {
                (Some((om, os)), Some((hm, hs))) => if om <= hm { os } else { hs },
                (Some((_, os)), None) => os,
                (None, Some((_, hs))) => hs,
                (None, None) => [global_a.dist.distance; 4],
            };
            let [mut sd_r, mut sd_g, mut sd_b, mut sd_a] = combined;

            // Stabilize nested islands (e.g. '回') and any overlapping-contour sign disagreement
            // against the exact non-zero winding rule.
            if (sd_a >= 0.0) != inside && global_a.dist.distance.is_finite() {
                let mag = global_a.dist.distance.abs();
                sd_a = if inside { mag } else { -mag };
            }
            if (median3(sd_r, sd_g, sd_b) >= 0.0) != inside {
                if let Some((_, matching)) = closest_matching {
                    [sd_r, sd_g, sd_b, sd_a] = matching;
                } else {
                    sd_r = sd_a;
                    sd_g = sd_a;
                    sd_b = sd_a;
                }
            }
            sd_r += bold_offset;
            sd_g += bold_offset;
            sd_b += bold_offset;
            sd_a += bold_offset;

            field[(py * width + px) as usize] = [sd_r, sd_g, sd_b, sd_a];
        }
    }

    correct_median_clashes(&mut field, width as usize, height as usize);

    let mut rgba = Vec::with_capacity(total * 4);
    for &[r, g, b, a] in &field {
        rgba.push(encode_u8(r, px_range));
        rgba.push(encode_u8(g, px_range));
        rgba.push(encode_u8(b, px_range));
        rgba.push(encode_u8(a, px_range));
    }

    let inv_em = 1.0 / f64::from(em_height);
    Some(SdfGlyphBitmap {
        width,
        height,
        left: (left_px * inv_em) as f32,
        top: (top_px * inv_em) as f32,
        em_scale: em_height,
        px_range: px_range_f32,
        rgba,
    })
}

#[inline]
fn encode_u8(sd: f64, px_range: f64) -> u8 {
    let norm = (0.5 + sd / px_range).clamp(0.0, 1.0);
    (norm * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// Lightweight Chlumský median clash check: collapse RGB to true SDF only on
/// neighboring pixels where two channels cross and invert the median sign against
/// the true signed distance, preserving genuine sharp corners untouched.
fn correct_median_clashes(field: &mut [[f64; 4]], width: usize, height: usize) {
    let mut flagged = vec![false; field.len()];
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            let a = field[idx];
            let mut clash = false;
            for (nx, ny) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if nx >= width || ny >= height {
                    continue;
                }
                let b = field[ny * width + nx];
                if pair_clashes(a, b) {
                    clash = true;
                    break;
                }
            }
            if clash {
                flagged[idx] = true;
            }
        }
    }
    for (pixel, is_flagged) in field.iter_mut().zip(flagged) {
        if is_flagged {
            let true_sd = pixel[3];
            pixel[0] = true_sd;
            pixel[1] = true_sd;
            pixel[2] = true_sd;
        }
    }
}

fn pair_clashes(a: [f64; 4], b: [f64; 4]) -> bool {
    const PAIRS: [(usize, usize); 3] = [(0, 1), (1, 2), (0, 2)];
    for (i, j) in PAIRS {
        let da = a[i] - a[j];
        let db = b[i] - b[j];
        let denom = da - db;
        if denom.abs() < 1e-6 {
            continue;
        }
        let t = da / denom;
        if !(0.05..=0.95).contains(&t) {
            continue;
        }
        let mid_r = a[0] + (b[0] - a[0]) * t;
        let mid_g = a[1] + (b[1] - a[1]) * t;
        let mid_b = a[2] + (b[2] - a[2]) * t;
        let mid_med = median3(mid_r, mid_g, mid_b);
        let mid_true = a[3] + (b[3] - a[3]) * t;
        // Genuine sharp corners keep the same sign and stay close to true SDF.
        if mid_med * mid_true < 0.0 && (mid_med - mid_true).abs() > 0.35 {
            return true;
        }
    }
    false
}
