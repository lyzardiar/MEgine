//! Solid-angle HDRI environment prefiltering (mip 0 sharp, mips 1..6 GGX
//! specular convolution, mips 7..10 exact Ramamoorthi-Hanrahan L2 SH9 cosine irradiance).

use std::borrow::Cow;
use super::{ENV_HDR_HEIGHT, ENV_HDR_MIPS, ENV_HDR_WIDTH};

/// Decode Radiance `.hdr` bytes (supporting both `#?RADIANCE` and Blender/Godot `#?RGBE` headers)
/// into linear `RGBA32F` pixels `(width, height, rgba32f)`.
pub fn decode_radiance_hdr_rgba32f(bytes: &[u8]) -> Result<(u32, u32, Vec<f32>), String> {
    let normalized: Cow<'_, [u8]> = if bytes.starts_with(b"#?RGBE\n") || bytes.starts_with(b"#?RGBE\r\n") {
        let mut out = Vec::with_capacity(bytes.len() + 4);
        out.extend_from_slice(b"#?RADIANCE");
        out.extend_from_slice(&bytes[b"#?RGBE".len()..]);
        Cow::Owned(out)
    } else {
        Cow::Borrowed(bytes)
    };
    let img = image::load_from_memory_with_format(&normalized, image::ImageFormat::Hdr).map_err(|e| e.to_string())?;
    let (width, height) = (img.width(), img.height());
    if width == 0 || height == 0 {
        return Err(format!("invalid HDR dimensions: {width}x{height}"));
    }
    Ok((width, height, img.into_rgba32f().into_raw()))
}

/// Total byte length of a pre-convolved `Rgba16Float` 11-mip equirectangular HDRI pyramid.
pub fn prepared_env_hdr_byte_len() -> usize {
    env_hdr_byte_len(ENV_HDR_WIDTH, ENV_HDR_HEIGHT, ENV_HDR_MIPS)
}

fn env_hdr_byte_len(mut lw: u32, mut lh: u32, mips: u32) -> usize {
    let mut total = 0usize;
    for _ in 0..mips {
        total += (lw * lh * 8) as usize;
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    total
}

#[inline]
fn sh9_basis(x: f32, y: f32, z: f32) -> [f32; 9] {
    [
        0.282_094_8,
        0.488_602_52 * y,
        0.488_602_52 * z,
        0.488_602_52 * x,
        1.092_548_4 * x * y,
        1.092_548_4 * y * z,
        0.315_391_57 * (3.0 * z * z - 1.0),
        1.092_548_4 * x * z,
        0.546_274_2 * (x * x - y * y),
    ]
}

/// Computes Ramamoorthi-Hanrahan normalized cosine-weighted L2 SH irradiance coefficients
/// (divided by PI so uniform `L = 1` evaluates to `1.0`).
fn project_hdr_sh9_irradiance(src: &[f32], w: u32, h: u32) -> [[f32; 3]; 9] {
    let mut c = [[0.0f32; 3]; 9];
    let d_theta = std::f32::consts::PI / h as f32;
    let d_phi = std::f32::consts::TAU / w as f32;
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        let theta = v * std::f32::consts::PI;
        let (sin_t, cos_t) = theta.sin_cos();
        let d_omega = sin_t * d_theta * d_phi;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let phi = (u - 0.5) * std::f32::consts::TAU;
            let (sin_p, cos_p) = phi.sin_cos();
            let basis = sh9_basis(sin_t * cos_p, cos_t, sin_t * sin_p);
            let si = ((y * w + x) * 4) as usize;
            let r = src[si] * d_omega;
            let g = src[si + 1] * d_omega;
            let b = src[si + 2] * d_omega;
            for k in 0..9 {
                let yk = basis[k];
                c[k][0] += r * yk;
                c[k][1] += g * yk;
                c[k][2] += b * yk;
            }
        }
    }
    const A: [f32; 9] = [1.0, 2.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, 0.25, 0.25, 0.25, 0.25, 0.25];
    for k in 0..9 {
        c[k][0] *= A[k];
        c[k][1] *= A[k];
        c[k][2] *= A[k];
    }
    c
}

fn evaluate_sh9_equirect(sh: &[[f32; 3]; 9], w: u32, h: u32) -> Vec<f32> {
    let mut out = vec![0.0f32; (w * h * 4) as usize];
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        let theta = v * std::f32::consts::PI;
        let (sin_t, cos_t) = theta.sin_cos();
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let phi = (u - 0.5) * std::f32::consts::TAU;
            let (sin_p, cos_p) = phi.sin_cos();
            let basis = sh9_basis(sin_t * cos_p, cos_t, sin_t * sin_p);
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            for k in 0..9 {
                let yk = basis[k];
                r += sh[k][0] * yk;
                g += sh[k][1] * yk;
                b += sh[k][2] * yk;
            }
            let di = ((y * w + x) * 4) as usize;
            out[di] = r.max(0.0);
            out[di + 1] = g.max(0.0);
            out[di + 2] = b.max(0.0);
            out[di + 3] = 1.0;
        }
    }
    out
}

/// CPU-parallel-safe helper: resamples and spherically convolves an equirectangular RGBA32F HDRI
/// into a contiguous 11-mip `Rgba16Float` pyramid ready for GPU upload or disk cache.
pub fn prepare_environment_hdr_f16(w: u32, h: u32, rgba32f: &[f32]) -> Option<Vec<u8>> {
    prepare_environment_hdr_f16_with_sun_exclusion(w, h, rgba32f, None)
}

/// Prepares the HDR pyramid with an optional solar cap specified by equirectangular UV and radius in degrees.
/// The sharp sky retains its RGB and marks covered texels with zero alpha. The lighting mips use an annular sky fill.
/// Invalid positions or radii outside 0.25 to 5 degrees leave the HDR unmodified.
pub fn prepare_environment_hdr_f16_with_sun_exclusion(w: u32, h: u32, rgba32f: &[f32], sun_exclusion: Option<([f32; 2], f32)>) -> Option<Vec<u8>> {
    prepare_hdr_pyramid(w, h, rgba32f, ENV_HDR_WIDTH, sun_exclusion)
}

pub(crate) fn prepare_hdr_pyramid(w: u32, h: u32, rgba32f: &[f32], width: u32, sun_exclusion: Option<([f32; 2], f32)>) -> Option<Vec<u8>> {
    let height = width / 2;
    let mips = width.ilog2() + 1;
    let byte_len = env_hdr_byte_len(width, height, mips);
    let len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if len == 0 || rgba32f.len() < len { return None; }
    if len == 4 && sun_exclusion.is_none() {
        // A constant radiance field is unchanged by every normalized convolution.
        let [r, g, b, _] = rgba32f.first_chunk::<4>()?.map(clean_hdr_channel);
        let mut texel = Vec::with_capacity(8);
        pack_rgba32f_to_f16_into(&[r, g, b, 1.0], &mut texel);
        return Some(texel.repeat(byte_len / 8));
    }
    let mut out = Vec::with_capacity(byte_len);
    let mut level = resample_environment_hdr(w, h, rgba32f, width, height);
    pack_rgba32f_to_f16_into(&level, &mut out);
    if let Some((uv, radius_deg)) = sun_exclusion { exclude_hdr_sun_disk(&mut level, &mut out, width, height, uv, radius_deg); }

    // Keep the source pyramid independent of the filtered levels. A sharp emitter
    // must contribute its full solid angle to each lobe, even above the f16 limit.
    let mut levels: Vec<Vec<f32>> = Vec::with_capacity(5);
    let mut source_width = width;
    while source_width > 64 {
        let next = downsample_hdr_2x2(levels.last().map_or(level.as_slice(), Vec::as_slice), source_width, source_width / 2, source_width / 2, source_width / 4);
        levels.push(next);
        source_width /= 2;
    }
    drop(level);
    let sh9 = project_hdr_sh9_irradiance(&levels[levels.len() - 2], 128, 64);
    for mip in 1..mips {
        let w = width >> mip;
        let h = (height >> mip).max(1);
        let pixels = if mip <= 6 {
            // Invert environment_mips() in pbr_forward.wgsl.
            let roughness = (1.7 - (2.89 - 2.8 * mip as f64 / 6.0).sqrt()) / 1.4;
            let first = [1024u32, 256, 128, 64, 64, 64][mip as usize - 1].min(width / 2);
            let first = (width / 2 / first).ilog2() as usize;
            prefilter_ggx(&levels[first..], roughness.powi(4), w, h)
        } else {
            evaluate_sh9_equirect(&sh9, w, h)
        };
        pack_rgba32f_to_f16_into(&pixels, &mut out);
    }
    Some(out)
}

fn exclude_hdr_sun_disk(level: &mut [f32], sky: &mut [u8], w: u32, h: u32, [u, v]: [f32; 2], radius_deg: f32) {
    use std::f64::consts::{PI, TAU};

    if !u.is_finite() || !(0.0..=1.0).contains(&v) || !(0.25..=5.0).contains(&radius_deg) { return; }
    let u = u.rem_euclid(1.0);
    let u = if u >= 1.0 { 0.0 } else { f64::from(u) };
    let theta = f64::from(v) * PI;
    let (sin_center, cos_center) = theta.sin_cos();
    let sin_center = if v == 0.0 || v == 1.0 { 0.0 } else { sin_center };
    let (w, h) = (w as usize, h as usize);
    let step = PI / h as f64;
    let radius = f64::from(radius_deg).to_radians();
    let longitude: Vec<_> = (0..w).map(|x| (TAU * ((x as f64 + 0.5) / w as f64 - u)).cos()).collect();
    let rows = |angle: f64| {
        let start = ((theta - angle) / step).floor().max(0.0) as usize;
        let end = (((theta + angle) / step).ceil() as usize).min(h);
        (start..end).map(move |y| {
            let (sin, cos) = ((y as f64 + 0.5) * step).sin_cos();
            (y, sin, cos * cos_center, sin * sin_center)
        })
    };

    let inner_ring = (1.25 * radius).cos();
    let outer_ring = (2.0 * radius).cos();
    let mut ring = [0.0; 3];
    let mut area = 0.0;
    let pixels = level.as_chunks_mut::<4>().0;
    for (y, weight, base, scale) in rows(2.0 * radius) {
        // All texels in a row have solid angle proportional to sin(theta).
        for (pixel, &cos) in pixels[y * w..(y + 1) * w].iter().zip(&longitude) {
            let dot = base + scale * cos;
            if (outer_ring..=inner_ring).contains(&dot) {
                area += weight;
                for c in 0..3 { ring[c] += f64::from(pixel[c]) * weight; }
            }
        }
    }
    if area == 0.0 { return; }
    let ring = ring.map(|sum| sum / area);
    let cap = radius.cos();
    let core = (0.75 * radius).cos();
    for (y, _, base, scale) in rows(radius) {
        for (x, &cos) in longitude.iter().enumerate() {
            let dot = base + scale * cos;
            if dot <= cap { continue; }
            let t = if dot >= core { 1.0 } else { ((radius - dot.clamp(-1.0, 1.0).acos()) / (0.25 * radius)).clamp(0.0, 1.0) };
            let fill = t * t * (3.0 - 2.0 * t);
            if fill == 0.0 { continue; }
            let i = y * w + x;
            sky[i * 8 + 6..i * 8 + 8].fill(0);
            for c in 0..3 {
                let value = f64::from(pixels[i][c]) * (1.0 - fill) + ring[c] * fill;
                pixels[i][c] = value.min(f64::from(f32::MAX)) as f32;
            }
        }
    }
}

fn resample_environment_hdr(sw: u32, sh: u32, src: &[f32], dw: u32, dh: u32) -> Vec<f32> {
    let src = src.as_chunks::<4>().0;
    let len = dw as usize * dh as usize;
    if (sw, sh) == (dw, dh) {
        let mut out = src[..len].to_vec();
        for pixel in &mut out {
            for c in &mut pixel[..3] { *c = clean_hdr_channel(*c); }
            pixel[3] = 1.0;
        }
        return out.into_flattened();
    }

    // Filter a shrinking longitude axis first. Expand it only after filtering latitude.
    let width = sw.min(dw) as usize;
    let mut rows = [vec![[0.0; 3]; width], vec![[0.0; 3]; width]];
    let mut cached_y = [None; 2];
    let mut acc = vec![[0.0; 3]; width];
    let mut out = vec![[0.0; 4]; len];
    let u_taps: Vec<_> = if dw > sw { (0..dw).map(|x| hdr_center_taps(x, sw, dw, true)).collect() } else { Vec::new() };
    let (sh64, dh64) = (u64::from(sh), u64::from(dh));
    let half_step = std::f64::consts::FRAC_PI_2 / (sh64 * dh64) as f64;
    // The cosine difference expressed as a product retains precision at the poles.
    let band_area = |lo: u64, hi: u64| 2.0 * ((lo as f64 + hi as f64) * half_step).sin() * (((hi - lo) as f64) * half_step).sin();
    for (y, dst) in out.chunks_exact_mut(dw as usize).enumerate() {
        acc.fill([0.0; 3]);
        let mut add_row = |sy: usize, weight: f64| {
            let slot = sy % 2;
            if cached_y[slot] != Some(sy) {
                let sw = sw as usize;
                resample_hdr_row(&src[sy * sw..(sy + 1) * sw], &mut rows[slot]);
                cached_y[slot] = Some(sy);
            }
            for (value, sample) in acc.iter_mut().zip(&rows[slot]) {
                for c in 0..3 { value[c] += sample[c] * weight; }
            }
        };
        if dh < sh {
            let lo = y as u64 * sh64;
            let hi = lo + sh64;
            let inv_area = 1.0 / band_area(lo, hi);
            for sy in lo / dh64..hi.div_ceil(dh64) {
                let weight = band_area(lo.max(sy * dh64), hi.min((sy + 1) * dh64)) * inv_area;
                add_row(sy as usize, weight);
            }
        } else if dh > sh {
            let (a, b, t) = hdr_center_taps(y as u32, sh, dh, false);
            add_row(a, 1.0 - t);
            if t > 0.0 { add_row(b, t); }
        } else {
            add_row(y, 1.0);
        }

        if u_taps.is_empty() {
            for (pixel, rgb) in dst.iter_mut().zip(&acc) { *pixel = hdr_output_pixel(*rgb); }
        } else {
            for (pixel, &(a, b, t)) in dst.iter_mut().zip(&u_taps) {
                *pixel = hdr_output_pixel(std::array::from_fn(|c| acc[a][c] * (1.0 - t) + acc[b][c] * t));
            }
        }
    }
    out.into_flattened()
}

fn resample_hdr_row(src: &[[f32; 4]], dst: &mut [[f64; 3]]) {
    if src.len() == dst.len() {
        for (value, sample) in dst.iter_mut().zip(src) {
            for c in 0..3 { value[c] = f64::from(clean_hdr_channel(sample[c])); }
        }
        return;
    }
    let (sw, dw) = (src.len() as u64, dst.len() as u64);
    let inv_width = 1.0 / sw as f64;
    for (x, value) in dst.iter_mut().enumerate() {
        let lo = x as u64 * sw;
        let hi = lo + sw;
        *value = [0.0; 3];
        for sx in lo / dw..hi.div_ceil(dw) {
            let weight = (hi.min((sx + 1) * dw) - lo.max(sx * dw)) as f64 * inv_width;
            for c in 0..3 { value[c] += f64::from(clean_hdr_channel(src[sx as usize][c])) * weight; }
        }
    }
}

fn hdr_center_taps(i: u32, src: u32, dst: u32, wrap: bool) -> (usize, usize, f64) {
    let x = (f64::from(i) + 0.5) * f64::from(src) / f64::from(dst) - 0.5;
    let x = if wrap { x.rem_euclid(f64::from(src)) } else { x.clamp(0.0, f64::from(src - 1)) };
    let a = x as u32 % src;
    let b = if wrap { (a + 1) % src } else { (a + 1).min(src - 1) };
    (a as usize, b as usize, x.fract())
}

fn clean_hdr_channel(value: f32) -> f32 { if value.is_finite() { value.max(0.0) } else { 0.0 } }

fn hdr_output_pixel(rgb: [f64; 3]) -> [f32; 4] {
    let [r, g, b] = rgb.map(|value| value.min(f64::from(f32::MAX)) as f32);
    [r, g, b, 1.0]
}

fn resample_hdr_equirect(sw: u32, sh: u32, src: &[f32], dw: u32, dh: u32) -> Vec<f32> {
    // The GGX pyramid uses power-of-two dimensions, so its center taps are exact in f32.
    let taps = |i, src, dst, wrap| {
        let (a, b, t) = hdr_center_taps(i, src, dst, wrap);
        let t = t as f32;
        (a, b, 1.0 - t, t)
    };
    let u_taps: Vec<_> = (0..dw).map(|x| taps(x, sw, dw, true)).collect();
    let v_taps = (0..dh).map(|y| taps(y, sh, dh, false));
    let src = src.as_chunks::<4>().0;
    let sw = sw as usize;
    let mut out = vec![[0.0; 4]; dw as usize * dh as usize];
    for (dst, (y0, y1, ty0, ty1)) in out.chunks_exact_mut(dw as usize).zip(v_taps) {
        let (row0, row1) = (&src[y0 * sw..][..sw], &src[y1 * sw..][..sw]);
        for (pixel, &(x0, x1, tx0, tx1)) in dst.iter_mut().zip(&u_taps) {
            let (p00, p10, p01, p11) = (row0[x0], row0[x1], row1[x0], row1[x1]);
            let (w00, w10, w01, w11) = (tx0 * ty0, tx1 * ty0, tx0 * ty1, tx1 * ty1);
            for c in 0..4 {
                let val = p00[c] * w00 + p10[c] * w10 + p01[c] * w01 + p11[c] * w11;
                pixel[c] = clean_hdr_channel(val);
            }
        }
    }
    if dh == sh * 2 {
        // Across a pole the missing quarter-tap is on the same row, half a turn away.
        // A half turn commutes with horizontal interpolation on the even-sized GGX levels.
        let width = dw as usize;
        for y in [0, dh as usize - 1] {
            let (west, east) = out[y * width..][..width].split_at_mut(width / 2);
            for (a, b) in west.iter_mut().zip(east) {
                for c in 0..4 {
                    (a[c], b[c]) = (a[c] * 0.75 + b[c] * 0.25, b[c] * 0.75 + a[c] * 0.25);
                }
            }
        }
    }
    out.into_flattened()
}

/// Integrate the normalized GGX split-sum kernel for V = N on the sphere.
/// Split its long tail into nested spherical caps. The coarsest grid covers
/// the hemisphere. Finer grids add just the part above the previous cap,
/// so small, bright emitters cannot be missed by a sparse sample sequence.
fn prefilter_ggx(levels: &[Vec<f32>], alpha_sq: f64, w: u32, h: u32) -> Vec<f32> {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let kernel = |mu: f64| {
        let d = (1.0 - mu) + alpha_sq * (1.0 + mu);
        mu.max(0.0) / (d * d)
    };
    let mut sum = Vec::new();
    let mut width = 32u32;
    for (i, src) in levels.iter().enumerate().rev() {
        let n = width * 2;
        sum = if sum.is_empty() {
            vec![0.0; src.len()]
        } else {
            resample_hdr_equirect(width, width / 2, &sum, n, n / 2)
        };
        width = n;
        let step = TAU / f64::from(n);
        // The next finer cap starts exactly where this one saturates.
        let cap = |width| if width == 1024 { 3.0 } else { 5.0 };
        let radius = if n == 64 { FRAC_PI_2 } else { cap(n) * step };
        let low = kernel(radius.cos());
        let high = if i == 0 { kernel(1.0) } else { kernel((cap(n * 2) * step * 0.5).cos()) };
        let n = n as usize;
        let lat: Vec<_> = (0..n / 2).map(|y| ((y as f64 + 0.5) * step).sin_cos()).collect();
        let cos_phi: Vec<_> = (0..=n / 2).map(|x| (x as f64 * step).cos()).collect();
        let reach = (radius / step).ceil() as usize;
        let mut rows: Vec<_> = sum.as_chunks_mut::<4>().0.chunks_exact_mut(n).enumerate().collect();
        // Polar rows cover far more longitudes. Schedule them independently.
        me_jobs::par_chunks_mut(&mut rows, if n >= 256 { 1 } else { 4 }, |chunk| {
            for (index, row) in chunk {
                let y = *index;
                let (sy, cy) = lat[y];
                for j in y.saturating_sub(reach)..=(y + reach).min(n / 2 - 1) {
                    let (sj, cj) = lat[j];
                    let source = &src.as_chunks::<4>().0[j * n..][..n];
                    for (dx, &cos) in cos_phi.iter().enumerate() {
                        let weight = kernel((cy * cj + sy * sj * cos).min(1.0)).min(high) - low;
                        if weight <= 0.0 { break; }
                        let weight = (weight * sj * step * step) as f32;
                        add_wrapped_row(row, source, dx, weight);
                        if dx > 0 && dx < n / 2 { add_wrapped_row(row, source, n - dx, weight); }
                    }
                }
            }
        });
    }
    for rgba in sum.as_chunks_mut::<4>().0 {
        let inv = 1.0 / rgba[3];
        for c in &mut rgba[..3] { *c *= inv; }
        rgba[3] = 1.0;
    }
    if w == width { sum } else { resample_hdr_equirect(width, width / 2, &sum, w, h) }
}

#[inline]
fn add_wrapped_row(out: &mut [[f32; 4]], src: &[[f32; 4]], offset: usize, weight: f32) {
    let (left, right) = src.split_at(offset);
    let (a, b) = out.split_at_mut(right.len());
    for (dst, pixels) in [(a, right), (b, left)] {
        for (value, sample) in dst.iter_mut().zip(pixels) {
            for c in 0..4 { value[c] += sample[c] * weight; }
        }
    }
}

fn downsample_hdr_2x2(src: &[f32], sw: u32, sh: u32, nw: u32, nh: u32) -> Vec<f32> {
    let mut out = vec![0.0f32; (nw * nh * 4) as usize];
    for y in 0..nh {
        let sy0 = (y * 2).min(sh - 1);
        let sy1 = (y * 2 + 1).min(sh - 1);
        let w0 = ((sy0 as f32 + 0.5) / sh as f32 * std::f32::consts::PI).sin().max(1e-4);
        let w1 = ((sy1 as f32 + 0.5) / sh as f32 * std::f32::consts::PI).sin().max(1e-4);
        let inv = 1.0 / (2.0 * (w0 + w1));
        let wt0 = w0 * inv;
        let wt1 = w1 * inv;
        for x in 0..nw {
            let sx0 = (x * 2) % sw;
            let sx1 = (x * 2 + 1) % sw;
            let i00 = ((sy0 * sw + sx0) * 4) as usize;
            let i10 = ((sy0 * sw + sx1) * 4) as usize;
            let i01 = ((sy1 * sw + sx0) * 4) as usize;
            let i11 = ((sy1 * sw + sx1) * 4) as usize;
            let di = ((y * nw + x) * 4) as usize;
            for c in 0..3 {
                out[di + c] = (src[i00 + c] + src[i10 + c]) * wt0 + (src[i01 + c] + src[i11 + c]) * wt1;
            }
            out[di + 3] = 1.0;
        }
    }
    out
}

fn f32_to_f16_bits(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let frac = bits & 0x7fffff;
    if exp == 255 {
        return sign | 0x7c00 | if frac != 0 { 0x0200 } else { 0 };
    }
    let new_exp = exp - 127 + 15;
    if new_exp >= 31 {
        return sign | 0x7c00;
    }
    if new_exp <= 0 {
        if new_exp < -10 {
            return sign;
        }
        let mant = (frac | 0x800000) >> (1 - new_exp + 13);
        return sign | (mant as u16);
    }
    sign | ((new_exp as u16) << 10) | ((frac >> 13) as u16)
}

fn pack_rgba32f_to_f16_into(rgba32f: &[f32], out: &mut Vec<u8>) {
    const FLOATS_PER_CHUNK: usize = 64 * 1024;
    let pack = |src: &[f32], dst: &mut [u8]| {
        for (&value, bytes) in src.iter().zip(dst.as_chunks_mut::<2>().0) {
            *bytes = f32_to_f16_bits(value.min(65504.0)).to_le_bytes();
        }
    };
    let start = out.len();
    out.resize(start + rgba32f.len() * 2, 0);
    let dst = &mut out[start..];

    if rgba32f.len() <= FLOATS_PER_CHUNK {
        pack(rgba32f, dst);
    } else {
        let mut chunks: Vec<_> = rgba32f.chunks(FLOATS_PER_CHUNK).zip(dst.chunks_mut(FLOATS_PER_CHUNK * 2)).collect();
        me_jobs::par_chunks_mut(&mut chunks, 1, |chunks| {
            for (src, dst) in chunks { pack(src, dst); }
        });
    }
}

#[cfg(test)]
mod environment_resampling_tests {
    use super::resample_environment_hdr;
    use std::f64::consts::{PI, TAU};

    #[test]
    fn hdr_ggx_polar_taps_cross_at_opposite_longitude() {
        let input: Vec<_> = [0.0, 0.0, 4.0, 4.0, 8.0, 8.0, 0.0, 0.0].into_iter().flat_map(|r| [r, 0.0, 0.0, 1.0]).collect();
        let output = super::resample_hdr_equirect(4, 2, &input, 8, 4);
        let red = |x: usize, y: usize| output[(y * 8 + x) * 4];
        assert_eq!((red(1, 0), red(5, 0)), (1.0, 3.0));
        assert_eq!((red(1, 3), red(5, 3)), (6.0, 2.0));
        assert_eq!((red(1, 1), red(5, 1)), (2.0, 3.0));
        assert!(output.chunks_exact(4).all(|p| p[3] == 1.0));
    }

    #[test]
    fn hdr_single_texel_is_constant_at_all_levels() {
        for (input, expected) in [
            ([2.0, 1.0, 0.5, 0.0], [0x4000u16, 0x3c00, 0x3800, 0x3c00]),
            ([f32::MAX, f32::NAN, f32::INFINITY, -1.0], [0x7bff, 0, 0, 0x3c00]),
        ] {
            let bytes = super::prepare_environment_hdr_f16(1, 1, &input).unwrap();
            let pixel = expected.map(u16::to_le_bytes);
            assert_eq!(bytes.len(), super::prepared_env_hdr_byte_len());
            assert!(bytes.chunks_exact(8).all(|p| p == pixel.as_flattened()));
        }
        assert!(super::prepare_environment_hdr_f16(1, 1, &[1.0; 3]).is_none());
    }

    #[test]
    fn hdr_f16_pack_preserves_existing_bits_and_prefix() {
        let cases = [
            (0.0, 0x0000u16), (-0.0, 0x8000),
            (f32::from_bits(0x337fffff), 0x0000), (f32::from_bits(0x33800000), 0x0001),
            (f32::from_bits(0x387fffff), 0x03ff), (f32::from_bits(0x38800000), 0x0400),
            (f32::from_bits(0x3f801fff), 0x3c00), (f32::from_bits(0x3f802000), 0x3c01),
            (65504.0, 0x7bff), (f32::MAX, 0x7bff), (f32::INFINITY, 0x7bff), (f32::NEG_INFINITY, 0xfc00),
            (f32::NAN, 0x7bff),
        ];
        let prefix = [0x35, 0xc8, 0x19];
        for len in [0, cases.len(), 64 * 1024, 64 * 1024 + cases.len()] {
            let input: Vec<_> = cases.iter().cycle().take(len).map(|&(value, _)| value).collect();
            let mut out = prefix.to_vec();
            super::pack_rgba32f_to_f16_into(&input, &mut out);
            assert_eq!(&out[..prefix.len()], &prefix);
            assert_eq!(out.len(), prefix.len() + len * 2);
            for (index, (actual, &(_, expected))) in out[prefix.len()..].chunks_exact(2).zip(cases.iter().cycle()).enumerate() {
                assert_eq!(actual, &expected.to_le_bytes(), "input len {len}, value {index}");
            }
        }
    }

    #[test]
    fn hdr_area_resampling_preserves_emitter_energy() {
        let band = |y: u32, h: u32| (PI * f64::from(y) / f64::from(h)).cos() - (PI * f64::from(y + 1) / f64::from(h)).cos();
        for (sw, sh, dw, dh) in [(8, 4, 2, 1), (7, 5, 3, 2)] {
            for (x, y) in [(0, 0), (sw / 2, sh / 2), (sw - 1, sh - 1)] {
                let mut src = vec![0.0; (sw * sh * 4) as usize];
                src[((y * sw + x) * 4) as usize] = 12_000.0;
                let dst = resample_environment_hdr(sw, sh, &src, dw, dh);
                let energy: f64 = dst.chunks_exact((dw * 4) as usize).enumerate().map(|(row, pixels)| {
                    pixels.iter().step_by(4).map(|&v| f64::from(v)).sum::<f64>() * band(row as u32, dh) * TAU / f64::from(dw)
                }).sum();
                let expected = 12_000.0 * band(y, sh) * TAU / f64::from(sw);
                assert!((energy - expected).abs() < expected * 1e-6, "{sw}x{sh} to {dw}x{dh}, emitter ({x}, {y}): {energy}, expected {expected}");
            }
        }
    }

    #[test]
    fn hdr_area_resampling_handles_mixed_axes_and_finite_range() {
        let mut src = vec![0.0; 2 * 4 * 4];
        src[8..16].copy_from_slice(&[4.0, 0.0, 0.0, 0.0, f32::INFINITY, 0.0, 0.0, 0.0]);
        let dst = resample_environment_hdr(2, 4, &src, 4, 2);
        for (&v, weight) in dst.iter().step_by(4).zip([0.75, 0.75, 0.25, 0.25, 0.0, 0.0, 0.0, 0.0]) {
            assert!((v - 4.0 * std::f32::consts::FRAC_1_SQRT_2 * weight).abs() < 1e-6);
        }

        for (sw, sh) in [(3, 3), (8, 2), (2, 8), (8, 8)] {
            let src = [f32::MAX, -1.0, f32::NAN, 0.0].repeat((sw * sh) as usize);
            let dst = resample_environment_hdr(sw, sh, &src, 3, 3);
            assert!(dst.chunks_exact(4).all(|pixel| pixel == [f32::MAX, 0.0, 0.0, 1.0]), "{sw}x{sh} to 3x3");
        }
    }
}

#[cfg(test)]
mod hdr_sun_exclusion_tests {
    use super::{ENV_HDR_HEIGHT, ENV_HDR_WIDTH, exclude_hdr_sun_disk, f32_to_f16_bits, pack_rgba32f_to_f16_into, prepare_environment_hdr_f16_with_sun_exclusion, prepared_env_hdr_byte_len};

    #[test]
    fn hdr_sun_exclusion_preserves_sky_and_cleans_the_lighting_mips() {
        let (w, h) = (ENV_HDR_WIDTH, ENV_HDR_HEIGHT);
        let n = (w * h) as usize;
        let background = [0.00390625, 0.0078125, 0.015625, 1.0];
        let sun = [60_000.0, 18_000.0, 7_000.0, 1.0];
        let mut hdr = background.repeat(n);
        let first = (w * (h / 2)) as usize;
        let last = first + w as usize - 1;
        for i in [first, last] { hdr[i * 4..i * 4 + 4].copy_from_slice(&sun); }
        let payload = prepare_environment_hdr_f16_with_sun_exclusion(w, h, &hdr, Some(([1.0, 0.5], 0.75))).expect("valid HDR");
        assert_eq!(payload.len(), prepared_env_hdr_byte_len());
        let (sky, lighting) = payload.split_at(n * 8);
        let half = |bytes: &[u8], c: usize| u16::from_le_bytes([bytes[2 * c], bytes[2 * c + 1]]);
        let one = f32_to_f16_bits(1.0);
        for (i, pixel) in sky.chunks_exact(8).enumerate() {
            for c in 0..3 { assert_eq!(half(pixel, c), f32_to_f16_bits(hdr[i * 4 + c])); }
        }
        for i in [first, last] { assert_eq!(half(&sky[i * 8..], 3), 0); }
        assert_eq!(half(sky, 3), one);
        let reference = background.map(f32_to_f16_bits);
        for pixel in lighting.chunks_exact(8) {
            for c in 0..3 { assert!(half(pixel, c).abs_diff(reference[c]) <= 1); }
            assert_eq!(half(pixel, 3), one);
        }
    }

    #[test]
    fn hdr_sun_exclusion_feathers_to_a_near_black_annulus() {
        let (w, h) = (720, 360);
        let background = [1e-15, 2e-12, 1e-8, 1.0];
        let sun = [f32::MAX, 8.0, 2.0, 1.0];
        let y = h / 2;
        let at = |x| (y * w + x) as usize;
        let mut hdr = background.repeat((w * h) as usize);
        for x in [0, 1, w - 2, w - 1] { hdr[at(x) * 4..at(x) * 4 + 4].copy_from_slice(&sun); }
        let mut sky = Vec::new();
        pack_rgba32f_to_f16_into(&hdr, &mut sky);
        exclude_hdr_sun_disk(&mut hdr, &mut sky, w, h, [-1.0, 0.5], 1.0);

        for x in [0, w - 1] { assert_eq!(&hdr[at(x) * 4..at(x) * 4 + 4], &background); }
        let angle = (0.25f64.to_radians().cos() * 0.75f64.to_radians().cos()).acos().to_degrees();
        let t = (1.0 - angle) / 0.25;
        let remain = 1.0 - t * t * (3.0 - 2.0 * t);
        for x in [1, w - 2] {
            assert!((f64::from(hdr[at(x) * 4]) / f64::from(f32::MAX) - remain).abs() < 1e-7);
            assert_eq!(&sky[at(x) * 8 + 6..at(x) * 8 + 8], &[0, 0]);
        }
        assert_eq!(&sky[at(2) * 8 + 6..at(2) * 8 + 8], &f32_to_f16_bits(1.0).to_le_bytes());
    }

    #[test]
    fn hdr_sun_exclusion_handles_poles_and_invalid_parameters() {
        let (w, h) = (180, 90);
        for (v, reverse) in [(0.0, false), (1.0, true)] {
            let row = |y| (if reverse { h - 1 - y } else { y }) as usize * w as usize;
            let mut hdr = [0.0, 0.0, 0.0, 1.0].repeat((w * h) as usize);
            for (y, red) in [(0, 255.0), (1, 255.0), (3, 2.0), (4, 6.0)] {
                for i in row(y)..row(y) + w as usize { hdr[i * 4] = red; }
            }
            let mut sky = Vec::new();
            pack_rgba32f_to_f16_into(&hdr, &mut sky);
            for (uv, radius) in [([f32::INFINITY, v], 4.9), ([0.0, f32::NAN], 4.9), ([0.0, 1.1], 4.9), ([0.0, v], 5.1), ([0.0, v], f32::NAN)] {
                exclude_hdr_sun_disk(&mut hdr, &mut sky, w, h, uv, radius);
            }
            assert_eq!(hdr[row(0) * 4], 255.0);
            assert_eq!(&sky[row(0) * 8 + 6..row(0) * 8 + 8], &f32_to_f16_bits(1.0).to_le_bytes());
            exclude_hdr_sun_disk(&mut hdr, &mut sky, w, h, [0.37, v], 4.9);
            let (a, b) = (7.0f64.to_radians().sin(), 9.0f64.to_radians().sin());
            let expected = ((2.0 * a + 6.0 * b) / (a + b)) as f32;
            for i in row(0)..row(0) + w as usize {
                assert!((hdr[i * 4] - expected).abs() < 1e-6);
                assert_eq!(hdr[i * 4 + 3], 1.0);
                assert_eq!(&sky[i * 8 + 6..i * 8 + 8], &[0, 0]);
            }
        }
    }
}
