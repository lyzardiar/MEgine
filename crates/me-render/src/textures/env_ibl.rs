//! Spherical solid-angle HDRI environment prefiltering (mip 0 sharp, mips 1..6 pole-wrapped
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
    let mut lw = ENV_HDR_WIDTH;
    let mut lh = ENV_HDR_HEIGHT;
    let mut total = 0usize;
    for _ in 0..ENV_HDR_MIPS {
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
    if w == 0 || h == 0 || rgba32f.len() < (w * h * 4) as usize {
        return None;
    }
    let mut out = Vec::with_capacity(prepared_env_hdr_byte_len());
    let mut level = resample_hdr_equirect(w, h, rgba32f, ENV_HDR_WIDTH, ENV_HDR_HEIGHT);

    let (mut sw, mut sh) = (ENV_HDR_WIDTH, ENV_HDR_HEIGHT);
    let mut sh_src = level.clone();
    while sw > 128 || sh > 64 {
        let (nw, nh) = ((sw / 2).max(1), (sh / 2).max(1));
        sh_src = downsample_hdr_2x2(&sh_src, sw, sh, nw, nh);
        sw = nw;
        sh = nh;
    }
    let sh9 = project_hdr_sh9_irradiance(&sh_src, sw, sh);
    drop(sh_src);

    let mut lw = ENV_HDR_WIDTH;
    let mut lh = ENV_HDR_HEIGHT;
    for mip in 0..ENV_HDR_MIPS {
        if mip >= 7 {
            let irr = evaluate_sh9_equirect(&sh9, lw, lh);
            pack_rgba32f_to_f16_into(&irr, &mut out);
        } else {
            let upload_buf: std::borrow::Cow<'_, [f32]> = if mip == 0 {
                std::borrow::Cow::Borrowed(&level)
            } else {
                let passes = match mip { 1 => 1, 2 => 2, 3 => 4, 4 => 7, 5 => 10, _ => 14 };
                let mut blurred = blur_hdr_equirect(&level, lw, lh, passes);
                if mip == 6 {
                    let irr = evaluate_sh9_equirect(&sh9, lw, lh);
                    for i in (0..blurred.len()).step_by(4) {
                        blurred[i] = blurred[i] * 0.65 + irr[i] * 0.35;
                        blurred[i + 1] = blurred[i + 1] * 0.65 + irr[i + 1] * 0.35;
                        blurred[i + 2] = blurred[i + 2] * 0.65 + irr[i + 2] * 0.35;
                    }
                }
                std::borrow::Cow::Owned(blurred)
            };
            pack_rgba32f_to_f16_into(&upload_buf, &mut out);
            if mip < 6 {
                let (nw, nh) = ((lw / 2).max(1), (lh / 2).max(1));
                let next = downsample_hdr_2x2(&upload_buf, lw, lh, nw, nh);
                drop(upload_buf);
                level = next;
            }
        }
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    Some(out)
}

fn resample_hdr_equirect(sw: u32, sh: u32, src: &[f32], dw: u32, dh: u32) -> Vec<f32> {
    let mut out = vec![0.0f32; (dw * dh * 4) as usize];
    for y in 0..dh {
        let v = (y as f32 + 0.5) / dh as f32;
        let fy = (v * sh as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
        let y0 = fy.floor() as u32;
        let y1 = (y0 + 1).min(sh - 1);
        let ty = fy - y0 as f32;
        for x in 0..dw {
            let u = (x as f32 + 0.5) / dw as f32;
            let fx = (u * sw as f32 - 0.5).rem_euclid(sw as f32);
            let x0 = fx.floor() as u32 % sw;
            let x1 = (x0 + 1) % sw;
            let tx = fx - fx.floor();
            let i00 = ((y0 * sw + x0) * 4) as usize;
            let i10 = ((y0 * sw + x1) * 4) as usize;
            let i01 = ((y1 * sw + x0) * 4) as usize;
            let i11 = ((y1 * sw + x1) * 4) as usize;
            let di = ((y * dw + x) * 4) as usize;
            let w00 = (1.0 - tx) * (1.0 - ty);
            let w10 = tx * (1.0 - ty);
            let w01 = (1.0 - tx) * ty;
            let w11 = tx * ty;
            for c in 0..3 {
                let val = src[i00 + c] * w00 + src[i10 + c] * w10 + src[i01 + c] * w01 + src[i11 + c] * w11;
                out[di + c] = if val.is_finite() { val.clamp(0.0, 256.0) } else { 0.0 };
            }
            out[di + 3] = 1.0;
        }
    }
    out
}

/// Separable 5-tap Gaussian convolution on an equirectangular HDRI (seamless wrap in U and over poles in V).
fn blur_hdr_equirect(src: &[f32], w: u32, h: u32, passes: usize) -> Vec<f32> {
    let wu = w as usize;
    let hu = h as usize;
    let mut cur = src.to_vec();
    let mut tmp = vec![0.0f32; cur.len()];
    let weights = [0.0625f32, 0.25, 0.375, 0.25, 0.0625];
    for _ in 0..passes {
        for y in 0..hu {
            let row = y * wu;
            for x in 0..wu {
                let mut acc = [0.0f32; 3];
                for (k, &wt) in weights.iter().enumerate() {
                    let dx = k as isize - 2;
                    let sx = ((x as isize + dx).rem_euclid(wu as isize)) as usize;
                    let si = (row + sx) * 4;
                    acc[0] += cur[si] * wt;
                    acc[1] += cur[si + 1] * wt;
                    acc[2] += cur[si + 2] * wt;
                }
                let di = (row + x) * 4;
                tmp[di] = acc[0];
                tmp[di + 1] = acc[1];
                tmp[di + 2] = acc[2];
                tmp[di + 3] = 1.0;
            }
        }
        for y in 0..hu {
            for x in 0..wu {
                let mut acc = [0.0f32; 3];
                for (k, &wt) in weights.iter().enumerate() {
                    let dy = k as isize - 2;
                    let sy = y as isize + dy;
                    let (sy_w, sx_w) = if sy < 0 {
                        ((-1 - sy).clamp(0, hu as isize - 1) as usize, (x + wu / 2) % wu)
                    } else if sy >= hu as isize {
                        ((2 * hu as isize - 1 - sy).clamp(0, hu as isize - 1) as usize, (x + wu / 2) % wu)
                    } else {
                        (sy as usize, x)
                    };
                    let si = (sy_w * wu + sx_w) * 4;
                    acc[0] += tmp[si] * wt;
                    acc[1] += tmp[si + 1] * wt;
                    acc[2] += tmp[si + 2] * wt;
                }
                let di = (y * wu + x) * 4;
                cur[di] = acc[0];
                cur[di + 1] = acc[1];
                cur[di + 2] = acc[2];
                cur[di + 3] = 1.0;
            }
        }
    }
    cur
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
    out.reserve(rgba32f.len() * 2);
    for &v in rgba32f {
        out.extend_from_slice(&f32_to_f16_bits(v).to_le_bytes());
    }
}
