//! CPU sampling of the base-level Sprite Alpha used by Canvas image masks and pointer hits.

use crate::UiRect;
use crate::rect_layout::contain_aspect;
use me_base::{SpriteDrawMode, sprite_geometry::{SpriteGeometry, SpriteQuadRegion}};
use me_gpu::QuadFilter;
use std::sync::Arc;

#[cfg(test)]
mod tests;

pub const DEFAULT_ALPHA_CUTOFF: f32 = 0.05;

pub fn effective_alpha_cutoff(value: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, 1.0) + 0.0 } else { DEFAULT_ALPHA_CUTOFF }
}

pub fn mask_alpha_passes(alpha: f32, cutoff: f32) -> bool {
    alpha > 0.0 && alpha >= effective_alpha_cutoff(cutoff)
}

/// Build the quads for both the template draw and CPU hit test in a common top-down space.
/// Pass the draw's outer rectangle and per-axis pixel scale, before snapping for Sliced/Tiled.
/// For local Y-up Canvas space, pass `CanvasRect::top_down()` and sample at `[x, -y]`.
pub fn canvas_mask_geometry(
    rect: UiRect, mode: SpriteDrawMode, source: [u32; 2], border: [f32; 4],
    target_units_per_pixel: [f32; 2], preserve_aspect: bool, pixel_perfect: bool,
) -> SpriteGeometry {
    canvas_image_geometry(rect, mode, source, border, target_units_per_pixel, preserve_aspect, pixel_perfect, true)
}

pub fn canvas_image_geometry(
    rect: UiRect, mode: SpriteDrawMode, source: [u32; 2], border: [f32; 4],
    target_units_per_pixel: [f32; 2], preserve_aspect: bool, pixel_perfect: bool, fill_center: bool,
) -> SpriteGeometry {
    if !matches!(mode, SpriteDrawMode::Simple | SpriteDrawMode::Sliced | SpriteDrawMode::Tiled)
        || [rect.x, rect.y, rect.width, rect.height].into_iter().any(|v| !v.is_finite())
        || rect.width <= 0.0 || rect.height <= 0.0 {
        return SpriteGeometry::default();
    }
    let rect = if mode == SpriteDrawMode::Simple && preserve_aspect { contain_aspect(rect, source) } else { rect };
    let scale = if mode == SpriteDrawMode::Simple { [1.0; 2] } else { target_units_per_pixel };
    let mut geometry = SpriteGeometry::build_canvas(mode, [rect.width, rect.height], source, border, scale, fill_center);
    for quad in &mut geometry.quads {
        let [x0, y0, x1, y1] = quad.target;
        quad.target = [rect.x + x0, rect.y + y0, rect.x + x1, rect.y + y1];
        if pixel_perfect { quad.target = quad.target.map(f32::round); }
    }
    geometry.quads.retain(|quad| quad.target.iter().all(|edge| edge.is_finite()) && quad.target[0] < quad.target[2] && quad.target[1] < quad.target[3]);
    geometry
}

/// Immutable alpha snapshot of one resolved source image or atlas page and its Sprite slice.
#[derive(Clone, Debug)]
pub struct CpuMaskSampler {
    alpha: Arc<[u8]>,
    stride: usize,
    rect_px: [u32; 4],
    filter: QuadFilter,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskAlphaSample {
    pub alpha: f32,
    pub texel: [u32; 2],
    pub texel_alpha: u8,
}

impl CpuMaskSampler {
    pub fn observe_quad(&self, point: [f32; 2], quad: &SpriteQuadRegion) -> Option<MaskAlphaSample> {
        self.observe_region(point, quad, quad.sample)
    }

    /// Source-Alpha hits in Sliced mode isolate the full nine-slice block on each quad.
    /// For Tiled tails use `observe_quad`, which keeps the original block instead of the cropped UVs.
    pub fn observe_sliced_quad(&self, point: [f32; 2], quad: &SpriteQuadRegion) -> Option<MaskAlphaSample> {
        let [x0, y0, x1, y1] = quad.source;
        self.observe_region(point, quad, [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)])
    }

    fn observe_region(&self, [x, y]: [f32; 2], quad: &SpriteQuadRegion, bounds: [f32; 4]) -> Option<MaskAlphaSample> {
        let [left, top, right, bottom] = quad.target;
        if !(x >= left && x < right && y >= top && y < bottom) { return None; }
        let [x0, y0, x1, y1] = quad.source;
        let u = (x - left) / (right - left);
        let v = (y - top) / (bottom - top);
        self.observe([x0 + (x1 - x0) * u, y0 + (y1 - y0) * v], bounds)
    }

    pub fn new(alpha: Arc<[u8]>, [width, height]: [u32; 2], rect_px: [u32; 4], filter: QuadFilter) -> Option<Self> {
        let [x, y, w, h] = rect_px;
        if w == 0 || h == 0 || x.checked_add(w)? > width || y.checked_add(h)? > height
            || (width as usize).checked_mul(height as usize)? != alpha.len() {
            return None;
        }
        Some(Self { alpha, stride: width as usize, rect_px, filter })
    }

    pub fn shares_alpha(&self, alpha: &Arc<[u8]>) -> bool { Arc::ptr_eq(&self.alpha, alpha) }

    /// Sample the actual draw quads. Shared edges belong to the quad starting at that edge.
    pub fn alpha_at(&self, [x, y]: [f32; 2], quads: &[SpriteQuadRegion]) -> f32 {
        quads.iter().find_map(|quad| self.observe_quad([x, y], quad)).map_or(0.0, |sample| sample.alpha)
    }
    /// Sample Sprite-relative pixel coordinates, clamped to the draw quad's full sampling bounds.
    /// A cropped tile tail still takes the bounds of its complete source block.
    pub fn sample(&self, point: [f32; 2], bounds: [f32; 4]) -> f32 {
        self.observe(point, bounds).map_or(0.0, |sample| sample.alpha)
    }

    fn observe(&self, point: [f32; 2], [x0, y0, x1, y1]: [f32; 4]) -> Option<MaskAlphaSample> {
        let [base_x, base_y, width, height] = self.rect_px;
        if !(0.0 <= x0 && x0 < x1 && x1 <= width as f32 && 0.0 <= y0 && y0 < y1 && y1 <= height as f32)
            || point.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let center = |value: f32, lo: f32, hi: f32| {
            let inset = ((hi - lo) * 0.5).min(0.5);
            value.clamp(lo + inset, (hi - inset).max(lo + inset))
        };
        let x = center(point[0], x0, x1);
        let y = center(point[1], y0, y1);
        let read = |x: usize, y: usize| self.alpha[(base_y as usize + y) * self.stride + base_x as usize + x];
        let texel = |x, y| f32::from(read(x, y)) / 255.0;
        let [tx, ty] = [(x as u32).min(width - 1), (y as u32).min(height - 1)];
        let mut sample = MaskAlphaSample { alpha: texel(tx as usize, ty as usize),
            texel: [base_x + tx, base_y + ty], texel_alpha: read(tx as usize, ty as usize) };
        if self.filter == QuadFilter::Nearest { return Some(sample); }
        let bilinear_axis = |value: f32, size: u32| {
            let value = (value - 0.5).clamp(0.0, (size - 1) as f32);
            let first = (value as usize).min(size as usize - 1);
            (first, (first + 1).min(size as usize - 1), value.fract())
        };
        let (left, right, fx) = bilinear_axis(x, width);
        let (top, bottom, fy) = bilinear_axis(y, height);
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        sample.alpha = lerp(lerp(texel(left, top), texel(right, top), fx), lerp(texel(left, bottom), texel(right, bottom), fx), fy);
        Some(sample)
    }

    pub fn passes(&self, point: [f32; 2], quads: &[SpriteQuadRegion], cutoff: f32) -> bool {
        mask_alpha_passes(self.alpha_at(point, quads), cutoff)
    }
}
