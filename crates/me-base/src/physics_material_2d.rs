//! Shared 2D physics material values used by asset import and simulation.
use crate::AssetGuid;
use serde::{Deserialize, Serialize};

pub const DEFAULT_MATERIAL_FRICTION_2D: f32 = 0.4;
pub const DEFAULT_MATERIAL_RESTITUTION_2D: f32 = 0.0;
pub const DEFAULT_COLLIDER_FRICTION_2D: f32 = 0.5;
pub const DEFAULT_COLLIDER_RESTITUTION_2D: f32 = 0.1;
pub const DEFAULT_TILEMAP_FRICTION_2D: f32 = 0.5;
pub const DEFAULT_TILEMAP_RESTITUTION_2D: f32 = 0.0;
pub const MIN_FRICTION_2D: f32 = 0.0;
pub const MAX_FRICTION_2D: f32 = 100.0;
pub const MIN_RESTITUTION_2D: f32 = 0.0;
pub const MAX_RESTITUTION_2D: f32 = 1.0;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
    rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum PhysicsMaterialCombine2D {
    #[default]
    Average = 0,
    #[serde(alias = "Min")]
    Minimum = 1,
    Multiply = 2,
    #[serde(alias = "Max")]
    Maximum = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(default)]
pub struct PhysicsMaterial2DData {
    pub friction: f32,
    pub restitution: f32,
    pub friction_combine: PhysicsMaterialCombine2D,
    pub restitution_combine: PhysicsMaterialCombine2D,
}

impl Default for PhysicsMaterial2DData {
    fn default() -> Self {
        Self {
            friction: DEFAULT_MATERIAL_FRICTION_2D,
            restitution: DEFAULT_MATERIAL_RESTITUTION_2D,
            friction_combine: PhysicsMaterialCombine2D::Average,
            restitution_combine: PhysicsMaterialCombine2D::Average,
        }
    }
}

impl PhysicsMaterial2DData {
    pub fn validate(&self) -> Result<(), String> {
        if !(MIN_FRICTION_2D..=MAX_FRICTION_2D).contains(&self.friction) {
            return Err("friction must be finite and between 0 and 100".into());
        }
        if !(MIN_RESTITUTION_2D..=MAX_RESTITUTION_2D).contains(&self.restitution) {
            return Err("restitution must be finite and between 0 and 1".into());
        }
        Ok(())
    }
}

pub const fn normalize_material_guid(guid: Option<AssetGuid>) -> Option<AssetGuid> {
    match guid {
        Some(id) if u128::from_le_bytes(id.0) == 0 => None,
        other => other,
    }
}

pub fn sanitize_friction_2d(value: f32, fallback: f32) -> f32 {
    sanitize(value, fallback, MAX_FRICTION_2D)
}

pub fn sanitize_restitution_2d(value: f32, fallback: f32) -> f32 {
    sanitize(value, fallback, MAX_RESTITUTION_2D)
}

fn sanitize(value: f32, fallback: f32, max: f32) -> f32 {
    let finite = if value.is_finite() { value } else { fallback };
    finite.clamp(0.0, max).abs()
}
