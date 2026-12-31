//! Evaluate the same normalized SH9 cosine convolution as the forward pass.
//! A planar UV island needs just one projection per occupied probe, even for a large map.

use me_base::{Mat4, Vec3};
use me_render::reflection_probe::{BakedReflectionProbes, ReflectionProbe};
use std::f32::consts::{PI, TAU};

pub(super) struct Receiver {
    origin: Vec3,
    u: Vec3,
    v: Vec3,
    normal: Vec3,
}

impl Receiver {
    pub(super) fn new(mesh_id: u32, model: Mat4) -> Result<Self, String> {
        if !matches!(mesh_id, 2 | 5) { return Err("lightmap requires a built-in Plane or Quad with unique UVs".into()); }
        if !model.is_finite() || model.determinant() == 0.0 { return Err("invalid lightmap transform".into()); }
        let meshes = me_render::builtin_meshes();
        let vertices = &meshes[mesh_id as usize].1.vertices;
        let corner = |uv| {
            let vertex = vertices.iter().find(|p| p.uv == uv).expect("planar UV corner");
            model.transform_point3(Vec3::from(vertex.position))
        };
        let origin = corner([0.0, 0.0]);
        let u = corner([1.0, 0.0]) - origin;
        let v = corner([0.0, 1.0]) - origin;
        let normal = model.inverse().transpose().transform_vector3(Vec3::from(vertices[0].normal))
            .try_normalize().ok_or("invalid lightmap normal")?;
        if !(origin.is_finite() && u.is_finite() && v.is_finite()) { return Err("invalid lightmap extent".into()); }
        Ok(Self { origin, u, v, normal })
    }
}

struct Band {
    probe: ReflectionProbe,
    rgb: Vec3,
}

// Addition theorem for the first three SH bands, with cosine factors 1, 2/3, 1/4.
// Integrate the original panorama with solid angle weights. Clamp only after summing.
fn project(rgba: &[f32], stride: usize, height: usize, normal: Vec3) -> Vec3 {
    let mut sum = [0.0f64; 3];
    let width = height * 2;
    let azimuth: Vec<_> = (0..width).map(|x| {
        let (sin, cos) = (TAU * ((x as f32 + 0.5) / width as f32 - 0.5)).sin_cos();
        normal.x * cos + normal.z * sin
    }).collect();
    for (y, row) in rgba.chunks_exact(stride * 4).take(height).enumerate() {
        let (sin, cos) = (PI * (y as f32 + 0.5) / height as f32).sin_cos();
        for (&horizontal, pixel) in azimuth.iter().zip(row.chunks_exact(4)) {
            let t = horizontal * sin + normal.y * cos;
            let weight = sin * (1.0 + 2.0 * t + 0.625 * (3.0 * t * t - 1.0));
            for (channel, &value) in sum.iter_mut().zip(pixel) { *channel += f64::from(value) * f64::from(weight); }
        }
    }
    let scale = std::f64::consts::FRAC_PI_2 / (width * height) as f64;
    Vec3::from(sum.map(|v| (v * scale).max(0.0) as f32))
}

fn sample(bands: &[Band], point: Vec3) -> (Vec3, f32) {
    // Same stable top two, radial smoothstep and global fade as probe_blend in WGSL.
    let mut best = [(0.0, Vec3::ZERO); 2];
    for band in bands {
        let t = (point.distance(Vec3::from(band.probe.position)) / band.probe.radius).min(1.0);
        let weight = 1.0 - t * t * (3.0 - 2.0 * t);
        if weight > best[0].0 { best = [(weight, band.rgb), best[0]]; }
        else if weight > best[1].0 { best[1] = (weight, band.rgb); }
    }
    let [(a, first), (b, second)] = best;
    if a == 0.0 { return (Vec3::ZERO, 0.0); }
    (first.lerp(second, b / (a + b)), (a + b).min(1.0))
}

// LM1: sRGB-encoded linear irradiance / 16, coverage in alpha. Clamp padding
// separates the island from the repeat sampler and the two header swatches.
pub(super) const SIZE: u32 = 128;
const PAD: u32 = SIZE / 8;
const HEADER: [[u8; 4]; 2] = [[255, 0, 255, 77], [0, 255, 255, 49]];

fn encode(value: f32) -> u8 {
    let v = (value / 16.0).min(1.0);
    let encoded = if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (encoded * 255.0).round() as u8
}

pub(super) fn rasterize(receiver: Receiver, descriptor: &[u8], radiance: &[u8]) -> Result<image::RgbaImage, String> {
    // Validate the digest, occupied slots and dimensions before addressing the packed rows.
    let probes = BakedReflectionProbes::decode(descriptor, radiance)?;
    let (width, _, rgba) = me_render::decode_radiance_hdr_rgba32f(radiance)?;
    let mut offset = 0;
    let mut bands = Vec::new();
    for (_, probe, resolution) in probes.iter() {
        let height = 2 * resolution as usize;
        let rgb = project(&rgba[offset..], width as usize, height, receiver.normal);
        if !rgb.is_finite() { return Err("non-finite probe irradiance".into()); }
        bands.push(Band { probe, rgb });
        offset += width as usize * height * 4;
    }

    let uv = |i: u32| ((i as f32 + 0.5 - PAD as f32) / (SIZE - 2 * PAD) as f32).clamp(0.0, 1.0);
    let mut covered = false;
    let pixels = image::RgbaImage::from_fn(SIZE, SIZE, |x, y| {
        if y < SIZE / 16 { return image::Rgba(HEADER[usize::from(x >= SIZE / 2)]); }
        let (color, weight) = sample(&bands, receiver.origin + receiver.u * uv(x) + receiver.v * uv(y));
        let [r, g, b] = color.to_array().map(encode);
        let a = (weight * 255.0).round() as u8;
        covered |= a != 0 && (PAD..SIZE - PAD).contains(&x) && (PAD..SIZE - PAD).contains(&y);
        image::Rgba([r, g, b, a])
    });
    if !covered { return Err("no baked probes cover this lightmap receiver".into()); }
    Ok(pixels)
}

pub(super) fn is_lightmap(bytes: &[u8]) -> bool {
    let mut decoder = image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(SIZE);
    limits.max_image_height = Some(SIZE);
    decoder.limits(limits);
    decoder.decode().is_ok_and(|image| {
        let pixels = image.to_rgba8();
        pixels.dimensions() == (SIZE, SIZE) && pixels.get_pixel(0, 0).0 == HEADER[0] && pixels.get_pixel(SIZE - 1, 0).0 == HEADER[1]
    })
}
