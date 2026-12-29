//! Conversion between scene-local script references and live generation-checked handles.

use super::{EntityRecord, SceneAsset};
use me_asset::ScriptAssetIndex;
use me_ecs::Entity;
use me_script::model::{ScriptComponents, ScriptEntityRef, ScriptFieldValue, ScriptSlot};
use std::collections::HashSet;

impl EntityRecord {
    pub fn has_scripts(&self) -> bool { !self.scripts.is_empty() || self.scripts_next_slot_id.is_some() }

    pub(super) fn capture_scripts(&mut self, scripts: &ScriptComponents, target_id: impl Fn(Entity) -> Option<u64>) {
        self.scripts.clone_from(&scripts.slots);
        self.scripts_next_slot_id = sparse_next_id(&self.scripts, scripts.next_slot_id);
        for reference in references_mut(&mut self.scripts) {
            if let ScriptEntityRef::Bound { entity_bits, stable_id } = *reference {
                *reference = Entity::try_from_bits(entity_bits).and_then(&target_id)
                    .map_or(ScriptEntityRef::Missing(stable_id), ScriptEntityRef::Entity);
            }
        }
    }

    pub(super) fn resolve_scripts(&self, resolve: impl Fn(u64) -> ScriptEntityRef) -> Option<ScriptComponents> {
        if !self.has_scripts() { return None; }
        let mut scripts = ScriptComponents::from_slots(self.scripts.clone(), self.scripts_next_slot_id.unwrap_or_default());
        for reference in scripts.entity_refs_mut() {
            if let ScriptEntityRef::Entity(id) | ScriptEntityRef::Bound { stable_id: id, .. } = *reference {
                *reference = resolve(id);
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

#[cfg(all(test, feature = "ron-format"))]
#[test]
fn script_snapshot_and_scene_formats_preserve_reference_identity() {
    use super::{capture_scene_document, capture_scene_snapshot, decode_scene_bin, decode_scene_ron, encode_scene_bin, restore_scene_snapshot};
    use crate::SceneName;
    use me_base::AssetGuid;
    use me_ecs::{LocalTransform, SceneRecordId, World};
    use me_script::ScriptFieldEntry;

    let mut world = World::new();
    let target = world.spawn((LocalTransform::IDENTITY, SceneName("Reference".into()), SceneRecordId(202))).id();
    world.spawn((LocalTransform::IDENTITY, SceneName("Reference".into()), SceneRecordId(303)));
    let asset = ScriptFieldValue::AssetRef { guid: Some(AssetGuid([7; 16])), path: "assets/Reference.wav".into() };
    let missing = ScriptFieldValue::EntityRef(ScriptEntityRef::Missing(404));
    let owner = world.spawn((LocalTransform::IDENTITY, SceneRecordId(101), ScriptComponents::from_slots(vec![
        ScriptSlot { slot_id: 1, fields: vec![
            ScriptFieldEntry { name: "target".into(), value: ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(target, 202)) },
            ScriptFieldEntry { name: "asset".into(), value: asset.clone() },
            ScriptFieldEntry { name: "missing".into(), value: missing.clone() },
        ], ..Default::default() },
    ], 2))).id();

    let snapshot = capture_scene_snapshot(&mut world, "Script references");
    let document = capture_scene_document(&mut world, "Script references");
    let from_bin = decode_scene_bin(&encode_scene_bin(&document).unwrap()).unwrap();
    let from_ron = decode_scene_ron(&ron::to_string(&document).unwrap()).unwrap();
    for (scene, owner_id, target_id) in [
        (snapshot, owner.to_bits(), target.to_bits()), (from_bin, 101, 202), (from_ron, 101, 202),
    ] {
        let owner_record = scene.entities.iter().find(|record| record.stable_id == owner_id).unwrap();
        assert_eq!(owner_record.scripts[0].fields[0].value, ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(target_id)));
        let mut restored = World::new();
        restored.spawn_empty();
        let live = restore_scene_snapshot(&mut restored, &scene);
        let target = live[&target_id];
        assert_eq!(crate::scene_record_id(&restored, live[&owner_id]), Some(101));
        assert_eq!(crate::scene_record_id(&restored, target), Some(202));
        let fields = &restored.get::<ScriptComponents>(live[&owner_id]).unwrap().slots[0].fields;
        assert_eq!(fields[0].value, ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(target, 202)));
        assert_eq!(fields[1].value, asset);
        assert_eq!(fields[2].value, missing);
    }
}
