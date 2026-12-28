//! Extract ECS sprites and build painter-ordered world-space quads.

#[cfg(all(feature = "anim", feature = "assets"))]
use crate::sprite_skin::{ExtractedSpriteSkin2D, SharedSpriteDraw2D, SpriteRigAssets2D, SpriteSkin2D, SpriteSkinPose2D};
use crate::frame_2d::sprite_normals;
use crate::lighting_frame_2d::{LitQuadRange, quad_visible};
#[cfg(feature = "assets")]
use crate::{LightMode2D, QuadChannel2D, QuadVisualOverrides2D, sorting_layer_rank};
#[cfg(not(feature = "assets"))]
use crate::{LightMode2D, sorting_layer_rank};
#[cfg(feature = "assets")]
use me_asset::SpriteFilterMode;
#[cfg(not(feature = "assets"))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SpriteFilterMode { #[default] Linear, Nearest }
use me_base::{AssetGuid, Mat4, SpriteDrawMode, SpriteTileMode, Vec2, Vec3};
use me_base::sprite_geometry::{DEFAULT_ADAPTIVE_THRESHOLD, SpriteCenterMode, SpriteGeometry, SpriteGeometryIssue, effective_adaptive_threshold, warn_sprite_geometry};
use me_ecs::{Component, Entity, HierarchyOrder, LocalTransform, Query, Resource, SceneHierarchy, WorldTransform};
use me_ecs::transform::RuntimeDisplayTransforms;
use me_gpu::{OrderedQuad, OrderedQuadSource, QuadFilter};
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
    #[serde(default = "default_normal_scale", skip_serializing_if = "is_default_normal_scale")]
    pub normal_scale: f32,
    #[serde(default, skip_serializing_if = "crate::SpriteMaskInteraction::is_none")]
    pub mask_interaction: crate::SpriteMaskInteraction,
    #[serde(default, skip_serializing_if = "is_continuous")]
    pub tile_mode: SpriteTileMode,
    #[serde(default = "default_adaptive_threshold", deserialize_with = "deserialize_adaptive_threshold", serialize_with = "serialize_adaptive_threshold", skip_serializing_if = "is_default_adaptive_threshold")]
    pub adaptive_threshold: f32,
}

fn default_normal_scale() -> f32 { 1.0 }
fn is_default_normal_scale(value: &f32) -> bool { *value == default_normal_scale() }
fn is_continuous(mode: &SpriteTileMode) -> bool { *mode == SpriteTileMode::Continuous }
fn default_adaptive_threshold() -> f32 { DEFAULT_ADAPTIVE_THRESHOLD }
fn is_default_adaptive_threshold(value: &f32) -> bool { effective_adaptive_threshold(*value) == DEFAULT_ADAPTIVE_THRESHOLD }

fn serialize_adaptive_threshold<S: serde::Serializer>(value: &f32, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f32(effective_adaptive_threshold(*value))
}

fn deserialize_adaptive_threshold<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    serde::Deserialize::deserialize(deserializer).map(effective_adaptive_threshold)
}

impl Default for SpriteRenderer {
    fn default() -> Self {
        Self { enabled: true, sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, draw_mode: SpriteDrawMode::Simple, size: None, color: [1.0; 4],
            flip_x: false, flip_y: false, sorting_layer: "Default".into(), order_in_layer: 0, light_mode: LightMode2D::Lit, normal_scale: default_normal_scale(),
            mask_interaction: Default::default(), tile_mode: SpriteTileMode::Continuous, adaptive_threshold: DEFAULT_ADAPTIVE_THRESHOLD }
    }
}

impl SpriteRenderer {
    pub fn effective_adaptive_threshold(&self) -> f32 { effective_adaptive_threshold(self.adaptive_threshold) }

    /// Effective strength and issue for runtime diagnostics. The authored value is preserved.
    #[cfg(feature = "assets")]
    pub fn effective_normal_scale(&self) -> (f32, Option<me_asset::SpriteNormalScaleIssue>) {
        me_asset::effective_sprite_normal_scale(self.normal_scale)
    }
    #[cfg(not(feature = "assets"))]
    pub fn effective_normal_scale(&self) -> (f32, Option<()>) {
        (if self.normal_scale.is_finite() { self.normal_scale.max(0.0) } else { 1.0 }, None)
    }
}

/// Transient authoring input. Extraction applies it to the matching Sprite without writing its ECS component.
#[derive(Resource, Clone, Debug)]
pub struct SpriteAdaptivePreview(pub Entity, pub f32, pub std::sync::Weak<()>);

impl SpriteAdaptivePreview {
    pub fn for_entity(&self, entity: Entity) -> Option<f32> {
        (self.0 == entity && self.2.strong_count() != 0).then_some(self.1)
    }
}

/// Back-to-front key shared by world Sprite, Tilemap and effect emitters.
pub type World2dSortKey = (i32, i32, i32, u32);
pub type SpriteSortKey = World2dSortKey;

/// Type order when an entity supplies more than one world drawing item at the same key.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum World2dDrawKind { Tilemap, Sprite, SpriteShape, Particle, Trail, LineRenderer2D }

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

    pub fn entity_bits(self) -> u64 { self.entity_bits }
    pub fn kind(self) -> World2dDrawKind { self.kind }
}

#[derive(Clone, Debug)]
pub struct ExtractedSprite {
    pub entity: Entity,
    pub sort_key: SpriteSortKey,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
    pub draw_mode: SpriteDrawMode,
    pub tile_mode: SpriteTileMode,
    pub adaptive_threshold: f32,
    pub size: Option<[f32; 2]>,
    /// The host tried to resolve the source and could not use it, even if an old GPU slot is still cached.
    pub missing_texture: bool,
    pub light_mode: LightMode2D,
    pub normal_scale: f32,
    pub model: Mat4,
    pub color: [f32; 4],
    pub flip_x: bool,
    pub flip_y: bool,
    #[cfg(all(feature = "anim", feature = "assets"))]
    pub skin: Option<ExtractedSpriteSkin2D>,
}

/// Ranks the authored layer and rounds world Z to 1/10,000 units.
pub fn world_sort_key(layer: &str, order_in_layer: i32, z: f32, entity: Entity, order: Option<&HierarchyOrder>) -> World2dSortKey {
    (sorting_layer_rank(layer), order_in_layer, (z * 10_000.0).round() as i32, order.map_or(entity.index_u32(), |index| index.0))
}

#[cfg(all(feature = "anim", feature = "assets"))]
pub(crate) type SpriteQuery<'w, 's> = Query<'w, 's, (Entity, &'static SpriteRenderer, &'static WorldTransform, Option<&'static HierarchyOrder>, Option<&'static SpriteSkin2D>, Option<&'static SpriteSkinPose2D>, Option<&'static SharedSpriteDraw2D>, Option<&'static crate::sprite_ik::SpriteIkReadout2D>)>;
#[cfg(not(all(feature = "anim", feature = "assets")))]
pub(crate) type SpriteQuery<'w, 's> = Query<'w, 's, (Entity, &'static SpriteRenderer, &'static WorldTransform, Option<&'static HierarchyOrder>)>;

#[cfg(all(feature = "anim", feature = "assets"))]
pub(crate) fn extract_sprites(out: &mut Vec<ExtractedSprite>, receivers: &mut HashMap<Entity, crate::SpriteMaskInteraction>, sprites: &SpriteQuery,
    hierarchy: &SceneHierarchy, display: Option<&RuntimeDisplayTransforms>, visuals: Option<&QuadVisualOverrides2D>, rigs: Option<&SpriteRigAssets2D>,
    adaptive_preview: Option<&SpriteAdaptivePreview>,
) {
    out.clear();
    receivers.clear();
    for (entity, sprite, transform, order, skin, pose, shared, ik) in sprites {
        if !sprite.enabled || !hierarchy.is_active(entity) { continue; }
        let model = crate::display_transform(display, entity, transform).to_mat4();
        if !model.is_finite() { continue; }
        let sort_key = world_sort_key(&sprite.sorting_layer, sprite.order_in_layer, model.w_axis.z, entity, order);
        let member = skin.is_some_and(|skin| skin.shared_member.is_some());
        let missing = if member { None } else { visuals.and_then(|visuals| visuals.missing_frame(entity, QuadChannel2D::Sprite)) };
        let shared = shared.filter(|_| member && skin.is_some_and(|skin| skin.enabled) && sprite.draw_mode == SpriteDrawMode::Simple);
        let (sprite_guid, sprite_path, sprite_slice_id) = if let Some(shared) = shared {
            let mesh = &shared.0.rig.asset().mesh;
            (Some(mesh.source_sprite_guid), mesh.source_sprite_path.clone(), mesh.source_sprite_slice_id)
        } else { missing.map_or_else(
            || (sprite.sprite_guid, sprite.sprite_path.clone(), sprite.sprite_slice_id),
            |frame| (frame.guid, frame.path.clone(), frame.slice_id),
        ) };
        let color = visuals.map_or(sprite.color, |visuals| visuals.tint(entity, QuadChannel2D::Sprite, sprite.color));
        let skin = shared.map(|draw| draw.0.clone()).or_else(|| skin.filter(|binding| binding.enabled && !member).and_then(|binding| rigs?.resolve(binding).ok())
            .map(|rig| ExtractedSpriteSkin2D { rig: rig.clone(), pose: ik.and_then(|ik| ik.pose()).or(pose).cloned().unwrap_or_default(), shared: None }));
        if !sprite.mask_interaction.is_none() { receivers.insert(entity, sprite.mask_interaction); }
        let adaptive_threshold = adaptive_preview.and_then(|preview| preview.for_entity(entity)).unwrap_or(sprite.adaptive_threshold);
        out.push(ExtractedSprite { entity, sort_key, sprite_guid, sprite_path, sprite_slice_id,
            draw_mode: sprite.draw_mode, tile_mode: sprite.tile_mode, adaptive_threshold, size: sprite.size, missing_texture: shared.is_none() && missing.is_some(), light_mode: sprite.light_mode, normal_scale: sprite.effective_normal_scale().0,
            model, color, flip_x: sprite.flip_x, flip_y: sprite.flip_y, skin });
    }
    me_base::sort::sort_unstable_by_key(out, |sprite| World2dOrder::new(sprite.sort_key, sprite.entity, World2dDrawKind::Sprite));
}

#[cfg(not(all(feature = "anim", feature = "assets")))]
pub(crate) fn extract_sprites(out: &mut Vec<ExtractedSprite>, receivers: &mut HashMap<Entity, crate::SpriteMaskInteraction>, sprites: &SpriteQuery,
    hierarchy: &SceneHierarchy, display: Option<&RuntimeDisplayTransforms>, adaptive_preview: Option<&SpriteAdaptivePreview>,
) {
    out.clear();
    receivers.clear();
    for (entity, sprite, transform, order) in sprites {
        if !sprite.enabled || !hierarchy.is_active(entity) { continue; }
        let model = crate::display_transform(display, entity, transform).to_mat4();
        if !model.is_finite() { continue; }
        let sort_key = world_sort_key(&sprite.sorting_layer, sprite.order_in_layer, model.w_axis.z, entity, order);
        if !sprite.mask_interaction.is_none() { receivers.insert(entity, sprite.mask_interaction); }
        let adaptive_threshold = adaptive_preview.and_then(|preview| preview.for_entity(entity)).unwrap_or(sprite.adaptive_threshold);
        out.push(ExtractedSprite { entity, sort_key, sprite_guid: sprite.sprite_guid, sprite_path: sprite.sprite_path.clone(), sprite_slice_id: sprite.sprite_slice_id,
            draw_mode: sprite.draw_mode, tile_mode: sprite.tile_mode, adaptive_threshold, size: sprite.size, missing_texture: false, light_mode: sprite.light_mode, normal_scale: sprite.effective_normal_scale().0,
            model, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y });
    }
    me_base::sort::sort_unstable_by_key(out, |sprite| World2dOrder::new(sprite.sort_key, sprite.entity, World2dDrawKind::Sprite));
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpriteGeometryReadout {
    pub size: [f32; 2],
    pub invalid_size: bool,
    pub invalid_border: bool,
    pub tile_limit: bool,
    pub center_modes: [SpriteCenterMode; 2],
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

    /// Effective local XY bounds, using the same pivot and draw-mode size as world drawing.
    pub fn local_bounds(self, mode: SpriteDrawMode, size: Option<[f32; 2]>) -> [Vec2; 2] {
        let (natural, pivot) = self.geometry_settings();
        sprite_local_bounds(sprite_size(natural, mode, size), pivot)
    }

    pub fn geometry_readout(self, sprite: &SpriteRenderer, threshold_override: Option<f32>) -> SpriteGeometryReadout {
        let mode = effective_draw_mode(sprite.draw_mode);
        let size = sprite_size(self.geometry_settings().0, mode, sprite.size);
        let threshold = (sprite.tile_mode == SpriteTileMode::Adaptive).then_some(threshold_override.unwrap_or(sprite.adaptive_threshold));
        let geometry = SpriteGeometry::inspect_world(mode, size, self.size(), self.border, self.pixels_per_unit, threshold);
        SpriteGeometryReadout { size, invalid_size: invalid_sprite_size(mode, sprite.size), invalid_border: geometry.invalid_border,
            tile_limit: geometry.tile_limit, center_modes: geometry.center_modes }
    }

    fn build_geometry(self, mode: SpriteDrawMode, size: [f32; 2], tile_mode: SpriteTileMode, threshold: f32, flip: [bool; 2]) -> SpriteGeometry {
        if mode == SpriteDrawMode::Tiled && tile_mode == SpriteTileMode::Adaptive {
            SpriteGeometry::build_adaptive(size, self.size(), self.border, self.pixels_per_unit, flip, threshold)
        } else {
            SpriteGeometry::build(mode, size, self.size(), self.border, [1.0 / self.pixels_per_unit.max(1.0); 2], flip)
        }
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

pub(crate) fn texel_center_bounds([x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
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

pub(crate) fn append_extracted_sprites(sprites: &[ExtractedSprite], textures: &HashMap<(AssetGuid, u32), SpriteTexture>, quads: &mut Vec<OrderedQuad>, pixel_grid: Option<PixelGrid2D>, capture_sources: bool, mut lighting: Option<SpriteQuadLighting<'_>>) {
    for sprite in sprites {
        let texture = sprite.texture(textures);
        let receives_light = sprite.light_mode.is_lit() && !sprite.is_missing(texture) && sprite.color[3] > 0.0;
        let normal = lighting.as_ref().filter(|_| receives_light && sprite.normal_scale > 0.0)
            .and_then(|lighting| sprite.texture(lighting.normals)).filter(|normal| texture.is_some_and(|albedo| albedo.size() == normal.size()));
        let start = quads.len();
        let bounds = append_sprite_quads(sprite, texture, quads, pixel_grid, normal, capture_sources);
        if receives_light && quads.len() > start && let Some(lighting) = &mut lighting
            && bounds.is_some_and(|(origin, axes)| quad_visible(lighting.view_proj, origin, axes))
        {
            lighting.ranges.push(LitQuadRange { rank: lighting.sorting_groups.map_or(sprite.sort_key.0, |groups| groups.root_layer_rank(World2dOrder::new(sprite.sort_key, sprite.entity, World2dDrawKind::Sprite))), quads: start..quads.len() });
        }
        if capture_sources {
            let source = sprite.debug_source();
            for quad in &mut quads[start..] { *quad = quad.with_debug_source(source); }
        }
        if tracing::enabled!(tracing::Level::TRACE) && quads.len() > start {
            tracing::trace!(entity = ?sprite.entity, sort_key = ?sprite.sort_key, guid = ?sprite.sprite_guid, slice_id = sprite.sprite_slice_id,
                slot = texture.map_or(0, |texture| texture.texture), draw_mode = ?sprite.draw_mode, quad_count = quads.len() - start, "Submit world sprite");
        }
    }
}

pub(crate) struct SpriteQuadLighting<'a> {
    pub(crate) sorting_groups: Option<&'a crate::SortingGroups2D>,
    pub(crate) view_proj: Mat4,
    pub(crate) ranges: &'a mut Vec<LitQuadRange>,
    pub(crate) normals: &'a HashMap<(AssetGuid, u32), SpriteTexture>,
}

impl ExtractedSprite {
    pub(crate) fn debug_source(&self) -> OrderedQuadSource {
        OrderedQuadSource { entity_bits: self.entity.to_bits(), sprite_guid: self.sprite_guid,
            sprite_slice_id: self.sprite_slice_id, sprite_sort_key: Some(self.sort_key) }
    }

    pub(crate) fn texture(&self, textures: &HashMap<(AssetGuid, u32), SpriteTexture>) -> Option<SpriteTexture> {
        let guid = self.sprite_guid.filter(|_| !self.missing_texture)?;
        textures.get(&(guid, self.sprite_slice_id)).copied()
    }

    fn is_missing(&self, texture: Option<SpriteTexture>) -> bool {
        texture.is_none() && (self.missing_texture || self.sprite_guid.is_some() || !self.sprite_path.is_empty() || self.sprite_slice_id != 0)
    }

    pub(crate) fn shadow_geometry(&self, textures: &HashMap<(AssetGuid, u32), SpriteTexture>, grid: Option<PixelGrid2D>) -> Option<([Vec2; 2], Mat4)> {
        let texture = self.texture(textures)?;
        let bounds = texture.local_bounds(self.draw_mode, self.size);
        let [min, max] = bounds;
        if !min.is_finite() || !max.is_finite() || !max.cmpgt(min).all() { return None; }
        let origin = self.model.transform_point3(Vec3::new(min.x, max.y, 0.0));
        let (snapped, _, _) = sprite_axes(self.model, origin, Some(texture), grid);
        let mut model = self.model;
        model.w_axis += (snapped - origin).extend(0.0);
        Some((bounds, model))
    }
}

fn sprite_local_bounds([w, h]: [f32; 2], [px, py]: [f32; 2]) -> [Vec2; 2] {
    [Vec2::new(-px * w, -py * h), Vec2::new((1.0 - px) * w, (1.0 - py) * h)]
}

fn sprite_size(natural: [f32; 2], mode: SpriteDrawMode, size: Option<[f32; 2]>) -> [f32; 2] {
    size.filter(|size| matches!(mode, SpriteDrawMode::Sliced | SpriteDrawMode::Tiled) && size.iter().all(|v| v.is_finite() && *v >= 0.0)).unwrap_or(natural)
}

fn effective_draw_mode(mode: SpriteDrawMode) -> SpriteDrawMode {
    if mode == SpriteDrawMode::Filled { SpriteDrawMode::Simple } else { mode }
}

fn invalid_sprite_size(mode: SpriteDrawMode, size: Option<[f32; 2]>) -> bool {
    mode != SpriteDrawMode::Simple && size.is_some_and(|size| size.into_iter().any(|v| !v.is_finite() || v < 0.0))
}

/// Reports the first property that prevents a Sprite from snapping to the active camera grid.
pub fn sprite_pixel_grid_issue([right, up]: [Vec3; 2], pixels_per_unit: f32, nearest: bool, camera_ppu: u32) -> Option<&'static str> {
    if pixels_per_unit != camera_ppu as f32 { return Some("Sprite PPU differs from camera Assets PPU"); }
    if !nearest { return Some("Sprite Filter Mode must be Nearest to snap"); }
    if !(right.distance(Vec3::X) <= 1e-5 && up.distance(Vec3::Y) <= 1e-5) {
        return Some("Sprite world rotation or scale prevents pixel snapping");
    }
    None
}

pub(crate) fn sprite_axes(model: Mat4, mut origin: Vec3, texture: Option<SpriteTexture>, pixel_grid: Option<PixelGrid2D>) -> (Vec3, Vec3, Vec3) {
    let x_axis = model.transform_vector3(Vec3::X);
    let down_axis = model.transform_vector3(Vec3::NEG_Y);
    if let (Some(grid), Some(tex)) = (pixel_grid, texture)
        && sprite_pixel_grid_issue([x_axis, -down_axis], tex.pixels_per_unit, tex.filter == QuadFilter::Nearest, grid.ppu).is_none()
    {
        let ppu = f64::from(grid.ppu);
        let x = f64::from(origin.x) * ppu - grid.left;
        let y = grid.top - f64::from(origin.y) * ppu;
        origin.x = ((grid.left + x.round()) / ppu) as f32;
        origin.y = ((grid.top - y.round()) / ppu) as f32;
    }
    (origin, x_axis, down_axis)
}

fn append_sprite_quads(sprite: &ExtractedSprite, texture: Option<SpriteTexture>, quads: &mut Vec<OrderedQuad>, pixel_grid: Option<PixelGrid2D>, normal: Option<SpriteTexture>, capture_sources: bool) -> Option<(Vec3, [Vec3; 2])> {
    let warn = |issue| warn_sprite_geometry(sprite.sprite_guid, &sprite.sprite_path, sprite.sprite_slice_id, issue);
    let mode = effective_draw_mode(sprite.draw_mode);
    if invalid_sprite_size(mode, sprite.size) {
        warn(SpriteGeometryIssue::InvalidSize);
    }
    let (natural, pivot) = texture.map_or(([1.0; 2], [0.5; 2]), SpriteTexture::geometry_settings);
    let [w, h] = sprite_size(natural, mode, sprite.size);
    if w == 0.0 || h == 0.0 { return None; }
    let [min, max] = sprite_local_bounds([w, h], pivot);
    let origin = sprite.model.transform_point3(Vec3::new(min.x, max.y, 0.0));
    let (origin, x_axis, down_axis) = sprite_axes(sprite.model, origin, texture, pixel_grid);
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
    let flip = [sprite.flip_x, sprite.flip_y];
    let make_quad = |origin, axes, source, sample| {
        let quad = OrderedQuad::world_sprite(origin, axes, texture.uv_for_source(source), sprite.color, texture.texture, texture.filter);
        let quad = texture.isolate_sampling(quad, source, sample);
        normal.map_or(quad, |normal| sprite_normals::apply(quad, normal, sprite.normal_scale, flip, source, sample))
    };
    if mode == SpriteDrawMode::Simple {
        let sample = texture.source_rect();
        let mut source = sample;
        if sprite.flip_x { source.swap(0, 2); }
        if sprite.flip_y { source.swap(1, 3); }
        quads.push(make_quad(origin.to_array(), edge_vectors(w, h), source, sample));
        return bounds;
    }
    let geometry = texture.build_geometry(mode, [w, h], sprite.tile_mode, sprite.adaptive_threshold, flip);
    if geometry.invalid_border { warn(SpriteGeometryIssue::InvalidBorder); }
    if geometry.tile_limit { warn(SpriteGeometryIssue::TileLimit); }
    for region in geometry.quads {
        let [x0, y0, x1, y1] = region.target;
        let top_left = origin + x_axis * x0 + down_axis * y0;
        if capture_sources {
            tracing::trace!(target: "me_render::sprite_geometry", entity = ?sprite.entity, target_rect = ?region.target, source_rect = ?region.source,
                uv = ?texture.uv_for_source(region.source), uv_clamp = ?texture.uv_clamp(region.sample), "Capture world sprite region");
        }
        quads.push(make_quad(top_left.to_array(), edge_vectors(x1 - x0, y1 - y0), region.source, region.sample));
    }
    bounds
}
