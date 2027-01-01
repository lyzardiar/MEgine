//! CPU-only, two-sided glTF thumbnails. All coordinates here are in an
//! orthographic Y-up camera space, with larger Z closer to the viewer.

use super::document_previews::SurfaceMaps;
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};
use image::{Rgba, RgbaImage};
use std::{path::Path, sync::OnceLock};

mod source;
#[cfg(test)]
mod tests;

pub(crate) fn supports(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| {
        ext.eq_ignore_ascii_case("glb")
            || ext.eq_ignore_ascii_case("gltf")
            || ext.eq_ignore_ascii_case("obj")
            || ext.eq_ignore_ascii_case("fbx")
    })
}

pub(super) fn supports_external_buffers(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("gltf"))
}

pub(super) fn decode(path: &Path, max_edge: u32) -> Option<RgbaImage> {
    if !supports(path) { return None; }
    decode_with_buffers(path, max_edge, |_, _| None)
}

pub(super) fn decode_with_buffers(
    path: &Path, max_edge: u32, external: impl FnMut(&Path, u64) -> Option<Vec<u8>>,
) -> Option<RgbaImage> {
    if max_edge == 0 { return None; }
    render(source::load(path, external)?, max_edge.min(192))
}

#[derive(Clone, Copy)]
struct Vertex {
    position: Vec3,
    normal: Vec3,
}

struct Primitive {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    color: Vec3,
    surface: Option<TexturedPrimitive>,
}

#[derive(Clone, Copy)]
struct SurfaceVertex {
    uv: Vec2,
    tangent: Vec4,
}

struct TexturedPrimitive {
    vertices: Vec<SurfaceVertex>,
    material: BuiltinSurface,
}

#[derive(Clone)]
pub(super) struct BuiltinSurface {
    pub maps: SurfaceMaps,
    pub alpha: f32,
    pub cutoff: f32,
}

pub(super) struct BuiltinInstance {
    pub mesh_id: u32,
    pub model_view: Mat4,
    pub color: Vec3,
    pub double_sided: bool,
    pub surface: Option<BuiltinSurface>,
}

pub(super) fn render_builtins(instances: &[BuiltinInstance], edge: u32, cancelled: &impl Fn() -> bool) -> Option<RgbaImage> {
    const MAX_TRIANGLES: usize = 12_000;
    static BUILTINS: OnceLock<[(&'static str, me_asset::CookedMesh); 6]> = OnceLock::new();
    if edge == 0 || edge > super::thumbnails::DETAIL_EDGE || cancelled() { return None; }
    let mut budget = MAX_TRIANGLES;
    let mut primitives = Vec::with_capacity(instances.len());
    for instance in instances {
        if cancelled() { return None; }
        let (_, mesh) = BUILTINS.get_or_init(me_render::builtin_meshes).get(instance.mesh_id as usize)?;
        budget = budget.checked_sub(mesh.indices.len() / 3)?;
        let basis = Mat3::from_mat4(instance.model_view);
        let determinant = basis.determinant();
        if !determinant.is_finite() || determinant == 0.0 { return None; }
        let normals = basis.inverse().transpose();
        if !normals.is_finite() { return None; }
        let mut vertices = Vec::with_capacity(mesh.vertices.len());
        let mut surface = instance.surface.as_ref().map(|material| TexturedPrimitive {
            vertices: Vec::with_capacity(mesh.vertices.len()), material: material.clone(),
        });
        for vertex in &mesh.vertices {
            let position = instance.model_view.transform_point3(Vec3::from_array(vertex.position));
            let normal = (normals * Vec3::from_array(vertex.normal)).normalize_or_zero();
            if !position.is_finite() || !normal.is_finite() { return None; }
            vertices.push(Vertex { position, normal });
            if let Some(surface) = &mut surface {
                let tangent = Vec4::from_array(vertex.tangent);
                surface.vertices.push(SurfaceVertex {
                    uv: Vec2::from_array(vertex.uv),
                    tangent: (basis * tangent.truncate()).normalize_or_zero().extend(tangent.w),
                });
            }
        }
        let mut indices = Vec::with_capacity(mesh.indices.len());
        for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
            let [a_pos, b_pos, c_pos] = [a, b, c].map(|i| vertices[i as usize].position);
            let facing = (b_pos - a_pos).cross(c_pos - a_pos).z;
            if instance.double_sided || facing > 0.0 { indices.extend_from_slice(&[a, b, c]); }
        }
        if !indices.is_empty() {
            primitives.push(Primitive { vertices, indices, color: instance.color, surface });
        }
    }
    render_cancellable(primitives, edge, cancelled)
}

fn render(meshes: Vec<Primitive>, edge: u32) -> Option<RgbaImage> {
    render_cancellable(meshes, edge, &|| false)
}

fn render_cancellable(mut meshes: Vec<Primitive>, edge: u32, cancelled: &impl Fn() -> bool) -> Option<RgbaImage> {
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for mesh in &meshes {
        if cancelled() { return None; }
        // Unreferenced vertices and stale accessor bounds must not affect framing.
        for &index in &mesh.indices {
            let p = mesh.vertices.get(index as usize)?.position.truncate();
            min = min.min(p);
            max = max.max(p);
        }
    }
    let size = (max - min).max_element();
    let center = min + (max - min) * 0.5;
    // Keep 2x edge coverage for grid thumbnails. The larger Inspector raster already
    // oversamples its usual display area. Keep its depth target and overdraw bounded.
    let supersample = edge <= 192;
    let side = if supersample { edge * 2 } else { edge };
    let scale = side as f32 * 0.88 / size;
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }

    let mut target = Target {
        image: RgbaImage::new(side, side),
        depth: vec![f32::NEG_INFINITY; (side * side) as usize],
        // Bound overdraw even for adversarial stacks of full-screen triangles.
        samples_left: 4_000_000,
    };
    for mesh in &mut meshes {
        for vertex in &mut mesh.vertices {
            let p = vertex.position;
            let xy = (p.truncate() - center) * scale + Vec2::splat(side as f32 * 0.5);
            vertex.position = xy.extend(p.z * scale);
            if !vertex.position.is_finite() {
                return None;
            }
        }
        for tri in mesh.indices.as_chunks::<3>().0 {
            if cancelled() { return None; }
            let vertices = tri.map(|i| mesh.vertices[i as usize]);
            if let Some(surface) = &mesh.surface {
                target.draw_textured(vertices, tri.map(|i| surface.vertices[i as usize]), &surface.material, mesh.color, cancelled)?;
            } else {
                target.draw_with(vertices, 1, cancelled, |_, normal, _| Some(shade(normal, mesh.color)))?;
            }
        }
    }
    target.resolve(supersample)
}

struct Target {
    image: RgbaImage,
    depth: Vec<f32>,
    samples_left: usize,
}

impl Target {
    fn draw_textured(&mut self, vertices: [Vertex; 3], [a, b, c]: [SurfaceVertex; 3], material: &BuiltinSurface,
        color: Vec3, cancelled: &impl Fn() -> bool) -> Option<()> {
        // Charge texture filtering and tangent-space lighting against the same overdraw budget.
        self.draw_with(vertices, 2, cancelled, |[u, v, w], normal, front| {
            let sample = material.maps.sample(a.uv * u + b.uv * v + c.uv * w);
            if material.cutoff > 0.001 && material.alpha * sample.alpha < material.cutoff { return None; }
            let normal = if front { normal } else { -normal };
            let tangent = a.tangent * u + b.tangent * v + c.tangent * w;
            let raw = tangent.truncate() - normal * normal.dot(tangent.truncate());
            let shaded = if raw.length_squared() > 1e-8 {
                let t = raw.normalize();
                let b = normal.cross(t) * if tangent.w.abs() > 0.5 { tangent.w } else { 1.0 };
                (t * sample.normal.x + b * sample.normal.y + normal * sample.normal.z.max(0.05)).normalize_or(normal)
            } else { normal };
            let [r, g, b] = light(shaded, color * sample.base).to_array().map(linear_to_srgb);
            Some(Rgba([r, g, b, 255]))
        })
    }

    fn draw_with(&mut self, [a, b, c]: [Vertex; 3], cost: usize, cancelled: &impl Fn() -> bool,
        shade_sample: impl Fn([f32; 3], Vec3, bool) -> Option<Rgba<u8>>) -> Option<()> {
        let p = a.position;
        let ab = b.position - p;
        let ac = c.position - p;
        let face = ab.cross(ac);
        if face.z.abs() < 1e-6 {
            return Some(());
        }
        let side = self.image.width();
        let min = p
            .min(b.position)
            .min(c.position)
            .truncate()
            .floor()
            .as_uvec2();
        let max = p
            .max(b.position)
            .max(c.position)
            .truncate()
            .ceil()
            .as_uvec2();
        let x_end = max.x.min(side);
        let y_end = max.y.min(side);
        let area = x_end.saturating_sub(min.x) * y_end.saturating_sub(min.y);
        self.samples_left = self.samples_left.checked_sub((area as usize).checked_mul(cost)?)?;

        let grad_b = Vec2::new(ac.y, -ac.x) / face.z;
        let grad_c = Vec2::new(-ab.y, ab.x) / face.z;
        let fallback = face.normalize_or_zero();
        for y in min.y..y_end {
            if cancelled() { return None; }
            for x in min.x..x_end {
                let offset = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - p.truncate();
                let v = offset.dot(grad_b);
                let w = offset.dot(grad_c);
                let u = 1.0 - v - w;
                if u < -1e-6 || v < -1e-6 || w < -1e-6 {
                    continue;
                }
                let z = p.z + v * ab.z + w * ac.z;
                let depth = &mut self.depth[(y * side + x) as usize];
                if z > *depth {
                    let normal =
                        (a.normal * u + b.normal * v + c.normal * w).normalize_or(fallback);
                    if let Some(pixel) = shade_sample([u, v, w], normal, face.z > 0.0) {
                        *depth = z;
                        self.image.put_pixel(x, side - 1 - y, pixel);
                    }
                }
            }
        }
        Some(())
    }

    fn resolve(self, supersample: bool) -> Option<RgbaImage> {
        if !self.depth.iter().any(|z| z.is_finite()) {
            return None;
        }
        if !supersample { return Some(self.image); }
        // Resolve 2x2 coverage into straight alpha, retaining the edge color.
        let edge = self.image.width() / 2;
        Some(RgbaImage::from_fn(edge, edge, |x, y| {
            let mut rgb = [0u16; 3];
            let mut count = 0;
            for dy in 0..2 {
                for dx in 0..2 {
                    let pixel = self.image.get_pixel(x * 2 + dx, y * 2 + dy);
                    if pixel[3] != 0 {
                        count += 1;
                        for i in 0..3 {
                            rgb[i] += pixel[i] as u16;
                        }
                    }
                }
            }
            if count == 0 {
                return Rgba([0; 4]);
            }
            let [r, g, b] = rgb.map(|v| (v / count) as u8);
            Rgba([r, g, b, ((count * 255 + 2) / 4) as u8])
        }))
    }
}

fn shade(normal: Vec3, color: Vec3) -> Rgba<u8> {
    let n = if normal.z < 0.0 { -normal } else { normal };
    let [r, g, b] = light(n, color).to_array().map(|v| (v * 255.0) as u8);
    Rgba([r, g, b, 255])
}

fn light(n: Vec3, color: Vec3) -> Vec3 {
    let key = n.dot(Vec3::new(-0.52, 0.74, 0.43)).max(0.0);
    let rim = (1.0 - n.z.max(0.0)).powi(3);
    let light =
        Vec3::new(0.36, 0.40, 0.48) + Vec3::new(0.68, 0.63, 0.55) * key + Vec3::splat(n.y * 0.06);
    color * light + Vec3::new(0.25, 0.35, 0.44) * rim
}

fn linear_to_srgb(value: f32) -> u8 {
    // Share a small table so sampling costs no powf per channel.
    const STEP: usize = 1024;
    static TABLE: OnceLock<[u8; STEP + 1]> = OnceLock::new();
    let table = TABLE.get_or_init(|| std::array::from_fn(|i| {
        let linear = i as f32 / STEP as f32;
        let srgb = if linear <= 0.003_130_8 { linear * 12.92 }
            else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 };
        (srgb * 255.0).round() as u8
    }));
    table[(value.clamp(0.0, 1.0) * STEP as f32).round() as usize]
}
