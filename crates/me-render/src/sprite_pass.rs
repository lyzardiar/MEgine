//! Extract ECS sprites and build painter-ordered world-space quads.

use me_asset::SpriteFilterMode;
use me_base::{AssetGuid, Mat4, SpriteDrawMode, Vec3};
use me_base::sprite_geometry::{SpriteGeometry, SpriteGeometryDiagnostics, SpriteGeometryIssue, warn_sprite_geometry};
use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, Query, SceneHierarchy, WorldTransform};
use me_gpu::{OrderedQuad, QuadFilter};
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
    pub model: Mat4,
    pub color: [f32; 4],
    pub flip_x: bool,
    pub flip_y: bool,
}

fn sorting_layer_rank(layer: &str) -> i32 {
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
                tracing::warn!(sorting_layer = unknown, "unknown sprite sorting layer; using Default");
            }
            0
        }
    }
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
            draw_mode: sprite.draw_mode, size: sprite.size, missing_texture: false,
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

#[derive(Clone, Copy, Debug)]
pub struct SpritePixelAlignment {
    pub ppu_matches: bool,
    pub nearest: bool,
    pub world_axes_aligned: bool,
}

impl SpritePixelAlignment {
    pub fn can_snap(self) -> bool { self.ppu_matches && self.nearest && self.world_axes_aligned }
}

impl SpriteTexture {
    pub fn pixel_alignment(self, model: Mat4, assets_ppu: u32) -> SpritePixelAlignment {
        self.pixel_alignment_for_axes(model.transform_vector3(Vec3::X), model.transform_vector3(Vec3::NEG_Y), assets_ppu)
    }

    fn pixel_alignment_for_axes(self, x_axis: Vec3, down_axis: Vec3, assets_ppu: u32) -> SpritePixelAlignment {
        SpritePixelAlignment {
            ppu_matches: self.pixels_per_unit == assets_ppu as f32,
            nearest: self.filter == QuadFilter::Nearest,
            world_axes_aligned: x_axis.distance(Vec3::X) <= 1e-5 && down_axis.distance(Vec3::NEG_Y) <= 1e-5,
        }
    }

    pub fn world_geometry_diagnostics(self, mode: SpriteDrawMode, size: Option<[f32; 2]>) -> SpriteGeometryDiagnostics {
        let natural = self.size().map(|px| px as f32 / self.pixels_per_unit.max(1.0));
        let (target, _) = sprite_size(mode, size, natural);
        SpriteGeometry::diagnostics(mode, target, self.size(), self.border, [1.0 / self.pixels_per_unit.max(1.0); 2])
    }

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

pub(crate) fn build_sprite_quads(sprites: &[ExtractedSprite], textures: &HashMap<(AssetGuid, u32), SpriteTexture>, quads: &mut Vec<OrderedQuad>, pixel_grid: Option<PixelGrid2D>) {
    quads.clear();
    for sprite in sprites {
        let texture = sprite.sprite_guid.filter(|_| !sprite.missing_texture).and_then(|guid| textures.get(&(guid, sprite.sprite_slice_id))).copied();
        let start = quads.len();
        append_sprite_quads(sprite, texture, quads, pixel_grid);
        if tracing::enabled!(tracing::Level::TRACE) && quads.len() > start {
            tracing::trace!(entity = ?sprite.entity, sort_key = ?sprite.sort_key, guid = ?sprite.sprite_guid, slice_id = sprite.sprite_slice_id,
                slot = texture.map_or(0, |texture| texture.texture), draw_mode = ?sprite.draw_mode, quad_count = quads.len() - start, "Submit world sprite");
        }
    }
}

fn sprite_size(mode: SpriteDrawMode, size: Option<[f32; 2]>, natural: [f32; 2]) -> ([f32; 2], bool) {
    match size {
        Some(size) if mode != SpriteDrawMode::Simple => {
            if size.into_iter().all(|v| v.is_finite() && v >= 0.0) { (size, false) } else { (natural, true) }
        }
        _ => (natural, false),
    }
}

fn append_sprite_quads(sprite: &ExtractedSprite, texture: Option<SpriteTexture>, quads: &mut Vec<OrderedQuad>, pixel_grid: Option<PixelGrid2D>) {
    let warn = |issue| warn_sprite_geometry(sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id, issue);
    let natural = texture.map_or([1.0; 2], |tex| tex.size().map(|px| px as f32 / tex.pixels_per_unit.max(1.0)));
    let mode = sprite.draw_mode;
    let ([w, h], invalid_size) = sprite_size(mode, sprite.size, natural);
    if invalid_size { warn(SpriteGeometryIssue::InvalidSize); }
    if w == 0.0 || h == 0.0 { return; }
    let [px, py] = texture.map_or([0.5; 2], |tex| tex.pivot.map(|p| p.clamp(0.0, 1.0)));
    let mut origin = sprite.model.transform_point3(Vec3::new(-px * w, (1.0 - py) * h, 0.0));
    let x_axis = sprite.model.transform_vector3(Vec3::X);
    let down_axis = sprite.model.transform_vector3(Vec3::NEG_Y);
    if let (Some(grid), Some(tex)) = (pixel_grid, texture)
        && tex.pixel_alignment_for_axes(x_axis, down_axis, grid.ppu).can_snap()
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
