//! Extract ECS sprites and build painter-ordered world-space quads.

use crate::lighting_2d::{LightMode2D, sorting_layer_rank};
use crate::lighting_frame_2d::{LitQuadRange, quad_visible};
use me_asset::SpriteFilterMode;
use me_base::{AssetGuid, Mat4, SpriteDrawMode, Vec2, Vec3};
use me_base::sprite_geometry::{SpriteGeometry, SpriteGeometryIssue, warn_sprite_geometry};
use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, Query, SceneHierarchy, WorldTransform};
use me_gpu::{OrderedQuad, QuadFilter};
use std::collections::HashMap;

#[derive(Component, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct SpriteRenderer {
    pub enabled: bool,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
    pub draw_mode: SpriteDrawMode,
    /// Optional Sliced or Tiled dimensions in local world units.
    pub size: Option<[f32; 2]>,
    pub color: [f32; 4],
    pub flip_x: bool,
    pub flip_y: bool,
    pub sorting_layer: String,
    pub order_in_layer: i32,
    #[serde(default, skip_serializing_if = "LightMode2D::is_lit")]
    pub light_mode: LightMode2D,
}

impl Default for SpriteRenderer {
    fn default() -> Self {
        Self { enabled: true, sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, draw_mode: SpriteDrawMode::Simple, size: None, color: [1.0; 4],
            flip_x: false, flip_y: false, sorting_layer: "Default".into(), order_in_layer: 0, light_mode: LightMode2D::Lit }
    }
}

pub type SpriteSortKey = (i32, i32, i32, u32);

#[derive(Clone, Debug)]
pub struct ExtractedSprite {
    pub entity: Entity,
    pub sort_key: SpriteSortKey,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
    pub draw_mode: SpriteDrawMode,
    pub size: Option<[f32; 2]>,
    /// The host tried to resolve the source and could not use it, even if an old GPU slot is still cached.
    pub missing_texture: bool,
    pub light_mode: LightMode2D,
    pub model: Mat4,
    pub color: [f32; 4],
    pub flip_x: bool,
    pub flip_y: bool,
}

pub(crate) type SpriteQuery<'w, 's> = Query<'w, 's, (Entity, &'static SpriteRenderer, &'static WorldTransform, Option<&'static HierarchyOrder>)>;

pub(crate) fn extract_sprites(out: &mut Vec<ExtractedSprite>, sprites: &SpriteQuery, hierarchy: &SceneHierarchy) {
    out.clear();
    for (entity, sprite, transform, order) in sprites {
        if !sprite.enabled || !hierarchy.is_active(entity) { continue; }
        let model = transform.to_mat4();
        if !model.is_finite() { continue; }
        let sort_key = (sorting_layer_rank(&sprite.sorting_layer), sprite.order_in_layer,
            (model.w_axis.z * 10_000.0).round() as i32, order.map_or(entity.index_u32(), |index| index.0));
        out.push(ExtractedSprite { entity, sort_key, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path.clone(), sprite_slice_id: sprite.sprite_slice_id,
            draw_mode: sprite.draw_mode, size: sprite.size, missing_texture: false, light_mode: sprite.light_mode,
            model, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y });
    }
    out.sort_by_key(|sprite| sprite.sort_key);
}

/// Sampled Sprite region and authoring settings. A texture can be a source image or an atlas page.
#[derive(Clone, Copy, Debug)]
pub struct SpriteTexture {
    pub texture: u16,
    pub texture_size: [u32; 2],
    pub rect_px: [u32; 4],
    pub pixels_per_unit: f32,
    pub pivot: [f32; 2],
    pub border: [f32; 4],
    pub filter: QuadFilter,
}

impl Default for SpriteTexture {
    fn default() -> Self {
        Self { texture: 0, texture_size: [1; 2], rect_px: [0, 0, 1, 1], pixels_per_unit: 100.0, pivot: [0.5; 2], border: [0.0; 4], filter: QuadFilter::Linear }
    }
}

impl SpriteTexture {
    pub fn size(self) -> [u32; 2] {
        [self.rect_px[2], self.rect_px[3]]
    }

    /// Pivoted local XY bounds shared by sprite drawing and shadow authoring.
    pub fn local_bounds(self, mode: SpriteDrawMode, size: Option<[f32; 2]>) -> [Vec2; 2] {
        let (natural, pivot) = self.geometry_settings();
        sprite_local_bounds(sprite_size(natural, mode, size), pivot)
    }

    fn geometry_settings(self) -> ([f32; 2], [f32; 2]) {
        (self.size().map(|px| px as f32 / self.pixels_per_unit.max(1.0)), self.pivot.map(|p| p.clamp(0.0, 1.0)))
    }

    pub fn source_rect(self) -> [f32; 4] {
        [0.0, 0.0, self.rect_px[2] as f32, self.rect_px[3] as f32]
    }

    pub fn uv_rect(self) -> [f32; 4] {
        self.uv_for_source(self.source_rect())
    }

    /// Translate source-relative pixel edges into normalized page or source-image coordinates.
    pub fn uv_for_source(self, [x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
        let [x, y, _, _] = self.rect_px.map(|v| v as f32);
        let [w, h] = self.texture_size.map(|v| v.max(1) as f32);
        [(x + x0) / w, (y + y0) / h, (x + x1) / w, (y + y1) / h]
    }

    /// `source` is the full region to isolate. Partial tiles interpolate cropped UVs separately.
    pub fn uv_clamp(self, bounds: [f32; 4]) -> [f32; 4] {
        self.uv_for_source(texel_center_bounds(bounds))
    }

    pub fn isolate_sampling(self, quad: OrderedQuad, source: [f32; 4], sample: [f32; 4]) -> OrderedQuad {
        if self.filter == QuadFilter::Nearest {
            quad.with_nearest_texels(source, texel_center_bounds(sample), [self.rect_px[0], self.rect_px[1]])
        } else {
            quad.with_uv_clamp(self.uv_clamp(sample))
        }
    }
}

fn texel_center_bounds([x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
    let dx = ((x1 - x0) * 0.5).min(0.5);
    let dy = ((y1 - y0) * 0.5).min(0.5);
    [x0 + dx, y0 + dy, x1 - dx, y1 - dy]
}

pub fn sprite_filter(mode: SpriteFilterMode) -> QuadFilter {
    match mode {
        SpriteFilterMode::Linear => QuadFilter::Linear,
        SpriteFilterMode::Nearest => QuadFilter::Nearest,
    }
}

/// World pixel coordinates of the reference RT's top-left point, plus grid density.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PixelGrid2D {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) ppu: u32,
}

pub(crate) fn build_sprite_quads(sprites: &[ExtractedSprite], textures: &HashMap<(AssetGuid, u32), SpriteTexture>, quads: &mut Vec<OrderedQuad>, pixel_grid: Option<PixelGrid2D>, mut lighting: Option<(Mat4, &mut Vec<LitQuadRange>)>) {
    quads.clear();
    for sprite in sprites {
        let texture = sprite.texture(textures);
        let start = quads.len();
        let bounds = append_sprite_quads(sprite, texture, quads, pixel_grid);
        if let Some((view_proj, ranges)) = lighting.as_mut()
            && sprite.light_mode.is_lit() && sprite.color[3] > 0.0 && !sprite.is_missing(texture)
            && let Some((origin, axes)) = bounds && start < quads.len() && quad_visible(*view_proj, origin, axes)
        {
            ranges.push(LitQuadRange { rank: sprite.sort_key.0, quads: start..quads.len() });
        }
        if tracing::enabled!(tracing::Level::TRACE) && quads.len() > start {
            tracing::trace!(entity = ?sprite.entity, sort_key = ?sprite.sort_key, guid = ?sprite.sprite_guid, slice_id = sprite.sprite_slice_id,
                slot = texture.map_or(0, |texture| texture.texture), draw_mode = ?sprite.draw_mode, quad_count = quads.len() - start, "Submit world sprite");
        }
    }
}

impl ExtractedSprite {
    pub(crate) fn texture(&self, textures: &HashMap<(AssetGuid, u32), SpriteTexture>) -> Option<SpriteTexture> {
        self.sprite_guid.filter(|_| !self.missing_texture).and_then(|guid| textures.get(&(guid, self.sprite_slice_id))).copied()
    }

    fn is_missing(&self, texture: Option<SpriteTexture>) -> bool {
        texture.is_none() && (self.sprite_guid.is_some() || !self.sprite_path.is_empty() || self.sprite_slice_id != 0)
    }

    pub(crate) fn shadow_bounds(&self, textures: &HashMap<(AssetGuid, u32), SpriteTexture>) -> Option<[Vec2; 2]> {
        let texture = self.texture(textures)?;
        let bounds = texture.local_bounds(self.draw_mode, self.size);
        (bounds[0].is_finite() && bounds[1].is_finite() && bounds[1].cmpgt(bounds[0]).all()).then_some(bounds)
    }
}

fn sprite_local_bounds([w, h]: [f32; 2], [px, py]: [f32; 2]) -> [Vec2; 2] {
    [Vec2::new(-px * w, -py * h), Vec2::new((1.0 - px) * w, (1.0 - py) * h)]
}

fn sprite_size(natural: [f32; 2], mode: SpriteDrawMode, size: Option<[f32; 2]>) -> [f32; 2] {
    size.filter(|size| mode != SpriteDrawMode::Simple && size.iter().all(|v| v.is_finite() && *v >= 0.0)).unwrap_or(natural)
}

fn append_sprite_quads(sprite: &ExtractedSprite, texture: Option<SpriteTexture>, quads: &mut Vec<OrderedQuad>, pixel_grid: Option<PixelGrid2D>) -> Option<(Vec3, [Vec3; 2])> {
    let warn = |issue| warn_sprite_geometry(sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id, issue);
    let mode = sprite.draw_mode;
    if mode != SpriteDrawMode::Simple && sprite.size.is_some_and(|size| size.into_iter().any(|v| !v.is_finite() || v < 0.0)) {
        warn(SpriteGeometryIssue::InvalidSize);
    }
    let (natural, pivot) = texture.map_or(([1.0; 2], [0.5; 2]), SpriteTexture::geometry_settings);
    let [w, h] = sprite_size(natural, mode, sprite.size);
    if w == 0.0 || h == 0.0 { return None; }
    let [min, max] = sprite_local_bounds([w, h], pivot);
    let mut origin = sprite.model.transform_point3(Vec3::new(min.x, max.y, 0.0));
    let x_axis = sprite.model.transform_vector3(Vec3::X);
    let down_axis = sprite.model.transform_vector3(Vec3::NEG_Y);
    if let (Some(grid), Some(tex)) = (pixel_grid, texture)
        && tex.pixels_per_unit == grid.ppu as f32 && tex.filter == QuadFilter::Nearest
        && x_axis.distance(Vec3::X) <= 1e-5 && down_axis.distance(Vec3::NEG_Y) <= 1e-5
    {
        let ppu = f64::from(grid.ppu);
        let x = f64::from(origin.x) * ppu - grid.left;
        let y = grid.top - f64::from(origin.y) * ppu;
        origin.x = ((grid.left + x.round()) / ppu) as f32;
        origin.y = ((grid.top - y.round()) / ppu) as f32;
    }
    let bounds = Some((origin, [x_axis * w, down_axis * h]));
    let edge_vectors = |width: f32, height: f32| [(x_axis * width).to_array(), (down_axis * height).to_array()];
    let Some(texture) = texture else {
        let axes = edge_vectors(w, h);
        quads.push(if sprite.is_missing(None) {
            OrderedQuad::world_missing_sprite(origin.to_array(), axes)
        } else {
            OrderedQuad::world_sprite(origin.to_array(), axes, [0.0, 0.0, 1.0, 1.0], sprite.color, 0, QuadFilter::Linear)
        });
        return bounds;
    };
    if mode == SpriteDrawMode::Simple {
        let sample = texture.source_rect();
        let mut source = sample;
        if sprite.flip_x { source.swap(0, 2); }
        if sprite.flip_y { source.swap(1, 3); }
        let quad = OrderedQuad::world_sprite(origin.to_array(), edge_vectors(w, h), texture.uv_for_source(source), sprite.color, texture.texture, texture.filter);
        quads.push(texture.isolate_sampling(quad, source, sample));
        return bounds;
    }
    let geometry = SpriteGeometry::build(mode, [w, h], texture.size(), texture.border, [1.0 / texture.pixels_per_unit.max(1.0); 2], [sprite.flip_x, sprite.flip_y]);
    if geometry.invalid_border { warn(SpriteGeometryIssue::InvalidBorder); }
    if geometry.tile_limit { warn(SpriteGeometryIssue::TileLimit); }
    for region in geometry.quads {
        let [x0, y0, x1, y1] = region.target;
        let top_left = origin + x_axis * x0 + down_axis * y0;
        let uv = texture.uv_for_source(region.source);
        let uv_clamp = texture.uv_clamp(region.sample);
        tracing::trace!(target: "me_render::sprite_geometry", entity = ?sprite.entity, target_rect = ?region.target, source_rect = ?region.source, ?uv, ?uv_clamp, "Submit world sprite region");
        let quad = OrderedQuad::world_sprite(top_left.to_array(), edge_vectors(x1 - x0, y1 - y0), uv, sprite.color, texture.texture, texture.filter);
        quads.push(texture.isolate_sampling(quad, region.source, region.sample));
    }
    bounds
}
