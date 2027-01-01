//! Transaction helpers for Wave 11 terrain and baked lightmap components:
//! `Terrain3D` and `BakedLightmap3D`.

use super::component_op::{apply_component, restore_component, validate_if_some};
use super::{InverseOp, TxError};
use crate::terrain_runtime::TerrainColliderSync3D;
use me_ecs::{Entity, World};
use me_render::{BakedLightmap3D, MAX_TERRAIN_RESOLUTION, MIN_TERRAIN_RESOLUTION, Terrain3D};

pub(super) fn is_valid_terrain(terrain: &Terrain3D) -> bool {
    let finite_pos = |v: f32| v.is_finite() && v > 0.0;
    let res_ok = (MIN_TERRAIN_RESOLUTION..=MAX_TERRAIN_RESOLUTION).contains(&terrain.resolution);
    let expected_len = (terrain.resolution as usize).saturating_mul(terrain.resolution as usize);
    let heights_ok = terrain.heights.is_empty()
        || (terrain.heights.len() == expected_len && terrain.heights.iter().all(|h| h.is_finite()));
    let splats_ok = terrain.splat_weights.is_empty() || terrain.splat_weights.len() == expected_len;
    let layers_ok = terrain.layers.iter().all(|l| {
        l.albedo_color.iter().all(|c| c.is_finite())
            && l.roughness.is_finite()
            && l.metallic.is_finite()
            && l.tiling.iter().all(|t| t.is_finite() && *t > 0.0)
            && l.height_blend_sharpness.is_finite()
    });
    finite_pos(terrain.size_x)
        && finite_pos(terrain.size_z)
        && finite_pos(terrain.max_height)
        && terrain.lod_distance_scale.is_finite()
        && terrain.lod_distance_scale > 0.0
        && terrain.skirt_depth.is_finite()
        && terrain.skirt_depth >= 0.0
        && res_ok
        && heights_ok
        && splats_ok
        && layers_ok
}

pub(super) fn changed_terrain(previous: Option<&Terrain3D>, next: Option<&Terrain3D>) -> Result<bool, TxError> {
    validate_if_some(previous, next, is_valid_terrain, TxError::InvalidTerrain3D)
}

pub(super) fn apply_terrain(world: &mut World, bits: u64, value: Option<&Terrain3D>) -> Result<InverseOp, TxError> {
    apply_component(world, bits, value, changed_terrain, restore_terrain, |e, p| InverseOp::RestoreTerrain3D(e, p.map(Box::new)))
}

pub(super) fn restore_terrain(world: &mut World, entity: Entity, value: Option<Terrain3D>) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        // Invalidate terrain collider sync so physics immediately re-syncs on the next step.
        owner.remove::<TerrainColliderSync3D>();
        if let Some(terrain) = value {
            owner.insert(terrain);
        } else {
            owner.remove::<Terrain3D>();
            #[cfg(feature = "physics-3d")]
            if matches!(
                owner.get::<me_physics::ColliderGeometry3D>(),
                Some(me_physics::ColliderGeometry3D::HeightField { .. })
            ) {
                owner.remove::<me_physics::ColliderGeometry3D>();
            }
        }
    }
}

pub(super) fn is_valid_baked_lightmap(lm: &BakedLightmap3D) -> bool {
    lm.uv_scale.iter().all(|v| v.is_finite())
        && lm.uv_offset.iter().all(|v| v.is_finite())
        && lm.intensity.is_finite()
        && lm.intensity >= 0.0
        && lm.mode <= 1
}

pub(super) fn changed_baked_lightmap(previous: Option<&BakedLightmap3D>, next: Option<&BakedLightmap3D>) -> Result<bool, TxError> {
    validate_if_some(previous, next, is_valid_baked_lightmap, TxError::InvalidBakedLightmap3D)
}

pub(super) fn apply_baked_lightmap(world: &mut World, bits: u64, value: Option<BakedLightmap3D>) -> Result<InverseOp, TxError> {
    apply_component(world, bits, value.as_ref(), changed_baked_lightmap, restore_baked_lightmap, InverseOp::RestoreBakedLightmap3D)
}

pub(super) fn restore_baked_lightmap(world: &mut World, entity: Entity, value: Option<BakedLightmap3D>) {
    restore_component(world, entity, value);
}
