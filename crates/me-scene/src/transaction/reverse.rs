use super::{InverseOp, PatchEffects, apply_inverse_op, camera_follow, camera_stack, joint_bindings, record_id, script_transaction};
use bevy_ecs::prelude::{Entity, World};
use std::collections::HashMap;

pub(super) fn reverse_ops(world: &mut World, inverses: impl IntoIterator<Item = InverseOp, IntoIter: DoubleEndedIterator>, mut effects: Option<&mut PatchEffects>) -> HashMap<u64, Entity> {
    let mut remapped = HashMap::new();
    let mut stable_ids = HashMap::new();
    let mut pending: Vec<_> = inverses.into_iter().collect();
    while let Some(mut inverse) = pending.pop() {
        if let InverseOp::RestorePrefabInstance(instance) = inverse {
            pending.extend(instance.operations);
            continue;
        }
        inverse.rebind(&remapped, &stable_ids);
        if let InverseOp::PatchTileCells(entity, edits) = inverse {
            if let Some(effects) = &mut effects {
                effects.write_inverse(world, entity, &edits).expect("preflighted inverse Tilemap patch");
            }
            continue;
        }
        if let Some((before, restored)) = apply_inverse_op(world, inverse, effects.is_none()) {
            remapped.insert(before.to_bits(), restored);
            stable_ids.insert(record_id(world, restored), restored);
        }
    }
    stable_ids.retain(|_, &mut entity| world.get_entity(entity).is_ok());
    joint_bindings::rebind_world(world, &remapped, &stable_ids);
    script_transaction::rebind_world_scripts(world, &remapped);
    camera_follow::rebind_world(world, &remapped);
    camera_stack::rebind_world(world, &remapped);
    crate::format::virtual_camera::rebind_world(world, &remapped);
    crate::format::lod_group::rebind_world(world, &remapped);
    crate::format::composite_2d::rebind_world(world, &remapped);
    remapped
}
