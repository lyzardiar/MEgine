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
    fs::write(&script, "export default {fields:{title:{type:'entity'}}, onCanvasClick(ctx){ctx.setText(this.title,'OK');}}").unwrap();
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
