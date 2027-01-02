//! Transaction helpers for Wave 9 3D rendering components: `AdvancedPbr3D`.

use super::component_op::simple_component_tx;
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

simple_component_tx!(some_boxed changed_advanced_pbr, dry_advanced_pbr, apply_advanced_pbr, restore_advanced_pbr, AdvancedPbr3D, RestoreAdvancedPbr3D, TxError::InvalidAdvancedPbr3D, is_valid_advanced_pbr, ());
