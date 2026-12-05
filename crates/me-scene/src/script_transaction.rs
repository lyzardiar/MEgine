//! Full script slot snapshots for editing, replay, and entity rebinding.

use super::{InverseOp, TxError, rebind_entity};
use me_ecs::{DetectChangesMut, Entity, World, bevy_ecs::{query::Without, world::EntityWorldMut}};
use me_script::model::{ScriptComponents, ScriptEntityRef, ScriptFieldValue};
use std::collections::{HashMap, HashSet};

pub(super) fn validate(world: &World, bits: u64, after: &ScriptComponents) -> Result<Entity, TxError> {
    let entity = Entity::try_from_bits(bits).filter(|&entity| world.get_entity(entity).is_ok()).ok_or(TxError::UnknownEntity(bits))?;
    let mut ids = HashSet::with_capacity(after.slots.len());
    if !after.slots.iter().all(|slot| slot.slot_id != 0 && ids.insert(slot.slot_id)) {
        return Err(TxError::InvalidScriptSlotIds);
    }
    Ok(entity)
}

pub(super) fn apply(world: &mut World, bits: u64, before: &ScriptComponents, after: &ScriptComponents) -> Result<InverseOp, TxError> {
    let entity = validate(world, bits, after)?;
    let live = world.entity_mut(entity);
    let water_mark = next_id(&live);
    let before = ScriptComponents::from_slots(before.slots.clone(), before.next_slot_id.max(water_mark));
    let after = ScriptComponents::from_slots(after.slots.clone(), after.next_slot_id.max(before.next_slot_id));
    write(live, after);
    Ok(InverseOp::RestoreScripts(entity, before))
}

pub(super) fn restore(world: &mut World, entity: Entity, mut scripts: ScriptComponents, rollback: bool) {
    if let Ok(live) = world.get_entity_mut(entity) {
        if !rollback { scripts.next_slot_id = scripts.next_slot_id.max(next_id(&live)); }
        write(live, scripts);
    }
}

fn next_id(entity: &EntityWorldMut<'_>) -> u32 {
    entity.get::<ScriptComponents>().map_or(1, |scripts| scripts.next_slot_id.max(ScriptComponents::inferred_next_slot_id(&scripts.slots)))
}

fn write(mut entity: EntityWorldMut<'_>, scripts: ScriptComponents) {
    if scripts.slots.is_empty() && scripts.next_slot_id == 1 {
        entity.remove::<ScriptComponents>();
    } else {
        entity.insert(scripts);
    }
}

pub(super) fn rebind_scripts(scripts: &mut ScriptComponents, entities: &HashMap<u64, Entity>) -> bool {
    let mut changed = false;
    for reference in scripts.entity_refs_mut() {
        if let ScriptEntityRef::Bound { entity_bits, stable_id } = *reference && let Some(&entity) = entities.get(&entity_bits) {
            *reference = ScriptEntityRef::bind_stable(entity, stable_id);
            changed = true;
        }
    }
    changed
}

pub(super) fn rebind_world_scripts(world: &mut World, entities: &HashMap<u64, Entity>) {
    if entities.is_empty() { return; }
    for mut scripts in world.query::<&mut ScriptComponents>().iter_mut(world) {
        if rebind_scripts(scripts.bypass_change_detection(), entities) { scripts.set_changed(); }
    }
}

#[derive(Clone, Debug)]
pub(super) struct RemovedScriptReference {
    owner: Entity,
    slot_id: u32,
    field_index: usize,
    stable_id: u64,
}

impl RemovedScriptReference {
    pub(super) fn detach(world: &mut World, target: Entity) -> Vec<Self> {
        let mut references = Vec::new();
        let target_bits = target.to_bits();
        for (owner, mut scripts) in world.query_filtered::<(Entity, &mut ScriptComponents), Without<crate::TransientSceneEntity>>().iter_mut(world) {
            if owner == target { continue; }
            let count_before = references.len();
            for slot in &mut scripts.bypass_change_detection().slots {
                for (field_index, field) in slot.fields.iter_mut().enumerate() {
                    if let ScriptFieldValue::EntityRef(ScriptEntityRef::Bound { entity_bits, stable_id }) = field.value && entity_bits == target_bits {
                        references.push(Self { owner, slot_id: slot.slot_id, field_index, stable_id });
                        field.value = ScriptFieldValue::EntityRef(ScriptEntityRef::Missing(stable_id));
                    }
                }
            }
            if references.len() != count_before { scripts.set_changed(); }
        }
        references
    }

    pub(super) fn restore(self, world: &mut World, target: Entity) {
        let Some(mut scripts) = world.get_mut::<ScriptComponents>(self.owner) else { return };
        let field = scripts.bypass_change_detection().slots.iter_mut().find(|slot| slot.slot_id == self.slot_id)
            .and_then(|slot| slot.fields.get_mut(self.field_index));
        if let Some(field) = field && field.value == ScriptFieldValue::EntityRef(ScriptEntityRef::Missing(self.stable_id)) {
            field.value = ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(target, self.stable_id));
            scripts.set_changed();
        }
    }

    pub(super) fn rebind(&mut self, entities: &HashMap<u64, Entity>) { rebind_entity(entities, &mut self.owner); }
}
