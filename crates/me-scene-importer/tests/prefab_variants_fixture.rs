use me_scene_importer::load_scene_ron;
use me_asset::{AssetMeta, ImporterKind};
use me_scene::{CanvasEntityBinding, PrefabAsset, PrefabSourceRef};
use ron::value::RawValue;
use serde::Deserialize;
use std::{collections::HashSet, fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Variant {
    schema_version: u32,
    name: String,
    base: PrefabSourceRef,
    patches: Vec<Patch>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    source_entity_id: u64,
    fields: Vec<Field>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    key: String,
    op: Operation,
}

#[derive(Deserialize)]
enum Operation {
    Set(Box<RawValue>),
}

#[test]
fn six_instances_use_sparse_sources_and_keep_member_references_local() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/prefab-variants");
    let read = |relative| fs::read_to_string(root.join(relative)).unwrap();
    let meta = |relative| ron::from_str::<AssetMeta>(&read(relative)).unwrap();
    let base_meta = meta("Prefabs/B.prefab.ron.meta");
    let v1_meta = meta("Prefabs/V1.prefab.ron.meta");
    let v2_meta = meta("Prefabs/V2.prefab.ron.meta");
    let scene_meta = meta("scenes/SixInstances.mscene.ron.meta");
    let truth_meta = meta("repros/pv-truth.json.meta");
    let all = [&base_meta, &v1_meta, &v2_meta, &scene_meta, &truth_meta];
    assert_eq!(all.iter().map(|m| m.guid).collect::<HashSet<_>>().len(), 5);
    assert_eq!(all.map(|m| m.importer), [ImporterKind::Prefab, ImporterKind::Prefab, ImporterKind::Prefab, ImporterKind::Scene, ImporterKind::Raw]);

    let base: PrefabAsset = ron::from_str(&read("Prefabs/B.prefab.ron")).unwrap();
    assert_eq!(base.entities.iter().map(|record| (record.stable_id, record.parent_id)).collect::<Vec<_>>(), [(10, None), (11, Some(10)), (12, Some(10))]);
    assert_eq!(base.entities[1].ui_image.as_ref().unwrap().color, [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(base.entities[2].ui_slider.as_ref().unwrap().target_graphic, CanvasEntityBinding::Entity(11));

    for (name, key) in [("V1", "ui_image.color"), ("V2", "tag")] {
        let text = fs::read_to_string(root.join(format!("Prefabs/{name}.prefab.ron"))).unwrap();
        let variant: Variant = ron::from_str(&text).unwrap();
        assert_eq!(variant.name, name);
        assert_eq!(variant.schema_version, base.schema_version);
        assert_eq!(variant.base.guid, Some(base_meta.guid));
        assert_eq!(variant.base.path, "assets/prefab-variants/Prefabs/B.prefab.ron");
        let [patch] = variant.patches.as_slice() else { panic!("{name}: expected one patched member") };
        assert_eq!(patch.source_entity_id, 11);
        let [field] = patch.fields.as_slice() else { panic!("{name}: expected one field") };
        assert_eq!(field.key, key);
        let Operation::Set(value) = &field.op;
        if name == "V1" {
            assert_eq!(ron::from_str::<[f32; 4]>(value.get_ron()).unwrap(), [0.0, 1.0, 0.0, 1.0]);
        } else {
            assert_eq!(ron::from_str::<String>(value.get_ron()).unwrap(), "VariantTwoGraphic");
        }
    }

    let scene = load_scene_ron(&root.join("scenes/SixInstances.mscene.ron")).unwrap();
    assert_eq!(scene.entities.len(), 20);
    let find = |id| scene.entities.iter().find(|record| record.stable_id == id).unwrap();
    let direct_sources = [
        (base_meta.guid, "B"), (v1_meta.guid, "V1"), (v1_meta.guid, "V1"),
        (v1_meta.guid, "V1"), (v2_meta.guid, "V2"), (v2_meta.guid, "V2"),
    ];
    for (index, (guid, source)) in direct_sources.into_iter().enumerate() {
        let root_id = (index as u64 + 1) * 100;
        let root = find(root_id);
        let graphic = find(root_id + 1);
        let control = find(root_id + 2);
        for (member_index, record) in [root, graphic, control].into_iter().enumerate() {
            let link = record.prefab_link.as_ref().unwrap();
            assert_eq!(link.instance_root_id, root_id);
            assert_eq!(link.source_entity_id, member_index as u64 + 10);
            assert_eq!(link.source.guid, Some(guid));
            assert_eq!(link.source.path, format!("assets/prefab-variants/Prefabs/{source}.prefab.ron"));
            assert!(link.overridden_fields.contains("@components-before-95.30"));
            let keys: Vec<_> = link.overridden_fields.iter().map(String::as_str).filter(|key| !me_scene::prefab_diff::is_override_metadata(key)).collect();
            let expected: &[_] = if member_index == 1 && matches!(index, 2 | 5) { &["ui_image.color"] } else { &[] };
            assert_eq!(keys, expected);
        }
        assert_eq!(root.parent_id, Some(2));
        assert_eq!(root.rect_transform.unwrap().anchored_position, [40.0 + 72.0 * index as f32, -60.0]);
        assert_eq!(graphic.parent_id, Some(root_id));
        assert_eq!(graphic.rect_transform.unwrap().size_delta, [40.0, 32.0]);
        assert_eq!(graphic.tag, if source == "V2" { "VariantTwoGraphic" } else { "BaseGraphic" });
        assert_eq!(control.parent_id, Some(root_id));
        assert_eq!(control.ui_slider.as_ref().unwrap().target_graphic, CanvasEntityBinding::Entity(root_id + 1));
    }
}
