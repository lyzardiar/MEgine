//! Direct lighting, sky visibility, and multi-bounce hemisphere GI ray tracer.

use std::f32::consts::{FRAC_1_PI, TAU};

use glam::{Vec2, Vec3};

use crate::sky::evaluate_procedural_sky_cpu;

use super::bvh::BakeBvh;
use super::gi_post::{bilateral_denoise, dilate_gutters, rasterize_gbuffer, TexelSample};
use super::{
    f32_to_f16, BakeLightInput, BakeLightKind, BakeProgress, BakeSkyInput, LightmapBakeMode,
    LightmapBakeSettings,
};

const MAX_F16_VALUE: f32 = 65_000.0;

/// Traces direct lights, sky occlusion, and multi-bounce indirect GI across all slices.
///
/// Uses normalized irradiance `E_norm = E / PI` matching `pbr_forward.wgsl`'s
/// `env_irradiance` convention, so Lambertian outgoing radiance is `albedo * E_norm`.
pub(crate) fn trace_scene_lightmaps(
    bvh: &BakeBvh,
    slice_count: usize,
    lights: &[BakeLightInput],
    sky: &BakeSkyInput,
    settings: &LightmapBakeSettings,
    progress: Option<&BakeProgress>,
) -> Result<Vec<Vec<u16>>, String> {
    let res = settings.resolution as usize;
    let slice_texels = res * res;
    let total_texels = slice_count * slice_texels;
    let scene_diag = (bvh.bounds_max - bvh.bounds_min).length().max(1.0);
    let ray_bias = (scene_diag * 1e-4).clamp(1e-4, 0.02);

    let gbuffer = rasterize_gbuffer(bvh, slice_count, settings.resolution);

    let mut direct_irr = vec![Vec3::ZERO; total_texels];
    let mut accum_indirect = vec![Vec3::ZERO; total_texels];
    let mut bounce_rad = vec![Vec3::ZERO; total_texels];

    // Pass 0: Direct lighting + sky visibility + direct emissive gather.
    for slice in 0..slice_count {
        if is_cancelled(progress) {
            return Err("lightmap bake cancelled".to_owned());
        }
        let base = slice * slice_texels;
        let mut row_outputs = vec![(Vec3::ZERO, Vec3::ZERO); slice_texels];

        par_rows_mut(&mut row_outputs, res, |y, row| {
            if is_cancelled(progress) {
                return;
            }
            for (x, out_slot) in row.iter_mut().enumerate() {
                let idx = base + y * res + x;
                let sample = &gbuffer[idx];
                if !sample.valid {
                    continue;
                }
                let direct = eval_direct_lights(bvh, sample, lights, ray_bias);
                let sky_em = eval_sky_and_emissive(
                    bvh,
                    sample,
                    sky,
                    settings.sky_intensity,
                    settings.hemisphere_samples,
                    ray_bias,
                    hash_seed(slice as u32, x as u32, y as u32, 0),
                );
                *out_slot = (direct, sky_em);
            }
            if let Some(p) = progress {
                p.advance(1);
            }
        });

        if is_cancelled(progress) {
            return Err("lightmap bake cancelled".to_owned());
        }
        for i in 0..slice_texels {
            let idx = base + i;
            if gbuffer[idx].valid {
                let (direct, sky_em) = row_outputs[i];
                direct_irr[idx] = direct;
                accum_indirect[idx] = sky_em;
                // Exclude direct emissive from bounce_rad because Pass 0 already gathered it.
                bounce_rad[idx] = gbuffer[idx].albedo * (direct + sky_em);
            }
        }
    }

    // Multi-bounce indirect GI (Neumann series, strictly energy-conserving).
    let mut next_irr = vec![Vec3::ZERO; slice_texels];
    for bounce in 1..=settings.bounces {
        if is_cancelled(progress) {
            return Err("lightmap bake cancelled".to_owned());
        }
        let mut next_bounce_rad = vec![Vec3::ZERO; total_texels];
        for slice in 0..slice_count {
            if is_cancelled(progress) {
                return Err("lightmap bake cancelled".to_owned());
            }
            let base = slice * slice_texels;
            next_irr.fill(Vec3::ZERO);

            par_rows_mut(&mut next_irr, res, |y, row| {
                if is_cancelled(progress) {
                    return;
                }
                for (x, out_irr) in row.iter_mut().enumerate() {
                    let idx = base + y * res + x;
                    let sample = &gbuffer[idx];
                    if !sample.valid {
                        continue;
                    }
                    let irr = eval_indirect_bounce(
                        bvh,
                        sample,
                        &gbuffer,
                        &bounce_rad,
                        settings.resolution,
                        slice_count,
                        settings.hemisphere_samples,
                        ray_bias,
                        hash_seed(slice as u32, x as u32, y as u32, bounce),
                    );
                    *out_irr = irr * settings.indirect_boost;
                }
                if let Some(p) = progress {
                    p.advance(1);
                }
            });

            if is_cancelled(progress) {
                return Err("lightmap bake cancelled".to_owned());
            }
            for i in 0..slice_texels {
                let idx = base + i;
                if gbuffer[idx].valid {
                    accum_indirect[idx] += next_irr[i];
                    next_bounce_rad[idx] = gbuffer[idx].albedo * next_irr[i];
                }
            }
        }
        bounce_rad = next_bounce_rad;
    }

    // Compose final RGB buffer, optionally denoise, dilate gutters, and pack Rgba16Float.
    let mut slices_rgba16f = Vec::with_capacity(slice_count);
    let sigma_pos2 = (scene_diag * 0.05).clamp(0.05, 2.0).powi(2) * 2.0;
    let dilate_iters = settings.chart_padding + 2;

    for slice in 0..slice_count {
        let base = slice * slice_texels;
        let slice_samples = &gbuffer[base..base + slice_texels];
        let mut rgb = vec![Vec3::ZERO; slice_texels];
        let mut valid = vec![false; slice_texels];

        for i in 0..slice_texels {
            if slice_samples[i].valid {
                let raw = match settings.mode {
                    LightmapBakeMode::IndirectOnly => accum_indirect[base + i],
                    LightmapBakeMode::FullBaked => direct_irr[base + i] + accum_indirect[base + i],
                };
                rgb[i] = sanitize_rgb(raw);
                valid[i] = true;
            }
        }

        if settings.denoise {
            rgb = bilateral_denoise(&rgb, slice_samples, res, sigma_pos2);
        }
        dilate_gutters(&mut rgb, &mut valid, res, dilate_iters);

        let mut packed = Vec::with_capacity(slice_texels * 4);
        let one_f16 = f32_to_f16(1.0);
        for c in rgb {
            let s = sanitize_rgb(c);
            packed.push(f32_to_f16(s.x));
            packed.push(f32_to_f16(s.y));
            packed.push(f32_to_f16(s.z));
            packed.push(one_f16);
        }
        slices_rgba16f.push(packed);
    }

    Ok(slices_rgba16f)
}

fn eval_direct_lights(bvh: &BakeBvh, sample: &TexelSample, lights: &[BakeLightInput], bias: f32) -> Vec3 {
    let mut e_norm = Vec3::ZERO;
    let t_min = bias * 0.5;
    let normal = sample.world_normal;
    let geom_n = if sample.double_sided && sample.geom_normal.dot(normal) < 0.0 {
        -sample.geom_normal
    } else {
        sample.geom_normal
    };
    let origin = sample.world_pos + geom_n * bias;

    for light in lights {
        let color = Vec3::from_array(light.color).max(Vec3::ZERO);
        let intensity = light.intensity.max(0.0);
        if intensity <= 0.0 || color.max_element() <= 0.0 {
            continue;
        }
        match light.kind {
            BakeLightKind::Directional { direction } => {
                let l_dir = (-Vec3::from_array(direction)).normalize_or_zero();
                if l_dir.length_squared() < 1e-6 {
                    continue;
                }
                let ndl = normal.dot(l_dir);
                if ndl <= 0.0 {
                    continue;
                }
                if light.cast_shadows && bvh.intersect_any(origin, l_dir, t_min, 1e5) {
                    continue;
                }
                e_norm += color * (intensity * ndl * FRAC_1_PI);
            }
            BakeLightKind::Point { position, range } => {
                let to_l = Vec3::from_array(position) - sample.world_pos;
                let dist2 = to_l.length_squared();
                if range <= 0.0 || dist2 >= range * range || dist2 < 1e-8 {
                    continue;
                }
                let dist = dist2.sqrt();
                let l_dir = to_l / dist;
                let ndl = normal.dot(l_dir);
                if ndl <= 0.0 {
                    continue;
                }
                let ratio = dist / range.max(1e-4);
                let window = (1.0 - ratio * ratio * ratio * ratio).clamp(0.0, 1.0);
                let atten = (window * window) / (dist2 + 0.35);
                if light.cast_shadows && bvh.intersect_any(origin, l_dir, t_min, (dist - bias * 2.0).max(t_min)) {
                    continue;
                }
                e_norm += color * (intensity * atten * ndl * FRAC_1_PI);
            }
            BakeLightKind::Spot {
                position,
                direction,
                range,
                inner_cos,
                outer_cos,
            } => {
                let to_l = Vec3::from_array(position) - sample.world_pos;
                let dist2 = to_l.length_squared();
                if range <= 0.0 || dist2 >= range * range || dist2 < 1e-8 {
                    continue;
                }
                let dist = dist2.sqrt();
                let l_dir = to_l / dist;
                let ndl = normal.dot(l_dir);
                if ndl <= 0.0 {
                    continue;
                }
                let spot_dir = Vec3::from_array(direction).normalize_or_zero();
                let cos_angle = spot_dir.dot(-l_dir);
                let cone = smoothstep(outer_cos, inner_cos, cos_angle);
                if cone <= 0.0 {
                    continue;
                }
                let ratio = dist / range.max(1e-4);
                let window = (1.0 - ratio * ratio * ratio * ratio).clamp(0.0, 1.0);
                let atten = ((window * window) / (dist2 + 0.35)) * cone;
                if light.cast_shadows && bvh.intersect_any(origin, l_dir, t_min, (dist - bias * 2.0).max(t_min)) {
                    continue;
                }
                e_norm += color * (intensity * atten * ndl * FRAC_1_PI);
            }
        }
    }
    e_norm
}

fn eval_sky_and_emissive(
    bvh: &BakeBvh,
    sample: &TexelSample,
    sky: &BakeSkyInput,
    sky_intensity: f32,
    sample_count: u32,
    bias: f32,
    seed: u32,
) -> Vec3 {
    let n = sample.world_normal;
    let geom_n = if sample.double_sided && sample.geom_normal.dot(n) < 0.0 {
        -sample.geom_normal
    } else {
        sample.geom_normal
    };
    let origin = sample.world_pos + geom_n * bias;
    let (tangent, bitangent) = build_onb(n);
    let rot_x = hash_to_unit(seed);
    let rot_y = hash_to_unit(seed.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b);
    let t_min = bias * 0.5;
    let mut sum = Vec3::ZERO;

    for i in 1..=sample_count {
        let u1 = (radical_inverse(i, 2) + rot_x).fract();
        let u2 = (radical_inverse(i, 3) + rot_y).fract();
        let dir = cosine_hemisphere_dir(u1, u2, tangent, bitangent, n);
        match bvh.intersect_closest(origin, dir, t_min, 1e5) {
            None => sum += eval_sky(sky, dir, sky_intensity),
            Some(hit) => {
                if hit.double_sided || hit.geom_normal.dot(-dir) > 0.0 {
                    sum += hit.emissive;
                }
            }
        }
    }
    sum / (sample_count as f32)
}

#[allow(clippy::too_many_arguments)]
fn eval_indirect_bounce(
    bvh: &BakeBvh,
    sample: &TexelSample,
    gbuffer: &[TexelSample],
    bounce_rad: &[Vec3],
    resolution: u32,
    slice_count: usize,
    sample_count: u32,
    bias: f32,
    seed: u32,
) -> Vec3 {
    let n = sample.world_normal;
    let geom_n = if sample.double_sided && sample.geom_normal.dot(n) < 0.0 {
        -sample.geom_normal
    } else {
        sample.geom_normal
    };
    let origin = sample.world_pos + geom_n * bias;
    let (tangent, bitangent) = build_onb(n);
    let rot_x = hash_to_unit(seed);
    let rot_y = hash_to_unit(seed.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b);
    let t_min = bias * 0.5;
    let mut sum = Vec3::ZERO;

    for i in 1..=sample_count {
        let u1 = (radical_inverse(i, 2) + rot_x).fract();
        let u2 = (radical_inverse(i, 3) + rot_y).fract();
        let dir = cosine_hemisphere_dir(u1, u2, tangent, bitangent, n);
        if let Some(hit) = bvh.intersect_closest(origin, dir, t_min, 1e5) {
            if !hit.double_sided && hit.geom_normal.dot(-dir) <= 0.0 {
                continue;
            }
            if hit.receives_lightmap && (hit.slice as usize) < slice_count {
                if let Some(rad) = sample_bounce_bilinear(bounce_rad, gbuffer, resolution, hit.slice, hit.uv2) {
                    sum += rad;
                }
            }
        }
    }
    sum / (sample_count as f32)
}

fn eval_sky(sky: &BakeSkyInput, ray_dir: Vec3, sky_intensity: f32) -> Vec3 {
    if sky_intensity <= 0.0 {
        return Vec3::ZERO;
    }
    if let Some(ref proc_sky) = sky.procedural {
        if proc_sky.enabled {
            let sun_dir = Vec3::from_array(sky.sun_direction).normalize_or_zero();
            return evaluate_procedural_sky_cpu(proc_sky, ray_dir, sun_dir).max(Vec3::ZERO) * sky_intensity;
        }
    }
    Vec3::from_array(sky.ambient_color).max(Vec3::ZERO) * sky.ambient_intensity.max(0.0) * sky_intensity
}

fn sample_bounce_bilinear(
    bounce_rad: &[Vec3],
    gbuffer: &[TexelSample],
    resolution: u32,
    slice: u32,
    uv: Vec2,
) -> Option<Vec3> {
    let res = resolution as i32;
    let slice_texels = (resolution as usize) * (resolution as usize);
    let base = (slice as usize) * slice_texels;
    let fx = (uv.x * resolution as f32 - 0.5).clamp(0.0, (res - 1) as f32);
    let fy = (uv.y * resolution as f32 - 0.5).clamp(0.0, (res - 1) as f32);
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let x1 = (x0 + 1).min(res - 1);
    let y1 = (y0 + 1).min(res - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let taps = [
        (x0, y0, (1.0 - tx) * (1.0 - ty)),
        (x1, y0, tx * (1.0 - ty)),
        (x0, y1, (1.0 - tx) * ty),
        (x1, y1, tx * ty),
    ];

    let mut acc = Vec3::ZERO;
    let mut weight = 0.0_f32;
    for (x, y, w) in taps {
        let idx = base + (y as usize) * (resolution as usize) + (x as usize);
        if gbuffer[idx].valid && w > 0.0 {
            acc += bounce_rad[idx] * w;
            weight += w;
        }
    }
    if weight > 0.0 { Some(acc / weight) } else { None }
}

#[inline]
fn par_rows_mut<T, F>(data: &mut [T], row_len: usize, f: F)
where
    T: Send,
    F: Fn(usize, &mut [T]) + Send + Sync,
{
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut rows: Vec<(usize, &mut [T])> = data.chunks_mut(row_len).enumerate().collect();
        me_jobs::par_chunks_mut(&mut rows, 4, |chunk| {
            for (y, row) in chunk.iter_mut() {
                f(*y, row);
            }
        });
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (y, row) in data.chunks_mut(row_len).enumerate() {
            f(y, row);
        }
    }
}

#[inline]
fn is_cancelled(progress: Option<&BakeProgress>) -> bool {
    progress.is_some_and(BakeProgress::is_cancelled)
}

#[inline]
fn sanitize_rgb(c: Vec3) -> Vec3 {
    Vec3::new(
        if c.x.is_finite() { c.x.clamp(0.0, MAX_F16_VALUE) } else { 0.0 },
        if c.y.is_finite() { c.y.clamp(0.0, MAX_F16_VALUE) } else { 0.0 },
        if c.z.is_finite() { c.z.clamp(0.0, MAX_F16_VALUE) } else { 0.0 },
    )
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge1 <= edge0 {
        return if x >= edge0 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn build_onb(n: Vec3) -> (Vec3, Vec3) {
    let sign = 1.0_f32.copysign(n.z);
    let a = -1.0 / (sign + n.z);
    let b = n.x * n.y * a;
    let tangent = Vec3::new(1.0 + sign * n.x * n.x * a, sign * b, -sign * n.x);
    let bitangent = Vec3::new(b, sign + n.y * n.y * a, -n.y);
    (tangent, bitangent)
}

#[inline]
fn cosine_hemisphere_dir(u1: f32, u2: f32, tangent: Vec3, bitangent: Vec3, normal: Vec3) -> Vec3 {
    let r = u1.clamp(0.0, 1.0).sqrt();
    let phi = TAU * u2;
    let (s, c) = phi.sin_cos();
    let z = (1.0 - u1).max(0.0).sqrt();
    (tangent * (r * c) + bitangent * (r * s) + normal * z).normalize_or_zero()
}

#[inline]
fn radical_inverse(mut n: u32, base: u32) -> f32 {
    let mut inv = 1.0 / base as f32;
    let mut result = 0.0;
    let base_f = base as f32;
    while n > 0 {
        result += (n % base) as f32 * inv;
        n /= base;
        inv /= base_f;
    }
    result
}

#[inline]
fn hash_seed(slice: u32, x: u32, y: u32, bounce: u32) -> u32 {
    let mut h = slice.wrapping_mul(0x27d4_eb2d);
    h ^= x.wrapping_mul(0x1656_67b1);
    h = h.rotate_left(13).wrapping_mul(0xc2b2_ae35);
    h ^= y.wrapping_mul(0x9e37_79b9);
    h = h.rotate_left(17).wrapping_mul(0x85eb_ca6b);
    h ^ bounce.wrapping_mul(0x7f4a_7c15)
}

#[inline]
fn hash_to_unit(mut h: u32) -> f32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}
