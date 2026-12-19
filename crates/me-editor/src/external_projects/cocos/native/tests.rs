use super::*;
use serde_json::{Value, json};

fn args(root: &Path, out: &Path, document: &str) -> Vec<OsString> {
    vec![
        "--import-cocos".into(),
        root.into(),
        "--import-to".into(),
        out.into(),
        "--import-document".into(),
        document.into(),
        "--nographics".into(),
    ]
}

#[test]
fn native_import_rejects_ambiguous_unsafe_and_linked_requests() {
    let root = Path::new("Source");
    let out = Path::new("Native");
    for p in [
        "../assets/a.prefab",
        "assets/../a.scene",
        "assets/./a.scene",
        "assets/a.js",
        "assets/D:/a.scene",
        "assets//a.scene",
        "/assets/a.scene",
    ] {
        assert!(parse(&args(root, out, p)).is_err(), "{p}");
    }
    let mut v = args(root, out, "assets/a.prefab");
    assert_eq!(parse(&v).unwrap().documents, ["assets/a.prefab"]);
    v.extend(["--creator-link".into(), "--project".into()]);
    assert!(parse(&v).is_err());
    let mut v = args(root, out, "assets/a.prefab");
    v.extend(["--import-document".into(), "assets/a.prefab".into()]);
    assert!(parse(&v).is_err());
}

fn fixture(root: &Path) {
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::write(
        root.join("package.json"),
        json!({"name":"sample","creator":{"version":"3.8.5"}}).to_string(),
    )
    .unwrap();
    fs::write(
        root.join("assets/Menu.prefab.meta"),
        json!({"importer":"prefab","uuid":"6c5891cb-4931-4d3b-9adb-06b28cf4bdac"}).to_string(),
    )
    .unwrap();
    let content = json!([
        {"__type__":"cc.Prefab","_name":"Menu","data":{"__id__":1}},
        {"__type__":"cc.Node","_name":"Menu","_children":[{"__id__":2}],"_components":[{"__id__":3}]},
        {"__type__":"cc.Node","_name":"Title","_parent":{"__id__":1},"_lpos":{"x":14,"y":-23},"_components":[{"__id__":4},{"__id__":5}],"_active":false},
        {"__type__":"cc.UITransform","node":{"__id__":1},"_anchorPoint":{"x":0.1,"y":0.4},"_contentSize":{"width":600,"height":900}},
        {"__type__":"cc.UITransform","node":{"__id__":2},"_contentSize":{"width":190,"height":45}},
        {"__type__":"cc.Label","node":{"__id__":2},"_string":"游戏标题","_fontSize":36}
    ]);
    fs::write(root.join("assets/Menu.prefab"), content.to_string()).unwrap();
}
#[test]
fn native_import_is_independent_editable_and_exclusive() {
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    let source_bytes = fs::read(root.join("assets/Menu.prefab")).unwrap();
    let request = args(&root, &out, "assets/Menu.prefab");
    let opened = import(&request).unwrap();
    assert_eq!(opened.len(), 3);
    assert_eq!(opened[0], "--project");
    assert_eq!(opened[2], "--nographics");
    let p = Project::open(&out).unwrap();
    let scene_path = p
        .scene(None, me_project::Role::Editor, true)
        .unwrap()
        .absolute;
    assert!(out.join("assets/prefabs/Menu.prefab.ron.meta").is_file());
    assert!(out.join("assets/scenes/Menu.mscene.ron.meta").is_file());
    assert!(!out.join("extensions").exists());
    let map: Value =
        serde_json::from_slice(&fs::read(out.join("Migration/Menu.json")).unwrap()).unwrap();
    assert_eq!(map["conversion"]["converted"]["UiText"], 1);
    let mut scene = me_scene::load_scene_ron(&scene_path).unwrap();
    assert_eq!(scene.entities.len(), 3);
    let title = scene
        .entities
        .iter_mut()
        .find(|e| e.name == "Title")
        .unwrap();
    assert!(!title.active);
    assert!(title.prefab_link.is_some());
    let rect = title.rect_transform.unwrap();
    assert_eq!(rect.anchor_min, [0.1, 0.4]);
    assert_eq!(rect.anchored_position, [14., -23.]);
    assert_eq!(title.ui_text.as_ref().unwrap().text, "游戏标题");
    title.ui_text.as_mut().unwrap().text = "Edited".into();
    me_scene::save_scene_ron(&scene_path, &scene).unwrap();
    let modified = fs::read(&scene_path).unwrap();
    assert!(import(&request).is_err());
    assert_eq!(fs::read(&scene_path).unwrap(), modified);
    assert_eq!(
        fs::read(root.join("assets/Menu.prefab")).unwrap(),
        source_bytes
    );
    fs::rename(&root, temp.path().join("disconnected-source")).unwrap();
    assert!(
        me_scene::load_scene_ron(&scene_path)
            .unwrap()
            .entities
            .iter()
            .any(|e| e.ui_text.as_ref().is_some_and(|t| t.text == "Edited"))
    );
}
#[test]
fn native_ports_require_explicit_matching_references_and_survive_prefab_save() {
    use sha2::{Digest, Sha256};
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    let file = root.join("assets/Menu.prefab");
    let mut v: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    v[3]["title"] = json!({"__id__":5});
    fs::write(&file, v.to_string()).unwrap();
    let code = "export default {onEnable(ctx){ctx.setText('ready')}}";
    let path = "scripts/ui.js";
    let script = temp.path().join(path);
    fs::create_dir(script.parent().unwrap()).unwrap();
    fs::write(&script, code).unwrap();
    let meta = AssetMeta::for_path(path, ImporterKind::Script);
    meta.write(&script).unwrap();
    let mut m = json!({
        "document":"assets/Menu.prefab",
        "sourceSha256":format!("{:x}",Sha256::digest(fs::read(&file).unwrap())),
        "bindings":[{"ownerComponent":3,"reference":"title","sourceComponent":5,"sourceNode":2,
         "nativeComponent":"UiText","script":path,"guidBytes":meta.guid.0}]
    });
    let manifest = temp.path().join("bindings.json");
    let mut request = args(&root, &out, "assets/Menu.prefab");
    request.extend(["--import-port".into(), manifest.clone().into_os_string()]);
    for (key, value) in [
        ("sourceNode", json!(1)),
        ("script", json!("scripts/../scripts/ui.js")),
        ("reference", json!("other")),
        ("guidBytes", json!(vec![0u8; 16])),
    ] {
        let mut bad = m.clone();
        bad["bindings"][0][key] = value;
        fs::write(&manifest, bad.to_string()).unwrap();
        assert!(import(&request).is_err(), "{key}");
        assert!(!out.exists());
    }
    fs::write(&manifest, m.to_string()).unwrap();
    import(&request).unwrap();
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let title = scene.entities.iter().find(|e| e.name == "Title").unwrap();
    assert!(title.prefab_link.is_some());
    let restored = me_script::ScriptComponents::from_slots(
        title.scripts.clone(),
        title.scripts_next_slot_id.unwrap_or_default(),
    );
    assert_eq!(restored.next_slot_id, 2);
    assert_eq!(restored.slots.len(), 1);
    assert_eq!(restored.slots[0].slot_id, 1);
    assert_eq!(title.scripts[0].script_guid, Some(meta.guid));
    let path = "assets/scripts/ui.js";
    let index = me_asset::ScriptAssetIndex::scan(&out).unwrap();
    assert_eq!(index.path_of(meta.guid), Some(path));
    assert_eq!(title.scripts[0].script_path, path);
    assert_eq!(fs::read_to_string(out.join(path)).unwrap(), code);
    assert_eq!(
        AssetMeta::read(&out.join(path), path, ImporterKind::Script)
            .unwrap()
            .guid,
        meta.guid
    );
    m["sourceSha256"] = json!("stale");
    fs::write(&manifest, m.to_string()).unwrap();
    request[3] = temp.path().join("stale").into_os_string();
    assert!(import(&request).unwrap_err().contains("different revision"));
}

#[test]
fn native_import_bad_second_document_publishes_no_partial_project() {
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    assert!(import(&args(&root, &root.join("inner"), "assets/Menu.prefab")).is_err());
    assert!(!root.join("inner").exists());
    let mut request = args(&root, &out, "assets/Menu.prefab");
    request.extend(["--import-document".into(), "assets/missing.prefab".into()]);
    assert!(import(&request).is_err());
    assert!(!out.exists());
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
}
