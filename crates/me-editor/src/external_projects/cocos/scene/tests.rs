use std::{fs, sync::{Arc, atomic::AtomicBool}};

use super::*;

#[test]
fn external_cocos_prefab_root_requires_matching_document_and_target_types() {
    let mut objects = vec![json!({"__type__":"cc.Prefab","data":{"__id__":1}}), json!({"__type__":"cc.Node"})];
    assert_eq!(serialized_root(&objects, true), Some(1));
    assert_eq!(serialized_root(&objects, false), None);
    objects[1]["_parent"] = json!({"__id__":1});
    assert_eq!(serialized_root(&objects, true), None);
    objects[1] = json!({"__type__":"cc.Scene"});
    assert_eq!(serialized_root(&objects, true), None);
    objects[0] = json!({"__type__":"cc.SceneAsset","scene":{"__id__":1}});
    assert_eq!(serialized_root(&objects, false), Some(1));
    assert_eq!(serialized_root(&objects, true), None);
}

#[test]
fn external_cocos_sparse_instance_uses_its_root_overrides_and_typed_asset_links() {
    let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let dir = project.path().join("assets");
    fs::create_dir(&dir).unwrap();
    let prefab_id = "00000000-0000-4000-8000-000000000001";
    let spine_id = "00000000-0000-4000-8000-000000000002";
    let script_id = "763e5d7a-e244-4887-b418-0ba70f3d42b0";
    let cube_id = "00000000-0000-4000-8000-000000000003";
    for (file, id, importer) in [("Enemy.prefab", prefab_id, "prefab"), ("Enemy.json", spine_id, "spine-data"), ("LoadScene.ts", script_id, "typescript"), ("Sky.hdr", cube_id, "erp-texture-cube")] {
        fs::write(dir.join(file), b"[]").unwrap();
        fs::write(dir.join(format!("{file}.meta")), json!({"uuid":id,"importer":importer}).to_string()).unwrap();
    }
    let objects = json!([
        {"__type__":"cc.SceneAsset","scene":{"__id__":1}},
        {"__type__":"cc.Scene","_children":[{"__id__":2}]},
        {"__type__":"cc.Node","_parent":{"__id__":1},"_prefab":{"__id__":3}},
        {"__type__":"cc.PrefabInfo","root":{"__id__":2},"fileId":"root-id","asset":{"__uuid__":prefab_id,"__expectedType__":"cc.Prefab"},"instance":{"__id__":4}},
        {"__type__":"cc.PrefabInstance","propertyOverrides":[{"__id__":5},{"__id__":6},{"__id__":7}]},
        {"__type__":"CCPropertyOverrideInfo","targetInfo":{"__id__":8},"propertyPath":["_name"],"value":"Enemy clone"},
        {"__type__":"CCPropertyOverrideInfo","targetInfo":{"__id__":8},"propertyPath":["_lpos"],"value":{"x":42}},
        {"__type__":"CCPropertyOverrideInfo","targetInfo":{"__id__":9},"propertyPath":["_lpos"],"value":{"x":-10}},
        {"__type__":"cc.TargetInfo","localID":["root-id"]},
        {"__type__":"cc.TargetInfo","localID":["root-id","child-id"]},
        {"__type__":"cc.ClickEvent","_componentId":"763e5164kRIh7QYC6cPPUKw"},
        {"__type__":"sp.Skeleton","_skeletonData":{"__uuid__":spine_id,"__expectedType__":"sp.SkeletonData"}},
        {"__type__":"sp.Skeleton","_skeletonData":{"__uuid__":prefab_id,"__expectedType__":"sp.SkeletonData"}},
        {"__type__":"cc.SkyboxInfo","_envmapHDR":{"__uuid__":cube_id,"__expectedType__":"cc.TextureCube"}},
        {"__type__":"cc.PrefabInfo","asset":{"__uuid__":spine_id,"__expectedType__":"sp.SkeletonData"}},
        {"__type__":"cc.ClickEvent","target":{"__id__":4}}
    ]);
    fs::write(dir.join("Main.scene"), objects.to_string()).unwrap();
    let mut source = Source::new(project.path(), Arc::new(AtomicBool::new(false))).unwrap();
    source.capture(|_| true).unwrap();
    let assets = AssetIndex::build(&source, &mut Vec::new()).unwrap();
    let asset = assets.entries().iter().find(|entry| entry.path == "assets/Main.scene").unwrap();
    let scene = Scene::read(&source, &assets, asset, None).unwrap();
    let node = scene.node(2).unwrap();
    assert_eq!(node.name, "Enemy clone");
    assert_eq!(node.position, [42.0, 0.0, 0.0]);
    assert_eq!(node.prefab_asset_id.as_deref(), Some(prefab_id));
    assert_eq!(node.prefab_asset_path.as_deref(), Some("assets/Enemy.prefab"));
    assert!(node.children.is_empty());
    for (property, target) in [("_componentId", script_id), ("_skeletonData", spine_id), ("_envmapHDR", cube_id)] {
        assert!(scene.references.iter().any(|r| r.property_path == property && r.target_id.as_deref() == Some(target) && r.status == "resolved"));
    }
    assert!(scene.references.iter().any(|r| r.property_path == "_skeletonData" && r.status == "invalid" && r.target_id.is_none()));
    for property in ["asset", "target"] {
        assert!(scene.references.iter().any(|r| r.property_path == property && r.status == "invalid" && r.target_id.is_none()));
    }
}
