//! CPU-only, two-sided glTF thumbnails. All coordinates here are in an
//! orthographic Y-up camera space, with larger Z closer to the viewer.

use glam::{Mat3, Mat4, Vec2, Vec3};
use image::{Rgba, RgbaImage};
use std::path::Path;

mod source;
#[cfg(test)]
mod tests;

pub(super) fn supports(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("glb") || ext.eq_ignore_ascii_case("gltf"))
}

pub(super) fn decode(path: &Path, max_edge: u32) -> Option<RgbaImage> {
    if !supports(path) || max_edge == 0 {
        return None;
    }
    render(source::load(path)?, max_edge.min(192))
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
}

pub(super) struct BuiltinInstance {
    pub mesh_id: u32,
    pub model_view: Mat4,
    pub color: Vec3,
    pub double_sided: bool,
}

pub(super) fn render_builtins(instances: &[BuiltinInstance], edge: u32, cancelled: &impl Fn() -> bool) -> Option<RgbaImage> {
    const MAX_TRIANGLES: usize = 12_000;
    static BUILTINS: std::sync::OnceLock<[(&'static str, me_asset::CookedMesh); 6]> = std::sync::OnceLock::new();
    if edge == 0 || edge > 192 || cancelled() { return None; }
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
        for vertex in &mesh.vertices {
            let position = instance.model_view.transform_point3(Vec3::from_array(vertex.position));
            let normal = (normals * Vec3::from_array(vertex.normal)).normalize_or_zero();
            if !position.is_finite() || !normal.is_finite() { return None; }
            vertices.push(Vertex { position, normal });
        }
        let mut indices = Vec::with_capacity(mesh.indices.len());
        for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
            let [a_pos, b_pos, c_pos] = [a, b, c].map(|i| vertices[i as usize].position);
            let facing = (b_pos - a_pos).cross(c_pos - a_pos).z;
            if instance.double_sided || facing > 0.0 { indices.extend_from_slice(&[a, b, c]); }
        }
        if !indices.is_empty() {
            primitives.push(Primitive { vertices, indices, color: instance.color });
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
    let scale = edge as f32 * 2.0 * 0.88 / size;
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }

    let side = edge * 2;
    let mut target = Target {
        image: RgbaImage::new(side, side),
        depth: vec![f32::NEG_INFINITY; (side * side) as usize],
        // Bound overdraw even for adversarial stacks of full-screen triangles.
        samples_left: 4_000_000,
    };
    for mesh in &mut meshes {
        for vertex in &mut mesh.vertices {
            let p = vertex.position;
            let xy = (p.truncate() - center) * scale + Vec2::splat(edge as f32);
            vertex.position = xy.extend(p.z * scale);
            if !vertex.position.is_finite() {
                return None;
            }
        }
        for tri in mesh.indices.as_chunks::<3>().0 {
            if cancelled() { return None; }
            target.draw(tri.map(|i| mesh.vertices[i as usize]), mesh.color, cancelled)?;
        }
    }
    target.resolve()
}

struct Target {
    image: RgbaImage,
    depth: Vec<f32>,
    samples_left: usize,
}

impl Target {
    fn draw(&mut self, [a, b, c]: [Vertex; 3], color: Vec3, cancelled: &impl Fn() -> bool) -> Option<()> {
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
        self.samples_left = self.samples_left.checked_sub(area as usize)?;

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
                    *depth = z;
                    let normal =
                        (a.normal * u + b.normal * v + c.normal * w).normalize_or(fallback);
                    self.image.put_pixel(x, side - 1 - y, shade(normal, color));
                }
            }
        }
        Some(())
    }

    fn resolve(self) -> Option<RgbaImage> {
        if !self.depth.iter().any(|z| z.is_finite()) {
            return None;
        }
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
    let key = n.dot(Vec3::new(-0.52, 0.74, 0.43)).max(0.0);
    let rim = (1.0 - n.z).powi(3);
    let light =
        Vec3::new(0.36, 0.40, 0.48) + Vec3::new(0.68, 0.63, 0.55) * key + Vec3::splat(n.y * 0.06);
    let rgb = color * light + Vec3::new(0.25, 0.35, 0.44) * rim;
    let [r, g, b] = rgb.to_array().map(|v| (v * 255.0) as u8);
    Rgba([r, g, b, 255])
}
