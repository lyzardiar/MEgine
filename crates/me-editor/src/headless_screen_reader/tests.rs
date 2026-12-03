use super::*;
use accesskit::{Action, Node, NodeId, Rect, Role, TreeUpdate};
use me_ui_bridge::CanvasA11ySnapshot;
use std::fs;

const FIXTURE: &str = "assets/canvas-screen-reader";
const MOVED: &str = r#"SetViewport(size: (960, 540), dpi: 1.5, content_origin_px: (36.0, 24.0), client_origin_px: (80.0, 40.0))"#;

fn replay(root: &Path, name: &str, scene: &str, input: &str) -> Value {
    let scene_path = root.join(format!("{FIXTURE}/scenes/{name}.mscene.ron"));
    let script = root.join(format!("{name}.ron"));
    let report = root.join(format!("{name}.json"));
    fs::write(&scene_path, scene).unwrap();
    fs::write(&script, input).unwrap();
    replay_scene(root, &scene_path, script, report)
}

fn replay_scene(root: &Path, scene: &Path, script: PathBuf, report: PathBuf) -> Value {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.to_owned(), root.join("assets"));
    state.open_scene_document(scene, &mut app).unwrap();
    app.tick_edit_only();
    let args = ["--width", "640", "--height", "360", "--canvas-screen-reader-evidence"].map(OsString::from);
    run(&mut app, &mut state, &Options::new(&args, script, report.clone()).unwrap()).unwrap();
    let saved = fs::read_to_string(report).unwrap();
    for private in ["SR_PRIVATE_A17", "SR_Z4", "SR_PREEDIT_M6", "SR_REPLACEMENT_B29", "SR_COMMIT_P8", "••", "**"] {
        assert!(!saved.contains(private), "private payload reached the report");
        assert!(state.console_logs.iter().all(|entry| !entry.message.contains(private)), "private payload reached the Editor console");
    }
    serde_json::from_str(&saved).unwrap()
}

fn raw(frame: &Value) -> TreeUpdate { serde_json::from_value(frame["evidence"]["tree_update"].clone()).unwrap() }

fn node<'a>(tree: &'a TreeUpdate, label: &str) -> (NodeId, &'a Node) {
    tree.nodes.iter().find(|(id, node)| CanvasA11ySnapshot::owns_id(*id) && node.label() == Some(label))
        .map(|(id, node)| (*id, node)).unwrap()
}

#[test]
#[ignore = "requires the frozen SR-05 scene, script and replay inputs"]
fn sr05_editor_pointer_release() {
    std::thread::Builder::new().stack_size(8 * 1024 * 1024).spawn(|| {
        let root = PathBuf::from(std::env::var_os("ME_SR05_HOST_FIXTURES").expect("SR-05 fixture directory"));
        let output = PathBuf::from(std::env::var_os("ME_SR05_HOST_OUTPUT").expect("SR-05 evidence directory"));
        fs::create_dir_all(&output).unwrap();
        for (case, expected_focus, x, y) in [("transparent", "音量", 80, 70), ("modal", "确认", 400, 56)] {
            for track in if case == "transparent" { &["pointer", "gamepad", "scroll"][..] } else { &["pointer", "gamepad"][..] } {
                let project = root.join(case);
                let scene = project.join(FIXTURE).join("scenes/Dynamic.mscene.ron");
                let report = output.join(format!("{case}-{track}-editor.json"));
                let script = output.join(format!("{case}-{track}.ron"));
                match *track {
                    "gamepad" => { fs::copy(project.join("gamepad.ron"), &script).unwrap(); }
                    "scroll" => {
                        let source = fs::read_to_string(project.join("pointer.ron")).unwrap();
                        fs::write(&script, source.replace("[GamepadButton(North, true)]", "[Wheel(80.0, 120.0, 0.0, -16.0)]")
                            .replace("Release(80.0, 120.0), GamepadButton(North, false)", "Release(80.0, 120.0)")).unwrap();
                    }
                    _ => {
                        let source = fs::read_to_string(project.join("pointer.ron")).unwrap();
                        let (frames, _) = source.rsplit_once("])").unwrap();
                        fs::write(&script, format!(r#"{frames}
                            (input: "[Press({x}.0, {y}.0)]"),
                            (input: "[Release({x}.0, {y}.0)]"),
                            (input: "[Release({x}.0, {y}.0)]"),
                        ])"#)).unwrap();
                    }
                }
                let result = replay_scene(&project, &scene, script, report.clone());
                let frames = result["frames"].as_array().unwrap();
                let label = |frame: usize| frames[frame]["nodes"].as_array().unwrap().iter().find(|node| node["id"] == frames[frame]["focus"]).unwrap()["label"].as_str().unwrap();
                assert_eq!(label(3), expected_focus, "{case}/{track}");
                assert_eq!(label(4), expected_focus, "{case}/{track}");
                assert_eq!(frames[4]["receipts"][0]["outcome"]["status"], "stale", "{case}/{track}");
                assert_eq!(frames[4]["evidence"]["callbacks"], json!([]), "{case}/{track}: {}", report.display());
                let pointer = |frame: usize, key: &str| &frames[frame]["evidence"]["scrollbar"][key][0];
                if *track == "gamepad" {
                    let callbacks = frames[2]["evidence"]["callbacks"].as_array().unwrap();
                    assert_eq!(callbacks.len(), 1);
                    assert_eq!(callbacks[0]["kind"], "toggle_value_changed");
                } else {
                    assert_eq!(pointer(2, "pointers")["capture"], 21);
                    assert_eq!(frames[3]["evidence"]["scrollbar"]["cancels"].as_array().unwrap().len(), 1);
                    assert_eq!(pointer(3, "cancels")["receiver"], 21);
                    if *track == "pointer" { assert_eq!(pointer(3, "cancels")["reason"], "ReceiverInvalid"); }
                    let release = pointer(4, "pointers");
                    assert_eq!(release["consumed"], true);
                    for field in ["hit", "receiver", "capture"] { assert_eq!(release[field], Value::Null); }
                    if *track == "pointer" {
                        assert_eq!(frames[5]["evidence"]["callbacks"], json!([]));
                        let callbacks = frames[6]["evidence"]["callbacks"].as_array().unwrap();
                        assert_eq!(callbacks.len(), 1);
                        assert_eq!(callbacks[0]["kind"], "click");
                        assert_eq!(frames[7]["evidence"]["callbacks"], json!([]));
                    } else { assert_eq!(frames[3]["evidence"]["game_wheel"][0]["layout_changed"], true); }
                }
                println!("SR-05 Editor {case}/{track}: focus={expected_focus}, stale, late release=0");
            }
        }
    }).unwrap().join().unwrap();
}

#[test]
fn sr06_scene_selection_and_ctrl_save() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = repo.join("tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_65def7de").join(me_project::unique_id().unwrap());
    let folder = root.join(FIXTURE).join("scenes");
    fs::create_dir_all(&folder).unwrap();
    let source = fs::read_to_string(repo.join(FIXTURE).join("scenes/Main.mscene.ron")).unwrap();
    // Opening a perspective scene leaves selection empty. Place the camera mesh to the right of the Canvas controls.
    let fixture = source.replacen("translation: (0.0, 0.0, 10.0)", "translation: (1.86, 0.7, -0.67)", 1)
        .replacen("projection: Orthographic", "projection: Perspective", 1)
        .replacen("camera: Some(", "mesh: Some((mesh_id: 0, base_color: (1.0, 1.0, 1.0, 1.0), metallic: 0.0, roughness: 0.6, emissive: (0.0, 0.0, 0.0), shading_model: 0, cast_shadows: 0)),\n            camera: Some(", 1);
    let meta = fs::read(repo.join(FIXTURE).join("scenes/Main.mscene.ron.meta")).unwrap();
    let sidecar = folder.join("Shell.mscene.ron.meta");
    fs::write(&sidecar, &meta).unwrap();
    let report = replay(&root, "Shell", &fixture, include_str!("shell.ron"));
    let frames = report["frames"].as_array().unwrap();
    assert_eq!(frames[0]["editor"]["game_focus"], true);
    assert_eq!(frames[1]["receipts"][0]["outcome"]["kind"], "queued");
    let scene = &frames[2];
    assert_eq!(scene["editor"]["panel"], "Scene");
    assert_eq!(scene["editor"]["game_captured"], false);
    assert_eq!(scene["editor"]["game_focus"], false);
    assert_eq!(scene["editor"]["game_attached"], false);
    assert_eq!(scene["editor"]["shell_actions"][0]["selection_before"], Value::Null);
    assert_eq!(scene["editor"]["shell_actions"][0]["selection_after"], 1);
    assert_eq!(scene["receipts"][0]["outcome"]["kind"], "unknown_target");
    assert_eq!(frames[3]["editor"]["game_captured"], true);
    assert_eq!(frames[3]["receipts"][0]["outcome"]["status"], "stale");
    assert_eq!(frames[4]["receipts"][0]["outcome"]["kind"], "queued");
    assert_eq!(frames[5]["editor"]["game_focus"], false);
    assert_eq!(frames[5]["receipts"][0]["outcome"]["status"], "blocked");
    for frame in frames {
        assert_eq!(frame["evidence"]["callbacks"], json!([]));
        assert_eq!(frame["events"]["clicks"], 0);
    }
    let save = &frames[6]["editor"]["shell_actions"][1];
    assert_eq!(save["kind"], "ctrl_save");
    assert_eq!(save["selection_after"], 1);
    assert_eq!(save["dirty_before"], true);
    assert_eq!(save["dirty_after"], false);
    assert_eq!(save["hash_before"], blake3::hash(fixture.as_bytes()).to_hex().as_str());
    let path = folder.join("Shell.mscene.ron");
    assert_eq!(save["hash_after"], blake3::hash(&fs::read(&path).unwrap()).to_hex().as_str());
    assert_ne!(save["hash_before"], save["hash_after"]);
    assert_eq!(fs::read(sidecar).unwrap(), meta);
    let document = me_scene::load_scene_ron(&path).unwrap();
    assert!(document.entities.iter().any(|entity| entity.stable_id == 1 && entity.name == "Main Camera SR-06" && entity.mesh.is_some()));
    println!("SR-06 evidence {}", root.join("Shell.json").display());
}

#[test]
fn sr_editor_physical_semantics_and_private_evidence() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = repo.join(format!("tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_62f14019/editor-{nonce}"));
    for directory in ["scenes", "textures"] { fs::create_dir_all(root.join(FIXTURE).join(directory)).unwrap(); }
    for file in ["Hole.png", "Hole.png.meta"] {
        let path = format!("{FIXTURE}/textures/{file}");
        fs::copy(repo.join(&path), root.join(path)).unwrap();
    }
    let source = fs::read_to_string(repo.join(format!("{FIXTURE}/scenes/Main.mscene.ron"))).unwrap();
    let geometry = replay(&root, "tree", &source, &format!(r#"EditorReplay(frames: [
        (input: "[A11y(Queue(1, Label(\"开始\"), Click))]"),
        (host: [{MOVED}], input: "[A11y(Dispatch)]"),
        (input: "[Frame([A11y(Queue(2, Label(\"开始\"), Click)), A11y(Dispatch)])]"),
        (input: "[Frame([A11y(Queue(3, Label(\"音乐\"), Click)), A11y(Queue(4, Label(\"音量\"), Increment)), A11y(Dispatch)])]"),
    ])"#));
    let base = raw(&geometry["frames"][0]);
    let moved = raw(&geometry["frames"][2]);
    for (label, initial, final_rect) in [
        ("开始", Rect::new(56.0, 56.0, 156.0, 88.0), Rect::new(120.0, 108.0, 270.0, 156.0)),
        ("音乐", Rect::new(56.0, 104.0, 156.0, 136.0), Rect::new(120.0, 180.0, 270.0, 228.0)),
        ("音量", Rect::new(56.0, 152.0, 216.0, 184.0), Rect::new(120.0, 252.0, 360.0, 300.0)),
        ("昵称", Rect::new(56.0, 200.0, 216.0, 224.0), Rect::new(120.0, 324.0, 360.0, 360.0)),
    ] {
        let (id, a) = node(&base, label);
        let (moved_id, b) = node(&moved, label);
        assert_eq!(id, moved_id);
        assert_eq!(a.bounds(), Some(initial));
        assert_eq!(b.bounds(), Some(final_rect));
    }
    assert_eq!(moved.focus, base.focus);
    let anchor = moved.nodes.iter().find(|(_, node)| node.children().contains(&moved.focus)).unwrap().1.bounds();
    assert_eq!(anchor, Some(Rect::new(36.0, 24.0, 996.0, 564.0)));
    assert_eq!(geometry["frames"][2]["nodes"][0]["bounds"], json!([200.0, 148.0, 150.0, 48.0]));
    assert_eq!(geometry["frames"][2]["evidence"]["callbacks"], json!([]));
    assert_eq!(geometry["frames"][2]["receipts"][0]["outcome"]["status"], "stale");
    assert_eq!(geometry["frames"][2]["evidence"]["tree_diff"]["focus_after"], json!(base.focus));
    let callbacks = &geometry["frames"][3]["evidence"]["callbacks"];
    assert_eq!(callbacks.as_array().unwrap().len(), 1);
    assert_eq!(callbacks[0]["kind"], "click");
    assert_eq!(callbacks[0]["count"], 1);
    let callbacks = &geometry["frames"][4]["evidence"]["callbacks"];
    assert_eq!(callbacks[0]["kind"], "toggle_value_changed");
    assert_eq!(callbacks[0]["value"], true);
    assert_eq!(callbacks[1]["kind"], "slider_value_changed");
    assert_eq!(callbacks[1]["value"], 6.0);

    let (before_mask, mask) = source.split_once("stable_id: 32,").unwrap();
    let mask = format!("{before_mask}stable_id: 32,{}", mask.replacen("active: false", "active: true", 1));
    let replay_mask = r#"[Frame([A11y(Queue(1, Label("边"), Focus)), A11y(Dispatch)])]"#;
    let masked = replay(&root, "image-mask", &mask, replay_mask);
    let tree = raw(&masked["frames"][1]);
    let (edge, opaque) = node(&tree, "边");
    assert_eq!(opaque.bounds(), Some(Rect::new(350.0, 144.0, 358.0, 152.0)));
    assert_eq!(tree.focus, edge);
    assert!(!tree.nodes.iter().any(|(id, n)| CanvasA11ySnapshot::owns_id(*id) && n.label() == Some("孔")));
    let missing_mask = mask.replace("sprite_guid: Some(((170, 255, 162, 199, 174, 55, 78, 248, 132, 156, 250, 179, 95, 238, 133, 106)))", "sprite_guid: None")
        .replace("textures/Hole.png", "textures/Missing.png");
    let missing = replay(&root, "image-mask-missing", &missing_mask, replay_mask);
    let tree = raw(&missing["frames"][1]);
    assert!(!tree.nodes.iter().any(|(id, n)| CanvasA11ySnapshot::owns_id(*id) && matches!(n.label(), Some("边" | "孔"))));
    assert_eq!(tree.focus, node(&tree, "开始").0);

    for (name, [x, y], host) in [
        ("scroll", [0.0, 0.0], ""),
        ("scroll-moved", [300.0, 120.0], "(host: [SetViewport(size: (640, 360), dpi: 1.0, content_origin_px: (300.0, 120.0), client_origin_px: (0.0, 0.0))]),"),
    ] {
        let scroll = replay(&root, name, &source, &format!(r#"EditorReplay(frames: [
            {host}
            (input: "[Frame([A11y(Queue(1, Label(\"音乐\"), Focus)), A11y(Dispatch)])]"),
            (input: "[Press(80.0, 120.0)]"),
            (before_input: "[A11y(Queue(2, Label(\"音乐\"), Click))]", input: "[Wheel(80.0, 120.0, 0.0, -16.0)]"),
            (input: "[Frame([Release(80.0, 120.0), A11y(Dispatch)])]"),
        ])"#));
        let offset = usize::from(!host.is_empty());
        let focused = raw(&scroll["frames"][1 + offset]);
        let music = node(&focused, "音乐").0;
        let volume = node(&focused, "音量").0;
        assert_eq!(focused.focus, music);
        let after_wheel = &scroll["frames"][3 + offset];
        assert_eq!(after_wheel["receipts"][0]["outcome"]["kind"], "queued");
        let wheel = &after_wheel["evidence"]["game_wheel"][0];
        assert_eq!(wheel["hover"], "game_view");
        assert_eq!(wheel["slot_px"], json!([x, y, 640.0, 360.0]));
        assert_eq!(wheel["game_handled"], true);
        assert_eq!(wheel["canvas_consumed"], true);
        assert_eq!(wheel["layout_changed"], true);
        assert_eq!(raw(after_wheel).focus, volume);
        assert!(after_wheel["evidence"]["tree_diff"]["removed"].as_array().unwrap().contains(&json!(music)));
        let after_release = &scroll["frames"][4 + offset];
        let after = raw(after_release);
        assert_eq!(after.focus, volume);
        assert!(!after.nodes.iter().any(|(id, _)| *id == music));
        assert_eq!(after_release["receipts"][0]["outcome"]["status"], "stale");
        assert_eq!(after_release["evidence"]["callbacks"], json!([]));
    }

    for (name, private) in [("password", "SR_PRIVATE_A17"), ("password-short", "SR_Z4")] {
        let password = source.replace("text: \"小雨\", character_limit: 8", &format!("text: \"{private}\", content_type: Password, character_limit: 64"));
        let report = replay(&root, name, &password, r#"[
            Frame([A11y(Queue(1, Label("昵称"), Focus)), A11y(Dispatch)]),
            Frame([A11y(Queue(2, Label("昵称"), Click)), A11y(Dispatch)]),
            ImePreedit("SR_PREEDIT_M6", None),
            Frame([A11y(Queue(3, Label("昵称"), SetText("SR_REPLACEMENT_B29"))), A11y(Dispatch)]),
            ImeCommit("SR_COMMIT_P8"), Key(Enter),
        ]"#);
        let frames = report["frames"].as_array().unwrap();
        assert_eq!(frames[4]["receipts"][0]["outcome"]["kind"], "rejected");
        for frame in frames {
            let tree = raw(frame);
            let (_, field) = node(&tree, "昵称");
            assert_eq!(field.role(), Role::PasswordInput);
            assert!(field.value().is_none() && field.text_selection().is_none() && !field.supports_action(Action::SetValue));
        }
        let callbacks: Vec<_> = frames.iter().flat_map(|frame| frame["evidence"]["callbacks"].as_array().unwrap()).collect();
        assert_eq!(callbacks.iter().map(|event| event["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["text_value_changed", "text_submitted"]);
        assert!(callbacks.iter().all(|event| event.get("value").is_none()));
    }
}
