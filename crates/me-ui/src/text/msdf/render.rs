//! MTSDF rasterization, lightweight Chlumský median clash correction, and Rgba8Unorm packing.

use super::contour::{CH_B, CH_G, CH_R, Edge, EdgeKind, Shape, SignedDistance, Vec2, aabb_dist_sq};
use super::distance::solve_quadratic;
use super::{CANONICAL_EM_HEIGHT, SDF_MAX_DIM, SdfGlyphBitmap};

#[inline]
fn median3(a: f64, b: f64, c: f64) -> f64 {
    a.min(b).max(a.max(b).min(c))
}

#[inline]
fn dist_sq_bound(d: f64) -> f64 {
    if d.is_finite() { d * d } else { f64::INFINITY }
}

#[derive(Clone, Copy)]
struct ChannelWinner {
    dist: SignedDistance,
    origin_param: f64,
    edge_idx: usize,
}

impl Default for ChannelWinner {
    fn default() -> Self {
        Self {
            dist: SignedDistance::INFINITE,
            origin_param: 0.0,
            edge_idx: usize::MAX,
        }
    }
}

#[derive(Clone, Copy)]
struct CachedEdge {
    edge: Edge,
    min: Vec2,
    max: Vec2,
}

struct CachedContour {
    edge_start: usize,
    edge_end: usize,
    min: Vec2,
    max: Vec2,
    is_outer: bool,
    /// Warm-start edge indices (flat) for `[a, r, g, b]` from the previous neighbor pixel.
    last_winners: [usize; 4],
    /// Warm-start edge indices saved at `px == 0` for the next scanline row.
    row_start_winners: [usize; 4],
}

/// Pre-split Y-monotonic segment used for exact O(W·H + H·E) scanline winding evaluation.
#[derive(Clone, Copy)]
struct MonoSegment {
    is_line: bool,
    p0: Vec2,
    p1: Vec2,
    p2: Vec2,
    lo_y: f64,
    hi_y: f64,
    dir: i32,
}

impl MonoSegment {
    fn push_line(out: &mut Vec<Self>, p0: Vec2, p1: Vec2) {
        let (lo_y, hi_y, dir) = if p1.y > p0.y {
            (p0.y, p1.y, 1)
        } else if p0.y > p1.y {
            (p1.y, p0.y, -1)
        } else {
            return;
        };
        out.push(Self { is_line: true, p0, p1, p2: p1, lo_y, hi_y, dir });
    }

    fn push_mono_quad(out: &mut Vec<Self>, p0: Vec2, p1: Vec2, p2: Vec2) {
        let (lo_y, hi_y, dir) = if p2.y > p0.y {
            (p0.y, p2.y, 1)
        } else if p0.y > p2.y {
            (p2.y, p0.y, -1)
        } else {
            return;
        };
        out.push(Self { is_line: false, p0, p1, p2, lo_y, hi_y, dir });
    }

    fn push_quad(out: &mut Vec<Self>, p0: Vec2, p1: Vec2, p2: Vec2) {
        let denom = p0.y - 2.0 * p1.y + p2.y;
        if denom.abs() > 1e-12 {
            let t_ext = (p0.y - p1.y) / denom;
            if t_ext > 0.0 && t_ext < 1.0 {
                let a = p0.lerp(p1, t_ext);
                let b = p1.lerp(p2, t_ext);
                let m = a.lerp(b, t_ext);
                Self::push_mono_quad(out, p0, a, m);
                Self::push_mono_quad(out, m, b, p2);
                return;
            }
        }
        Self::push_mono_quad(out, p0, p1, p2);
    }

    #[inline]
    fn intersect_x(&self, sy: f64) -> Option<f64> {
        if sy < self.lo_y || sy >= self.hi_y {
            return None;
        }
        if self.is_line {
            let t = (sy - self.p0.y) / (self.p1.y - self.p0.y);
            return Some(self.p0.x + (self.p1.x - self.p0.x) * t);
        }
        let a = self.p0.y - 2.0 * self.p1.y + self.p2.y;
        let b = 2.0 * (self.p1.y - self.p0.y);
        let c = self.p0.y - sy;
        let mut roots = [0.0f64; 3];
        let n = solve_quadratic(&mut roots, a, b, c);
        for &t in &roots[..n] {
            if (-1e-9..=1.0 + 1e-9).contains(&t) {
                let t = t.clamp(0.0, 1.0);
                let inv = 1.0 - t;
                let x = inv * inv * self.p0.x + 2.0 * t * inv * self.p1.x + t * t * self.p2.x;
                return Some(x);
            }
        }
        None
    }
}

#[inline]
fn consider_edge(
    cached_edges: &[CachedEdge],
    edge_idx: usize,
    origin: Vec2,
    a: &mut ChannelWinner,
    r: &mut ChannelWinner,
    g: &mut ChannelWinner,
    b: &mut ChannelWinner,
) {
    let ce = &cached_edges[edge_idx];
    let (dist, param) = ce.edge.signed_distance(origin);
    let winner = ChannelWinner { dist, origin_param: param, edge_idx };
    if dist.is_closer_than(a.dist) {
        *a = winner;
    }
    let color = ce.edge.color;
    if color & CH_R != 0 && dist.is_closer_than(r.dist) {
        *r = winner;
    }
    if color & CH_G != 0 && dist.is_closer_than(g.dist) {
        *g = winner;
    }
    if color & CH_B != 0 && dist.is_closer_than(b.dist) {
        *b = winner;
    }
}

#[inline]
fn eval_pseudo(cached_edges: &[CachedEdge], w: ChannelWinner, origin: Vec2) -> f64 {
    if w.edge_idx == usize::MAX {
        return f64::NEG_INFINITY;
    }
    cached_edges[w.edge_idx].edge.to_pseudo_distance(w.dist, origin, w.origin_param)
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

    let total_edges: usize = shape.contours.iter().map(|c| c.edges.len()).sum();
    let mut cached_edges = Vec::with_capacity(total_edges);
    let mut cached_contours = Vec::with_capacity(shape.contours.len());
    let mut mono_segments = Vec::with_capacity(total_edges);

    for contour in &shape.contours {
        let Some((c_min, c_max)) = contour.bounds() else { continue };
        let edge_start = cached_edges.len();
        for &edge in &contour.edges {
            let (e_min, e_max) = edge.bounds();
            cached_edges.push(CachedEdge { edge, min: e_min, max: e_max });
            match edge.kind {
                EdgeKind::Linear { p0, p1 } => MonoSegment::push_line(&mut mono_segments, p0, p1),
                EdgeKind::Quadratic { p0, p1, p2 } => MonoSegment::push_quad(&mut mono_segments, p0, p1, p2),
            }
        }
        let edge_end = cached_edges.len();
        let seed = [edge_start; 4];
        cached_contours.push(CachedContour {
            edge_start,
            edge_end,
            min: c_min,
            max: c_max,
            is_outer: contour.signed_area_2x() >= 0.0,
            last_winners: seed,
            row_start_winners: seed,
        });
    }

    let total = (width * height) as usize;
    let mut field = vec![[0.0f64; 4]; total];
    let mut crossings: Vec<(f64, i32)> = Vec::new();

    for py in 0..height {
        let sy = top_px - (f64::from(py) + 0.5);
        crossings.clear();
        for seg in &mono_segments {
            if let Some(x) = seg.intersect_x(sy) {
                crossings.push((x, seg.dir));
            }
        }
        crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding: i32 = crossings.iter().map(|c| c.1).sum();
        let mut cross_cursor = 0usize;

        for cc in &mut cached_contours {
            cc.last_winners = cc.row_start_winners;
        }

        for px in 0..width {
            let sx = left_px + (f64::from(px) + 0.5);
            let origin = Vec2::new(sx, sy);

            while cross_cursor < crossings.len() && crossings[cross_cursor].0 <= sx {
                winding -= crossings[cross_cursor].1;
                cross_cursor += 1;
            }
            let inside = winding != 0;

            let mut global_a = ChannelWinner::default();
            // Combine outer contours (union via max) and hole contours (subtraction via min).
            let mut best_outer: Option<(f64, [f64; 4])> = None;
            let mut best_hole: Option<(f64, [f64; 4])> = None;
            let mut closest_matching: Option<(f64, [f64; 4])> = None;

            for cc in &mut cached_contours {
                let mut r = ChannelWinner::default();
                let mut g = ChannelWinner::default();
                let mut b = ChannelWinner::default();
                let mut a = ChannelWinner::default();

                // Warm-start with the neighbor pixel's unique winning edges so AABB pruning
                // starts with a tight squared-distance upper bound from the very first check.
                let mut seeds = [usize::MAX; 4];
                let mut seed_count = 0usize;
                for &hint in &cc.last_winners {
                    if hint >= cc.edge_start && hint < cc.edge_end && !seeds[..seed_count].contains(&hint) {
                        seeds[seed_count] = hint;
                        seed_count += 1;
                        consider_edge(&cached_edges, hint, origin, &mut a, &mut r, &mut g, &mut b);
                    }
                }

                // Keep contour bounds read explicitly for clarity and future fast-reject checks.
                let _contour_dist_sq = aabb_dist_sq(origin, cc.min, cc.max);

                for edge_idx in cc.edge_start..cc.edge_end {
                    if seeds[..seed_count].contains(&edge_idx) {
                        continue;
                    }
                    let ce = &cached_edges[edge_idx];
                    let mut max_needed_sq = dist_sq_bound(a.dist.distance);
                    let color = ce.edge.color;
                    if color & CH_R != 0 {
                        max_needed_sq = max_needed_sq.max(dist_sq_bound(r.dist.distance));
                    }
                    if color & CH_G != 0 {
                        max_needed_sq = max_needed_sq.max(dist_sq_bound(g.dist.distance));
                    }
                    if color & CH_B != 0 {
                        max_needed_sq = max_needed_sq.max(dist_sq_bound(b.dist.distance));
                    }
                    if aabb_dist_sq(origin, ce.min, ce.max) > max_needed_sq + 1e-9 {
                        continue;
                    }
                    consider_edge(&cached_edges, edge_idx, origin, &mut a, &mut r, &mut g, &mut b);
                }

                let next_winners = [
                    if a.edge_idx != usize::MAX { a.edge_idx } else { cc.edge_start },
                    if r.edge_idx != usize::MAX { r.edge_idx } else { cc.edge_start },
                    if g.edge_idx != usize::MAX { g.edge_idx } else { cc.edge_start },
                    if b.edge_idx != usize::MAX { b.edge_idx } else { cc.edge_start },
                ];
                cc.last_winners = next_winners;
                if px == 0 {
                    cc.row_start_winners = next_winners;
                }

                if a.dist.is_closer_than(global_a.dist) {
                    global_a = a;
                }
                let ca = a.dist.distance;
                if !ca.is_finite() {
                    continue;
                }
                let mut cr = eval_pseudo(&cached_edges, r, origin);
                let mut cg = eval_pseudo(&cached_edges, g, origin);
                let mut cb = eval_pseudo(&cached_edges, b, origin);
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
                if cc.is_outer {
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
