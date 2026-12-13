//! Incoming animation bindings belong to a cut, never to an ordinary copy.
use super::SceneSubtree;
use crate::{AnimationPlayer2D, RuntimeAnimationTarget2D as Target, TransientSceneEntity};
use crate::record_keys::{assign_document_ids, record_id};
use crate::transaction::{InverseOp, SceneOp, TransactionLog, rebind_entity};
use bevy_ecs::prelude::*;
use me_ecs::LocalTransform;
use std::collections::HashMap;

#[derive(Clone, Debug)]
struct Slot {
    owner: Entity,
    slot: u32,
    missing: u64,
    target_index: usize,
}

#[derive(Clone, Debug)]
pub(super) struct CutAnimation {
    deletion: u64,
    active: bool,
    first_spawn: usize,
    slots: Vec<Slot>,
}

impl CutAnimation {
    pub(super) fn rebind(&mut self, remapped: &HashMap<u64, Entity>) {
        for slot in &mut self.slots { rebind_entity(remapped, &mut slot.owner); }
    }
}

fn collect_removed(ops: &[InverseOp], indices: &HashMap<Entity, usize>, slots: &mut Vec<Slot>) {
    for op in ops {
        match op {
            InverseOp::RestorePrefabInstance(instance) => collect_removed(&instance.operations, indices, slots),
            InverseOp::RespawnRemoved(removed) => {
                let (target, incoming) = removed.removed_animation_slots();
                let Some(&target_index) = indices.get(&target) else { continue };
                for &(owner, slot, missing) in incoming {
                    if !indices.contains_key(&owner) { slots.push(Slot { owner, slot, missing, target_index }); }
                }
            }
            _ => {}
        }
    }
}

impl SceneSubtree {
    /// Called only after the Hierarchy cut committed. Never infer a previous
    /// binding by searching the world for a matching Missing ID.
    pub fn remember_cut(&mut self, log: &TransactionLog) {
        let Some(tx) = log.undo_stack.last() else { return };
        let indices = self.source_entities().enumerate().map(|(i, entity)| (entity, i)).collect();
        let mut slots = Vec::new();
        collect_removed(&tx.inverse_ops, &indices, &mut slots);
        self.cut = (!slots.is_empty()).then_some(CutAnimation { deletion: tx.id, active: true, first_spawn: 0, slots });
    }

    pub fn finish_cut(&mut self) { self.cut = None; }

    // Undo followed by an independent deletion of the original is not a cut.
    pub(in crate::transaction) fn set_cut_active(&mut self, transaction: u64, active: bool) {
        if let Some(cut) = &mut self.cut && cut.deletion == transaction { cut.active = active; }
    }

    pub(in crate::transaction) fn prepare_cut_paste(&mut self, world: &World, first_spawn: usize) {
        if let Some(cut) = &mut self.cut {
            if cut.active && self.source_world == Some(world.id()) { cut.first_spawn = first_spawn; }
            else { self.finish_cut(); }
        }
    }

    /// All fallible operations and replay ID restoration have completed. Keep
    /// only the slots actually changed by this paste in its history entry.
    pub(in crate::transaction) fn connect_cut_slots(world: &mut World, ops: &mut [SceneOp], spawned: &[Entity]) {
        for op in ops {
            let SceneOp::PasteSubtree { subtree, .. } = op else { continue };
            if subtree.source_world != Some(world.id()) { continue; }
            let Some(cut) = &mut subtree.cut else { continue };
            let first_spawn = cut.first_spawn;
            cut.slots.retain(|row| {
                let Some(&entity) = spawned.get(first_spawn + row.target_index) else { return false };
                if world.get::<LocalTransform>(entity).is_none() || world.get::<TransientSceneEntity>(row.owner).is_some()
                    || world.get::<AnimationPlayer2D>(row.owner).and_then(|player| player.bindings().get(&row.slot))
                        != Some(&Target::Missing(row.missing))
                { return false; }
                if crate::scene_record_id(world, entity).is_none() { assign_document_ids(world); }
                let target = Target::Entity { entity, stable_id: record_id(world, entity) };
                let Some(mut player) = world.get_mut::<AnimationPlayer2D>(row.owner) else { return false };
                player.set_binding(row.slot, Some(target));
                true
            });
        }
    }

    pub(in crate::transaction) fn disconnect_cut_slots(world: &mut World, ops: &[SceneOp], spawned: &[Entity]) {
        for op in ops {
            let SceneOp::PasteSubtree { subtree, .. } = op else { continue };
            if subtree.source_world != Some(world.id()) { continue; }
            let Some(cut) = &subtree.cut else { continue };
            for row in &cut.slots {
                if let Some(&created) = spawned.get(cut.first_spawn + row.target_index)
                    && let Some(mut player) = world.get_mut::<AnimationPlayer2D>(row.owner)
                    && matches!(player.bindings().get(&row.slot), Some(Target::Entity { entity, .. }) if *entity == created)
                {
                    player.set_binding(row.slot, Some(Target::Missing(row.missing)));
                }
            }
        }
    }
}
