//! ECS extraction for world 2D lighting. SpriteBounds resolves against the renderer's current texture bindings.

use crate::lighting_2d::{Light2D, Light2DKind, Light2DIssue, ShadowCaster2D, ShadowCaster2DIssue, ShadowShape2D};
use crate::sprite_pass::PixelGrid2D;
use crate::{ExtractedSprite, SpriteRenderer, SpriteTexture};
use me_base::shadow_2d::{ShadowPolygon2D, ShadowPolygonError};
use me_base::{AssetGuid, Mat4, Vec2};
use me_ecs::{Component, Entity, HierarchyOrder, Local, Query, SceneHierarchy, WorldTransform};
use me_ecs::bevy_ecs::system::SystemParam;
use me_ecs::tilemap::Tilemap;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, OnceLock};

/// Runtime-only world-space shadow geometry published by a solid-cell outline producer.
#[derive(Clone, Component, Default)]
pub struct TilemapShadowOutlines2D {
    chunks: BTreeMap<[i32; 2], (u64, Arc<[ShadowPolygon2D]>)>,
}

impl TilemapShadowOutlines2D {
    /// Reuse validated world geometry while the producer's owner-chunk revision stays the same.
    pub fn update_chunk(&mut self, owner_chunk: [i32; 2], revision: u64, build: impl FnOnce() -> Vec<ShadowPolygon2D>) {
        if self.chunks.get(&owner_chunk).is_some_and(|(cached, _)| *cached == revision) { return; }
        self.chunks.insert(owner_chunk, (revision, build().into()));
    }

    pub fn retain_chunks(&mut self, mut live: impl FnMut([i32; 2]) -> bool) {
        self.chunks.retain(|&coord, _| live(coord));
    }
}

#[derive(Clone, Default)]
pub struct ExtractedLighting2D {
    pub(crate) lights: Vec<ExtractedLight2D>,
    pub(crate) casters: Vec<ExtractedCaster2D>,
    pub(crate) lit_external: HashSet<u64>,
}

impl ExtractedLighting2D {
    /// Includes valid zero-intensity lights and lights with an empty target mask.
    pub fn active_lights(&self) -> usize { self.lights.len() }

    pub(crate) fn has_sprite_bounds(&self) -> bool { self.casters.iter().any(ExtractedCaster2D::uses_sprite_bounds) }

    /// Layers targeted by a legal active light, including zero-intensity lights.
    pub fn matched_layers(&self) -> u8 { self.lights.iter().fold(0, |mask, light| mask | light.layers) }
}

#[derive(Clone)]
pub(crate) struct ExtractedLight2D {
    pub(crate) entity: Entity,
    pub(crate) layers: u8,
    pub(crate) radiance: [f32; 3],
    pub(crate) point: Option<Point2D>,
    kind: Light2DKind,
}

impl ExtractedLight2D {
    pub(crate) fn is_global(&self) -> bool { self.kind == Light2DKind::Global }
}

#[derive(Clone, Copy)]
pub(crate) struct Point2D {
    pub(crate) position: Vec2,
    pub(crate) inner_radius: f32,
    pub(crate) outer_radius: f32,
    pub(crate) falloff_exponent: f32,
    pub(crate) shadow_strength: f32,
}

#[derive(Clone)]
pub(crate) struct ExtractedCaster2D {
    pub(crate) entity: Entity,
    pub(crate) layers: u8,
    pub(crate) self_shadows: bool,
    shape: CasterShape,
}

#[derive(Clone)]
enum CasterShape {
    Polygon(ShadowPolygon2D),
    SpriteBounds,
    Tilemap(Vec<Arc<[ShadowPolygon2D]>>),
}

impl ExtractedCaster2D {
    pub(crate) fn uses_sprite_bounds(&self) -> bool { matches!(self.shape, CasterShape::SpriteBounds) }

    pub(crate) fn polygons<'a>(&'a self, sprites: &HashMap<Entity, &ExtractedSprite>, textures: &HashMap<(AssetGuid, u32), SpriteTexture>, grid: Option<PixelGrid2D>) -> Result<Vec<Cow<'a, ShadowPolygon2D>>, LightingIssue> {
        match &self.shape {
            CasterShape::Polygon(polygon) => Ok(vec![Cow::Borrowed(polygon)]),
            CasterShape::Tilemap(chunks) => Ok(chunks.iter().flat_map(|polygons| polygons.iter().map(Cow::Borrowed)).collect()),
            CasterShape::SpriteBounds => {
                let sprite = sprites.get(&self.entity).ok_or(LightingIssue::Caster(ShadowCaster2DIssue::MissingSpriteBounds))?;
                let (bounds, model) = sprite.shadow_geometry(textures, grid).ok_or(LightingIssue::SpriteGeometry)?;
                Ok(vec![Cow::Owned(rect_polygon(bounds, model)?)])
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LightingIssue {
    Light(Light2DIssue),
    PointTransform,
    Caster(ShadowCaster2DIssue),
    SpriteGeometry,
    Polygon(ShadowPolygonError),
}

impl From<ShadowPolygonError> for LightingIssue {
    fn from(error: ShadowPolygonError) -> Self { Self::Polygon(error) }
}

#[derive(Default)]
pub(crate) struct LightingDiagnostics2D(HashMap<Entity, Vec<LightingIssue>>);

impl LightingDiagnostics2D {
    pub(crate) fn warn(&mut self, entity: Entity, issue: LightingIssue) {
        let issues = self.0.entry(entity).or_default();
        if issues.contains(&issue) { return; }
        issues.push(issue);
        let reason = match issue {
            LightingIssue::Light(error) => error.to_string(),
            LightingIssue::PointTransform => "point light requires a finite world transform and world radii".into(),
            LightingIssue::Caster(error) => error.to_string(),
            LightingIssue::SpriteGeometry => "SpriteBounds requires a resolved Sprite with nonzero local geometry".into(),
            LightingIssue::Polygon(error) => error.to_string(),
        };
        tracing::warn!(?entity, %reason, "2D lighting configuration skipped");
    }
}

pub(crate) type LightQuery2D<'w, 's> = Query<'w, 's, (Entity, &'static Light2D, &'static WorldTransform, Option<&'static HierarchyOrder>)>;
type CasterQuery2D<'w, 's> = Query<'w, 's, (Entity, &'static ShadowCaster2D, &'static WorldTransform, Option<&'static HierarchyOrder>, Option<&'static SpriteRenderer>, Option<&'static Tilemap>, Option<&'static TilemapShadowOutlines2D>)>;

#[derive(SystemParam)]
pub struct LightingQueries2D<'w, 's> {
    lights: LightQuery2D<'w, 's>,
    casters: CasterQuery2D<'w, 's>,
    receivers: Query<'w, 's, (Entity, &'static crate::LightMode2D)>,
    diagnostics: Local<'s, LightingDiagnostics2D>,
}

impl LightingQueries2D<'_, '_> {
    pub(crate) fn extract(&mut self, out: &mut ExtractedLighting2D, hierarchy: &SceneHierarchy) {
        extract_lighting_2d(out, &self.lights, &self.casters, hierarchy, &mut self.diagnostics);
        out.lit_external.clear();
        if out.active_lights() != 0 {
            out.lit_external.extend(self.receivers.iter().filter(|(entity, mode)| mode.is_lit() && hierarchy.is_active(*entity))
                .map(|(entity, _)| entity.to_bits()));
        }
    }
}

pub(crate) fn extract_lighting_2d(out: &mut ExtractedLighting2D, lights: &LightQuery2D<'_, '_>, casters: &CasterQuery2D<'_, '_>, hierarchy: &SceneHierarchy<'_, '_>, diagnostics: &mut LightingDiagnostics2D) {
    out.lights.clear();
    out.casters.clear();
    // Sort the sparse component sets rather than scanning all scene entities.
    let mut lights = lights.iter().filter(|(entity, light, ..)| light.enabled && hierarchy.is_active(*entity)).collect::<Vec<_>>();
    lights.sort_unstable_by_key(|(entity, _, _, order)| stable_order(*entity, *order));
    for (entity, light, transform, _) in lights {
        let layers = light.target_sorting_layers.bits();
        if let Err(error) = light.validate() {
            diagnostics.warn(entity, LightingIssue::Light(error));
            continue;
        }
        let radiance = light.color.map(|channel| srgb_to_linear(channel) * light.intensity);
        let point = if light.kind == Light2DKind::Point {
            match extract_point(light, transform.to_mat4()) {
                Ok(point) => point,
                Err(issue) => { diagnostics.warn(entity, issue); None }
            }
        } else { None };
        out.lights.push(ExtractedLight2D { entity, layers, radiance, point, kind: light.kind });
    }
    let mut casters = casters.iter().filter(|(entity, caster, ..)| caster.enabled && hierarchy.is_active(*entity)).collect::<Vec<_>>();
    casters.sort_unstable_by_key(|(entity, _, _, order, ..)| stable_order(*entity, *order));
    for (entity, caster, transform, _, sprite, tilemap, outlines) in casters {
        let layers = caster.target_sorting_layers.bits();
        match extract_caster(caster, transform.to_mat4(), sprite.is_some_and(|sprite| sprite.enabled), tilemap, outlines) {
            Ok(shape) => out.casters.push(ExtractedCaster2D { entity, layers, self_shadows: caster.self_shadows, shape }),
            Err(issue) => diagnostics.warn(entity, issue),
        }
    }
}

fn stable_order(entity: Entity, order: Option<&HierarchyOrder>) -> (u32, u64) {
    (order.map_or(entity.index_u32(), |order| order.0), entity.to_bits())
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

fn extract_point(light: &Light2D, world: Mat4) -> Result<Option<Point2D>, LightingIssue> {
    if !world.is_finite() { return Err(LightingIssue::PointTransform); }
    let x = world.x_axis.truncate().truncate().as_dvec2();
    let y = world.y_axis.truncate().truncate().as_dvec2();
    let scale = x.length().max(y.length());
    let [inner_radius, outer_radius] = [light.inner_radius, light.outer_radius].map(|radius| (f64::from(radius) * scale) as f32);
    if !outer_radius.is_finite() { return Err(LightingIssue::PointTransform); }
    Ok((outer_radius > 1e-5).then_some(Point2D {
        position: world.w_axis.truncate().truncate(), inner_radius, outer_radius, falloff_exponent: light.falloff_exponent,
        shadow_strength: if light.shadows_enabled { light.shadow_strength } else { 0.0 },
    }))
}

fn extract_caster(caster: &ShadowCaster2D, world: Mat4, has_sprite: bool, tilemap: Option<&Tilemap>, outlines: Option<&TilemapShadowOutlines2D>) -> Result<CasterShape, LightingIssue> {
    caster.validate().map_err(LightingIssue::Caster)?;
    let polygon = match &caster.shape {
        ShadowShape2D::Rect { size, offset } => {
            let half = Vec2::from_array(*size) * 0.5;
            let offset = Vec2::from_array(*offset);
            rect_polygon([offset - half, offset + half], world)?
        }
        ShadowShape2D::Polygon { vertices } => {
            let vertices = vertices.iter().copied().map(Vec2::from_array).collect::<Vec<_>>();
            transform_polygon(&ShadowPolygon2D::new(&vertices)?, world)?
        }
        ShadowShape2D::SpriteBounds => return if has_sprite { Ok(CasterShape::SpriteBounds) }
            else { Err(LightingIssue::Caster(ShadowCaster2DIssue::MissingSpriteBounds)) },
        ShadowShape2D::TilemapSolidCells => {
            let tilemap = tilemap.ok_or(LightingIssue::Caster(ShadowCaster2DIssue::MissingTilemap))?;
            let chunks = outlines.into_iter().filter(|_| tilemap.enabled)
                .flat_map(|outlines| outlines.chunks.values().map(|(_, polygons)| Arc::clone(polygons))).collect();
            return Ok(CasterShape::Tilemap(chunks));
        }
    };
    Ok(CasterShape::Polygon(polygon))
}

fn transform_polygon(polygon: &ShadowPolygon2D, world: Mat4) -> Result<ShadowPolygon2D, ShadowPolygonError> {
    if !world.is_finite() || world.as_dmat4().determinant() == 0.0 { return Err(ShadowPolygonError::InvalidTransform); }
    polygon.transformed(world)
}

fn rect_polygon([min, max]: [Vec2; 2], world: Mat4) -> Result<ShadowPolygon2D, ShadowPolygonError> {
    static UNIT_RECT: OnceLock<ShadowPolygon2D> = OnceLock::new();
    let unit = UNIT_RECT.get_or_init(|| ShadowPolygon2D::new(&[Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y]).unwrap());
    let model = world * Mat4::from_translation(min.extend(0.0)) * Mat4::from_scale((max - min).extend(1.0));
    transform_polygon(unit, model)
}
