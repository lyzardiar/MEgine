//! Authored 2D light and shadow components shared by scene IO, Inspector and extraction.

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
}

fn default_point_height() -> f32 { 1.0 }
fn is_default_point_height(value: &f32) -> bool { *value == default_point_height() }

impl Default for Light2D {
    fn default() -> Self {
        Self { enabled: true, kind: Light2DKind::Point, color: [1.0; 3], intensity: 1.0, target_sorting_layers: SortingLayerMask2D::All,
            inner_radius: 0.5, outer_radius: 5.0, falloff_exponent: 1.0, shadows_enabled: true, shadow_strength: 1.0, height: default_point_height() }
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
}

impl std::fmt::Display for Light2DIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Color => "color channels must be finite and within 0..=1",
            Self::Intensity => "intensity must be finite and within 0..=64",
            Self::Radii => "point radii must satisfy 0 <= inner <= outer <= 1024",
            Self::FalloffExponent => "falloff exponent must be finite and within 0.1..=16",
            Self::ShadowStrength => "shadow strength must be finite and within 0..=1",
            Self::Height => "point height must be finite and within 0.05..=256",
        })
    }
}

impl Light2D {
    const MIN_HEIGHT: f32 = 0.05;
    const MAX_HEIGHT: f32 = 256.0;

    fn point_height_valid(&self) -> bool { (Self::MIN_HEIGHT..=Self::MAX_HEIGHT).contains(&self.height) }

    /// Use the default height for invalid point lights when the author requests repair.
    pub fn repair_point_height(&mut self) {
        if self.kind == Light2DKind::Point && !self.point_height_valid() { self.height = default_point_height(); }
    }

    pub fn validate(&self) -> Result<(), Light2DIssue> {
        if !self.color.iter().all(|channel| (0.0..=1.0).contains(channel)) { return Err(Light2DIssue::Color); }
        if !(0.0..=64.0).contains(&self.intensity) { return Err(Light2DIssue::Intensity); }
        if self.kind == Light2DKind::Point {
            if !(0.0..=1024.0).contains(&self.outer_radius) || !(0.0..=self.outer_radius).contains(&self.inner_radius) {
                return Err(Light2DIssue::Radii);
            }
            if !(0.1..=16.0).contains(&self.falloff_exponent) { return Err(Light2DIssue::FalloffExponent); }
            if !(0.0..=1.0).contains(&self.shadow_strength) { return Err(Light2DIssue::ShadowStrength); }
            if !self.point_height_valid() { return Err(Light2DIssue::Height); }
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
