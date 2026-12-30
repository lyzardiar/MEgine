//! Author: MiYu. Exercise sparse inheritance and placement through the on-disk registry.

use super::{PrefabSourceRef, PrefabSourceRegistry, PrefabVariantSourceFailure, nested::{MAX_NESTED_DEPTH, NestedPrefabFailure, NestedPrefabWorkspace, NestedRevertScope}};
use crate::{CanvasEntityBinding, EntityRecord, NavigationMode, PrefabAsset, RectTransform, SCENE_SCHEMA_VERSION, SerializedUiNavigation, prefab_diff::PrefabFieldValue, prefab_variant::{PrefabVariantDocument, PrefabVariantOp}};
use me_asset::{AssetMeta, create_prefab_asset};
use me_project::StagingDir;
use std::{fs, path::Path};

fn project() -> StagingDir {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/b37-prefab");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = StagingDir::new(&artifacts).unwrap();
    fs::create_dir_all(stage.path().join("assets")).unwrap();
    stage
}

fn create(project: &Path, name: &str, text: &str) -> PrefabSourceRef {
    PrefabSourceRef::from(&create_prefab_asset(project, &format!("assets/{name}.prefab.ron"), text.as_bytes()).unwrap())
}

fn ordinary(project: &Path, name: &str, leaf: bool) -> PrefabSourceRef {
    let mut root: EntityRecord = ron::from_str(r#"(stable_id:1,name:"Root",tag:"base",parent_id:None,translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))"#).unwrap();
    root.rect_transform = Some(RectTransform::default());
    let mut entities = vec![root];
    if leaf {
        let mut child = entities[0].clone();
        child.stable_id = 2;
        child.parent_id = Some(1);
        entities[0].ui_navigation = Some(SerializedUiNavigation { mode: NavigationMode::Explicit, select_on_right: CanvasEntityBinding::Entity(2), ..Default::default() });
        entities.push(child);
    }
    let asset = PrefabAsset { schema_version: SCENE_SCHEMA_VERSION, name: name.into(), entities };
    create(project, name, &ron::to_string(&asset).unwrap())
}

fn sparse(base: &PrefabSourceRef, tag: Option<(u64, &str)>) -> PrefabVariantDocument {
    let mut doc = PrefabVariantDocument { schema_version: SCENE_SCHEMA_VERSION, name: "Variant".into(), base: base.clone(), patches: Vec::new() };
    if let Some((id, tag)) = tag {
        doc.set_patch(id, &"tag".parse().unwrap(), Some(PrefabVariantOp::set(&PrefabFieldValue::new(&tag).unwrap()).unwrap())).unwrap();
    }
    doc
}

fn layer(project: &Path, name: &str, base: &PrefabSourceRef, tag: Option<(u64, &str)>) -> PrefabSourceRef {
    create(project, name, &sparse(base, tag).to_ron().unwrap())
}

fn member(asset: &PrefabAsset, id: u64) -> &EntityRecord { asset.entities.iter().find(|record| record.stable_id == id).unwrap() }

#[test]
fn multilevel_variant_keeps_equal_keys_reverts_one_layer_and_guards_ancestors() {
    let stage = project();
    let root = stage.path();
    let base = ordinary(root, "Base", true);
    let parent = layer(root, "Parent", &base, Some((2, "green")));
    let middle = layer(root, "Middle", &parent, None);
    let leaf = layer(root, "Leaf", &middle, Some((2, "green")));
    let mut registry = PrefabSourceRegistry::scan(root).unwrap();
    let entry = registry.register(&leaf);
    assert_eq!(entry.dependency_depth(), 3);
    assert_eq!(entry.dependencies().count(), 3);
    let variant = entry.variant.as_ref().unwrap();
    assert_eq!(&*variant.base_chain, &[middle.clone(), parent.clone(), base.clone()]);
    assert!(variant.effective_keys[&2].iter().any(|field| field.as_str() == "tag"));
    let original = fs::read(root.join(&leaf.path)).unwrap();
    let mut cleared = variant.document.clone();
    cleared.set_patch(2, &"tag".parse().unwrap(), None).unwrap();
    let bytes = cleared.to_ron().unwrap();
    let sidecar = AssetMeta::sidecar_path(&root.join(&base.path));
    let meta = fs::read(&sidecar).unwrap();
    let mut changed = meta.clone();
    changed.push(b'\n');
    fs::write(&sidecar, changed).unwrap();
    assert!(variant.replace_for_apply(root, bytes.as_bytes()).is_err());
    fs::write(&sidecar, &meta).unwrap();
    let updated = sparse(&base, Some((2, "blue"))).to_ron().unwrap();
    fs::write(root.join(&parent.path), &updated).unwrap();
    assert!(variant.replace_for_apply(root, bytes.as_bytes()).is_err());
    assert_eq!(fs::read(root.join(&leaf.path)).unwrap(), original);
    registry.reload(root).unwrap();
    let entry = registry.register(&leaf);
    assert_eq!(member(entry.template.as_ref().unwrap(), 2).tag, "green");
    let variant = entry.variant.as_ref().unwrap();
    assert_eq!(member(&variant.base_template, 2).tag, "blue");
    variant.replace_for_apply(root, bytes.as_bytes()).unwrap();
    registry.reload(root).unwrap();
    assert_eq!(member(registry.register(&leaf).template.as_ref().unwrap(), 2).tag, "blue");
    assert_eq!(fs::read_to_string(root.join(&parent.path)).unwrap(), updated);
    assert_eq!(fs::read(sidecar).unwrap(), meta);
}

#[test]
fn nested_variants_project_references_and_revert_positions_independently() {
    let stage = project();
    let root = stage.path();
    let base = ordinary(root, "Base", true);
    let first = layer(root, "First", &base, Some((2, "inherited")));
    let second = layer(root, "Second", &first, None);
    let parent = ordinary(root, "Parent", false);
    let mut edit = NestedPrefabWorkspace::open(root, &parent).unwrap();
    let left = edit.insert_position(&second, 1, 0, [1.0, 0.0, 0.0]).unwrap();
    let right = edit.insert_position(&second, 1, 1, [2.0, 0.0, 0.0]).unwrap();
    let (info, template) = edit.resolve().unwrap();
    let a = info.positions[&left].members[&2];
    let b = info.positions[&right].members[&2];
    assert_ne!(a, b);
    for (slot, target) in [(left, a), (right, b)] {
        assert_eq!(member(&template, slot).ui_navigation.as_ref().unwrap().select_on_right, CanvasEntityBinding::Entity(target));
        assert_eq!(member(&template, target).tag, "inherited");
        assert_eq!(info.member_in_source(target, &base), Some(2));
    }
    let tag = "tag".parse().unwrap();
    edit.set_field(a, &tag, Some(&PrefabFieldValue::new(&"position").unwrap())).unwrap();
    edit.revert(NestedRevertScope::Position(left)).unwrap();
    assert_eq!(member(&edit.resolve().unwrap().1, a).tag, "inherited");
    assert!(edit.undo());
    assert_eq!(member(&edit.resolve().unwrap().1, a).tag, "position");
    assert!(edit.redo());
    edit.set_field(a, &tag, Some(&PrefabFieldValue::new(&"position").unwrap())).unwrap();
    edit.save().unwrap();

    let outer = layer(root, "Outer", &parent, Some((b, "outer")));
    let final_layer = layer(root, "Final", &outer, None);
    let mut registry = PrefabSourceRegistry::scan(root).unwrap();
    let entry = registry.register(&final_layer);
    assert_eq!((entry.dependency_depth(), entry.dependencies().count()), (5, 5));
    let nested = entry.nested.as_ref().unwrap();
    assert_eq!(nested.parent, final_layer);
    assert_eq!(nested.ancestry(a)[0].child, second);
    assert_eq!(nested.member_in_source(b, &first), Some(2));
    assert_eq!(member(entry.template.as_ref().unwrap(), a).tag, "position");
    assert_eq!(member(entry.template.as_ref().unwrap(), b).tag, "outer");
    assert_eq!(member(&registry.register(&outer).variant.as_ref().unwrap().base_template, b).tag, "inherited");
    let mut locked = sparse(&parent, None);
    locked.set_patch(left, &"transform.translation".parse().unwrap(), Some(PrefabVariantOp::set(&PrefabFieldValue::new(&[9.0f32; 3]).unwrap()).unwrap())).unwrap();
    assert!(locked.materialize(registry.register(&parent).template.as_ref().unwrap()).is_err());
    let original = fs::read(root.join(&parent.path)).unwrap();
    assert!(edit.insert_position(&final_layer, 1, 2, [0.0; 3]).is_err());
    fs::write(root.join(&first.path), sparse(&base, Some((2, "changed"))).to_ron().unwrap()).unwrap();
    assert!(edit.save().is_err());
    assert_eq!(fs::read(root.join(&parent.path)).unwrap(), original);
}

#[test]
fn nested_variant_checks_final_script_array_on_cached_placement() {
    use me_script::{ScriptEntityRef as Ref, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};

    let stage = project();
    let root = stage.path();
    let base = ordinary(root, "Base", true);
    let base_path = root.join(&base.path);
    let mut asset: PrefabAsset = ron::from_str(&fs::read_to_string(&base_path).unwrap()).unwrap();
    asset.entities[0].scripts.push(ScriptSlot { slot_id: 1, fields: vec![ScriptFieldEntry {
        name: "targets".into(), value: ScriptFieldValue::EntityList(vec![Ref::Missing(99)]),
    }], ..Default::default() });
    fs::write(base_path, ron::to_string(&asset).unwrap()).unwrap();

    let values = ScriptFieldValue::EntityList(vec![Ref::Entity(2), Ref::Entity(1), Ref::Entity(2), Ref::Unassigned]);
    let mut variant = sparse(&base, None);
    let value = PrefabFieldValue::new(&values).unwrap();
    variant.set_patch(1, &"scripts.1.targets".parse().unwrap(), Some(PrefabVariantOp::set(&value).unwrap())).unwrap();
    let repaired = create(root, "Repaired", &variant.to_ron().unwrap());
    let host = ordinary(root, "Host", false);
    let mut edit = NestedPrefabWorkspace::open(root, &host).unwrap();
    let left = edit.insert_position(&repaired, 1, 0, [0.0; 3]).unwrap();
    let right = edit.insert_position(&repaired, 1, 1, [1.0; 3]).unwrap();
    let (info, template) = edit.resolve().unwrap();
    for position in [left, right] {
        let target = info.positions[&position].members[&2];
        assert_eq!(member(&template, position).scripts[0].fields[0].value.entity_refs(),
            &[Ref::Entity(target), Ref::Entity(position), Ref::Entity(target), Ref::Unassigned]);
    }
    edit.save().unwrap();

    // The lower position caches Base while resolving Repaired. The higher position uses Base directly.
    let direct = left.max(right);
    let host_path = root.join(&host.path);
    let mut asset: PrefabAsset = ron::from_str(&fs::read_to_string(&host_path).unwrap()).unwrap();
    for link in asset.entities.iter_mut().filter_map(|record| record.prefab_link.as_mut()).filter(|link| link.instance_root_id == direct) {
        link.source = base.clone();
    }
    fs::write(host_path, ron::to_string(&asset).unwrap()).unwrap();
    let mut registry = PrefabSourceRegistry::scan(root).unwrap();
    let entry = registry.register(&host);
    assert!(entry.template.is_none());
    let issue = entry.nested_issue.as_ref().unwrap();
    assert_eq!((issue.position, &issue.child), (direct, &base));
    assert!(matches!(&issue.failure, NestedPrefabFailure::Reference(reason) if reason.contains("scripts.1.targets") && reason.contains("99")));
}

#[test]
fn variant_depth_counts_placements_and_rejects_mixed_cycles() {
    let stage = project();
    let root = stage.path();
    let base = ordinary(root, "Base", false);
    let mut tail = base.clone();
    for n in 1..=MAX_NESTED_DEPTH { tail = layer(root, &format!("Layer{n}"), &tail, None); }
    let overflow = layer(root, "Overflow", &tail, None);
    let host = ordinary(root, "Host", false);
    let child = layer(root, "Child", &base, None);
    let mut registry = PrefabSourceRegistry::scan(root).unwrap();
    assert_eq!(registry.register(&tail).dependency_depth(), MAX_NESTED_DEPTH);
    let bad = registry.register(&overflow);
    assert!(bad.template.is_none() && bad.variant_issue.as_ref().unwrap().to_string().contains("Depth"));
    let mut edit = NestedPrefabWorkspace::open(root, &host).unwrap();
    assert!(edit.insert_position(&tail, 1, 0, [0.0; 3]).is_err());
    assert!(!edit.undo());
    let slot = edit.insert_position(&child, 1, 0, [0.0; 3]).unwrap();
    edit.save().unwrap();
    fs::write(root.join(&child.path), sparse(&host, None).to_ron().unwrap()).unwrap();
    let issue = registry.register(&host).nested_issue.as_ref().unwrap();
    assert_eq!(issue.position, slot);
    assert_eq!(issue.failure, NestedPrefabFailure::Cycle(vec![host.clone(), child.clone(), host]));
    fs::write(root.join(&child.path), sparse(&child, None).to_ron().unwrap()).unwrap();
    assert_eq!(registry.register(&child).variant_issue.as_ref().unwrap().failure, PrefabVariantSourceFailure::PrefabVariantCycle);
}
