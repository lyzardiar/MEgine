//! Transaction helpers for Wave 13 components: `NetworkObject3D`, `NetworkTransform3D`.

use super::component_op::{apply_component, dry_component, restore_component, validate_if_some};
use super::{InverseOp, TxError};
use crate::{NetworkObject3D, NetworkTransform3D};
use me_ecs::{Entity, World};
use std::collections::{HashMap, HashSet};

fn is_valid_net_object(obj: &NetworkObject3D) -> bool {
    obj.sync_interval_secs.is_finite() && obj.sync_interval_secs > 0.0
}

fn is_valid_net_transform(nt: &NetworkTransform3D) -> bool {
    nt.interpolation_delay_secs.is_finite()
        && nt.interpolation_delay_secs >= 0.0
        && nt.reconciliation_threshold.is_finite()
        && nt.reconciliation_threshold >= 0.0
        && nt.position_threshold.is_finite()
        && nt.position_threshold >= 0.0
        && nt.rotation_threshold_deg.is_finite()
        && (0.0..=180.0).contains(&nt.rotation_threshold_deg)
}

macro_rules! wave13_ops {
    ($dry_fn:ident, $apply_fn:ident, $restore_fn:ident, $ty:ty, $inv:ident, $err:expr, $valid:expr) => {
        pub(super) fn $dry_fn(
            world: &World, despawned: &HashSet<Entity>, staged: &mut HashMap<Entity, Option<$ty>>,
            bits: u64, next: Option<&$ty>,
        ) -> Result<bool, TxError> {
            dry_component(world, despawned, staged, bits, next, |p, n| validate_if_some(p, n, $valid, $err))
        }

        pub(super) fn $apply_fn(world: &mut World, bits: u64, next: Option<&$ty>) -> Result<InverseOp, TxError> {
            apply_component(world, bits, next, |p, n| validate_if_some(p, n, $valid, $err), $restore_fn, |e, p| InverseOp::$inv(e, p.map(Box::new)))
        }

        pub(super) fn $restore_fn(world: &mut World, entity: Entity, value: Option<$ty>) {
            restore_component(world, entity, value);
        }
    };
}

wave13_ops!(dry_network_object, apply_network_object, restore_network_object, NetworkObject3D, RestoreNetworkObject3D, TxError::InvalidNetworkObject3D, is_valid_net_object);
wave13_ops!(dry_network_transform, apply_network_transform, restore_network_transform, NetworkTransform3D, RestoreNetworkTransform3D, TxError::InvalidNetworkTransform3D, is_valid_net_transform);
