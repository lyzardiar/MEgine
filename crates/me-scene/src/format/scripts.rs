//! Conversion between scene-local script references and live generation-checked handles.

use super::{EntityRecord, SceneAsset};
use me_asset::ScriptAssetIndex;
use me_ecs::Entity;
use me_script::model::{ScriptComponents, ScriptEntityRef, ScriptSlot};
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
    slots.iter_mut().flat_map(|slot| &mut slot.fields).flat_map(|field| field.value.entity_refs_mut())
}

#[cfg(test)]
#[test]
fn pre_b33_script_field_archives_decode_as_scalar_values() {
    use me_base::AssetGuid;
    use me_script::ScriptFieldValue;
    use rkyv::{Archived, Archive, Serialize, from_bytes, rancor::Error, to_bytes};
    use std::mem::{align_of, size_of};

    // Keep the original discriminant order and payloads of .mscene.bin script fields.
    #[derive(Archive, Serialize)]
    enum LegacyField {
        Bool(bool),
        I32(i32),
        F32(f32),
        Vec2([f32; 2]),
        Vec3([f32; 3]),
        Color([f32; 4]),
        Str(String),
        EntityRef(ScriptEntityRef),
        AssetRef { guid: Option<AssetGuid>, path: String },
    }

    assert_eq!(size_of::<Archived<LegacyField>>(), size_of::<Archived<ScriptFieldValue>>());
    assert_eq!(align_of::<Archived<LegacyField>>(), align_of::<Archived<ScriptFieldValue>>());
    let guid = Some(AssetGuid([7; 16]));
    let path = "assets/reference.with-a-long-path.wav";
    let reference = ScriptEntityRef::Missing(404);
    let legacy = vec![LegacyField::Bool(true), LegacyField::I32(-2), LegacyField::F32(0.25), LegacyField::Vec2([1.0, 2.0]),
        LegacyField::Vec3([1.0, 2.0, 3.0]), LegacyField::Color([0.1, 0.2, 0.3, 1.0]), LegacyField::Str(path.into()),
        LegacyField::EntityRef(reference), LegacyField::AssetRef { guid, path: path.into() }];
    let bytes = to_bytes::<Error>(&legacy).unwrap();
    assert_eq!(from_bytes::<Vec<ScriptFieldValue>, Error>(&bytes).unwrap(), vec![
        ScriptFieldValue::Bool(true), ScriptFieldValue::I32(-2), ScriptFieldValue::F32(0.25), ScriptFieldValue::Vec2([1.0, 2.0]),
        ScriptFieldValue::Vec3([1.0, 2.0, 3.0]), ScriptFieldValue::Color([0.1, 0.2, 0.3, 1.0]), ScriptFieldValue::Str(path.into()),
        ScriptFieldValue::EntityRef(reference), ScriptFieldValue::AssetRef { guid, path: path.into() },
    ]);
}

#[cfg(all(test, feature = "ron-format"))]
#[test]
fn script_snapshot_and_scene_formats_preserve_reference_identity() {
    use super::{capture_scene_document, capture_scene_snapshot, decode_scene_bin, decode_scene_ron, encode_scene_bin, restore_scene_snapshot};
    use crate::SceneName;
    use me_base::AssetGuid;
    use me_ecs::{LocalTransform, SceneRecordId, World};
    use me_script::{ScriptAssetItem, ScriptFieldEntry, ScriptFieldValue};

    let mut world = World::new();
    let target = world.spawn((LocalTransform::IDENTITY, SceneName("Reference".into()), SceneRecordId(202))).id();
    world.spawn((LocalTransform::IDENTITY, SceneName("Reference".into()), SceneRecordId(303)));
    let asset = ScriptFieldValue::AssetRef { guid: Some(AssetGuid([7; 16])), path: "assets/Reference.wav".into() };
    let missing = ScriptFieldValue::EntityRef(ScriptEntityRef::Missing(404));
    let assets = ScriptFieldValue::AssetList(vec![ScriptAssetItem { guid: Some(AssetGuid([7; 16])), path: "assets/Reference.wav".into() }, ScriptAssetItem { guid: None, path: String::new() }]);
    let owner = world.spawn((LocalTransform::IDENTITY, SceneRecordId(101), ScriptComponents::from_slots(vec![
        ScriptSlot { slot_id: 1, fields: vec![
            ScriptFieldEntry { name: "target".into(), value: ScriptFieldValue::EntityRef(ScriptEntityRef::bind_stable(target, 202)) },
            ScriptFieldEntry { name: "asset".into(), value: asset.clone() },
            ScriptFieldEntry { name: "missing".into(), value: missing.clone() },
            ScriptFieldEntry { name: "targets".into(), value: ScriptFieldValue::EntityList(vec![
                ScriptEntityRef::bind_stable(target, 202), ScriptEntityRef::Unassigned, ScriptEntityRef::Missing(404),
            ]) },
            ScriptFieldEntry { name: "assets".into(), value: assets.clone() },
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
        assert_eq!(fields[3].value.entity_refs(), &[ScriptEntityRef::bind_stable(target, 202), ScriptEntityRef::Unassigned, ScriptEntityRef::Missing(404)]);
        assert_eq!(fields[4].value, assets);
    }
}
