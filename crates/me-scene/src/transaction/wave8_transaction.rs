//! Transaction helpers for Wave 8 3D rendering components:
//! `WaterSurface3D`, `FoliageSway3D`, and `InstancedFoliage3D`.

use super::component_op::{apply_component, restore_component};
use super::{InverseOp, TxError};
use me_ecs::{Entity, World};
use me_render::{FoliageSway3D, InstancedFoliage3D, WaterSurface3D};

macro_rules! wave8_ops {
    ($changed:ident, $apply:ident, $restore:ident, $ty:ty, $inv:ident) => {
        pub(super) fn $changed(previous: Option<&$ty>, next: Option<&$ty>) -> bool {
            previous != next
        }

        pub(super) fn $apply(world: &mut World, bits: u64, next: Option<&$ty>) -> Result<InverseOp, TxError> {
            apply_component(
                world,
                bits,
                next,
                |p, n| Ok($changed(p, n)),
                $restore,
                |e, prev| InverseOp::$inv(e, prev.map(Box::new)),
            )
        }

        pub(super) fn $restore(world: &mut World, entity: Entity, value: Option<$ty>) {
            restore_component(world, entity, value);
        }
    };
}

wave8_ops!(changed_water, apply_water, restore_water, WaterSurface3D, RestoreWaterSurface3D);
wave8_ops!(changed_foliage_sway, apply_foliage_sway, restore_foliage_sway, FoliageSway3D, RestoreFoliageSway3D);
wave8_ops!(changed_instanced_foliage, apply_instanced_foliage, restore_instanced_foliage, InstancedFoliage3D, RestoreInstancedFoliage3D);
