//! Transaction helpers for Wave 8 3D rendering components:
//! `WaterSurface3D`, `FoliageSway3D`, and `InstancedFoliage3D`.

use super::component_op::simple_component_tx;
use super::{InverseOp, TxError};
use me_ecs::{Entity, World};
use me_render::{FoliageSway3D, InstancedFoliage3D, WaterSurface3D};

simple_component_tx!(eq_boxed changed_water, apply_water, restore_water, WaterSurface3D, RestoreWaterSurface3D);
simple_component_tx!(eq_boxed changed_foliage_sway, apply_foliage_sway, restore_foliage_sway, FoliageSway3D, RestoreFoliageSway3D);
simple_component_tx!(eq_boxed changed_instanced_foliage, apply_instanced_foliage, restore_instanced_foliage, InstancedFoliage3D, RestoreInstancedFoliage3D);
