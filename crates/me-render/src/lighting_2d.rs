//! Authored 2D light and shadow components shared by scene IO, Inspector and extraction.

use me_base::Vec2;
use me_base::shadow_2d::ShadowPolygon2D;
use me_ecs::{Component, LocalTransform, WorldTransform};
use std::collections::{BTreeSet, HashSet};
use std::sync::{Mutex, OnceLock};

pub use crate::extract_lighting_2d::rect_polygon as shadow_rect_world;

mod reflection;

pub(crate) fn register_reflection(app: &mut me_app::App) { reflection::register(app); }

pub const SORTING_LAYERS_2D: [(&str, i32); 5] = [
    ("Background", -100), ("Default", 0), ("Gameplay", 100), ("Foreground", 200), ("Overlay2D", 300),
];
const DEFAULT_LAYER_INDEX: usize = 1;
const ALL_LAYERS: u8 = (1 << SORTING_LAYERS_2D.len()) - 1;

fn layer_index(name: &str) -> Option<usize> {
    SORTING_LAYERS_2D.iter().position(|(layer, _)| *layer == name)
}

fn warn_unknown_layer(name: &str, is_filter: bool) {
    static WARNED: OnceLock<Mutex<HashSet<(String, bool)>>> = OnceLock::new();
    let first = WARNED.get_or_init(Mutex::default).lock().unwrap_or_else(|err| err.into_inner()).insert((name.into(), is_filter));
    if first {
        if is_filter {
            tracing::warn!(sorting_layer = name, "unknown 2D lighting filter layer; ignoring (0 bit)");
        } else {
            tracing::warn!(sorting_layer = name, "unknown world 2D sorting layer; using Default");
        }
    }
}

fn renderer_layer_index(name: &str) -> usize {
    layer_index(name).unwrap_or_else(|| {
        warn_unknown_layer(name, false);
        DEFAULT_LAYER_INDEX
    })
}

pub fn sorting_layer_rank(name: &str) -> i32 { SORTING_LAYERS_2D[renderer_layer_index(name)].1 }
pub fn sorting_layer_bit(name: &str) -> u8 { 1 << renderer_layer_index(name) }

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum SortingLayerMask2D {
    #[default]
    All,
    Layers(Vec<String>),
}

impl SortingLayerMask2D {
    pub fn bits(&self) -> u8 {
        let Self::Layers(names) = self else { return ALL_LAYERS; };
        let mut bits = 0;
        for name in names {
            if let Some(index) = layer_index(name) { bits |= 1 << index; }
            else { warn_unknown_layer(name, true); }
        }
        bits
    }

    pub fn unknown_layers(&self) -> Vec<&str> {
        let Self::Layers(names) = self else { return Vec::new(); };
        names.iter().map(String::as_str).filter(|name| layer_index(name).is_none()).collect::<BTreeSet<_>>().into_iter().collect()
    }

    pub fn canonicalized(&self) -> Self {
        let Self::Layers(names) = self else { return Self::All; };
        let known = SORTING_LAYERS_2D.iter().map(|(name, _)| *name).filter(|name| names.iter().any(|candidate| candidate == name));
        Self::Layers(known.chain(self.unknown_layers()).map(str::to_owned).collect())
    }
}

impl serde::Serialize for SortingLayerMask2D {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.canonicalized() {
            Self::All => serializer.serialize_unit_variant("SortingLayerMask2D", 0, "All"),
            Self::Layers(names) => serializer.serialize_newtype_variant("SortingLayerMask2D", 1, "Layers", &names),
        }
    }
}

#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum LightMode2D {
    #[default]
    Lit,
    Unlit,
}

impl LightMode2D {
    pub fn is_lit(&self) -> bool { *self == Self::Lit }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum Light2DKind {
    Global,
    #[default]
    Point,
    Spot,
    Freeform,
}

#[derive(Component, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct Light2D {
    pub enabled: bool,
    pub kind: Light2DKind,
    /// Authored in sRGB. Extraction converts to linear.
    pub color: [f32; 3],
    pub intensity: f32,
    pub target_sorting_layers: SortingLayerMask2D,
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub falloff_exponent: f32,
    pub shadows_enabled: bool,
    pub shadow_strength: f32,
    /// Height above the world XY plane. Global lights retain the authored value.
    #[serde(default = "default_point_height", skip_serializing_if = "is_default_point_height")]
    pub height: f32,
    /// Full inner cone angle in degrees for `Light2DKind::Spot`.
    #[serde(default = "default_inner_angle_deg", skip_serializing_if = "is_default_inner_angle_deg")]
    pub inner_angle_deg: f32,
    /// Full outer cone angle in degrees for `Light2DKind::Spot`.
    #[serde(default = "default_outer_angle_deg", skip_serializing_if = "is_default_outer_angle_deg")]
    pub outer_angle_deg: f32,
    /// Local XY CCW polygon vertices for `Light2DKind::Freeform`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shape_vertices: Vec<[f32; 2]>,
    /// Outer feather distance in local units for `Light2DKind::Freeform`.
    #[serde(default = "default_falloff_distance", skip_serializing_if = "is_default_falloff_distance")]
    pub falloff_distance: f32,
    /// World-unit disk light radius for geometric penumbra soft shadows (`0.0` = hard stencil).
    #[serde(default, skip_serializing_if = "is_zero_f32")]
    pub shadow_softness: f32,
    /// Direction for normal-mapped `Global` light. `[0, 0, 1]` behaves as pure ambient light.
    #[serde(default = "default_global_normal_dir", skip_serializing_if = "is_default_global_normal_dir")]
    pub global_normal_dir: [f32; 3],
}

fn default_point_height() -> f32 { 1.0 }
fn is_default_point_height(value: &f32) -> bool { *value == default_point_height() }
fn default_inner_angle_deg() -> f32 { 30.0 }
fn is_default_inner_angle_deg(value: &f32) -> bool { *value == default_inner_angle_deg() }
fn default_outer_angle_deg() -> f32 { 60.0 }
fn is_default_outer_angle_deg(value: &f32) -> bool { *value == default_outer_angle_deg() }
fn default_falloff_distance() -> f32 { 1.0 }
fn is_default_falloff_distance(value: &f32) -> bool { *value == default_falloff_distance() }
fn is_zero_f32(value: &f32) -> bool { *value == 0.0 }
fn default_global_normal_dir() -> [f32; 3] { [0.0, 0.0, 1.0] }
fn is_default_global_normal_dir(value: &[f32; 3]) -> bool { *value == default_global_normal_dir() }

impl Default for Light2D {
    fn default() -> Self {
        Self {
            enabled: true,
            kind: Light2DKind::Point,
            color: [1.0; 3],
            intensity: 1.0,
            target_sorting_layers: SortingLayerMask2D::All,
            inner_radius: 0.5,
            outer_radius: 5.0,
            falloff_exponent: 1.0,
            shadows_enabled: true,
            shadow_strength: 1.0,
            height: default_point_height(),
            inner_angle_deg: default_inner_angle_deg(),
            outer_angle_deg: default_outer_angle_deg(),
            shape_vertices: Vec::new(),
            falloff_distance: default_falloff_distance(),
            shadow_softness: 0.0,
            global_normal_dir: default_global_normal_dir(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Light2DIssue {
    Color,
    Intensity,
    Radii,
    FalloffExponent,
    ShadowStrength,
    Height,
    SpotAngles,
    ShapeVertices,
    FalloffDistance,
    ShadowSoftness,
    GlobalNormalDir,
}

impl std::fmt::Display for Light2DIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Color => "color channels must be finite and within 0..=1",
            Self::Intensity => "intensity must be finite and within 0..=64",
            Self::Radii => "point/spot radii must satisfy 0 <= inner <= outer <= 1024",
            Self::FalloffExponent => "falloff exponent must be finite and within 0.1..=16",
            Self::ShadowStrength => "shadow strength must be finite and within 0..=1",
            Self::Height => "light height must be finite and within 0.05..=256",
            Self::SpotAngles => "spot angles must satisfy 0 <= inner <= outer <= 360 and 1 <= outer",
            Self::ShapeVertices => "freeform shape requires 3..=64 finite non-degenerate polygon vertices",
            Self::FalloffDistance => "freeform falloff distance must be finite and within 0..=512",
            Self::ShadowSoftness => "shadow softness must be finite and within 0..=2",
            Self::GlobalNormalDir => "global normal direction must be finite and have non-zero length",
        })
    }
}

impl Light2D {
    const MIN_HEIGHT: f32 = 0.05;
    const MAX_HEIGHT: f32 = 256.0;

    /// Returns a default CCW unit-half-extent square for new Freeform lights.
    pub fn default_freeform_vertices() -> Vec<[f32; 2]> {
        vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
    }

    fn point_height_valid(&self) -> bool { (Self::MIN_HEIGHT..=Self::MAX_HEIGHT).contains(&self.height) }

    /// Use the default height for invalid local lights when the author requests repair.
    pub fn repair_point_height(&mut self) {
        if self.kind != Light2DKind::Global && !self.point_height_valid() { self.height = default_point_height(); }
    }

    /// Returns the normalized directional global normal if non-ambient (differs from `[0, 0, 1]`).
    pub fn directional_global_normal(&self) -> Option<[f32; 3]> {
        if self.kind != Light2DKind::Global { return None; }
        let d = me_base::Vec3::from_array(self.global_normal_dir);
        let len = d.length();
        if !d.is_finite() || len <= 1.0e-5 { return None; }
        let n = d / len;
        (n.distance_squared(me_base::Vec3::Z) > 1.0e-6).then_some(n.to_array())
    }

    pub fn validate(&self) -> Result<(), Light2DIssue> {
        if !self.color.iter().all(|channel| (0.0..=1.0).contains(channel)) { return Err(Light2DIssue::Color); }
        if !(0.0..=64.0).contains(&self.intensity) { return Err(Light2DIssue::Intensity); }
        match self.kind {
            Light2DKind::Global => {
                let d = self.global_normal_dir;
                let norm_sq = f64::from(d[0]) * f64::from(d[0]) + f64::from(d[1]) * f64::from(d[1]) + f64::from(d[2]) * f64::from(d[2]);
                if !d.iter().all(|v| v.is_finite()) || !norm_sq.is_finite() || norm_sq <= 1.0e-10 {
                    return Err(Light2DIssue::GlobalNormalDir);
                }
            }
            Light2DKind::Point | Light2DKind::Spot => {
                if !(0.0..=1024.0).contains(&self.outer_radius) || !(0.0..=self.outer_radius).contains(&self.inner_radius) {
                    return Err(Light2DIssue::Radii);
                }
                if !(0.1..=16.0).contains(&self.falloff_exponent) { return Err(Light2DIssue::FalloffExponent); }
                if !(0.0..=1.0).contains(&self.shadow_strength) { return Err(Light2DIssue::ShadowStrength); }
                if !(0.0..=2.0).contains(&self.shadow_softness) { return Err(Light2DIssue::ShadowSoftness); }
                if !self.point_height_valid() { return Err(Light2DIssue::Height); }
                if self.kind == Light2DKind::Spot
                    && (!(1.0..=360.0).contains(&self.outer_angle_deg)
                        || !(0.0..=self.outer_angle_deg).contains(&self.inner_angle_deg))
                {
                    return Err(Light2DIssue::SpotAngles);
                }
            }
            Light2DKind::Freeform => {
                if !(3..=64).contains(&self.shape_vertices.len()) { return Err(Light2DIssue::ShapeVertices); }
                let verts: Vec<Vec2> = self.shape_vertices.iter().copied().map(Vec2::from_array).collect();
                if ShadowPolygon2D::new(&verts).is_err() { return Err(Light2DIssue::ShapeVertices); }
                if !(0.0..=512.0).contains(&self.falloff_distance) { return Err(Light2DIssue::FalloffDistance); }
                if !(0.1..=16.0).contains(&self.falloff_exponent) { return Err(Light2DIssue::FalloffExponent); }
                if !(0.0..=1.0).contains(&self.shadow_strength) { return Err(Light2DIssue::ShadowStrength); }
                if !(0.0..=2.0).contains(&self.shadow_softness) { return Err(Light2DIssue::ShadowSoftness); }
                if !self.point_height_valid() { return Err(Light2DIssue::Height); }
            }
        }
        Ok(())
    }

    pub fn is_valid(&self) -> bool { self.validate().is_ok() }
    pub fn is_active(&self, hierarchy_active: bool) -> bool { hierarchy_active && self.enabled && self.is_valid() }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum ShadowShape2D {
    Rect { size: [f32; 2], offset: [f32; 2] },
    SpriteBounds,
    Polygon { vertices: Vec<[f32; 2]> },
    TilemapSolidCells,
}

impl Default for ShadowShape2D {
    fn default() -> Self { Self::Rect { size: [1.0; 2], offset: [0.0; 2] } }
}

#[derive(Component, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[require(LocalTransform, WorldTransform)]
#[serde(default)]
pub struct ShadowCaster2D {
    pub enabled: bool,
    pub shape: ShadowShape2D,
    pub self_shadows: bool,
    pub target_sorting_layers: SortingLayerMask2D,
}

impl Default for ShadowCaster2D {
    fn default() -> Self {
        Self { enabled: true, shape: ShadowShape2D::default(), self_shadows: false, target_sorting_layers: SortingLayerMask2D::All }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShadowCaster2DIssue {
    Rect,
    PolygonVertexCount,
    PolygonVertex,
    MissingSpriteBounds,
    MissingTilemap,
}

impl std::fmt::Display for ShadowCaster2DIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Rect => "rect size must be within (0.0001, 4096] and offset must be finite",
            Self::PolygonVertexCount => "polygon vertex count must be within 3..=64",
            Self::PolygonVertex => "polygon vertices must be finite",
            Self::MissingSpriteBounds => "missing enabled SpriteRenderer with valid nonzero bounds; shadow skipped",
            Self::MissingTilemap => "missing Tilemap with solid-cell geometry; shadow skipped",
        })
    }
}

impl ShadowCaster2D {
    /// Validate point inputs before polygon topology and world-space checks in the geometry stage.
    pub fn validate(&self) -> Result<(), ShadowCaster2DIssue> {
        match &self.shape {
            ShadowShape2D::Rect { size, offset } if !size.iter().all(|axis| *axis > 1e-4 && *axis <= 4096.0)
                || !offset.iter().all(|axis| axis.is_finite()) => Err(ShadowCaster2DIssue::Rect),
            ShadowShape2D::Polygon { vertices } if !(3..=64).contains(&vertices.len()) => Err(ShadowCaster2DIssue::PolygonVertexCount),
            ShadowShape2D::Polygon { vertices } if !vertices.iter().flatten().all(|axis| axis.is_finite()) => Err(ShadowCaster2DIssue::PolygonVertex),
            _ => Ok(()),
        }
    }

    /// Resource-dependent checks use the effective geometry resolved for the same entity.
    pub fn validate_source(&self, has_sprite_bounds: bool, has_tilemap: bool) -> Result<(), ShadowCaster2DIssue> {
        self.validate()?;
        match self.shape {
            ShadowShape2D::SpriteBounds if !has_sprite_bounds => Err(ShadowCaster2DIssue::MissingSpriteBounds),
            ShadowShape2D::TilemapSolidCells if !has_tilemap => Err(ShadowCaster2DIssue::MissingTilemap),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;
