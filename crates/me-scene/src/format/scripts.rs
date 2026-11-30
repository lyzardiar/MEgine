//! Conversion between scene-local script references and live generation-checked handles.

use super::{EntityRecord, SceneAsset};
use me_asset::ScriptAssetIndex;
use me_ecs::{Entity, LocalTransform, World};
use me_script::model::{ScriptComponents, ScriptEntityRef, ScriptFieldValue, ScriptSlot};
use std::collections::HashSet;

impl EntityRecord {
    pub(super) fn has_scripts(&self) -> bool { !self.scripts.is_empty() || self.scripts_next_slot_id.is_some() }

    pub(super) fn capture_scripts(&mut self, world: &World, scripts: &ScriptComponents) {
        self.scripts.clone_from(&scripts.slots);
        self.scripts_next_slot_id = sparse_next_id(&self.scripts, scripts.next_slot_id);
        for reference in references_mut(&mut self.scripts) {
            if let ScriptEntityRef::Bound { stable_id, .. } = *reference {
                *reference = reference.target(world).filter(|&target| world.get::<LocalTransform>(target).is_some())
                    .map_or(ScriptEntityRef::Missing(stable_id), |target| ScriptEntityRef::Entity(target.to_bits()));
            }
        }
    }

    pub(super) fn resolve_scripts(&self, resolve: impl Fn(u64) -> Option<Entity>) -> Option<ScriptComponents> {
        if !self.has_scripts() { return None; }
        let mut scripts = ScriptComponents::from_slots(self.scripts.clone(), self.scripts_next_slot_id.unwrap_or_default());
        for reference in scripts.entity_refs_mut() {
            if let ScriptEntityRef::Entity(id) | ScriptEntityRef::Bound { stable_id: id, .. } = *reference {
                *reference = resolve(id).map_or(ScriptEntityRef::Missing(id), |entity| ScriptEntityRef::bind_stable(entity, id));
            }
        }
        Some(scripts)
    }
}

impl SceneAsset {
    /// Refresh path hints after an explicit save request using a fresh project asset index.
    /// Unresolved or conflicting identities and all authored field entries are preserved.
    pub fn refresh_script_paths(&mut self, assets: &ScriptAssetIndex) -> usize {
        let mut changed = 0;
        for slot in self.entities.iter_mut().flat_map(|record| &mut record.scripts) {
            if let Some(path) = slot.script_guid.and_then(|guid| assets.path_of(guid)) && slot.script_path != path {
                slot.script_path = path.to_owned();
                changed += 1;
            }
        }
        changed
    }

    pub(super) fn normalize_script_records(&mut self) {
        if !self.entities.iter().any(EntityRecord::has_scripts) { return; }
        let ids: HashSet<_> = self.entities.iter().map(|record| record.stable_id).collect();
        for record in &mut self.entities {
            record.scripts_next_slot_id = sparse_next_id(&record.scripts, record.scripts_next_slot_id.unwrap_or_default());
            for reference in references_mut(&mut record.scripts) {
                if let ScriptEntityRef::Entity(id) | ScriptEntityRef::Bound { stable_id: id, .. } = *reference {
                    *reference = if ids.contains(&id) { ScriptEntityRef::Entity(id) } else { ScriptEntityRef::Missing(id) };
                }
            }
        }
    }
}

fn sparse_next_id(slots: &[ScriptSlot], next_slot_id: u32) -> Option<u32> {
    (next_slot_id > ScriptComponents::inferred_next_slot_id(slots)).then_some(next_slot_id)
}

fn references_mut(slots: &mut [ScriptSlot]) -> impl Iterator<Item = &mut ScriptEntityRef> {
    slots.iter_mut().flat_map(|slot| &mut slot.fields).filter_map(|field| match &mut field.value {
        ScriptFieldValue::EntityRef(reference) => Some(reference),
        _ => None,
    })
}
