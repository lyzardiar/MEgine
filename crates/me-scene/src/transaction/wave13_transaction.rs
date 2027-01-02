//! Transaction helpers for Wave 13 components: `NetworkObject3D`, `NetworkTransform3D`.

use super::component_op::simple_component_tx;
use super::{InverseOp, TxError};
use crate::{NetworkObject3D, NetworkTransform3D};
use me_ecs::{Entity, World};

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

simple_component_tx!(some_boxed changed_network_object, dry_network_object, apply_network_object, restore_network_object, NetworkObject3D, RestoreNetworkObject3D, TxError::InvalidNetworkObject3D, is_valid_net_object, ());
simple_component_tx!(some_boxed changed_network_transform, dry_network_transform, apply_network_transform, restore_network_transform, NetworkTransform3D, RestoreNetworkTransform3D, TxError::InvalidNetworkTransform3D, is_valid_net_transform, ());
