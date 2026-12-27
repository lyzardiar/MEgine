//! CPU-parallel RGBA8 texture resampling, normal renormalization, alpha-edge color dilation,
//! and alpha-weighted sRGB/linear mip chain preparation.

use std::sync::OnceLock;

fn srgb_to_linear_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0.0f32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let v = i as f32 / 255.0;
            *slot = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        }
        t
    })
}

fn linear_to_srgb_lut() -> &'static [u8; 4097] {
    static LUT: OnceLock<[u8; 4097]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0u8; 4097];
        for (i, slot) in t.iter_mut().enumerate() {
            let v = i as f32 / 4096.0;
            let e = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
            *slot = (e.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        t
    })
}

#[inline]
pub(super) fn round_to_u8(value: f32) -> u8 {
    // The float just below 0.5 would round to 1.0 after adding 0.5.
    if value >= 0.5 { (value + 0.5) as u8 } else { 0 }
}

fn renormalize_normals(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let nx = px[0] as f32 * (2.0 / 255.0) - 1.0;
        let ny = px[1] as f32 * (2.0 / 255.0) - 1.0;
        let nz = (px[2] as f32 * (2.0 / 255.0) - 1.0).max(0.05);
        let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-5);
        px[0] = round_to_u8((nx * inv * 0.5 + 0.5) * 255.0);
        px[1] = round_to_u8((ny * inv * 0.5 + 0.5) * 255.0);
        px[2] = round_to_u8((nz * inv * 0.5 + 0.5) * 255.0);
        px[3] = 255;
    }
}

/// Total byte length of a flat RGBA8 full mipmap chain starting at square `base_size`.
pub fn prepared_mip_chain_byte_len(base_size: u32) -> usize {
    let mut s = base_size;
    let mut total = 0usize;
    loop {
        total += (s * s * 4) as usize;
        if s <= 1 {
            break;
        }
        s = (s / 2).max(1);
    }
    total
}

fn dilate_alpha_edges(rgba: &mut [u8], size: usize, max_steps: u8) {
    if size == 0 || max_steps == 0 || rgba.len() < size * size * 4 {
        return;
    }
    const UNVISITED: u8 = u8::MAX;
    const QUEUED: u8 = u8::MAX - 1;
    let total = size * size;
    let pixels = rgba[..total * 4].as_chunks::<4>().0;
    let transparent_first = pixels[0][3] < 16;
    let Some(mixed_at) = pixels.iter().position(|px| (px[3] < 16) != transparent_first) else {
        return;
    };
    let mut dist = vec![if transparent_first { UNVISITED } else { 0 }; total];
    for (distance, pixel) in dist[mixed_at..].iter_mut().zip(&pixels[mixed_at..]) {
        *distance = if pixel[3] < 16 { UNVISITED } else { 0 };
    }
    let mut frontier = Vec::new();
    for y in 0..size {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(size - 1);
        for x in 0..size {
            let idx = y * size + x;
            if dist[idx] != 0 {
                continue;
            }
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(size - 1);
            let mut on_edge = false;
            'scan: for ny in y0..=y1 {
                let row = ny * size;
                for nx in x0..=x1 {
                    if dist[row + nx] == UNVISITED {
                        on_edge = true;
                        break 'scan;
                    }
                }
            }
            if on_edge {
                frontier.push(idx);
            }
        }
    }
    let mut candidates = Vec::new();
    for step in 1..=max_steps {
        if frontier.is_empty() {
            break;
        }
        candidates.clear();
        for &idx in &frontier {
            let x = idx % size;
            let y = idx / size;
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(size - 1);
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(size - 1);
            for ny in y0..=y1 {
                let row = ny * size;
                for nx in x0..=x1 {
                    let ni = row + nx;
                    if dist[ni] == UNVISITED {
                        dist[ni] = QUEUED;
                        candidates.push(ni);
                    }
                }
            }
        }
        if candidates.is_empty() {
            break;
        }
        for &ci in &candidates {
            let x = ci % size;
            let y = ci / size;
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(size - 1);
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(size - 1);
            let mut r_sum = 0u32;
            let mut g_sum = 0u32;
            let mut b_sum = 0u32;
            let mut count = 0u32;
            for ny in y0..=y1 {
                let row = ny * size;
                for nx in x0..=x1 {
                    let ni = row + nx;
                    if dist[ni] < step {
                        let pi = ni * 4;
                        r_sum += u32::from(rgba[pi]);
                        g_sum += u32::from(rgba[pi + 1]);
                        b_sum += u32::from(rgba[pi + 2]);
                        count += 1;
                    }
                }
            }
            if count > 0 {
                let half = count / 2;
                let di = ci * 4;
                rgba[di] = ((r_sum + half) / count) as u8;
                rgba[di + 1] = ((g_sum + half) / count) as u8;
                rgba[di + 2] = ((b_sum + half) / count) as u8;
            }
        }
        for &ci in &candidates {
            dist[ci] = step;
        }
        std::mem::swap(&mut frontier, &mut candidates);
    }
}

/// CPU-parallel-safe helper: resizes an RGBA8 image to `target_size`, optionally renormalizes
/// normal vectors, applies alpha-bleed dilation for sRGB color textures, and generates the
/// entire mip chain into one contiguous byte buffer.
pub fn prepare_texture_mips_rgba(
    w: u32,
    h: u32,
    rgba: &[u8],
    target_size: u32,
    srgb: bool,
    is_normal: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(prepared_mip_chain_byte_len(target_size));
    resample_rgba_bilinear(w, h, rgba, target_size, srgb && !is_normal, &mut out);
    if is_normal {
        renormalize_normals(&mut out);
    } else if srgb {
        dilate_alpha_edges(&mut out, target_size as usize, 12);
    }
    let s2l = if srgb { Some(srgb_to_linear_lut()) } else { None };
    let l2s = if srgb { Some(linear_to_srgb_lut()) } else { None };
    let mut cur_size = target_size as usize;
    let mut cur_len = out.len();
    while cur_size > 1 {
        let next_size = cur_size / 2;
        let next_len = next_size * next_size * 4;
        let offset = out.len();
        out.resize(offset + next_len, 0);
        let (previous, next) = out.split_at_mut(offset);
        downsample_rgba_2x2(&previous[offset - cur_len..], cur_size, next_size, s2l, l2s, next);
        if is_normal {
            renormalize_normals(next);
        }
        cur_size = next_size;
        cur_len = next_len;
    }
    out
}

fn downsample_rgba_2x2(
    src: &[u8],
    sw: usize,
    nw: usize,
    s2l: Option<&[f32; 256]>,
    l2s: Option<&[u8; 4097]>,
    out: &mut [u8],
) {
    let row_stride = sw * 4;
    if let (Some(s2l), Some(l2s)) = (s2l, l2s) {
        for y in 0..nw {
            let r0 = &src[(y * 2) * row_stride..(y * 2 + 1) * row_stride];
            let r1 = &src[(y * 2 + 1) * row_stride..(y * 2 + 2) * row_stride];
            let dst = &mut out[y * nw * 4..(y + 1) * nw * 4];
            for x in 0..nw {
                let sx = x * 8;
                let dx = x * 4;
                let a0 = r0[sx + 3];
                let a1 = r0[sx + 7];
                let a2 = r1[sx + 3];
                let a3 = r1[sx + 7];
                let w0 = a0 as f32;
                let w1 = a1 as f32;
                let w2 = a2 as f32;
                let w3 = a3 as f32;
                let w_sum = w0 + w1 + w2 + w3;
                let (r, g, b) = if w_sum > 0.0 {
                    let inv_w = 1.0 / w_sum;
                    (
                        (s2l[r0[sx] as usize] * w0 + s2l[r0[sx + 4] as usize] * w1 + s2l[r1[sx] as usize] * w2 + s2l[r1[sx + 4] as usize] * w3) * inv_w,
                        (s2l[r0[sx + 1] as usize] * w0 + s2l[r0[sx + 5] as usize] * w1 + s2l[r1[sx + 1] as usize] * w2 + s2l[r1[sx + 5] as usize] * w3) * inv_w,
                        (s2l[r0[sx + 2] as usize] * w0 + s2l[r0[sx + 6] as usize] * w1 + s2l[r1[sx + 2] as usize] * w2 + s2l[r1[sx + 6] as usize] * w3) * inv_w,
                    )
                } else {
                    (
                        (s2l[r0[sx] as usize] + s2l[r0[sx + 4] as usize] + s2l[r1[sx] as usize] + s2l[r1[sx + 4] as usize]) * 0.25,
                        (s2l[r0[sx + 1] as usize] + s2l[r0[sx + 5] as usize] + s2l[r1[sx + 1] as usize] + s2l[r1[sx + 5] as usize]) * 0.25,
                        (s2l[r0[sx + 2] as usize] + s2l[r0[sx + 6] as usize] + s2l[r1[sx + 2] as usize] + s2l[r1[sx + 6] as usize]) * 0.25,
                    )
                };
                let a = (a0 as u32 + a1 as u32 + a2 as u32 + a3 as u32 + 2) >> 2;
                dst[dx] = l2s[(r * 4096.0 + 0.5).clamp(0.0, 4096.0) as usize];
                dst[dx + 1] = l2s[(g * 4096.0 + 0.5).clamp(0.0, 4096.0) as usize];
                dst[dx + 2] = l2s[(b * 4096.0 + 0.5).clamp(0.0, 4096.0) as usize];
                dst[dx + 3] = a as u8;
            }
        }
    } else {
        for y in 0..nw {
            let r0 = &src[(y * 2) * row_stride..(y * 2 + 1) * row_stride];
            let r1 = &src[(y * 2 + 1) * row_stride..(y * 2 + 2) * row_stride];
            let dst = &mut out[y * nw * 4..(y + 1) * nw * 4];
            for x in 0..nw {
                let sx = x * 8;
                let dx = x * 4;
                dst[dx] = ((r0[sx] as u32 + r0[sx + 4] as u32 + r1[sx] as u32 + r1[sx + 4] as u32 + 2) >> 2) as u8;
                dst[dx + 1] = ((r0[sx + 1] as u32 + r0[sx + 5] as u32 + r1[sx + 1] as u32 + r1[sx + 5] as u32 + 2) >> 2) as u8;
                dst[dx + 2] = ((r0[sx + 2] as u32 + r0[sx + 6] as u32 + r1[sx + 2] as u32 + r1[sx + 6] as u32 + 2) >> 2) as u8;
                dst[dx + 3] = ((r0[sx + 3] as u32 + r0[sx + 7] as u32 + r1[sx + 3] as u32 + r1[sx + 7] as u32 + 2) >> 2) as u8;
            }
        }
    }
}

fn resample_rgba_bilinear(sw: u32, sh: u32, src: &[u8], dst: u32, srgb: bool, out: &mut Vec<u8>) {
    let expected = (sw * sh * 4) as usize;
    if sw == dst && sh == dst && src.len() >= expected {
        out.extend_from_slice(&src[..expected]);
        return;
    }
    out.resize((dst * dst * 4) as usize, 255);
    if src.len() < expected || sw == 0 || sh == 0 {
        return;
    }
    let transfer = srgb.then(|| (srgb_to_linear_lut(), linear_to_srgb_lut()));
    if dst != 0 && sw >= dst * 2 && sh >= dst * 2 && sw.is_multiple_of(dst) && sh.is_multiple_of(dst) {
        let bx = (sw / dst) as usize;
        let by = (sh / dst) as usize;
        let count = (bx * by) as u64;
        let half = count / 2;
        let swu = sw as usize;
        let dstu = dst as usize;
        for y in 0..dstu {
            for x in 0..dstu {
                let di = (y * dstu + x) * 4;
                if let Some((s2l, l2s)) = transfer {
                    let mut rgb_w = [0.0f64; 3];
                    let mut rgb_u = [0.0f64; 3];
                    let mut a_sum = 0u64;
                    for oy in 0..by {
                        let row = (y * by + oy) * swu;
                        for ox in 0..bx {
                            let si = (row + x * bx + ox) * 4;
                            let a = u64::from(src[si + 3]);
                            for c in 0..3 {
                                let color = f64::from(s2l[src[si + c] as usize]);
                                rgb_w[c] += color * a as f64;
                                rgb_u[c] += color;
                            }
                            a_sum += a;
                        }
                    }
                    let (rgb, weight) = if a_sum > 0 { (rgb_w, a_sum) } else { (rgb_u, count) };
                    let encode_scale = 4096.0 / weight as f64;
                    for c in 0..3 {
                        out[di + c] = l2s[(rgb[c] * encode_scale + 0.5).clamp(0.0, 4096.0) as usize];
                    }
                    out[di + 3] = ((a_sum + half) / count) as u8;
                } else {
                    let mut acc = [0u64; 4];
                    for oy in 0..by {
                        let row = (y * by + oy) * swu;
                        for ox in 0..bx {
                            let si = (row + x * bx + ox) * 4;
                            acc[0] += u64::from(src[si]);
                            acc[1] += u64::from(src[si + 1]);
                            acc[2] += u64::from(src[si + 2]);
                            acc[3] += u64::from(src[si + 3]);
                        }
                    }
                    out[di] = ((acc[0] + half) / count) as u8;
                    out[di + 1] = ((acc[1] + half) / count) as u8;
                    out[di + 2] = ((acc[2] + half) / count) as u8;
                    out[di + 3] = ((acc[3] + half) / count) as u8;
                }
            }
        }
        return;
    }
    let scale_x = sw as f32 / dst as f32;
    let scale_y = sh as f32 / dst as f32;
    let swi = (sw - 1) as f32;
    let shi = (sh - 1) as f32;
    let horizontal: Vec<_> = (0..dst).map(|x| {
        let fx = ((x as f32 + 0.5) * scale_x - 0.5).clamp(0.0, swi);
        let x0 = fx.floor() as u32;
        let x1 = (x0 + 1).min(sw - 1);
        let tx = fx - x0 as f32;
        (x0, x1, tx, 1.0 - tx)
    }).collect();
    for y in 0..dst {
        let fy = ((y as f32 + 0.5) * scale_y - 0.5).clamp(0.0, shi);
        let y0 = fy.floor() as u32;
        let y1 = (y0 + 1).min(sh - 1);
        let ty = fy - y0 as f32;
        let inv_ty = 1.0 - ty;
        for (x, &(x0, x1, tx, inv_tx)) in horizontal.iter().enumerate() {
            let i00 = ((y0 * sw + x0) * 4) as usize;
            let i10 = ((y0 * sw + x1) * 4) as usize;
            let i01 = ((y1 * sw + x0) * 4) as usize;
            let i11 = ((y1 * sw + x1) * 4) as usize;
            let di = ((y * dst + x as u32) * 4) as usize;
            let w00 = inv_tx * inv_ty;
            let w10 = tx * inv_ty;
            let w01 = inv_tx * ty;
            let w11 = tx * ty;
            if let Some((s2l, l2s)) = transfer {
                let wa00 = w00 * src[i00 + 3] as f32;
                let wa10 = w10 * src[i10 + 3] as f32;
                let wa01 = w01 * src[i01 + 3] as f32;
                let wa11 = w11 * src[i11 + 3] as f32;
                let a = wa00 + wa10 + wa01 + wa11;
                let (rw00, rw10, rw01, rw11, encode_scale) = if a > 0.0 {
                    (wa00, wa10, wa01, wa11, 4096.0 / a)
                } else {
                    (w00, w10, w01, w11, 4096.0)
                };
                for c in 0..3 {
                    let v = s2l[src[i00 + c] as usize] * rw00
                        + s2l[src[i10 + c] as usize] * rw10
                        + s2l[src[i01 + c] as usize] * rw01
                        + s2l[src[i11 + c] as usize] * rw11;
                    out[di + c] = l2s[(v * encode_scale + 0.5).clamp(0.0, 4096.0) as usize];
                }
                out[di + 3] = round_to_u8(a);
            } else {
                for c in 0..4 {
                    let v = src[i00 + c] as f32 * w00
                        + src[i10 + c] as f32 * w10
                        + src[i01 + c] as f32 * w01
                        + src[i11 + c] as f32 * w11;
                    out[di + c] = round_to_u8(v);
                }
            }
        }
    }
}
