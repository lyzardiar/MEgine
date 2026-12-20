use super::*;
use sha2::{Digest, Sha256};

/// The callback receiver is on the parent. The script must live on the button,
/// but its fields must still resolve from the original receiver.
fn menu(root: &Path, base: &Path) -> (Value, Value) {
    fixture(root);
    let mut source: Value =
        serde_json::from_slice(&fs::read(root.join("assets/Menu.prefab")).unwrap()).unwrap();
    source[1]["_components"] = json!([{"__id__":3},{"__id__":6}]);
    source[2]["_components"] = json!([{"__id__":4},{"__id__":5},{"__id__":7}]);
    source[2]["_active"] = json!(true);
    source.as_array_mut().unwrap().extend([
        json!({"__type__":"SampleMenu","node":{"__id__":1},"caption":{"__id__":5}}),
        json!({"__type__":"cc.Button","node":{"__id__":2},"clickEvents":[{"__id__":8}]}),
        json!({"__type__":"cc.ClickEvent","target":{"__id__":1},"_componentId":"SampleMenu","handler":"Start","customEventData":""}),
    ]);
    let name = "scripts/control.js";
    let script = base.join(name);
    fs::create_dir_all(script.parent().unwrap()).unwrap();
    fs::write(&script, "export default {fields:{title:{type:'entity'},receiver:{type:'entity'},go:{type:'string',default:''},box:{type:'string',default:''},handlerName:{type:'string',default:''}}, onCanvasClick(ctx){if(this.go)ctx.scene.load(this.go);else ctx.setText(this.title,'OK');}}").unwrap();
    let meta = AssetMeta::for_path(name, ImporterKind::Script);
    meta.write(&script).unwrap();
    let behaviour = json!({"ownerComponent":6,"script":name,"guidBytes":meta.guid.0,
        "entityFields":[{"name":"title","target":{"reference":"caption","sourceNode":2}}],
        "clickEvent":{"buttonComponent":7,"sourceNode":2,"handler":"Start"}});
    (source, behaviour)
}

fn prepare(root: &Path, out: &Path, source: &Value, behaviours: Value) -> Vec<OsString> {
    let file = "assets/Menu.prefab";
    let doc = source.to_string();
    fs::write(root.join(file), &doc).unwrap();
    let port = json!({"document":file,"sourceSha256":format!("{:x}",Sha256::digest(doc.as_bytes())),"behaviours":behaviours});
    let path = out.parent().unwrap().join("port.json");
    fs::write(&path, port.to_string()).unwrap();
    let mut request = args(root, out, file);
    request.extend(["--import-port".into(), path.into_os_string()]);
    request
}

#[test]
fn native_button_click_port_requires_the_original_single_event() {
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path().join("Source");
    let out = dir.path().join("Native");
    let (doc, behaviour) = menu(&root, dir.path());
    for (path, bad) in [
        ("/8/handler", json!("Different")),
        ("/8/target", json!({"__id__":2})),
        ("/8/_componentId", json!("Other")),
        ("/8/customEventData", json!("unhandled")),
        ("/7/clickEvents", json!([{"__id__":8},{"__id__":8}])),
        ("/7/clickEvents", json!([{"__id__":999}])),
        ("/7/__type__", json!("cc.Toggle")),
    ] {
        let mut stale = doc.clone();
        *stale.pointer_mut(path).unwrap() = bad;
        let err = import(&prepare(&root, &out, &stale, json!([behaviour]))).unwrap_err();
        assert!(err.contains("click port"), "{path}: {err}");
        assert!(!out.exists());
    }
    let err = import(&prepare(&root, &out, &doc, json!([behaviour, behaviour]))).unwrap_err();
    assert!(err.contains("Duplicate button port"), "{err}");
    assert!(!out.exists());
}

#[test]
fn native_button_click_port_attaches_to_button_and_keeps_receiver_fields() {
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path().join("Source");
    let out = dir.path().join("Native");
    let (doc, behaviour) = menu(&root, dir.path());
    import(&prepare(&root, &out, &doc, json!([behaviour]))).unwrap();
    let map: Value =
        serde_json::from_slice(&fs::read(out.join("Migration/Menu.json")).unwrap()).unwrap();
    assert_eq!(map["conversion"]["converted"]["ButtonClickPort"], 1);
    assert_eq!(map["nativePorts"][0]["clickEvent"]["event"], 8);
    assert!(
        map["nativePorts"][0]["clickEvent"]
            .get("handlerField")
            .is_none()
    );
    assert!(
        !map["conversion"]["limitations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["component"] == 7)
    );
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let button = scene
        .entities
        .iter()
        .find(|e| e.ui_button.is_some())
        .unwrap();
    assert!(button.prefab_link.is_some());
    assert_eq!(button.scripts.len(), 1);
    assert_eq!(button.scripts[0].fields.len(), 1);
    assert_eq!(
        button.scripts[0].fields[0].value,
        me_script::ScriptFieldValue::EntityRef(me_script::ScriptEntityRef::Entity(
            button.stable_id
        ))
    );
    assert!(
        scene
            .entities
            .iter()
            .filter(|e| e.ui_button.is_none())
            .all(|e| e.scripts.is_empty())
    );
}

#[test]
fn native_scene_fields_point_to_the_published_document_even_with_duplicate_stems() {
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path().join("Source");
    let out = dir.path().join("Native");
    let (doc, mut b) = menu(&root, dir.path());
    let destination = "assets/sub/Menu.prefab";
    fs::create_dir(root.join("assets/sub")).unwrap();
    fs::write(root.join(destination), doc.to_string()).unwrap();
    fs::write(
        root.join(format!("{destination}.meta")),
        json!({"importer":"prefab","uuid":"7d8d19f1-41bb-41e4-bbf4-c5b729abacaa"}).to_string(),
    )
    .unwrap();

    b["sceneFields"] = json!([{"name":"go","document":destination}]);
    let mut req = prepare(&root, &out, &doc, json!([b]));
    let err = import(&req).unwrap_err();
    assert!(err.contains("outside this import"), "{err}");
    assert!(!out.exists());

    let mut clash = b.clone();
    clash["sceneFields"][0]["name"] = json!("title");
    let mut bad = prepare(&root, &out, &doc, json!([clash]));
    bad.extend(["--import-document".into(), destination.into()]);
    let err = import(&bad).unwrap_err();
    assert!(err.contains("duplicate script field title"), "{err}");
    assert!(!out.exists());

    req = prepare(&root, &out, &doc, json!([b]));
    req.extend(["--import-document".into(), destination.into()]);
    import(&req).unwrap();
    let report: Value =
        serde_json::from_slice(&fs::read(out.join("Migration/cocos-import.json")).unwrap())
            .unwrap();
    let target = report["documents"][1]["scene"].as_str().unwrap();
    assert!(out.join(target).is_file());
    assert_ne!(target, "assets/scenes/Menu.mscene.ron");
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let button = scene
        .entities
        .iter()
        .find(|e| e.ui_button.is_some())
        .unwrap();
    let field = &button.scripts[0].fields[1];
    assert_eq!(field.name, "go");
    assert_eq!(field.value, me_script::ScriptFieldValue::Str(target.into()));
    let map: Value =
        serde_json::from_slice(&fs::read(out.join("Migration/Menu.json")).unwrap()).unwrap();
    assert_eq!(map["nativePorts"][0]["sceneFields"]["go"]["path"], target);
}

#[test]
fn native_click_data_is_local_to_each_button_even_when_script_is_shared() {
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path().join("Source");
    let out = dir.path().join("Native");
    let (mut doc, mut first) = menu(&root, dir.path());
    // Add a second button using the same receiver and script.
    doc[1]["_children"] = json!([{"__id__":2},{"__id__":9}]);
    doc[8]["customEventData"] = json!("0");
    doc.as_array_mut().unwrap().extend([
        json!({"__type__":"cc.Node","_name":"Chest","_parent":{"__id__":1},"_components":[{"__id__":10},{"__id__":11}]}),
        json!({"__type__":"cc.UITransform","node":{"__id__":9},"_contentSize":{"width":64,"height":64}}),
        json!({"__type__":"cc.Button","node":{"__id__":9},"_clickEvents":[{"__id__":12}]}),
        json!({"__type__":"cc.ClickEvent","target":{"__id__":1},"_componentId":"SampleMenu","handler":"OpenChest","customEventData":"02号"}),
    ]);
    first["clickEvent"]["dataField"] = json!("title");
    let bad = prepare(&root, &out, &doc, json!([first]));
    assert!(
        import(&bad)
            .unwrap_err()
            .contains("duplicate script field title")
    );
    assert!(!out.exists());
    first["clickEvent"]["dataField"] = json!("box");
    first["clickEvent"]["handlerField"] = json!("handlerName");
    first["entityFields"] =
        json!([{"name":"receiver","target":{"reference":"node","sourceNode":1}}]);
    let mut second = first.clone();
    second["clickEvent"]["sourceNode"] = json!(9);
    second["clickEvent"]["buttonComponent"] = json!(11);
    second["clickEvent"]["handler"] = json!("OpenChest");
    let request = prepare(&root, &out, &doc, json!([first, second]));
    import(&request).unwrap();
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let receiver = scene.entities.iter().find(|e| e.name == "Menu").unwrap();
    let map: Value =
        serde_json::from_slice(&fs::read(out.join("Migration/Menu.json")).unwrap()).unwrap();
    for (index, (name, data, handler)) in [("Title", "0", "Start"), ("Chest", "02号", "OpenChest")]
        .into_iter()
        .enumerate()
    {
        let e = scene.entities.iter().find(|e| e.name == name).unwrap();
        let fields = &e.scripts[0].fields;
        let value = |name: &str| {
            &fields
                .iter()
                .find(|field| field.name == name)
                .unwrap()
                .value
        };
        assert_eq!(value("box"), &me_script::ScriptFieldValue::Str(data.into()));
        assert_eq!(
            value("handlerName"),
            &me_script::ScriptFieldValue::Str(handler.into())
        );
        assert_eq!(
            value("receiver"),
            &me_script::ScriptFieldValue::EntityRef(me_script::ScriptEntityRef::Entity(
                receiver.stable_id
            ))
        );
        let click = &map["nativePorts"][index]["clickEvent"];
        assert_eq!(click["handler"], handler);
        assert_eq!(click["handlerField"], "handlerName");
        assert_eq!(click["dataField"], "box");
    }
}

#[test]
fn native_button_click_handler_field_requires_the_source_handler_and_a_unique_slot_name() {
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path().join("Source");
    let out = dir.path().join("Native");
    let (doc, mut behaviour) = menu(&root, dir.path());
    behaviour["sceneFields"] = json!([{"name":"go","document":"assets/Menu.prefab"}]);
    behaviour["clickEvent"]["dataField"] = json!("box");
    for invalid in ["box", "title", "go", "", "bad field"] {
        behaviour["clickEvent"]["handlerField"] = json!(invalid);
        let err = import(&prepare(&root, &out, &doc, json!([behaviour]))).unwrap_err();
        assert!(
            err.contains("Invalid or duplicate script field"),
            "{invalid}: {err}"
        );
        assert!(!out.exists());
    }
    behaviour["clickEvent"]["handlerField"] = json!("handlerName");
    behaviour["clickEvent"]
        .as_object_mut()
        .unwrap()
        .remove("dataField");
    let mut changed = doc.clone();
    changed[8]["handler"] = json!("NotStart");
    let err = import(&prepare(&root, &out, &changed, json!([behaviour]))).unwrap_err();
    assert!(err.contains("click port"), "{err}");
    assert!(!out.exists());
    import(&prepare(&root, &out, &doc, json!([behaviour]))).unwrap();
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let button = scene
        .entities
        .iter()
        .find(|e| e.ui_button.is_some())
        .unwrap();
    assert_eq!(
        button.scripts[0].fields.last().unwrap().value,
        me_script::ScriptFieldValue::Str("Start".into())
    );
}

#[test]
fn native_button_click_handler_and_data_fields_both_count_toward_slot_limit() {
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path().join("Source");
    let out = dir.path().join("Native");
    let (doc, mut behaviour) = menu(&root, dir.path());
    behaviour["entityFields"] = Value::Array(
        (0..255)
            .map(|i| {
                json!({
                    "name":format!("receiver{i}"), "target":{"reference":"node","sourceNode":1}
                })
            })
            .collect(),
    );
    behaviour["clickEvent"]["dataField"] = json!("box");
    behaviour["clickEvent"]["handlerField"] = json!("handlerName");
    let err = import(&prepare(&root, &out, &doc, json!([behaviour]))).unwrap_err();
    assert!(err.contains("Too many native script fields"), "{err}");
    assert!(!out.exists());
}

#[test]
fn native_generated_button_target_roundtrips_without_a_name_search() {
    use me_script::{ScriptEntityRef, ScriptFieldValue};
    let dir = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = dir.path().join("Source");
    let out = dir.path().join("Native");
    let (doc, mut b) = menu(&root, dir.path());
    let config = dir.path().join("port.json");
    for (owner, key) in [(6, 2), (3, 99), (3, 2)] {
        b["entityFields"][0]["target"] = json!({"generatedBy":owner,"key":key});
        let request = prepare(&root, &out, &doc, json!([b]));
        let mut manifest: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
        // The source button and both generated labels have the same name.
        manifest["generatedUi"] = json!([{"ownerComponent":3,"nodes":[
            {"key":1,"name":"Title","rect":{},"label":{"text":"first"}},
            {"key":2,"name":"Title","rect":{},"label":{"text":"second"}}]}]);
        fs::write(&config, manifest.to_string()).unwrap();
        let result = import(&request);
        if owner != 3 || key != 2 {
            assert!(
                result
                    .unwrap_err()
                    .contains("Missing native entity for field title")
            );
            assert!(!out.exists());
        } else {
            result.unwrap();
        }
    }
    let path = out.join("assets/scenes/Menu.mscene.ron");
    let scene = me_scene::load_scene_ron(&path).unwrap();
    let button = scene
        .entities
        .iter()
        .find(|r| r.ui_button.is_some())
        .unwrap();
    let target = scene
        .entities
        .iter()
        .find(|r| r.ui_text.as_ref().is_some_and(|t| t.text == "second"))
        .unwrap();
    assert_eq!(target.name, button.name);
    assert_ne!(target.stable_id, button.stable_id);
    assert!(target.prefab_link.is_some());
    assert_eq!(
        button.scripts[0].fields[0].value,
        ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(target.stable_id))
    );
}
