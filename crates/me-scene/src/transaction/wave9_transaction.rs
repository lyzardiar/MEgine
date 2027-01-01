//! Transaction helpers for Wave 9 3D rendering components: `AdvancedPbr3D`.

use super::component_op::{apply_component, restore_component, validate_if_some};
use super::{InverseOp, TxError};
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
    validate_if_some(previous, next, is_valid_advanced_pbr, TxError::InvalidAdvancedPbr3D)
}

pub(super) fn apply_advanced_pbr(
    world: &mut World,
    bits: u64,
    pbr: Option<&AdvancedPbr3D>,
) -> Result<InverseOp, TxError> {
    apply_component(
        world,
        bits,
        pbr,
        changed_advanced_pbr,
        restore_advanced_pbr,
        |e, prev| InverseOp::RestoreAdvancedPbr3D(e, prev.map(Box::new)),
    )
}

pub(super) fn restore_advanced_pbr(world: &mut World, entity: Entity, pbr: Option<AdvancedPbr3D>) {
    restore_component(world, entity, pbr);
}
