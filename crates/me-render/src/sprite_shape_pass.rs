use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use glam::{DVec2, Mat4};
use me_base::spline_shape_2d::{PreparedSplineShape2D, SplineControlPoint2D, SplineShapeError, SplineShapeParams2D, prepare_spline_shape_2d};
use me_ecs::{Entity, HierarchyOrder, Query, SceneHierarchy, World, WorldTransform};
use me_gpu::{OrderedPrimitive, OrderedQuad, OrderedQuadDraw, OrderedQuadSource};

use crate::extract::display_transform;
use me_ecs::transform::RuntimeDisplayTransforms;
use crate::sprite_assets::{LoadedSprite, SpriteAssets, SpriteAtlasBinding, SpriteReference, SpriteSampling};
use crate::sprite_shape_2d::{EdgeUvMode, SpriteShape2D};
use crate::sprite_shape_mesh::{Triangle, edge_mesh, fill_mesh};
use crate::{LightMode2D, SceneRenderer, SpriteTexture, World2dDraw, World2dDrawKind, World2dOrder, world_sort_key};

#[path = "sprite_shape_pass/projection.rs"]
mod projection;
pub use projection::validate_sprite_shape_transform;
#[cfg(test)]
#[path = "sprite_shape_pass/tests.rs"]
mod tests;

pub(crate) type ShapeQuery<'w, 's> = Query<'w, 's, (Entity, &'static SpriteShape2D, &'static WorldTransform, Option<&'static HierarchyOrder>)>;

#[derive(Clone, Debug)]
pub struct ExtractedSpriteShape2D {
    entity: Entity,
    order: World2dOrder,
    shape: SpriteShape2D,
    model: Mat4,
}

impl ExtractedSpriteShape2D {
    pub fn entity(&self) -> Entity { self.entity }
}

pub(crate) fn extract_shapes(out: &mut Vec<ExtractedSpriteShape2D>, query: &ShapeQuery, hierarchy: &SceneHierarchy, display: Option<&RuntimeDisplayTransforms>) {
    out.clear();
    for (entity, shape, transform, order) in query {
        if !shape.enabled || !hierarchy.is_active(entity) { continue; }
        let model = display_transform(display, entity, transform).to_mat4();
        let key = world_sort_key(&shape.sorting_layer, shape.order_in_layer, model.w_axis.z, entity, order);
        out.push(ExtractedSpriteShape2D { entity, order: World2dOrder::new(key, entity, World2dDrawKind::SpriteShape), shape: shape.clone(), model });
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Binding {
    Hidden,
    Solid,
    Missing,
    Sprite(LoadedSprite),
}

impl Binding {
    fn texture(self) -> Option<SpriteTexture> {
        match self {
            Self::Sprite(sprite) => Some(sprite.texture),
            Self::Missing => Some(SpriteTexture { pixels_per_unit: 1.0, ..SpriteTexture::default() }),
            _ => None,
        }
    }

    fn material(self, color: [f32; 4]) -> OrderedQuad {
        let color = color.map(|value| value.clamp(0.0, 1.0));
        match self {
            Self::Sprite(sprite) => {
                let texture = sprite.texture;
                let source = texture.source_rect();
                texture.isolate_sampling(OrderedQuad::world_sprite([0.0; 3], [[0.0; 3]; 2], texture.uv_rect(), color, texture.texture, texture.filter), source, source)
            }
            Self::Missing => OrderedQuad::missing_sprite([0.0, 0.0, 1.0, 1.0], None),
            Self::Solid | Self::Hidden => OrderedQuad::world_solid([0.0; 3], [[0.0; 3]; 2], color),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum FillUv {
    Hidden,
    Solid,
    Tiled { pixels: [u32; 2], ppu: f32, scale: f32, phase: [f64; 2] },
}

impl FillUv {
    fn new(binding: Binding, shape: &SpriteShape2D) -> Self {
        match binding {
            Binding::Hidden => Self::Hidden,
            Binding::Solid => Self::Solid,
            _ => {
                let texture = binding.texture().expect("tiled shape fill");
                Self::Tiled { pixels: texture.size(), ppu: texture.pixels_per_unit.max(1.0), scale: shape.fill_pixels_per_unit_scale,
                    phase: shape.fill_uv_offset.map(|value| { let value = f64::from(value); value - value.floor() }) }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct EdgeUv {
    width: u32,
    ppu: f32,
    mode: EdgeUvMode,
}

#[derive(Clone, Copy, PartialEq)]
struct LocalShapeUvKey2D {
    fill: FillUv,
    edge: Option<EdgeUv>,
}

struct CachedShapeLocalMesh2D {
    params: SplineShapeParams2D,
    controls: Vec<SplineControlPoint2D>,
    geometry: Result<PreparedSplineShape2D, SplineShapeError>,
    uv_key: Option<LocalShapeUvKey2D>,
    triangles: [Vec<Triangle>; 2],
    limited: [bool; 2],
}

impl CachedShapeLocalMesh2D {
    fn new(shape: &SpriteShape2D) -> Self {
        let params = shape.spline_params();
        Self { params, controls: shape.control_points.clone(), geometry: prepare_spline_shape_2d(&shape.control_points, params),
            uv_key: None, triangles: Default::default(), limited: [false; 2] }
    }

    fn update_uv(&mut self, key: LocalShapeUvKey2D) -> bool {
        if self.uv_key == Some(key) { return false; }
        let Ok(geometry) = &self.geometry else { return false; };
        if self.uv_key.is_none_or(|old| old.fill != key.fill) {
            (self.triangles[0], self.limited[0]) = match key.fill {
                FillUv::Hidden => (Vec::new(), false),
                FillUv::Solid => fill_mesh(geometry, None, DVec2::ZERO),
                FillUv::Tiled { pixels, ppu, scale, phase } => {
                    let size = DVec2::from_array(pixels.map(f64::from)) / (f64::from(ppu) * f64::from(scale));
                    fill_mesh(geometry, Some(size), DVec2::from_array(phase))
                }
            };
        }
        if self.uv_key.is_none_or(|old| old.edge != key.edge) {
            (self.triangles[1], self.limited[1]) = key.edge.map_or_else(|| (Vec::new(), false),
                |edge| edge_mesh(geometry, f64::from(edge.width) / f64::from(edge.ppu), edge.mode));
        }
        self.uv_key = Some(key);
        true
    }
}

struct CachedMaterial {
    binding: Binding,
    color: [f32; 4],
    slot_generation: u64,
    quad: OrderedQuad,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum Notice {
    Geometry(SplineShapeError),
    Missing(&'static str, SpriteReference, String),
    FillBudget,
    EdgeBudget,
}

#[derive(Default)]
struct ShapeEntry {
    mesh: Option<CachedShapeLocalMesh2D>,
    materials: [Option<CachedMaterial>; 2],
    active_notices: HashSet<Notice>,
    geometry_error: Option<SplineShapeError>,
}

impl ShapeEntry {
    fn diagnose(&mut self, entity: Entity, notices: HashSet<Notice>, count: &mut u64) {
        self.geometry_error = None;
        for notice in &notices {
            if let Notice::Geometry(error) = notice { self.geometry_error = Some(*error); }
            if self.active_notices.contains(notice) { continue; }
            if matches!(notice, Notice::Geometry(_)) { *count += 1; }
            tracing::warn!(?entity, ?notice, "SpriteShape2D render recovery");
        }
        self.active_notices = notices;
    }

    fn update(&mut self, shape: &SpriteShape2D, bindings: [Binding; 2], model: Mat4, rebuilds: &mut u64) -> Result<(), SplineShapeError> {
        shape.validate_uv_inputs()?;
        if self.mesh.as_ref().is_none_or(|mesh| mesh.params != shape.spline_params() || mesh.controls != shape.control_points) {
            self.mesh = Some(CachedShapeLocalMesh2D::new(shape));
        }
        let mesh = self.mesh.as_mut().expect("shape mesh initialized");
        let geometry = mesh.geometry.as_ref().map_err(|error| *error)?;
        validate_sprite_shape_transform(model, geometry.is_closed.then_some(geometry.area))?;
        let fill = FillUv::new(bindings[0], shape);
        let edge = bindings[1].texture().map(|texture| EdgeUv { width: texture.rect_px[2], ppu: texture.pixels_per_unit.max(1.0), mode: shape.edge_uv_mode });
        *rebuilds += u64::from(mesh.update_uv(LocalShapeUvKey2D { fill, edge }));
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct ShapeCache {
    entries: HashMap<Entity, ShapeEntry>,
    resolutions: HashMap<SpriteReference, Result<(LoadedSprite, Option<SpriteAtlasBinding>, SpriteSampling), String>>,
    rebuilds: u64,
    geometry_warnings: u64,
}

pub(crate) struct ProjectedShapeChannel {
    order: World2dOrder,
    light_mode: LightMode2D,
    primitives: Vec<OrderedPrimitive>,
}

impl ProjectedShapeChannel {
    pub(crate) fn draw(&self) -> World2dDraw<'_> {
        World2dDraw::new(self.order, OrderedQuadDraw::Primitives { primitives: &self.primitives, light_slice: None }).with_light_mode(self.light_mode)
    }
}

impl ShapeCache {
    pub(crate) fn project(&mut self, shapes: &[ExtractedSpriteShape2D], view_proj: Mat4, slot_generations: &HashMap<u16, u64>, capture_sources: bool) -> Vec<ProjectedShapeChannel> {
        let mut draws = Vec::new();
        for item in shapes {
            let shape = &item.shape;
            let entry = self.entries.entry(item.entity).or_default();
            let mut notices = HashSet::new();
            let mut bindings = [
                if shape.is_closed && shape.fill_enabled && shape.fill_color[3] > 0.0 { Binding::Solid } else { Binding::Hidden },
                Binding::Hidden,
            ];
            for (channel, reference) in shape.sprite_references() {
                let index = usize::from(channel == "edge");
                if [shape.fill_color[3], shape.edge_color[3]][index] <= 0.0 { continue; }
                bindings[index] = match self.resolutions.get(&reference) {
                    Some(Ok((sprite, _, _))) => Binding::Sprite(*sprite),
                    result => {
                        let reason = result.and_then(|result| result.as_ref().err()).cloned().unwrap_or_else(|| "sprite assets have not been synchronized".into());
                        notices.insert(Notice::Missing(channel, reference, reason));
                        Binding::Missing
                    }
                };
            }
            match entry.update(shape, bindings, item.model, &mut self.rebuilds) {
                Ok(()) => {
                    let mesh = entry.mesh.as_ref().expect("valid shape mesh");
                    if mesh.limited[0] { notices.insert(Notice::FillBudget); }
                    if mesh.limited[1] { notices.insert(Notice::EdgeBudget); }
                    for (index, (&binding, triangles)) in bindings.iter().zip(&mesh.triangles).enumerate() {
                        if triangles.is_empty() { continue; }
                        let color = [shape.fill_color, shape.edge_color][index];
                        let slot_generation = binding.texture().and_then(|texture| slot_generations.get(&texture.texture)).copied().unwrap_or_default();
                        let cached = &mut entry.materials[index];
                        if cached.as_ref().is_none_or(|cached| (cached.binding, cached.color, cached.slot_generation) != (binding, color, slot_generation)) {
                            *cached = Some(CachedMaterial { binding, color, slot_generation, quad: binding.material(color) });
                        }
                        let mut material = cached.as_ref().expect("shape material initialized").quad;
                        if capture_sources {
                            let key = if let Binding::Sprite(sprite) = binding { Some(sprite.key) } else { None };
                            material = material.with_debug_source(OrderedQuadSource { entity_bits: item.entity.to_bits(), sprite_guid: key.map(|key| key.guid),
                                sprite_slice_id: key.map_or(0, |key| key.slice_id), sprite_sort_key: Some(item.order.key) });
                        }
                        let mut primitives = Vec::with_capacity(triangles.len());
                        let matrix = view_proj * item.model;
                        for triangle in triangles { projection::append_triangle(&mut primitives, *triangle, matrix, material); }
                        if !primitives.is_empty() {
                            let light_mode = if binding == Binding::Missing { LightMode2D::Unlit } else { shape.light_mode };
                            draws.push(ProjectedShapeChannel { order: item.order, light_mode, primitives });
                        }
                    }
                }
                Err(error) => {
                    notices.clear();
                    notices.insert(Notice::Geometry(error));
                }
            }
            entry.diagnose(item.entity, notices, &mut self.geometry_warnings);
        }
        draws
    }
}

impl SceneRenderer {
    /// Synchronize the SpriteShape draw bindings against the same SpriteAssets used by the scene.
    pub fn sync_sprite_shape_assets(&mut self, world: &mut World, assets: &mut Option<Result<SpriteAssets, String>>, project: &Path) {
        let mut shapes = world.query::<(Entity, &SpriteShape2D)>();
        let mut references = BTreeSet::new();
        for (_, shape) in shapes.iter(world) { references.extend(shape.sprite_references().map(|(_, reference)| reference)); }
        self.frame_2d.sprite_shapes.entries.retain(|&entity, _| shapes.get(world, entity).is_ok_and(|(_, shape)| shape.enabled));
        self.frame_2d.sprite_shapes.resolutions.retain(|reference, _| references.contains(reference));
        if references.is_empty() { return; }
        let assets = assets.get_or_insert_with(|| SpriteAssets::open(project));
        for reference in references {
            let result = assets.as_mut().map_err(|error| error.clone()).and_then(|assets| assets.resolve_with_sampling(self, &reference)).map(|(sprite, sampling)| {
                let binding = if let SpriteSampling::Atlas(atlas) = &sampling { Some(SpriteAtlasBinding { guid: atlas.guid, generation: atlas.content_key.clone(), page: atlas.page }) } else { None };
                (sprite, binding, sampling)
            });
            self.frame_2d.sprite_shapes.resolutions.insert(reference, result);
        }
    }

    /// Resolution error recorded by the last asset sync, for Player startup preflight.
    pub fn sprite_shape_asset_error(&self, reference: &SpriteReference) -> Option<&str> {
        self.frame_2d.sprite_shapes.resolutions.get(reference)?.as_ref().err().map(String::as_str)
    }

    /// Resolved SpriteShape sample and its atlas binding, when the page is resident.
    pub fn sprite_shape_asset_binding(&self, reference: &SpriteReference) -> Option<(LoadedSprite, Option<&SpriteAtlasBinding>)> {
        let (sprite, atlas, _) = self.frame_2d.sprite_shapes.resolutions.get(reference)?.as_ref().ok()?;
        Some((*sprite, atlas.as_ref()))
    }

    /// Sampling mode from the last asset sync, including source fallback for an unavailable atlas page.
    pub fn sprite_shape_asset_sampling(&self, reference: &SpriteReference) -> Option<&SpriteSampling> {
        self.frame_2d.sprite_shapes.resolutions.get(reference)?.as_ref().ok().map(|(_, _, sampling)| sampling)
    }

    /// Geometry error from the last world pass. A valid edit clears it in that pass.
    pub fn sprite_shape_geometry_error(&self, entity: Entity) -> Option<SplineShapeError> {
        self.frame_2d.sprite_shapes.entries.get(&entity).and_then(|entry| entry.geometry_error)
    }

    /// Cumulative local mesh builds. Compare before and after a SpriteAtlas rebake.
    pub fn sprite_shape_local_mesh_rebuild_count(&self) -> u64 { self.frame_2d.sprite_shapes.rebuilds }

    /// Cumulative deduplicated geometry warnings, including new failures after recovery.
    pub fn sprite_shape_geometry_warning_count(&self) -> u64 { self.frame_2d.sprite_shapes.geometry_warnings }
}
