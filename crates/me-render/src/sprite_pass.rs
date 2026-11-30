//! Extract ECS sprites and build painter-ordered world-space quads.

use crate::{QuadChannel2D, QuadVisualOverrides2D};
use me_asset::SpriteFilterMode;
use me_base::{AssetGuid, Mat4, SpriteDrawMode, Vec3};
use me_base::sprite_geometry::{SpriteGeometry, SpriteGeometryIssue, warn_sprite_geometry};
use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, Query, SceneHierarchy, WorldTransform};
use me_gpu::{OrderedQuad, OrderedQuadSource, QuadFilter};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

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
}

impl Default for SpriteRenderer {
    fn default() -> Self {
        Self { enabled: true, sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, draw_mode: SpriteDrawMode::Simple, size: None, color: [1.0; 4],
            flip_x: false, flip_y: false, sorting_layer: "Default".into(), order_in_layer: 0 }
    }
}

/// Back-to-front key shared by world Sprite, Tilemap and effect emitters.
pub type World2dSortKey = (i32, i32, i32, u32);
pub type SpriteSortKey = World2dSortKey;

/// Type order when an entity supplies more than one world drawing item at the same key.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum World2dDrawKind { Tilemap, Sprite, Particle }

/// Stable order of a world drawing item within one scene instance.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct World2dOrder {
    pub key: World2dSortKey,
    entity_bits: u64,
    kind: World2dDrawKind,
}

impl World2dOrder {
    pub fn new(key: World2dSortKey, entity: Entity, kind: World2dDrawKind) -> Self {
        Self { key, entity_bits: entity.to_bits(), kind }
    }
}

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
    pub model: Mat4,
    pub color: [f32; 4],
    pub flip_x: bool,
    pub flip_y: bool,
}

pub fn sorting_layer_rank(layer: &str) -> i32 {
    match layer {
        "Background" => -100,
        "Default" => 0,
        "Gameplay" => 100,
        "Foreground" => 200,
        "Overlay2D" => 300,
        unknown => {
            static WARNED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
            let mut warned = WARNED.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
            if !warned.contains(unknown) {
                warned.insert(unknown.to_owned());
                drop(warned);
                tracing::warn!(sorting_layer = unknown, "unknown world 2D sorting layer; using Default");
            }
            0
        }
    }
}

/// Ranks the authored layer and rounds world Z to 1/10,000 units.
pub fn world_sort_key(layer: &str, order_in_layer: i32, z: f32, entity: Entity, order: Option<&HierarchyOrder>) -> World2dSortKey {
    (sorting_layer_rank(layer), order_in_layer, (z * 10_000.0).round() as i32, order.map_or(entity.index_u32(), |index| index.0))
}

pub(crate) type SpriteQuery<'w, 's> = Query<'w, 's, (Entity, &'static SpriteRenderer, &'static WorldTransform, Option<&'static HierarchyOrder>)>;

pub(crate) fn extract_sprites(out: &mut Vec<ExtractedSprite>, sprites: &SpriteQuery, hierarchy: &SceneHierarchy, visuals: Option<&QuadVisualOverrides2D>) {
    out.clear();
    for (entity, sprite, transform, order) in sprites {
        if !sprite.enabled || !hierarchy.is_active(entity) { continue; }
        let model = transform.to_mat4();
        if !model.is_finite() { continue; }
        let sort_key = world_sort_key(&sprite.sorting_layer, sprite.order_in_layer, model.w_axis.z, entity, order);
        let missing = visuals.and_then(|visuals| visuals.missing_frame(entity, QuadChannel2D::Sprite));
        let (sprite_guid, sprite_path, sprite_slice_id) = missing.map_or_else(
            || (sprite.sprite_guid, sprite.sprite_path.clone(), sprite.sprite_slice_id),
            |frame| (frame.guid, frame.path.clone(), frame.slice_id),
        );
        let color = visuals.map_or(sprite.color, |visuals| visuals.tint(entity, QuadChannel2D::Sprite, sprite.color));
        out.push(ExtractedSprite { entity, sort_key, sprite_guid, sprite_path, sprite_slice_id,
            draw_mode: sprite.draw_mode, size: sprite.size, missing_texture: missing.is_some(),
            model, color, flip_x: sprite.flip_x, flip_y: sprite.flip_y });
    }
    out.sort_unstable_by_key(|sprite| World2dOrder::new(sprite.sort_key, sprite.entity, World2dDrawKind::Sprite));
}

/// Sampled Sprite region and authoring settings. A texture can be a source image or an atlas page.
#[derive(Clone, Copy, Debug, PartialEq)]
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

pub(crate) fn build_sprite_quads(sprites: &[ExtractedSprite], textures: &HashMap<(AssetGuid, u32), SpriteTexture>, quads: &mut Vec<OrderedQuad>, pixel_grid: Option<PixelGrid2D>, capture_sources: bool) {
    quads.clear();
    append_extracted_sprites(sprites, textures, quads, pixel_grid, capture_sources);
}

pub(crate) fn append_extracted_sprites(sprites: &[ExtractedSprite], textures: &HashMap<(AssetGuid, u32), SpriteTexture>, quads: &mut Vec<OrderedQuad>, pixel_grid: Option<PixelGrid2D>, capture_sources: bool) {
    for sprite in sprites {
        let texture = sprite.sprite_guid.filter(|_| !sprite.missing_texture).and_then(|guid| textures.get(&(guid, sprite.sprite_slice_id))).copied();
        let start = quads.len();
        append_sprite_quads(sprite, texture, quads, pixel_grid);
        if capture_sources {
            let source = OrderedQuadSource { entity_bits: sprite.entity.to_bits(), sprite_guid: sprite.sprite_guid,
                sprite_slice_id: sprite.sprite_slice_id, sprite_sort_key: Some(sprite.sort_key) };
            for quad in &mut quads[start..] { *quad = quad.with_debug_source(source); }
        }
        if tracing::enabled!(tracing::Level::TRACE) && quads.len() > start {
            tracing::trace!(entity = ?sprite.entity, sort_key = ?sprite.sort_key, guid = ?sprite.sprite_guid, slice_id = sprite.sprite_slice_id,
                slot = texture.map_or(0, |texture| texture.texture), draw_mode = ?sprite.draw_mode, quad_count = quads.len() - start, "Submit world sprite");
        }
    }
}

fn append_sprite_quads(sprite: &ExtractedSprite, texture: Option<SpriteTexture>, quads: &mut Vec<OrderedQuad>, pixel_grid: Option<PixelGrid2D>) {
    let warn = |issue| warn_sprite_geometry(sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id, issue);
    let natural = texture.map_or([1.0; 2], |tex| tex.size().map(|px| px as f32 / tex.pixels_per_unit.max(1.0)));
    let mode = sprite.draw_mode;
    let [w, h] = match sprite.size {
        Some(size) if mode != SpriteDrawMode::Simple => {
            if size.into_iter().all(|v| v.is_finite() && v >= 0.0) { size } else {
                warn(SpriteGeometryIssue::InvalidSize);
                natural
            }
        }
        _ => natural,
    };
    if w == 0.0 || h == 0.0 { return; }
    let [px, py] = texture.map_or([0.5; 2], |tex| tex.pivot.map(|p| p.clamp(0.0, 1.0)));
    let mut origin = sprite.model.transform_point3(Vec3::new(-px * w, (1.0 - py) * h, 0.0));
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
    let edge_vectors = |width: f32, height: f32| [(x_axis * width).to_array(), (down_axis * height).to_array()];
    let Some(texture) = texture else {
        let axes = edge_vectors(w, h);
        let has_reference = sprite.sprite_guid.is_some() || !sprite.sprite_path.is_empty() || sprite.sprite_slice_id != 0;
        quads.push(if has_reference {
            OrderedQuad::world_missing_sprite(origin.to_array(), axes)
        } else {
            OrderedQuad::world_sprite(origin.to_array(), axes, [0.0, 0.0, 1.0, 1.0], sprite.color, 0, QuadFilter::Linear)
        });
        return;
    };
    if mode == SpriteDrawMode::Simple {
        let sample = texture.source_rect();
        let mut source = sample;
        if sprite.flip_x { source.swap(0, 2); }
        if sprite.flip_y { source.swap(1, 3); }
        let quad = OrderedQuad::world_sprite(origin.to_array(), edge_vectors(w, h), texture.uv_for_source(source), sprite.color, texture.texture, texture.filter);
        quads.push(texture.isolate_sampling(quad, source, sample));
        return;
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
}
