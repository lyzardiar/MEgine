mod audio;
mod button_click;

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

pub(super) fn fixture(root: &Path) {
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
fn native_initial_values_target_real_components_and_are_only_applied_once() {
    use sha2::{Digest, Sha256};
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    let file = root.join("assets/Menu.prefab");
    let mut doc: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    doc[3]["title"] = json!({"__id__":5});
    fs::write(&file, doc.to_string()).unwrap();
    let binding = |value: Value| json!({"ownerComponent":3,"target":{"reference":"title","sourceNode":2},"value":value});
    let mut m = json!({"document":"assets/Menu.prefab","sourceSha256":format!("{:x}",Sha256::digest(fs::read(&file).unwrap()))});
    let manifest = temp.path().join("initial.json");
    let mut request = args(&root, &out, "assets/Menu.prefab");
    request.extend(["--import-port".into(), manifest.clone().into_os_string()]);
    for bad in [
        vec![binding(json!({"spriteFrame":"missing"}))],
        vec![
            binding(json!({"active":true})),
            binding(json!({"active":false})),
        ],
    ] {
        m["nodeDefaults"] = json!(bad);
        fs::write(&manifest, m.to_string()).unwrap();
        assert!(import(&request).is_err());
        assert!(!out.exists());
    }
    m["nodeDefaults"] = json!([
        binding(json!({"text":"队长"})),
        binding(json!({"active":true}))
    ]);
    fs::write(&manifest, m.to_string()).unwrap();
    import(&request).unwrap();
    let path = out.join("assets/scenes/Menu.mscene.ron");
    let mut scene = me_scene::load_scene_ron(&path).unwrap();
    let label = scene
        .entities
        .iter_mut()
        .find(|e| e.ui_text.is_some())
        .unwrap();
    assert!(label.active);
    assert_eq!(label.ui_text.as_ref().unwrap().text, "队长");
    label.ui_text.as_mut().unwrap().text = "Edited".to_owned();
    me_scene::save_scene_ron(&path, &scene).unwrap();
    assert!(
        me_scene::load_scene_ron(&path)
            .unwrap()
            .entities
            .iter()
            .any(|e| e.ui_text.as_ref().is_some_and(|t| t.text == "Edited"))
    );
}

#[test]
fn native_behaviour_follows_source_edges_and_persists_entity_fields() {
    use me_script::{ScriptEntityRef, ScriptFieldValue};
    use sha2::{Digest, Sha256};
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    let file = root.join("assets/Menu.prefab");
    let mut doc: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    doc[3]["panel"] = json!({"__id__":1});
    fs::write(&file, doc.to_string()).unwrap();
    let path = "scripts/control.js";
    let script = temp.path().join(path);
    fs::create_dir(script.parent().unwrap()).unwrap();
    fs::write(&script, "export default {fields:{title:{type:'entity'}}}").unwrap();
    let meta = AssetMeta::for_path(path, ImporterKind::Script);
    meta.write(&script).unwrap();
    let field =
        json!({"name":"title","target":{"reference":"panel","children":[0],"sourceNode":2}});
    let m = json!({"document":"assets/Menu.prefab","sourceSha256":format!("{:x}",Sha256::digest(fs::read(&file).unwrap())),
        "behaviours":[{"ownerComponent":3,"script":path,"guidBytes":meta.guid.0,"entityFields":[field]}]});
    let manifest = temp.path().join("native.json");
    let mut request = args(&root, &out, "assets/Menu.prefab");
    request.extend(["--import-port".into(), manifest.clone().into_os_string()]);
    for bad in [
        json!([field, field]),
        json!([{"name":"title","target":{"reference":"panel","children":[0],"sourceNode":1}}]),
        json!([{"name":"title","target":{"reference":"panel","children":[1],"sourceNode":2}}]),
    ] {
        let mut invalid = m.clone();
        invalid["behaviours"][0]["entityFields"] = bad;
        fs::write(&manifest, invalid.to_string()).unwrap();
        assert!(import(&request).is_err());
        assert!(!out.exists());
    }
    fs::write(&manifest, m.to_string()).unwrap();
    import(&request).unwrap();
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let control = scene
        .entities
        .iter()
        .find(|e| !e.scripts.is_empty())
        .unwrap();
    let title = scene.entities.iter().find(|e| e.ui_text.is_some()).unwrap();
    assert_eq!(control.scripts[0].fields[0].name, "title");
    assert_eq!(
        control.scripts[0].fields[0].value,
        ScriptFieldValue::EntityRef(ScriptEntityRef::Entity(title.stable_id))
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
fn native_baked_sequence_is_editable_and_preserves_prefab_animation_targets() {
    use sha2::{Digest, Sha256};
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    let digest = Sha256::digest(fs::read(root.join("assets/Menu.prefab")).unwrap());
    let bundle = temp.path().join("sequence.json");
    let path = temp.path().join("timing.json");
    fs::write(&bundle,json!({"document":"assets/Menu.prefab","sourceSha256":format!("{digest:x}"),
        "imageSequences":[{"ownerComponent":3,"name":"Effect","timing":"timing.json","posterFrame":2}]
    }).to_string()).unwrap();
    let mut request = args(&root, &out, "assets/Menu.prefab");
    request.extend(["--import-port".into(), bundle.into_os_string()]);
    for (i, alpha) in [0, 0, 255, 0].into_iter().enumerate() {
        image::RgbaImage::from_pixel(2, 3, image::Rgba([255, 0, 0, alpha]))
            .save(temp.path().join(format!("{i}.png")))
            .unwrap();
    }
    let times = json!({"schemaVersion":1,"width":2,"height":3,"fps":4,"durationSeconds":1.,"loop":true,
       "logicalSize":[23,34],"pivot":[0.5,1],"alphaMode":"straight","interpolation":"step",
       "keys":(0..4).map(|i|json!({"frame":i,"timeSeconds":f64::from(i)*0.25,"path":format!("{i}.png")})).collect::<Vec<_>>()});
    for (key, val) in [
        ("path", json!("../2.png")),
        ("timeSeconds", json!(0.6)),
        ("frame", json!(1)),
    ] {
        let mut bad = times.clone();
        bad["keys"][2][key] = val;
        fs::write(&path, bad.to_string()).unwrap();
        assert!(import(&request).is_err(), "{key}");
        assert!(!out.exists());
    }
    fs::write(&path, times.to_string()).unwrap();
    import(&request).unwrap();
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let effect = scene.entities.iter().find(|e| e.name == "Effect").unwrap();
    let rect = effect.rect_transform.unwrap();
    assert_eq!(rect.anchor_min, [0.1, 0.4]);
    assert_eq!(rect.size_delta, [23.0, 34.0]);
    assert!(effect.prefab_link.is_some());
    let player = effect.animation_player_2d.as_ref().unwrap();
    assert_eq!(
        player.bindings[0].target,
        me_scene::AnimationTarget2D::Entity(effect.stable_id)
    );
    let me_scene::AnimationDriver2D::Timeline(clip) = &player.driver else {
        panic!("Missing clip")
    };
    let text = fs::read_to_string(out.join(&clip.path)).unwrap();
    let (clip, errors) = me_anim::AnimationClip2D::from_ron(&text).unwrap();
    assert!(errors.is_empty());
    let me_anim::TrackKind2D::ImageFrame { keys } = &clip.tracks[0].kind else {
        panic!("Missing frames")
    };
    assert_eq!(keys.iter().map(|e| e.tick).collect::<Vec<_>>(), [0, 2, 3]);
    assert_eq!(keys[0].value, keys[2].value);
    assert_ne!(keys[0].value, keys[1].value);
    assert_eq!(
        Some(keys[1].value.sprite_guid),
        effect.ui_image.as_ref().unwrap().sprite_guid
    );
    for key in keys {
        let png = out.join(&key.value.sprite_path);
        assert!(png.is_file() && AssetMeta::sidecar_path(&png).is_file());
    }
}

#[test]
fn native_generated_ui_checks_parent_order_and_reopens_with_local_script() {
    use sha2::{Digest, Sha256};
    let temp = StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    let digest = Sha256::digest(fs::read(root.join("assets/Menu.prefab")).unwrap());
    let script = "scripts/phase.js";
    let meta = AssetMeta::for_path(script, ImporterKind::Script);
    fs::create_dir(temp.path().join("scripts")).unwrap();
    fs::write(
        temp.path().join(script),
        "export default {onEnable(ctx){ctx.setText('Ready')}}",
    )
    .unwrap();
    meta.write(&temp.path().join(script)).unwrap();
    let nodes = json!([
        {"key":1,"name":"Guide","rect":{}},
        {"key":2,"parent":1,"name":"Area","rect":{"size_delta":[110,2]},"fill":[1,0,0,1]},
        {"key":3,"name":"Info","rect":{"anchored_position":[0,-610]},
          "label":{"text":"启动","font_size":26},"script":{"path":script,"guidBytes":meta.guid.0}}
    ]);
    let manifest = temp.path().join("group.json");
    let mut request = args(&root, &out, "assets/Menu.prefab");
    request.extend(["--import-port".into(), manifest.clone().into_os_string()]);
    let write = |children: Value| {
        fs::write(
            &manifest,
            json!({"document":"assets/Menu.prefab","sourceSha256":format!("{digest:x}"),
            "generatedUi":[{"ownerComponent":3,"prepend":true,"nodes":children}]})
            .to_string(),
        )
        .unwrap();
    };
    for (key, val) in [
        ("parent", json!(3)),
        ("key", json!(1)),
        ("fill", json!([1, 0, -1, 1])),
    ] {
        let mut bad = nodes.clone();
        bad[1][key] = val;
        write(bad);
        assert!(import(&request).is_err());
        assert!(!out.exists());
    }
    write(nodes);
    import(&request).unwrap();
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let lookup = |name: &str| scene.entities.iter().find(|e| e.name == name).unwrap();
    assert_eq!(lookup("Title").sibling_index, 2);
    assert_eq!(lookup("Area").parent_id, Some(lookup("Guide").stable_id));
    let area = lookup("Area");
    assert!(area.active && area.ui_button.is_none());
    assert!(!area.ui_image.as_ref().unwrap().raycast_target);
    let info = lookup("Info");
    assert_eq!(info.ui_text.as_ref().unwrap().text, "启动");
    assert_eq!(info.scripts[0].script_guid, Some(meta.guid));
    assert_eq!(info.scripts[0].script_path, "assets/scripts/phase.js");
    assert!(info.active && info.scripts[0].fields.is_empty());
    assert!(info.prefab_link.is_some());
}

#[test]
fn native_generated_ui_button_roundtrips_and_dispatches_its_scene_field() {
    use me_script::{
        ActiveRuntimeScene, SceneSwitchQueue, SceneSwitchTarget, ScriptSessionOptions,
    };
    use sha2::{Digest, Sha256};

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E567");
    fs::create_dir_all(&base).unwrap();
    let temp = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    let menu = "assets/Menu.prefab";
    let target = "assets/sub/Menu.prefab";
    let data = fs::read(root.join(menu)).unwrap();
    let digest = Sha256::digest(&data);
    fs::create_dir(root.join("assets/sub")).unwrap();
    fs::write(root.join(target), data).unwrap();
    fs::write(
        root.join(format!("{target}.meta")),
        json!({"importer":"prefab","uuid":"7d8d19f1-41bb-41e4-bbf4-c5b729abacaa"}).to_string(),
    )
    .unwrap();
    let script = "scripts/open.js";
    let asset = temp.path().join(script);
    fs::create_dir(asset.parent().unwrap()).unwrap();
    fs::write(&asset, "export default {fields:{destination:{type:'string',default:''}},onCanvasClick(ctx){ctx.scene.load(this.destination)}}").unwrap();
    let meta = AssetMeta::for_path(script, ImporterKind::Script);
    meta.write(&asset).unwrap();
    let manifest = temp.path().join("ui.json");
    let mut request = args(&root, &out, menu);
    request.extend([
        "--import-document".into(),
        target.into(),
        "--import-port".into(),
        manifest.clone().into_os_string(),
    ]);
    let button = json!({"key":1,"name":"Continue","rect":{"size_delta":[140,44]},
        "fill":[0.1,0.4,0.7,1],"button":true,
        "script":{"path":script,"guidBytes":meta.guid.0,"sceneFields":[{"name":"destination","document":target}]}});
    let write = |nodes: Value| {
        fs::write(
            &manifest,
            json!({"document":menu,"sourceSha256":format!("{digest:x}"),
        "generatedUi":[{"ownerComponent":3,"nodes":nodes}]})
            .to_string(),
        )
        .unwrap()
    };

    for (key, value, error) in [
        (
            "fill",
            Value::Null,
            "requires fill, spriteFrame or spriteResource and a script",
        ),
        (
            "script",
            Value::Null,
            "requires fill, spriteFrame or spriteResource and a script",
        ),
        ("active", json!("false"), "boolean"),
        ("button", json!(1), "boolean"),
    ] {
        let mut invalid = button.clone();
        invalid[key] = value;
        write(json!([invalid]));
        let message = import(&request).unwrap_err();
        assert!(message.contains(error), "{message}");
        assert!(!out.exists());
    }
    for (fields, error) in [
        (
            json!([{"name":"destination","document":target},{"name":"destination","document":menu}]),
            "duplicate script field",
        ),
        (
            json!([{"name":"bad name","document":target}]),
            "Invalid or duplicate script field",
        ),
        (
            json!([{"name":"destination","document":"assets/Missing.prefab"}]),
            "outside this import",
        ),
        (
            Value::Array(
                (0..257)
                    .map(|i| json!({"name":format!("field{i}"),"document":target}))
                    .collect(),
            ),
            "Too many native script fields",
        ),
    ] {
        let mut invalid = button.clone();
        invalid["script"]["sceneFields"] = fields;
        write(json!([invalid]));
        let message = import(&request).unwrap_err();
        assert!(message.contains(error), "{message}");
        assert!(!out.exists());
    }

    let mut hidden = button.clone();
    hidden["key"] = json!(2);
    hidden["name"] = json!("Back");
    hidden["active"] = json!(false);
    hidden["script"]["sceneFields"][0]["document"] = json!(menu);
    write(json!([button, hidden]));
    import(&request).unwrap();
    let report: Value =
        serde_json::from_slice(&fs::read(out.join("Migration/cocos-import.json")).unwrap())
            .unwrap();
    let first = report["documents"][0]["scene"].as_str().unwrap();
    let second = report["documents"][1]["scene"].as_str().unwrap();
    assert_ne!(first, second);
    assert!(out.join(second).is_file());
    let scene = me_scene::load_scene_ron(&out.join(first)).unwrap();
    let ports: Value =
        serde_json::from_slice(&fs::read(out.join("Migration/Menu.json")).unwrap()).unwrap();
    let ports = ports["nativePorts"].as_array().unwrap();
    let group = ports.iter().find(|p| p["type"] == "generatedUi").unwrap();
    for (key, name, active, document, path) in [
        (1, "Continue", true, target, second),
        (2, "Back", false, menu, first),
    ] {
        let e = scene.entities.iter().find(|e| e.name == name).unwrap();
        assert_eq!(e.active, active);
        assert!(
            e.ui_button.as_ref().unwrap().interactable
                && e.ui_image.as_ref().unwrap().raycast_target
        );
        assert!(e.prefab_link.is_some());
        let slot = &e.scripts[0];
        assert_eq!(slot.script_guid, Some(meta.guid));
        assert_eq!(slot.fields[0].name, "destination");
        assert_eq!(
            slot.fields[0].value,
            me_script::ScriptFieldValue::Str(path.into())
        );
        let script = ports
            .iter()
            .find(|p| p["type"] == "uiScript" && p["entity"] == e.stable_id)
            .unwrap();
        assert_eq!(script["slot"], slot.slot_id);
        assert_eq!(
            script["sceneFields"]["destination"],
            json!({"document":document,"path":path})
        );
        let node = group["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["key"] == key)
            .unwrap();
        assert_eq!(node["button"], true);
        assert_eq!(
            node.get("active").and_then(Value::as_bool).unwrap_or(true),
            active
        );
    }

    let mut app = crate::build_editor_shell_app(true);
    let entities = me_scene::restore_scene_snapshot(&mut app.world, &scene);
    app.world
        .insert_resource(SceneSwitchQueue::new(ActiveRuntimeScene {
            name: "Menu".into(),
            path: first.into(),
            build_index: Some(0),
            enabled_count: 2,
        }));
    me_script::begin_play_session(
        &mut app.world,
        ScriptSessionOptions::editor(&out, None).with_adapter(me_scene::SceneScriptHost),
    )
    .unwrap();
    let hidden = scene.entities.iter().find(|e| e.name == "Back").unwrap();
    me_script::dispatch_canvas_click(&mut app.world, entities[&hidden.stable_id], 1, None).unwrap();
    assert!(app.world.resource::<SceneSwitchQueue>().pending().is_none());
    let owner = scene
        .entities
        .iter()
        .find(|e| e.name == "Continue")
        .unwrap();
    me_script::dispatch_canvas_click(&mut app.world, entities[&owner.stable_id], 1, None).unwrap();
    assert_eq!(
        app.world.resource_mut::<SceneSwitchQueue>().take_request(),
        Some(SceneSwitchTarget::PathOrName(second.into()))
    );
}

#[test]
fn native_generated_ui_sprite_frames_reopen_with_native_pixels_guids_and_buttons() {
    use sha2::{Digest, Sha256};

    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/E570");
    fs::create_dir_all(&base).unwrap();
    let temp = StagingDir::new(&base.canonicalize().unwrap()).unwrap();
    let root = temp.path().join("Source");
    let out = temp.path().join("Native");
    fixture(&root);
    let owner = "00000000-0000-4000-8000-000000000123";
    let uuid = format!("{owner}@f9941");
    let pixel = image::Rgba([42u8, 128, 175, 255]);
    image::RgbaImage::from_pixel(4, 3, pixel)
        .save(root.join("assets/hero.png"))
        .unwrap();
    fs::write(
        root.join("assets/hero.png.meta"),
        json!({"importer":"image","uuid":owner,
        "subMetas":{"f9941":{"importer":"sprite-frame","name":"spriteFrame","uuid":uuid,
            "userData":{"trimX":1,"width":2,"height":3,"rawWidth":4,"rawHeight":3}}}})
        .to_string(),
    )
    .unwrap();

    let menu = "assets/Menu.prefab";
    let mut doc: Value = serde_json::from_slice(&fs::read(root.join(menu)).unwrap()).unwrap();
    doc[1]["_components"]
        .as_array_mut()
        .unwrap()
        .push(json!({"__id__":6}));
    doc.as_array_mut()
        .unwrap()
        .push(json!({"__type__":"cc.Sprite","node":{"__id__":1},
        "_type":0,"_spriteFrame":{"__uuid__":uuid}}));
    let data = serde_json::to_vec(&doc).unwrap();
    let digest = Sha256::digest(&data);
    fs::write(root.join(menu), data).unwrap();
    let script = "scripts/battle.js";
    let asset = temp.path().join(script);
    fs::create_dir(asset.parent().unwrap()).unwrap();
    fs::write(&asset, "export default {onCanvasClick(ctx){}}").unwrap();
    let script_meta = AssetMeta::for_path(script, ImporterKind::Script);
    script_meta.write(&asset).unwrap();

    let manifest = temp.path().join("ui.json");
    let mut request = args(&root, &out, menu);
    request.extend(["--import-port".into(), manifest.clone().into_os_string()]);
    let write = |nodes: Value| {
        fs::write(
            &manifest,
            json!({"document":menu,"sourceSha256":format!("{digest:x}"),
            "generatedUi":[{"ownerComponent":3,"nodes":nodes}]})
            .to_string(),
        )
        .unwrap()
    };
    let battle = json!({"key":1,"name":"Battle","rect":{},"fill":[0.25,0.5,1,0.75],
        "spriteFrame":{"uuid":uuid}});
    for (field, value, token, reason) in [
        (
            "spriteFrame",
            json!({"uuid":"unresolved"}),
            "unresolved",
            "invalid SpriteFrame",
        ),
        (
            "spriteFrame",
            json!({"uuid":uuid,"preserveOriginal":"yes"}),
            uuid.as_str(),
            "boolean",
        ),
        ("spriteFrame", json!({}), "<missing UUID>", "missing field"),
        (
            "label",
            json!({"text":"overlap"}),
            uuid.as_str(),
            "cannot share",
        ),
        ("fill", json!([0, 0, 2, 1]), uuid.as_str(), "channels"),
        ("button", json!(true), uuid.as_str(), "script"),
    ] {
        let mut invalid = battle.clone();
        invalid[field] = value;
        write(json!([invalid]));
        let error = import(&request).unwrap_err();
        for context in [menu, "Battle", "key 1", token, reason] {
            assert!(error.contains(context), "missing {context:?} in {error}");
        }
        assert!(!out.exists());
    }

    let gate = json!({"key":2,"name":"Gate","rect":{},"button":true,
        "script":{"path":script,"guidBytes":script_meta.guid.0},
        "spriteFrame":{"uuid":uuid,"preserveOriginal":true}});
    write(json!([battle, gate]));
    import(&request).unwrap();
    fs::rename(&root, temp.path().join("disconnected-source")).unwrap();
    let scene = me_scene::load_scene_ron(&out.join("assets/scenes/Menu.mscene.ron")).unwrap();
    let source: me_scene::PrefabAsset =
        ron::from_str(&fs::read_to_string(out.join("assets/prefabs/Menu.prefab.ron")).unwrap())
            .unwrap();
    let find = |name: &str| scene.entities.iter().find(|e| e.name == name).unwrap();
    let cropped = find("Battle").ui_image.as_ref().unwrap();
    let original = find("Gate").ui_image.as_ref().unwrap();
    let ordinary = find("Menu").ui_image.as_ref().unwrap();
    assert_eq!(ordinary.sprite_guid, cropped.sprite_guid);
    assert_eq!(ordinary.sprite_path, cropped.sprite_path);
    assert_ne!(cropped.sprite_guid, original.sprite_guid);
    assert_ne!(cropped.sprite_path, original.sprite_path);
    assert_eq!(cropped.color, [0.25, 0.5, 1.0, 0.75]);
    assert!(!cropped.raycast_target && find("Battle").ui_button.is_none());
    assert_eq!(original.color, [1.0; 4]);
    assert!(original.raycast_target && find("Gate").ui_button.as_ref().unwrap().interactable);
    assert_eq!(find("Gate").scripts[0].script_guid, Some(script_meta.guid));

    let report: Value =
        serde_json::from_slice(&fs::read(out.join("Migration/Menu.json")).unwrap()).unwrap();
    let group = report["nativePorts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["type"] == "generatedUi")
        .unwrap();
    for (name, preserve_original, image, width) in
        [("Battle", false, cropped, 2), ("Gate", true, original, 4)]
    {
        let host = find(name);
        assert!(host.prefab_link.is_some());
        let template = source.entities.iter().find(|e| e.name == name).unwrap();
        assert_eq!(template.ui_image, host.ui_image);
        assert_eq!(template.ui_button, host.ui_button);
        let native = out.join(&image.sprite_path);
        let meta = AssetMeta::read(&native, &image.sprite_path, ImporterKind::Sprite).unwrap();
        assert_eq!(image.sprite_guid, Some(meta.guid));
        let pixels = image::open(native).unwrap().to_rgba8();
        assert_eq!(pixels.dimensions(), (width, 3));
        assert_eq!(*pixels.get_pixel(1, 1), pixel);
        if preserve_original {
            assert_eq!(pixels.get_pixel(0, 1)[3], 0);
            assert_eq!(pixels.get_pixel(3, 1)[3], 0);
        }
        let node = group["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"] == name)
            .unwrap();
        assert_eq!(
            node["spriteFrame"],
            json!({"uuid":uuid,"preserveOriginal":preserve_original,
            "spritePath":image.sprite_path,"spriteGuid":meta.guid.to_string(),"spriteSliceId":image.sprite_slice_id})
        );
    }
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
