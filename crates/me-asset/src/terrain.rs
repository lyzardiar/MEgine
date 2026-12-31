//! Bake a PNG heightmap into an ordinary static GLB and its matching walkable surface.
//! The image's top left is the minimum X/Z corner. Height samples are data, not sRGB.
use image::{ImageBuffer, ImageEncoder, ImageReader, Luma};
use me_base::Vec3;
use std::io::Cursor;

mod forest;
mod glb;
mod heights;
pub use heights::{Brush, HeightField};
#[cfg(test)]
mod tests;

pub const MAX_INPUT_BYTES: usize = 16 << 20;
const EDGE: u32 = 2048;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Settings {
    /// Extents in metres along X and Z.
    pub size: [f32; 2],
    pub height: f32,
    pub cells: u32,
    /// Maximum number of trees. Steep or dense sites can produce fewer.
    pub trees: u32,
    pub seed: u32,
}

impl Default for Settings {
    fn default() -> Self { Self { size: [32.0; 2], height: 6.0, cells: 64, trees: 48, seed: 1 } }
}

#[derive(Debug)]
pub struct Baked {
    pub glb: Vec<u8>,
    /// Only the ground collides. Decorative geometry stays in the GLB.
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub trees: u32,
}

#[derive(Default)]
struct Part {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    triangles: Vec<[u32; 3]>,
}

type Heightmap = ImageBuffer<Luma<u16>, Vec<u16>>;

pub fn bake_png(bytes: &[u8], settings: Settings) -> Result<Baked, String> {
    validate(settings)?;
    let field = HeightField::from_png(bytes, settings.cells)?;
    bake(&field, settings)
}

fn validate(settings: Settings) -> Result<(), String> {
    if !settings.size.into_iter().all(|m| (4.0..=512.0).contains(&m)) || !(0.0..=128.0).contains(&settings.height) {
        return Err("Terrain dimensions must be 4–512 m and height 0–128 m.".into());
    }
    if !(4..=128).contains(&settings.cells) || settings.trees > 512 {
        return Err("Use 4–128 cells per side and at most 512 trees.".into());
    }
    Ok(())
}

fn bake(field: &HeightField, settings: Settings) -> Result<Baked, String> {
    let (ground, png) = surface(field, settings)?;
    let mut parts = [ground, Part::default(), Part::default()];
    let trees = forest::plant(&mut parts, settings);
    let glb = glb::encode(&parts, &png, settings, trees)?;
    let [ground, _, _] = parts;
    Ok(Baked { glb, vertices: ground.positions, triangles: ground.triangles, trees })
}

fn decode(bytes: &[u8]) -> Result<Heightmap, String> {
    if bytes.len() > MAX_INPUT_BYTES { return Err("Heightmap exceeds 16 MiB.".into()); }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(EDGE);
    limits.max_image_height = Some(EDGE);
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| format!("Expected a 2–{EDGE} px PNG heightmap. {e}"))?;
    if image.width() < 2 || image.height() < 2 { return Err("Heightmap must span at least 2 pixels on both axes.".into()); }
    Ok(image.into_luma16())
}

fn sample(map: &Heightmap, u: f32, v: f32) -> f32 {
    let (w, h) = map.dimensions();
    let x = u * (w - 1) as f32;
    let z = v * (h - 1) as f32;
    let (i, j) = (x as u32, z as u32);
    let row = |k| {
        let a = map.get_pixel(i, k)[0] as f32;
        let b = map.get_pixel((i + 1).min(w - 1), k)[0] as f32;
        a + (b - a) * x.fract()
    };
    let a = row(j);
    (a + (row((j + 1).min(h - 1)) - a) * z.fract()) / 65535.0
}

fn surface(field: &HeightField, settings: Settings) -> Result<(Part, Vec<u8>), String> {
    let cells = settings.cells;
    let stride = cells + 1;
    let count = (stride * stride) as usize;
    let mut positions = Vec::with_capacity(count);
    let mut uv = Vec::with_capacity(count);
    let mut triangles = Vec::with_capacity((2 * cells * cells) as usize);
    let mut normals = vec![Vec3::ZERO; count];
    for z in 0..stride {
        for x in 0..stride {
            let u = x as f32 / cells as f32;
            let v = z as f32 / cells as f32;
            positions.push([(u - 0.5) * settings.size[0], field.samples()[(z * stride + x) as usize] * settings.height, (v - 0.5) * settings.size[1]]);
            // One texel per vertex. Keep the endpoints inside the repeat-wrapped base map.
            uv.push([(x as f32 + 0.5) / stride as f32, (z as f32 + 0.5) / stride as f32]);
            if x < cells && z < cells {
                let a = z * stride + x;
                triangles.extend([[a, a + stride, a + 1], [a + 1, a + stride, a + stride + 1]]);
            }
        }
    }
    for tri in &triangles {
        let [a, b, c] = tri.map(|i| Vec3::from_array(positions[i as usize]));
        let normal = (b - a).cross(c - a);
        for &i in tri { normals[i as usize] += normal; }
    }
    let mut pixels = Vec::with_capacity(count * 3);
    let normals = normals.into_iter().zip(&positions).map(|(n, p)| {
        let n = n.normalize();
        let h = p[1] / settings.height.max(0.01);
        let meadow = Vec3::new(79.0, 123.0, 89.0).lerp(Vec3::new(185.0, 172.0, 102.0), h);
        let rock = ((0.92 - n.y) * 4.0).clamp(0.0, 1.0);
        let color = meadow.lerp(Vec3::new(134.0, 128.0, 116.0), rock);
        pixels.extend(color.to_array().map(|c| c.round() as u8));
        n.to_array()
    }).collect();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(&pixels, stride, stride, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
    Ok((Part { positions, normals, uv, triangles }, png))
}
