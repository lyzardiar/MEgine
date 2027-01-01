//! Ordered quad CPU/GPU instance layout, material flags, and builder methods.

use crate::draw_truncate::OrderedQuadDebugSource;
use crate::{OrderedParticleQuad2D, OrderedQuadKind, OrderedQuadSource};
use bytemuck::{Pod, Zeroable};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum QuadFilter {
    #[default]
    Linear,
    Nearest,
}

/// Straight-alpha sRGB tint. Texture and glyph UV endpoints use a top-left origin.
#[derive(Clone, Copy, Debug)]
pub struct OrderedQuad {
    pub(crate) instance: QuadInstance,
    pub(crate) source: Option<OrderedQuadDebugSource>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct QuadInstance {
    pub(crate) origin: [f32; 3],
    pub(crate) axis_x: [f32; 3],
    pub(crate) axis_y: [f32; 3],
    pub(crate) material: QuadMaterial,
    // Keep the GPU stride at 176 bytes without shifting the existing attribute offsets.
    pub(crate) _padding: u32,
}

const _: () = assert!(std::mem::size_of::<QuadInstance>() == 176);

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct QuadMaterial {
    pub(crate) color: [f32; 4],
    pub(crate) uv_rect: [f32; 4],
    pub(crate) clip_edges: [f32; 4],
    pub(crate) rect_size_radius: [f32; 3],
    pub(crate) kind_texture_filter: [u32; 3],
    pub(crate) uv_clamp: [f32; 4],
    pub(crate) normal_uv_rect: [f32; 4],
    pub(crate) normal_uv_clamp: [f32; 4],
    pub(crate) normal_params: [u32; 4],
}

impl QuadMaterial {
    pub(crate) const WORLD_TRAIL: u32 = 6;
    const WORLD_LINE: u32 = 7;
    pub(crate) const SDF_GLYPH: u32 = 8;
    const SPRITE: u32 = 1;
    pub(crate) const GLYPH: u32 = 2;
    const MISSING_SPRITE: u32 = 3;
    pub(crate) const NEAREST_TEXEL: u32 = 2;
    const FILTER_MASK: u32 = 0xff;
    pub(crate) const LIGHT_ENABLED: u32 = 1 << 8;
    const CANVAS_COVERAGE: u32 = 1 << 9;
    pub(crate) const CANVAS_GRADIENT: u32 = 1 << 10;
    const WORLD_TRIANGLE: u32 = 1 << 11;
    const ALPHA_PREVIEW: u32 = 1 << 12;
    const LIGHT_SLICE_SHIFT: u32 = 16;
    pub(crate) const UNCLIPPED: [f32; 4] = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
    const FULL_UV: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    pub(crate) fn rect_edges([x, y, w, h]: [f32; 4]) -> [f32; 4] { [x, y, x + w, y + h] }

    pub(crate) fn use_effect_atlas(&mut self, [x0, y0, x1, y1]: [u32; 4], [w, h]: [u32; 2], outline: bool) {
        let [w, h] = [w as f32, h as f32];
        let [x0, y0, x1, y1] = [x0 as f32, y0 as f32, x1 as f32, y1 as f32];
        self.uv_rect = [x0 / w, y0 / h, x1 / w, y1 / h];
        self.uv_clamp = [(x0 + 0.5) / w, (y0 + 0.5) / h, (x1 - 0.5) / w, (y1 - 0.5) / h];
        self.kind_texture_filter = [if outline { 5 } else { 4 }, 0, 0];
    }

    pub(crate) fn set_light_slice(&mut self, slice: u8) {
        let filter = &mut self.kind_texture_filter[2];
        if *filter & Self::CANVAS_GRADIENT != 0 { return; }
        *filter = (*filter & (Self::FILTER_MASK | 0xff00_0000)) | Self::LIGHT_ENABLED | (u32::from(slice) << Self::LIGHT_SLICE_SHIFT);
    }

    pub(crate) fn lightmap_slice(&self) -> Option<u8> {
        let flags = self.kind_texture_filter[2];
        (flags & Self::LIGHT_ENABLED != 0).then_some((flags >> Self::LIGHT_SLICE_SHIFT) as u8)
    }

    pub(crate) fn texture(&self) -> Option<u16> {
        (self.kind_texture_filter[0] == Self::SPRITE).then_some(self.kind_texture_filter[1] as u16)
    }

    pub(crate) fn is_glyph(&self) -> bool {
        matches!(self.kind_texture_filter[0], Self::GLYPH | Self::SDF_GLYPH)
    }

    pub(crate) fn kind(&self) -> OrderedQuadKind {
        match self.kind_texture_filter[0] {
            Self::SPRITE => OrderedQuadKind::Sprite,
            Self::GLYPH | Self::SDF_GLYPH => OrderedQuadKind::Glyph,
            Self::MISSING_SPRITE => OrderedQuadKind::Missing,
            Self::WORLD_TRAIL => OrderedQuadKind::Trail,
            Self::WORLD_LINE => OrderedQuadKind::LineRenderer2D,
            _ => OrderedQuadKind::Solid,
        }
    }
}

impl OrderedQuad {
    pub(crate) fn world_line_material(color: [f32; 4]) -> Self {
        let mut quad = Self::solid([0.0; 4], color, 0.0, None);
        // The shader's solid fallback uses this color directly with the radius left at zero.
        quad.instance.material.kind_texture_filter[0] = QuadMaterial::WORLD_LINE;
        quad
    }

    pub(crate) fn world_trail_material(start: [f32; 4], end: [f32; 4], world_space: bool) -> Self {
        let mut quad = Self::solid([0.0; 4], start, 0.0, None);
        quad.instance.material.kind_texture_filter[0] = QuadMaterial::WORLD_TRAIL;
        if world_space { quad.instance.material.kind_texture_filter[2] |= QuadMaterial::WORLD_TRIANGLE; }
        quad.instance.material.normal_uv_rect = end;
        quad
    }

    /// Whether a Canvas color quad has zero tint alpha across all its vertices.
    /// Texture and glyph coverage are applied later and do not affect this test.
    pub fn canvas_vertices_transparent(&self) -> bool {
        let material = &self.instance.material;
        if material.kind_texture_filter[0] == QuadMaterial::SDF_GLYPH {
            let outline_a = if f32::from_bits(material.normal_params[0]) > 0.0 { material.normal_uv_rect[3] } else { 0.0 };
            let shadow_a = material.normal_uv_clamp[3];
            return material.color[3] <= 0.0 && outline_a <= 0.0 && shadow_a <= 0.0;
        }
        if material.color[3] <= 0.0 { return true; }
        if material.kind_texture_filter[2] & QuadMaterial::CANVAS_GRADIENT == 0 { return false; }
        let (start, end) = if material.normal_params[2] & 2 == 0 {
            (material.normal_uv_rect[3], material.normal_uv_clamp[3])
        } else {
            (material.normal_uv_clamp[3], material.normal_uv_rect[3])
        };
        // The shader interpolates this coordinate, then clamps it to the gradient range.
        let first = f32::from_bits(material.normal_params[0]);
        let last = first + f32::from_bits(material.normal_params[1]);
        (start == 0.0 && end == 0.0)
            || (start == 0.0 && first.max(last) <= 0.0)
            || (end == 0.0 && first.min(last) >= 1.0)
    }

    /// Paint-space bounds of a Canvas source, including its own clip.
    pub fn canvas_coverage_bounds(&self) -> Option<[f32; 4]> {
        let q = self.instance;
        if q.material.kind() == OrderedQuadKind::Missing || !(q.material.color[3] > 0.0) { return None; }
        let [left, top, right, bottom] = q.material.clip_edges;
        let x = q.origin[0].max(left);
        let y = q.origin[1].max(top);
        let r = (q.origin[0] + q.axis_x[0]).min(right);
        let b = (q.origin[1] + q.axis_y[1]).min(bottom);
        (r > x && b > y && [x, y, r, b].into_iter().all(f32::is_finite)).then_some([x, y, r, b])
    }

    pub(super) fn for_canvas_coverage(mut self) -> Self {
        let material = &mut self.instance.material;
        material.kind_texture_filter[2] = (material.kind_texture_filter[2] & (QuadMaterial::FILTER_MASK | QuadMaterial::CANVAS_GRADIENT)) | QuadMaterial::CANVAS_COVERAGE;
        self
    }

    /// Apply an unlit Canvas gradient on one axis of the entire Image paint rect.
    /// Endpoint colors are straight-alpha linear RGBA.
    pub fn with_canvas_gradient(mut self, axis: usize, [origin, size]: [f32; 2], reverse: bool, start: [f32; 4], end: [f32; 4]) -> Self {
        let quad = &mut self.instance;
        let (position, span) = if axis == 0 { (quad.origin[0], quad.axis_x[0]) } else { (quad.origin[1], quad.axis_y[1]) };
        let offset = (position - origin) / size;
        let scale = span / size;
        let material = &mut quad.material;
        if size > 0.0 && offset.is_finite() && scale.is_finite() {
            // Canvas never binds a normal map. Reuse its vertex attributes to keep the GLES layout within 16 slots.
            material.kind_texture_filter[2] |= QuadMaterial::CANVAS_GRADIENT;
            material.normal_uv_rect = start;
            material.normal_uv_clamp = end;
            material.normal_params[..3].copy_from_slice(&[offset.to_bits(), scale.to_bits(), (axis != 0) as u32 | ((reverse as u32) << 1)]);
        }
        self
    }

    /// `bounds` and `clip` are pixel-space `[x, y, width, height]`. An empty clip suppresses the quad.
    pub(super) fn screen(bounds: [f32; 4], color: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        let [x, y, w, h] = bounds;
        Self { instance: QuadInstance { _padding: 0,
            origin: [x, y, 0.0], axis_x: [w, 0.0, 0.0], axis_y: [0.0, h, 0.0],
            material: QuadMaterial {
                color, clip_edges: clip.map_or(QuadMaterial::UNCLIPPED, QuadMaterial::rect_edges),
                rect_size_radius: [w, h, 0.0], uv_clamp: QuadMaterial::FULL_UV, ..QuadMaterial::zeroed()
            },
        }, source: None }
    }

    pub fn with_debug_source(mut self, source: OrderedQuadSource) -> Self {
        self.source = Some(OrderedQuadDebugSource { quad: source, particle_2d: None });
        self
    }

    pub fn with_particle_2d_debug_source(mut self, source: OrderedQuadSource, ordinal: u64, frame_index: Option<u8>) -> Self {
        self.source = Some(OrderedQuadDebugSource { quad: source, particle_2d: Some(OrderedParticleQuad2D { ordinal, frame_index }) });
        self
    }

    pub fn solid(bounds: [f32; 4], color: [f32; 4], corner_radius: f32, clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.instance.material.rect_size_radius[2] = corner_radius;
        quad
    }

    pub fn sprite(bounds: [f32; 4], uv_rect: [f32; 4], color: [f32; 4], texture: u16, filter: QuadFilter, clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.instance.material.uv_rect = uv_rect;
        quad.instance.material.kind_texture_filter = [QuadMaterial::SPRITE, u32::from(texture), filter as u32];
        quad
    }

    /// Display the sampled opacity as an opaque grayscale image. Applies only
    /// to this screen-space sprite, without changing the shared texture.
    pub fn sprite_alpha_preview(bounds: [f32; 4], texture: u16, filter: QuadFilter) -> Self {
        let mut quad = Self::sprite(bounds, [0.0, 0.0, 1.0, 1.0], [1.0; 4], texture, filter, None);
        quad.instance.material.kind_texture_filter[2] |= QuadMaterial::ALPHA_PREVIEW;
        quad
    }

    /// Limit interpolation to texel centers within a sprite or tile, keeping derivatives continuous.
    pub fn with_uv_clamp(mut self, bounds: [f32; 4]) -> Self {
        self.instance.material.uv_clamp = bounds;
        self
    }

    pub fn uv_rect(&self) -> [f32; 4] {
        self.instance.material.uv_rect
    }

    pub fn uv_clamp(&self) -> [f32; 4] {
        self.instance.material.uv_clamp
    }

    /// Interpolate in source-local texels so moving the region to a page cannot change rounding.
    pub fn with_nearest_texels(mut self, edges: [f32; 4], bounds: [f32; 4], origin: [u32; 2]) -> Self {
        let material = &mut self.instance.material;
        material.uv_rect = edges;
        material.uv_clamp = bounds;
        // Sprite quads use this field for the texture origin instead of a rounded rectangle.
        material.rect_size_radius = [origin[0] as f32, origin[1] as f32, 0.0];
        material.kind_texture_filter[2] = (material.kind_texture_filter[2] & !QuadMaterial::FILTER_MASK) | QuadMaterial::NEAREST_TEXEL;
        self
    }

    /// Opt this world quad into a 2D lightmap array slice. Missing sprites always bypass lighting.
    pub fn with_light_slice(mut self, slice: u8) -> Self {
        self.instance.material.set_light_slice(slice);
        self
    }

    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.instance.material.color[3] *= opacity;
        self
    }

    pub fn missing_sprite(bounds: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, [1.0; 4], clip);
        quad.instance.material.kind_texture_filter[0] = QuadMaterial::MISSING_SPRITE;
        quad
    }

    pub fn glyph(bounds: [f32; 4], uv_rect: [f32; 4], color: [f32; 4], clip: Option<[f32; 4]>) -> Self {
        let mut quad = Self::screen(bounds, color, clip);
        quad.instance.material.uv_rect = uv_rect;
        quad.instance.material.kind_texture_filter[0] = QuadMaterial::GLYPH;
        quad
    }

    /// Place screen quads laid out in a local viewport into the enclosing render target.
    pub fn offset_screen(&mut self, [x, y]: [f32; 2]) {
        self.instance.origin[0] += x;
        self.instance.origin[1] += y;
        let edges = &mut self.instance.material.clip_edges;
        if *edges != QuadMaterial::UNCLIPPED {
            edges[0] += x;
            edges[1] += y;
            edges[2] += x;
            edges[3] += y;
        }
    }

    /// World-space top-left corner and full right/down edge vectors after the entity transform.
    pub fn world_sprite(origin: [f32; 3], [axis_x, axis_y]: [[f32; 3]; 2], uv_rect: [f32; 4], color: [f32; 4], texture: u16, filter: QuadFilter) -> Self {
        Self { instance: QuadInstance { _padding: 0,
            origin, axis_x, axis_y,
            material: QuadMaterial {
                color, uv_rect, clip_edges: QuadMaterial::UNCLIPPED, uv_clamp: QuadMaterial::FULL_UV,
                kind_texture_filter: [QuadMaterial::SPRITE, u32::from(texture), filter as u32], ..QuadMaterial::zeroed()
            },
        }, source: None }
    }

    pub fn world_solid(origin: [f32; 3], [axis_x, axis_y]: [[f32; 3]; 2], color: [f32; 4]) -> Self {
        Self { instance: QuadInstance { _padding: 0, origin, axis_x, axis_y, material: QuadMaterial { color, clip_edges: QuadMaterial::UNCLIPPED, ..QuadMaterial::zeroed() } }, source: None }
    }

    pub fn world_missing_sprite(origin: [f32; 3], [axis_x, axis_y]: [[f32; 3]; 2]) -> Self {
        Self { instance: QuadInstance { _padding: 0,
            origin, axis_x, axis_y,
            material: QuadMaterial { color: [1.0; 4], clip_edges: QuadMaterial::UNCLIPPED, kind_texture_filter: [QuadMaterial::MISSING_SPRITE, 0, 0], ..QuadMaterial::zeroed() },
        }, source: None }
    }
}
