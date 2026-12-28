//! Resolved 2D material data. Hosts own asset loading, identity checks and diagnostics.

use me_base::{
    AssetGuid, PhysicsMaterial2DData, PhysicsMaterialCombine2D, normalize_material_guid,
    physics_material_2d::{
        DEFAULT_COLLIDER_FRICTION_2D, DEFAULT_COLLIDER_RESTITUTION_2D,
        DEFAULT_TILEMAP_FRICTION_2D, DEFAULT_TILEMAP_RESTITUTION_2D,
        sanitize_friction_2d, sanitize_restitution_2d,
    },
};
use me_ecs::{Resource, bevy_ecs};
#[cfg(feature = "physics-2d")]
use rapier2d::prelude::CoefficientCombineRule;
use std::collections::BTreeMap;

#[cfg(all(test, feature = "physics-2d"))]
mod tests;

#[derive(Resource, Clone, Debug, Default)]
pub struct PhysicsMaterial2DRegistry {
    authored_assets: BTreeMap<AssetGuid, PhysicsMaterial2DData>,
    play_overrides: BTreeMap<AssetGuid, PhysicsMaterial2DData>,
    revision: u64,
}

impl PhysicsMaterial2DRegistry {
    pub fn revision(&self) -> u64 { self.revision }

    pub fn get(&self, guid: AssetGuid) -> Option<PhysicsMaterial2DData> {
        self.play_overrides.get(&guid).or_else(|| self.authored_assets.get(&guid)).copied()
    }

    pub fn get_authored(&self, guid: AssetGuid) -> Option<PhysicsMaterial2DData> {
        self.authored_assets.get(&guid).copied()
    }

    pub fn has_play_override(&self, guid: AssetGuid) -> bool {
        self.play_overrides.contains_key(&guid)
    }

    /// Publish an authored value. Invalid updates withdraw a stale value so the
    /// collider falls back to its own inline coefficients on the next sync.
    pub fn insert(&mut self, guid: AssetGuid, data: PhysicsMaterial2DData) {
        let Some(data) = checked(guid, data) else {
            self.remove(guid);
            return;
        };
        if self.authored_assets.insert(guid, data) != Some(data) {
            self.revision += 1;
        }
    }

    /// Remove an authored value, retaining any independent play-session override.
    pub fn remove(&mut self, guid: AssetGuid) {
        if self.authored_assets.remove(&guid).is_some() {
            self.revision += 1;
        }
    }

    /// Atomically replace a whole import or cooked table without discarding play overrides.
    pub fn replace_authored(&mut self, mut entries: BTreeMap<AssetGuid, PhysicsMaterial2DData>) {
        entries.retain(|&guid, data| {
            let Some(valid) = checked(guid, *data) else { return false };
            *data = valid;
            true
        });
        if self.authored_assets != entries {
            self.authored_assets = entries;
            self.revision += 1;
        }
    }

    pub fn set_play_override(&mut self, guid: AssetGuid, data: PhysicsMaterial2DData) -> Result<(), String> {
        let Some(valid) = checked(guid, data) else {
            return Err("Invalid PhysicsMaterial2D override or empty GUID".into());
        };
        if self.play_overrides.insert(guid, valid) != Some(valid) {
            self.revision += 1;
        }
        Ok(())
    }

    pub fn clear_play_overrides(&mut self) {
        if !self.play_overrides.is_empty() {
            self.play_overrides.clear();
            self.revision += 1;
        }
    }
}

fn checked(guid: AssetGuid, mut data: PhysicsMaterial2DData) -> Option<PhysicsMaterial2DData> {
    normalize_material_guid(Some(guid))?;
    data.validate().ok()?;
    data.friction = data.friction.abs();
    data.restitution = data.restitution.abs();
    Some(data)
}

/// Shared by solver publication and Inspector previews. Absence of the registry,
/// a missing asset and an unbound collider all use the same inline fallback.
pub fn effective_surface_material_2d(
    material: Option<AssetGuid>, friction: f32, restitution: f32, tilemap: bool,
    registry: Option<&PhysicsMaterial2DRegistry>,
) -> PhysicsMaterial2DData {
    if let Some(guid) = normalize_material_guid(material)
        && let Some(shared) = registry.and_then(|r| r.get(guid))
    {
        return shared;
    }
    let (default_f, default_e) = if tilemap {
        (DEFAULT_TILEMAP_FRICTION_2D, DEFAULT_TILEMAP_RESTITUTION_2D)
    } else {
        (DEFAULT_COLLIDER_FRICTION_2D, DEFAULT_COLLIDER_RESTITUTION_2D)
    };
    PhysicsMaterial2DData {
        friction: sanitize_friction_2d(friction, default_f),
        restitution: sanitize_restitution_2d(restitution, default_e),
        friction_combine: PhysicsMaterialCombine2D::Average,
        restitution_combine: PhysicsMaterialCombine2D::Average,
    }
}

#[cfg(feature = "physics-2d")]
pub(crate) fn solver_rule(rule: PhysicsMaterialCombine2D) -> CoefficientCombineRule {
    match rule {
        PhysicsMaterialCombine2D::Average => CoefficientCombineRule::Average,
        PhysicsMaterialCombine2D::Minimum => CoefficientCombineRule::Min,
        PhysicsMaterialCombine2D::Multiply => CoefficientCombineRule::Multiply,
        PhysicsMaterialCombine2D::Maximum => CoefficientCombineRule::Max,
    }
}
