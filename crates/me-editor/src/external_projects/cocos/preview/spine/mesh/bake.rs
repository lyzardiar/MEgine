//! Rasterize a non-affine setup mesh once in skeleton space. The resulting
//! sprite stays in slot order and can be reused across instances and renders.
use std::sync::Arc;

use glam::{IVec2, Mat4, Vec2};
use image::{Rgba, RgbaImage};
use serde_json::Value;

use super::super::super::{Sprite, TextureCache, mapping::Mapping, raster, textures::Frame};

const MAX_EDGE: f32 = 1024.0;
const MAX_PIXELS: u64 = 4 * 1024 * 1024;
const MAX_TRIANGLES: usize = 32768;
const MAX_SAMPLES: u64 = 8_000_000;
const SUBPIXEL: i32 = 256;

#[derive(Default)]
pub(in super::super) struct Budget {
    pixels: u64,
    triangles: usize,
    samples: u64,
}

pub(in super::super) struct Baker<'a> {
    textures: &'a mut TextureCache,
    budget: &'a mut Budget,
    density: f32,
    pub(in super::super) baked: usize,
    pub(in super::super) limited: usize,
}

impl<'a> Baker<'a> {
    pub(in super::super) fn new(textures: &'a mut TextureCache, budget: &'a mut Budget) -> Self {
        Self {
            textures,
            budget,
            density: 1.0,
            baked: 0,
            limited: 0,
        }
    }

    /// Script sheets sample an intermediate image. Keep two intermediate
    /// samples per output pixel while preserving the skeleton-space bounds.
    pub(in super::super) fn for_output(mut self, pixels_per_unit: f32) -> Self {
        self.density = (pixels_per_unit * 2.0).clamp(0.25, 1.0);
        self
    }

    pub(in super::super) fn rasterize(
        &mut self,
        points: &[(Vec2, Vec2)],
        indices: &Value,
        to_original: Mat4,
        source: &Frame,
        color: [u8; 4],
    ) -> Option<Sprite> {
        let indices = indices.as_array()?;
        if indices.is_empty() || indices.len() % 3 != 0 {
            return None;
        }
        let count = indices.len() / 3;
        if count > 2048 || self.budget.triangles + count > MAX_TRIANGLES {
            self.limited += 1;
            return None;
        }
        let mut min = Vec2::splat(f32::INFINITY);
        let mut max = Vec2::splat(f32::NEG_INFINITY);
        for &(_, pos) in points {
            min = min.min(pos.floor());
            max = max.max(pos.ceil());
        }
        let extent = max - min;
        if !extent.is_finite() || extent.min_element() < 1.0 {
            return None;
        }
        if extent.max_element() > MAX_EDGE {
            self.limited += 1;
            return None;
        }
        let raster_size = (extent * self.density).ceil();
        let scale = raster_size / extent;
        let width = raster_size.x as u32;
        let height = raster_size.y as u32;
        let pixels = u64::from(width) * u64::from(height);
        if self.budget.pixels + pixels > MAX_PIXELS {
            self.limited += 1;
            return None;
        }

        // Invert the region's packing transform once per mesh. Both the input
        // UVs and the packed UVs are Y-up until the PNG sample below.
        let packed = to_original.inverse();
        let mut vertices = Vec::with_capacity(points.len());
        for &(uv, pos) in points {
            let uv = packed.transform_point3(uv.extend(0.0)).truncate();
            if !uv.is_finite() {
                return None;
            }
            let pos = (((pos - min) * scale).min(raster_size) * SUBPIXEL as f32).round().as_ivec2();
            vertices.push(Vertex { pos, uv });
        }
        let vertex = |index: &Value| vertices.get(usize::try_from(index.as_u64()?).ok()?).copied();
        let mut triangles = Vec::with_capacity(count);
        let mut samples = 0;
        for ids in indices.chunks_exact(3) {
            let a = vertex(&ids[0])?;
            let mut b = vertex(&ids[1])?;
            let mut c = vertex(&ids[2])?;
            let area = edge(a.pos, b.pos, c.pos);
            if area == 0 {
                continue;
            }
            if area < 0 {
                std::mem::swap(&mut b, &mut c);
            }
            let low = a.pos.min(b.pos).min(c.pos) / SUBPIXEL;
            let high = (a.pos.max(b.pos).max(c.pos) + IVec2::splat(SUBPIXEL - 1)) / SUBPIXEL;
            samples += (high.x - low.x) as u64 * (high.y - low.y) as u64;
            triangles.push(Triangle {
                a,
                b,
                c,
                low,
                high,
                area: area.abs() as f32,
            });
        }
        if triangles.is_empty() {
            return None;
        }
        // Charge even transparent samples. Reserve decoded bytes only after
        // validating every index and the total cost of all bounding boxes.
        if self.budget.samples + samples > MAX_SAMPLES || self.textures.reserve_rgba(width, height).is_err() {
            self.limited += 1;
            return None;
        }
        self.budget.triangles += count;
        self.budget.pixels += pixels;
        self.budget.samples += samples;
        let mut image = RgbaImage::new(width, height);
        for triangle in triangles {
            triangle.draw(source, &mut image);
        }
        self.baked += 1;
        let frame = Frame {
            image: Arc::new(image),
            crop: [0, 0, width, height],
            original_size: raster_size,
            offset: Vec2::ZERO,
            nearest: source.nearest,
        };
        Some(Sprite {
            frame,
            mapping: Mapping::Simple,
            world: Mat4::IDENTITY,
            min,
            max,
            color,
        })
    }
}

#[derive(Clone, Copy)]
struct Vertex {
    pos: IVec2,
    uv: Vec2,
}

struct Triangle {
    a: Vertex,
    b: Vertex,
    c: Vertex,
    low: IVec2,
    high: IVec2,
    area: f32,
}

// Fixed-point edge tests give adjacent triangles identical edge values with
// opposite signs. Only the top or left edge owns centers exactly on a seam.
fn edge(a: IVec2, b: IVec2, p: IVec2) -> i64 {
    let d = b - a;
    let q = p - a;
    i64::from(d.x) * i64::from(q.y) - i64::from(d.y) * i64::from(q.x)
}

fn includes(a: IVec2, b: IVec2, value: i64) -> bool {
    value > 0 || (value == 0 && (a.y > b.y || (a.y == b.y && a.x > b.x)))
}

#[cfg(test)]
#[test]
fn external_preview_spine_shared_mesh_edges_have_one_owner() {
    for end in [IVec2::X, IVec2::Y, IVec2::ONE, IVec2::new(1, -1)] {
        let a = IVec2::ZERO;
        let b = end * SUBPIXEL;
        let center = b / 2;
        assert_ne!(includes(a, b, edge(a, b, center)), includes(b, a, edge(b, a, center)));
    }
}

#[cfg(test)]
#[test]
fn external_preview_spine_over_budget_mesh_does_not_consume_texture_bytes() {
    let mut textures = TextureCache::default();
    let mut budget = Budget::default();
    let source = Frame {
        image: Arc::new(RgbaImage::new(1, 1)),
        crop: [0, 0, 1, 1],
        original_size: Vec2::ONE,
        offset: Vec2::ZERO,
        nearest: [true; 2],
    };
    let mut baker = Baker::new(&mut textures, &mut budget);
    let points = [Vec2::ZERO, Vec2::X, Vec2::Y].map(|v| (v, v * MAX_EDGE));
    // Eight overlapping bounding boxes exceed the sample budget.
    let indices = serde_json::json!([0, 1, 2].repeat(8));
    assert!(
        baker
            .rasterize(&points, &indices, Mat4::IDENTITY, &source, [255; 4])
            .is_none()
    );
    assert_eq!(baker.limited, 1);
    assert_eq!(budget.samples, 0);
    textures.reserve_rgba(4096, 4096).unwrap();
    textures.reserve_rgba(4096, 4096).unwrap();
}

impl Triangle {
    fn draw(&self, source: &Frame, output: &mut RgbaImage) {
        let (a, b, c) = (self.a, self.b, self.c);
        for y in self.low.y..self.high.y {
            for x in self.low.x..self.high.x {
                let p = IVec2::new(x, y) * SUBPIXEL + IVec2::splat(SUBPIXEL / 2);
                let wa = edge(b.pos, c.pos, p);
                let wb = edge(c.pos, a.pos, p);
                let wc = edge(a.pos, b.pos, p);
                if !includes(b.pos, c.pos, wa) || !includes(c.pos, a.pos, wb) || !includes(a.pos, b.pos, wc) {
                    continue;
                }
                let uv = (a.uv * wa as f32 + b.uv * wb as f32 + c.uv * wc as f32) / self.area;
                if !(0.0..=1.0).contains(&uv.x) || !(0.0..=1.0).contains(&uv.y) {
                    continue;
                }
                let rgba = raster::sample(source, uv.x, 1.0 - uv.y, source.nearest[0]);
                output.put_pixel(
                    x as u32,
                    output.height() - 1 - y as u32,
                    Rgba(rgba.map(|v| v.round() as u8)),
                );
            }
        }
    }
}

#[cfg(test)]
#[test]
fn external_preview_spine_mesh_density_preserves_world_bounds_and_coverage() {
    let source = Frame {
        image: Arc::new(RgbaImage::from_pixel(2, 2, Rgba([9, 44, 97, 255]))),
        crop: [0, 0, 2, 2],
        original_size: Vec2::splat(2.),
        offset: Vec2::ZERO,
        nearest: [true; 2],
    };
    let origin = Vec2::new(-77., 55.);
    let extent = Vec2::new(123., 93.);
    let points = [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|v| (v, origin + v * extent));
    let indices = serde_json::json!([0, 1, 2, 1, 2, 3]);
    for (density, size) in [(0.19, [47, 36]), (1.0, [123, 93]), (0.01, [31, 24])] {
        let mut textures = TextureCache::default();
        let mut budget = Budget::default();
        let sprite = Baker::new(&mut textures, &mut budget).for_output(density)
            .rasterize(&points, &indices, Mat4::IDENTITY, &source, [255; 4]).unwrap();
        assert_eq!(sprite.min, origin);
        assert_eq!(sprite.max, origin + extent);
        assert_eq!(sprite.frame.crop, [0, 0, size[0], size[1]]);
        assert_eq!(budget.pixels, (size[0] * size[1]) as u64);
        assert!(sprite.frame.image.pixels().all(|c| *c == Rgba([9, 44, 97, 255])));
    }
}
