use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use super::{AssetIndex, Scene, Source, expand, local_index};

const LEAF: &str = "11111111-1111-4111-8111-111111111111";
const WRAPPER: &str = "22222222-2222-4222-8222-222222222222";

fn r(index: usize) -> Value {
    json!({"__id__":index})
}
fn target(keys: &[&str]) -> Value {
    json!({"__type__":"cc.TargetInfo","localID":keys})
}
fn info(root: usize, id: &str) -> Value {
    json!({"__type__":"cc.PrefabInfo","root":r(root),"fileId":id})
}
fn instance_info(root: usize, id: &str, uuid: &str, instance: usize) -> Value {
    json!({"__type__":"cc.PrefabInfo","root":r(root),"fileId":id,"instance":r(instance),
        "asset":{"__uuid__":uuid,"__expectedType__":"cc.Prefab"}})
}
fn property(target: usize, path: &[&str], value: Value) -> Value {
    json!({"__type__":"CCPropertyOverrideInfo","targetInfo":r(target),"propertyPath":path,"value":value})
}

fn write_asset(dir: &Path, name: &str, uuid: &str, objects: &[Value]) {
    fs::write(dir.join(name), serde_json::to_vec(objects).unwrap()).unwrap();
    fs::write(
        dir.join(format!("{name}.meta")),
        json!({"uuid":uuid,"importer":"prefab"}).to_string(),
    )
    .unwrap();
}

fn fixture(
    leaf_uuid: &str,
) -> (
    me_project::StagingDir,
    Source,
    AssetIndex,
    Scene,
    Arc<AtomicBool>,
) {
    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let dir = project.path().join("assets");
    fs::create_dir(&dir).unwrap();
    write_asset(
        &dir,
        "Leaf.prefab",
        LEAF,
        &[
            json!({"__type__":"cc.Prefab","data":r(1)}),
            json!({"__type__":"cc.Node","_name":"Leaf","_parent":null,"_prefab":r(2),"_components":[r(3),r(6)]}),
            info(1, "leaf"),
            json!({"__type__":"cc.Sprite","node":r(1),"__prefab":r(4),"events":[r(5)],"bad":r(9)}),
            json!({"__type__":"cc.CompPrefabInfo","fileId":"sprite"}),
            json!({"__type__":"cc.ClickEvent","target":r(1)}),
            json!({"__type__":"cc.Widget","node":r(1),"__prefab":r(7)}),
            json!({"__type__":"cc.CompPrefabInfo","fileId":"widget"}),
        ],
    );
    write_asset(
        &dir,
        "Wrap.prefab",
        WRAPPER,
        &[
            json!({"__type__":"cc.Prefab","data":r(1)}),
            json!({"__type__":"cc.Node","_name":"Wrap","_children":[r(3)],"_prefab":r(2)}),
            info(1, "wrap"),
            json!({"__type__":"cc.Node","_parent":r(1),"_prefab":r(4)}),
            instance_info(3, "leafAlias", leaf_uuid, 5),
            json!({"__type__":"cc.PrefabInstance","fileId":"inside","propertyOverrides":[r(6),r(8)],"removedComponents":[r(10)],"mountedComponents":[r(11)]}),
            property(7, &["_name"], json!("inner name")),
            target(&["leafAlias"]),
            property(9, &["events", "0", "target"], r(1)),
            target(&["sprite"]),
            target(&["widget"]),
            json!({"__type__":"cc.MountedComponentsInfo","targetInfo":r(7),"components":[r(12)]}),
            json!({"__type__":"cc.Label","node":r(3),"_string":"mounted"}),
        ],
    );
    let host = json!([
        {"__type__":"cc.SceneAsset","scene":r(1)},
        {"__type__":"cc.Scene","_name":"Host","_children":[r(2),r(8)],"_prefab":r(11),"_components":[r(12)]},
        {"__type__":"cc.Node","_parent":r(1),"_id":"original-id","_prefab":r(3)},
        instance_info(2,"wrapAlias",WRAPPER,4),
        {"__type__":"cc.PrefabInstance","fileId":"first","propertyOverrides":[r(5),r(7)]},
        property(6,&["_name"],json!("host wins")),
        target(&["inside","leaf"]),
        property(6,&["custom"],r(8)),
        {"__type__":"cc.Node","_parent":r(1),"_prefab":r(9)},
        instance_info(8,"wrapAlias",WRAPPER,10),
        {"__type__":"cc.PrefabInstance","fileId":"second"},
        {"__type__":"cc.PrefabInfo","root":r(1),"targetOverrides":[r(13),r(15)]},
        {"__type__":"cc.Camera","node":r(1)},
        {"__type__":"cc.TargetOverrideInfo","source":r(12),"target":r(2),"targetInfo":r(14),"propertyPath":["lensTarget"]},
        target(&["inside","leaf"]),
        {"__type__":"cc.TargetOverrideInfo","source":null,"target":r(2),"targetInfo":r(14),"propertyPath":["missing"]}
    ]);
    fs::write(dir.join("Host.scene"), host.to_string()).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let mut source = Source::new(project.path(), Arc::clone(&cancel)).unwrap();
    source.capture(|_| true).unwrap();
    let assets = AssetIndex::build(&source, &mut Vec::new()).unwrap();
    let asset = assets
        .entries()
        .iter()
        .find(|a| a.path == "assets/Host.scene")
        .unwrap();
    let scene = Scene::read(&source, &assets, asset, None).unwrap();
    (project, source, assets, scene, cancel)
}

#[test]
fn external_model_instances_keep_subasset_types_without_parsing_the_container_as_json() {
    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let dir = project.path().join("assets");
    fs::create_dir(&dir).unwrap();
    let model = format!("{LEAF}@scene");
    fs::write(dir.join("Model.fbx"), b"binary FBX").unwrap();
    fs::write(
        dir.join("Model.fbx.meta"),
        json!({
            "uuid":LEAF, "importer":"fbx",
            "subMetas":{
                "scene":{"uuid":model,"importer":"gltf-scene"},
                "mesh":{"uuid":format!("{LEAF}@mesh"),"importer":"gltf-mesh"},
                "material":{"uuid":format!("{LEAF}@material"),"importer":"gltf-material"}
            }
        })
        .to_string(),
    )
    .unwrap();
    let host = json!([
        {"__type__":"cc.SceneAsset","scene":r(1)},
        {"__type__":"cc.Scene","_children":[r(2)]},
        {"__type__":"cc.Node","_parent":r(1),"_prefab":r(3)},
        instance_info(2,"alias",&model,4),
        {"__type__":"cc.PrefabInstance","fileId":"instance"}
    ]);
    fs::write(dir.join("Host.scene"), host.to_string()).unwrap();
    let mut source = Source::new(project.path(), Arc::new(AtomicBool::new(false))).unwrap();
    source.capture(|_| true).unwrap();
    let assets = AssetIndex::build(&source, &mut Vec::new()).unwrap();
    let asset = assets
        .entries()
        .iter()
        .find(|a| a.path == "assets/Host.scene")
        .unwrap();
    let scene = Scene::read(&source, &assets, asset, None).unwrap();
    let preview = expand(&scene, &source, &assets).unwrap().unwrap();
    assert_eq!(
        preview.node(2).unwrap().prefab_asset_path.as_deref(),
        Some("assets/Model.fbx")
    );
    assert!(
        preview
            .issues
            .iter()
            .any(|i| i.code == "MODEL_INSTANCE_PREVIEW_UNAVAILABLE")
    );
    assert!(!preview.issues.iter().any(|i| matches!(
        i.code,
        "INVALID_SCENE"
            | "INVALID_REFERENCE"
            | "PREFAB_INSTANCE_UNRESOLVED"
            | "PREFAB_INSTANCE_MISSING"
    )));
    use super::ResolvedAsset;
    for (suffix, expected) in [
        ("scene", "cc.Prefab"),
        ("mesh", "cc.Mesh"),
        ("material", "cc.Material"),
    ] {
        let token = format!("{LEAF}@{suffix}");
        assert!(matches!(
            assets.resolve_typed(&token, Some(expected)),
            ResolvedAsset::Found(_)
        ));
        assert!(matches!(
            assets.resolve_typed(&token, Some("cc.SpriteFrame")),
            ResolvedAsset::Invalid
        ));
        assert!(matches!(
            assets.resolve_typed(LEAF, Some(expected)),
            ResolvedAsset::Invalid
        ));
    }
}

#[test]
fn external_cocos_nested_instance_overrides_and_aliases_use_declaring_scope() {
    let (_project, source, assets, raw, _) = fixture(LEAF);
    let preview = expand(&raw, &source, &assets).unwrap().unwrap();
    assert_eq!(raw.nodes.len(), 3);
    assert_eq!(preview.nodes.len(), 5);
    assert_eq!(
        preview.node(2).unwrap().serialized_id.as_deref(),
        Some("original-id")
    );
    let first = preview.node(2).unwrap().children[0];
    let second = preview.node(8).unwrap().children[0];
    assert_eq!(preview.node(first).unwrap().name, "host wins");
    assert_eq!(preview.node(second).unwrap().name, "inner name");
    assert_eq!(preview.objects[first]["custom"], r(8));
    assert_eq!(preview.objects[12]["lensTarget"], r(first));
    assert_eq!(raw.objects[12].get("lensTarget"), None);
    for (leaf, wrapper) in [(first, 2), (second, 8)] {
        let attached = &preview.node(leaf).unwrap().components;
        let types: Vec<_> = attached
            .iter()
            .map(|&i| preview.objects[i]["__type__"].as_str().unwrap())
            .collect();
        assert_eq!(types, ["cc.Sprite", "cc.Label"]);
        let sprite = &preview.objects[attached[0]];
        assert_eq!(sprite["node"], r(leaf));
        assert!(local_index(&sprite["bad"]).unwrap() >= preview.objects.len());
        let event = local_index(&sprite["events"][0]).unwrap();
        assert_eq!(preview.objects[event]["target"], r(wrapper));
    }
    assert_eq!(
        preview
            .issues
            .iter()
            .filter(|i| i.code == "PREFAB_TARGET_OVERRIDE_SKIPPED")
            .count(),
        1
    );
    assert!(
        !preview
            .issues
            .iter()
            .any(|i| i.code == "PREFAB_INSTANCE_OPERATION_UNSUPPORTED")
    );
}

#[test]
fn external_cocos_nested_instance_cycle_missing_and_cancellation() {
    for (uuid, expected) in [
        (WRAPPER, "PREFAB_INSTANCE_CYCLE"),
        ("unknown", "PREFAB_INSTANCE_UNRESOLVED"),
    ] {
        let (_project, source, assets, raw, cancel) = fixture(uuid);
        let preview = expand(&raw, &source, &assets).unwrap().unwrap();
        assert!(preview.issues.iter().any(|i| i.code == expected));
        assert_eq!(preview.nodes.len(), 5);
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            expand(&raw, &source, &assets).unwrap_err().code,
            "CANCELLED"
        );
    }
}

#[test]
fn external_cocos_nested_instance_object_budget_includes_every_copy() {
    let (_project, source, assets, mut raw, _) = fixture(LEAF);
    // Leave room for one wrapper + leaf, but not their second copy.
    raw.objects.resize(super::MAX_OBJECTS - 20, Value::Null);
    let error = expand(&raw, &source, &assets).unwrap_err();
    assert_eq!(error.code, "LIMIT_EXCEEDED");
    assert_eq!(
        error.property_path.as_deref(),
        Some("prefabExpandedObjects")
    );
    assert_eq!(raw.nodes.len(), 3);
}

#[test]
fn external_cocos_nested_instance_cross_overrides_follow_creator_document_root() {
    let (_project, source, assets, mut raw, _) = fixture(LEAF);
    // 16: non-instance source with sourceInfo keeps its direct object.
    // 17: child PrefabInfo has no load hook. All endpoints WOULD resolve.
    // 18: ordinary target with targetInfo cannot resolve; its node is not an instance.
    // 19: missing localID in a genuine expanded source instance.
    raw.objects.extend([
        json!({"__type__":"cc.TargetOverrideInfo","source":r(12),"sourceInfo":r(14),
            "target":r(2),"targetInfo":r(14),"propertyPath":["directFallback"]}),
        json!({"__type__":"cc.TargetOverrideInfo","source":r(12),
            "target":r(2),"targetInfo":r(14),"propertyPath":["inactiveBinding"]}),
        json!({"__type__":"cc.TargetOverrideInfo","source":r(12),"sourceInfo":r(14),
            "target":r(1),"targetInfo":r(14),"propertyPath":["ordinaryTarget"]}),
        json!({"__type__":"cc.TargetOverrideInfo","source":r(2),"sourceInfo":r(20),
            "target":r(2),"targetInfo":r(14),"propertyPath":["staleId"]}),
        target(&["missing"]),
    ]);
    raw.objects[11]["targetOverrides"] = json!([r(16), r(18), r(19)]);
    raw.objects[3]["targetOverrides"] = json!([r(17)]);
    let preview = expand(&raw, &source, &assets).unwrap().unwrap();
    let first = preview.node(2).unwrap().children[0];
    assert_eq!(preview.objects[12]["directFallback"], r(first));
    assert!(preview.objects[12].get("inactiveBinding").is_none());
    assert!(preview.objects[12].get("ordinaryTarget").is_none());
    let cause = |row: usize| {
        preview
            .issues
            .iter()
            .find(|i| {
                i.raw_token
                    .as_ref()
                    .is_some_and(|t| t["previewObjectIndex"].as_u64() == Some(row as u64))
            })
            .unwrap()
    };
    assert_eq!(cause(17).code, "PREFAB_TARGET_OVERRIDE_SKIPPED");
    assert!(cause(17).message.as_deref().unwrap().contains("non-root"));
    assert!(
        cause(18)
            .message
            .as_deref()
            .unwrap()
            .contains("not a prefab instance")
    );
    assert_eq!(cause(19).code, "PREFAB_TARGET_OVERRIDE_UNRESOLVED");
    assert_eq!(
        cause(19).raw_token.as_ref().unwrap()["sourceInfo"],
        json!(["missing"])
    );
}
