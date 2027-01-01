//! Transaction helpers for Wave 9 3D rendering components: `AdvancedPbr3D`.

use super::{InverseOp, TxError, entity_from_bits};
use me_ecs::{Entity, World};
use me_render::AdvancedPbr3D;

pub(super) fn is_valid_advanced_pbr(pbr: &AdvancedPbr3D) -> bool {
    let in_range = |v: f32, min: f32, max: f32| v.is_finite() && (min..=max).contains(&v);
    in_range(pbr.clearcoat, 0.0, 1.0)
        && in_range(pbr.clearcoat_roughness, 0.04, 1.0)
        && pbr.subsurface_color.into_iter().all(|c| in_range(c, 0.0, 1.0))
        && in_range(pbr.subsurface_strength, 0.0, 1.0)
        && in_range(pbr.subsurface_wrap, 0.0, 1.0)
        && in_range(pbr.subsurface_thickness, 0.05, 10.0)
        && in_range(pbr.anisotropy, -1.0, 1.0)
        && pbr.anisotropy_rotation.is_finite()
}

pub(super) fn changed_advanced_pbr(
    previous: Option<&AdvancedPbr3D>,
    next: Option<&AdvancedPbr3D>,
) -> Result<bool, TxError> {
    if next.is_some_and(|value| !is_valid_advanced_pbr(value)) {
        return Err(TxError::InvalidAdvancedPbr3D);
    }
    Ok(previous != next)
}

pub(super) fn apply_advanced_pbr(
    world: &mut World,
    bits: u64,
    pbr: Option<&AdvancedPbr3D>,
) -> Result<InverseOp, TxError> {
    let entity = entity_from_bits(bits)?;
    if !crate::format::authored_scene_entity(world, entity) {
        return Err(TxError::UnknownEntity(bits));
    }
    let previous = world.get::<AdvancedPbr3D>(entity);
    if !changed_advanced_pbr(previous, pbr)? {
        return Ok(InverseOp::Noop);
    }
    let previous = previous.copied().map(Box::new);
    restore_advanced_pbr(world, entity, pbr.copied());
    Ok(InverseOp::RestoreAdvancedPbr3D(entity, previous))
}

pub(super) fn restore_advanced_pbr(
    world: &mut World,
    entity: Entity,
    pbr: Option<AdvancedPbr3D>,
) {
    if let Ok(mut owner) = world.get_entity_mut(entity) {
        if let Some(pbr) = pbr {
            owner.insert(pbr);
        } else {
            owner.remove::<AdvancedPbr3D>();
        }
    }
}
