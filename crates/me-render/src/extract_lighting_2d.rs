//! ECS extraction for world 2D lighting (Global, Point, Spot, Freeform).
//!
//! Spot 2D rotation convention: local `+Y` (`world.y_axis.xy`), matching Unity URP 2D `Light2D`.

use crate::lighting_2d::{Light2D, Light2DKind, Light2DIssue, ShadowCaster2D, ShadowCaster2DIssue, ShadowShape2D};
use crate::sprite_pass::PixelGrid2D;
use crate::{ExtractedSprite, SpriteRenderer, SpriteTexture};
use me_base::shadow_2d::{FreeformLightMesh2D, ShadowContours2D, ShadowPolygon2D, ShadowPolygonError, ShadowProjection2D, SoftShadowProjection2D};
use me_base::{AssetGuid, Mat4, Vec2};
use me_ecs::bevy_ecs::system::SystemParam;
use me_ecs::tilemap::Tilemap;
use me_ecs::transform::RuntimeDisplayTransforms;
use me_ecs::{Component, Entity, HierarchyOrder, Local, Query, SceneHierarchy, WorldTransform};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

pub(crate) const POINT_SPOT_SENTINEL: [f32; 4] = [1.0, 0.0, -2.0, -2.0];

/// Runtime-only world-space shadow geometry published by a solid-cell outline producer.
#[derive(Clone, Component, Default)]
pub struct TilemapShadowOutlines2D {
    revisions: Vec<([i32; 2], u64)>,
    contours: Option<Arc<ShadowContours2D>>,
}

impl TilemapShadowOutlines2D {
    /// Revisions are in stable chunk order.
    pub fn matches_revisions(&self, revisions: impl Iterator<Item = ([i32; 2], u64)>) -> bool {
        revisions.eq(self.revisions.iter().copied())
    }

    /// Rebuild the solid region when any owner-chunk revision changes.
    pub fn update(&mut self, revisions: impl Iterator<Item = ([i32; 2], u64)> + Clone, build: impl FnOnce() -> ShadowContours2D) {
        if self.matches_revisions(revisions.clone()) { return; }
        self.revisions = revisions.collect();
        self.contours = (!self.revisions.is_empty()).then(|| Arc::new(build()));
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
    pub(crate) fn spot_lights(&self) -> usize { self.lights.iter().filter(|l| l.kind == Light2DKind::Spot).count() }
    pub(crate) fn freeform_lights(&self) -> usize { self.lights.iter().filter(|l| l.kind == Light2DKind::Freeform).count() }
    pub(crate) fn soft_shadow_lights(&self) -> usize {
        self.lights.iter().filter(|l| {
            l.point.is_some_and(|p| p.shadow_strength > 0.0 && p.shadow_softness > 1e-4)
                || l.freeform.as_ref().is_some_and(|f| f.shadow_strength > 0.0 && f.shadow_softness > 1e-4)
        }).count()
    }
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
    pub(crate) freeform: Option<Freeform2D>,
    pub(crate) global_normal_dir: Option<[f32; 3]>,
    pub(crate) kind: Light2DKind,
}

impl ExtractedLight2D {
    pub(crate) fn is_global(&self) -> bool { self.kind == Light2DKind::Global }
}

#[derive(Clone, Copy)]
pub(crate) struct Point2D {
    pub(crate) position: Vec2,
    pub(crate) height: f32,
    pub(crate) inner_radius: f32,
    pub(crate) outer_radius: f32,
    pub(crate) falloff_exponent: f32,
    pub(crate) shadow_strength: f32,
    pub(crate) shadow_softness: f32,
    pub(crate) spot_dir_cos: [f32; 4],
}

#[derive(Clone)]
pub(crate) struct Freeform2D {
    pub(crate) mesh: FreeformLightMesh2D,
    pub(crate) center: Vec2,
    pub(crate) bounding_radius: f32,
    pub(crate) height: f32,
    pub(crate) falloff_exponent: f32,
    pub(crate) shadow_strength: f32,
    pub(crate) shadow_softness: f32,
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
    Tilemap(Option<Arc<ShadowContours2D>>),
}

impl ExtractedCaster2D {
    pub(crate) fn uses_sprite_bounds(&self) -> bool { matches!(self.shape, CasterShape::SpriteBounds) }

    pub(crate) fn geometry<'a>(&'a self, sprites: &HashMap<Entity, &ExtractedSprite>, textures: &HashMap<(AssetGuid, u32), SpriteTexture>, grid: Option<PixelGrid2D>) -> Result<Option<CasterGeometry<'a>>, LightingIssue> {
        match &self.shape {
            CasterShape::Polygon(polygon) => Ok(Some(CasterGeometry::Polygon(Cow::Borrowed(polygon)))),
            CasterShape::Tilemap(contours) => Ok(contours.as_deref().map(CasterGeometry::Contours)),
            CasterShape::SpriteBounds => {
                let sprite = sprites.get(&self.entity).ok_or(LightingIssue::Caster(ShadowCaster2DIssue::MissingSpriteBounds))?;
                let (bounds, model) = sprite.shadow_geometry(textures, grid).ok_or(LightingIssue::SpriteGeometry)?;
                Ok(Some(CasterGeometry::Polygon(Cow::Owned(rect_polygon(bounds, model)?))))
            }
        }
    }
}

pub(crate) enum CasterGeometry<'a> {
    Polygon(Cow<'a, ShadowPolygon2D>),
    Contours(&'a ShadowContours2D),
}

impl CasterGeometry<'_> {
    pub(crate) fn project(&self, position: Vec2, radius: f32, self_shadows: bool) -> ShadowProjection2D {
        match self {
            Self::Polygon(polygon) => polygon.project(position, radius, self_shadows),
            Self::Contours(contours) => contours.project(position, radius, self_shadows),
        }
    }

    pub(crate) fn project_soft(&self, position: Vec2, radius: f32, softness_radius: f32, self_shadows: bool) -> SoftShadowProjection2D {
        match self {
            Self::Polygon(polygon) => polygon.project_soft_shadow(position, radius, softness_radius, self_shadows),
            Self::Contours(contours) => contours.project_soft_shadow(position, radius, softness_radius, self_shadows),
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
            LightingIssue::PointTransform => "light requires a finite world transform and valid world orientation/radii".into(),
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
    pub(crate) fn extract(&mut self, out: &mut ExtractedLighting2D, hierarchy: &SceneHierarchy, display: Option<&RuntimeDisplayTransforms>) {
        extract_lighting_2d(out, &self.lights, &self.casters, hierarchy, &mut self.diagnostics, display);
        out.lit_external.clear();
        if out.active_lights() != 0 {
            out.lit_external.extend(self.receivers.iter().filter(|(entity, mode)| mode.is_lit() && hierarchy.is_active(*entity))
                .map(|(entity, _)| entity.to_bits()));
        }
    }
}

fn extract_lighting_2d(out: &mut ExtractedLighting2D, lights: &LightQuery2D<'_, '_>, casters: &CasterQuery2D<'_, '_>, hierarchy: &SceneHierarchy<'_, '_>, diagnostics: &mut LightingDiagnostics2D, display: Option<&RuntimeDisplayTransforms>) {
    out.lights.clear();
    out.casters.clear();
    let mut lights = lights.iter().filter(|(entity, light, ..)| light.enabled && hierarchy.is_active(*entity)).collect::<Vec<_>>();
    me_base::sort::sort_unstable_by_key(&mut lights, |(entity, _, _, order)| stable_order(*entity, *order));
    for (entity, light, transform, _) in lights {
        let layers = light.target_sorting_layers.bits();
        if let Err(error) = light.validate() {
            diagnostics.warn(entity, LightingIssue::Light(error));
            continue;
        }
        let radiance = light.color.map(|channel| srgb_to_linear(channel) * light.intensity);
        let world = crate::display_transform(display, entity, transform).to_mat4();
        let (point, freeform, global_normal_dir) = match light.kind {
            Light2DKind::Global => (None, None, light.directional_global_normal()),
            Light2DKind::Point | Light2DKind::Spot => match extract_point(light, world) {
                Ok(point) => (point, None, None),
                Err(issue) => { diagnostics.warn(entity, issue); continue; }
            },
            Light2DKind::Freeform => match extract_freeform(light, world) {
                Ok(freeform) => (None, Some(freeform), None),
                Err(issue) => { diagnostics.warn(entity, issue); continue; }
            },
        };
        out.lights.push(ExtractedLight2D { entity, layers, radiance, point, freeform, global_normal_dir, kind: light.kind });
    }
    let mut casters = casters.iter().filter(|(entity, caster, ..)| caster.enabled && hierarchy.is_active(*entity)).collect::<Vec<_>>();
    me_base::sort::sort_unstable_by_key(&mut casters, |(entity, _, _, order, ..)| stable_order(*entity, *order));
    for (entity, caster, transform, _, sprite, tilemap, outlines) in casters {
        let layers = caster.target_sorting_layers.bits();
        match extract_caster(caster, crate::display_transform(display, entity, transform).to_mat4(), sprite.is_some_and(|sprite| sprite.enabled), tilemap, outlines) {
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
    let spot_dir_cos = if light.kind == Light2DKind::Spot {
        // Local +Y is the 2D Spot forward direction (Unity URP 2D convention).
        let largest = y.abs().max_element();
        if largest <= 1e-8 { return Err(LightingIssue::PointTransform); }
        let dir = (y / largest).normalize().as_vec2();
        let cos_outer = (light.outer_angle_deg * 0.5).to_radians().cos();
        let cos_inner = (light.inner_angle_deg * 0.5).to_radians().cos();
        [dir.x, dir.y, cos_outer, cos_inner]
    } else {
        POINT_SPOT_SENTINEL
    };
    Ok((outer_radius > 1e-5).then_some(Point2D {
        position: world.w_axis.truncate().truncate(),
        height: light.height,
        inner_radius,
        outer_radius,
        falloff_exponent: light.falloff_exponent,
        shadow_strength: if light.shadows_enabled { light.shadow_strength } else { 0.0 },
        shadow_softness: light.shadow_softness,
        spot_dir_cos,
    }))
}

fn extract_freeform(light: &Light2D, world: Mat4) -> Result<Freeform2D, LightingIssue> {
    let vertices: Vec<Vec2> = light.shape_vertices.iter().copied().map(Vec2::from_array).collect();
    let local_poly = ShadowPolygon2D::new(&vertices)?;
    let world_poly = transform_polygon(&local_poly, world)?;
    let x = world.x_axis.truncate().truncate().as_dvec2();
    let y = world.y_axis.truncate().truncate().as_dvec2();
    let scale = x.length().max(y.length());
    let falloff_distance = (f64::from(light.falloff_distance) * scale) as f32;
    let mesh = FreeformLightMesh2D::build(&world_poly, falloff_distance);
    let center = mesh.centroid;
    let bounding_radius = mesh.vertices.iter().map(|v| Vec2::from_array(v.position).distance(center)).fold(0.0_f32, f32::max);
    Ok(Freeform2D {
        mesh,
        center,
        bounding_radius,
        height: light.height,
        falloff_exponent: light.falloff_exponent,
        shadow_strength: if light.shadows_enabled { light.shadow_strength } else { 0.0 },
        shadow_softness: light.shadow_softness,
    })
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
            let contours = outlines.filter(|_| tilemap.enabled).and_then(|outlines| outlines.contours.clone());
            return Ok(CasterShape::Tilemap(contours));
        }
    };
    Ok(CasterShape::Polygon(polygon))
}

fn transform_polygon(polygon: &ShadowPolygon2D, world: Mat4) -> Result<ShadowPolygon2D, ShadowPolygonError> {
    if !world.is_finite() || world.as_dmat4().determinant() == 0.0 { return Err(ShadowPolygonError::InvalidTransform); }
    polygon.transformed(world)
}

/// Transform a local bounds rectangle using the same unit mesh for previews and runtime shadows.
pub fn rect_polygon([min, max]: [Vec2; 2], world: Mat4) -> Result<ShadowPolygon2D, ShadowPolygonError> {
    static UNIT_RECT: OnceLock<ShadowPolygon2D> = OnceLock::new();
    let unit = UNIT_RECT.get_or_init(|| ShadowPolygon2D::new(&[Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y]).unwrap());
    let model = world * Mat4::from_translation(min.extend(0.0)) * Mat4::from_scale((max - min).extend(1.0));
    transform_polygon(unit, model)
}

#[cfg(test)]
#[path = "extract_lighting_2d/authoring_tests.rs"]
mod authoring_tests;

#[cfg(test)]
mod pillar3_tests {
    use super::*;
    use me_base::{Quat, Vec3};

    #[test]
    fn spot_extraction_uses_local_plus_y_and_computes_half_angle_cosines() {
        let mut light = Light2D {
            kind: Light2DKind::Spot,
            inner_angle_deg: 20.0,
            outer_angle_deg: 60.0,
            shadow_softness: 0.4,
            ..Default::default()
        };
        let rot = Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2); // rotates +Y to +X
        let world = Mat4::from_scale_rotation_translation(Vec3::ONE, rot, Vec3::new(3.0, 4.0, 0.0));
        let spot = extract_point(&light, world).unwrap().unwrap();
        assert_eq!(spot.position, Vec2::new(3.0, 4.0));
        assert!((spot.spot_dir_cos[0] - 1.0).abs() < 1e-5 && spot.spot_dir_cos[1].abs() < 1e-5);
        assert!((spot.spot_dir_cos[2] - 30.0_f32.to_radians().cos()).abs() < 1e-5);
        assert!((spot.spot_dir_cos[3] - 10.0_f32.to_radians().cos()).abs() < 1e-5);
        assert_eq!(spot.shadow_softness, 0.4);

        light.kind = Light2DKind::Point;
        assert_eq!(extract_point(&light, world).unwrap().unwrap().spot_dir_cos, POINT_SPOT_SENTINEL);
    }

    #[test]
    fn freeform_extraction_transforms_mesh_and_scales_falloff() {
        let light = Light2D {
            kind: Light2DKind::Freeform,
            shape_vertices: Light2D::default_freeform_vertices(),
            falloff_distance: 0.5,
            shadow_softness: 0.25,
            ..Default::default()
        };
        let world = Mat4::from_scale_rotation_translation(Vec3::new(2.0, 2.0, 1.0), Quat::IDENTITY, Vec3::new(5.0, -3.0, 0.0));
        let ff = extract_freeform(&light, world).unwrap();
        assert!((ff.center - Vec2::new(5.0, -3.0)).length() < 1e-4);
        assert!(!ff.mesh.vertices.is_empty());
        assert_eq!(ff.mesh.vertices.len() % 3, 0);
        // Scaled [-2, 2] + rounded corner feather 1.0 -> farthest arc vertex distance = 2*sqrt(2) + 1 ≈ 3.83.
        assert!((ff.bounding_radius - (2.0 * 2.0_f32.sqrt() + 1.0)).abs() < 0.05);
        assert_eq!(ff.shadow_softness, 0.25);
    }

    #[test]
    fn freeform_bounding_radius_covers_skewed_anti_diagonal_vertex() {
        let light = Light2D {
            kind: Light2DKind::Freeform,
            shape_vertices: vec![[4.0, 0.0], [10.0, 0.0], [10.0, 4.0], [6.0, 4.0], [0.0, 10.0], [0.0, 9.0], [4.0, 3.0]],
            falloff_distance: 0.0,
            ..Default::default()
        };
        let ff = extract_freeform(&light, Mat4::IDENTITY).unwrap();
        let anti_diag = Vec2::new(0.0, 10.0).distance(ff.center);
        let bounds_diag = ff.mesh.bounds[0].distance(ff.center).max(ff.mesh.bounds[1].distance(ff.center));
        assert!(anti_diag > bounds_diag, "fixture must put farthest vertex on anti-diagonal");
        assert!(ff.bounding_radius + 1e-5 >= anti_diag, "bounding_radius={} < anti_diag={}", ff.bounding_radius, anti_diag);
    }
}
