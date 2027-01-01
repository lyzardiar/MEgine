use accesskit::{Action, Node, NodeId, Rect, Role, TreeUpdate};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command, time::{SystemTime, UNIX_EPOCH}};

const SCENE: &str = "assets/canvas-screen-reader/scenes/Main.mscene.ron";
const RACE: &str = r#"PlayerReplay(frames: [
 (input: "[Frame([A11y(Queue(1, Label(\"开始\"), Focus)), A11y(Dispatch)])]"),
 (input: "[Press(96.0, 72.0)]"),
 (before_input: "[Frame([A11y(Queue(2, Label(\"开始\"), Click)), A11y(Dispatch), A11y(Resubmit(2)), A11y(Dispatch)])]", input: "[Release(96.0, 72.0)]"),
 (input: "[Frame([A11y(Resubmit(2)), A11y(Dispatch)])]"),
 (input: "[Frame([A11y(Queue(3, Label(\"开始\"), Click)), A11y(Dispatch)])]"),
 (input: "[Press(96.0, 72.0)]"),
 (input: "[Frame([Release(96.0, 72.0), A11y(Queue(4, Label(\"开始\"), Click)), A11y(Dispatch)])]"),
 (input: "[Frame([A11y(Queue(5, Label(\"音乐\"), Click)), A11y(Queue(6, Label(\"音量\"), Increment)), A11y(Dispatch)])]"),
 (host: [SetViewport(size: (960, 540), dpi: 1.5, content_origin_px: (36.0, 24.0), client_origin_px: (80.0, 40.0))]),
 (input: "[Frame([A11y(Queue(7, Label(\"昵称\"), Focus)), A11y(Queue(8, Label(\"昵称\"), Click)), A11y(Dispatch)])]"),
 (input: "[Frame([A11y(Queue(9, Label(\"昵称\"), SetText(\"阿青\"))), A11y(Dispatch)])]"),
 (input: "[Frame([A11y(Queue(10, Label(\"昵称\"), Click)), A11y(Dispatch)])]"),
 (host: [DestroyWindow]),
])"#;

const PASSWORD: &str = r#"[
 Frame([A11y(Queue(1, Label("昵称"), Focus)), A11y(Dispatch)]),
 Frame([A11y(Queue(2, Label("昵称"), Click)), A11y(Dispatch)]),
 ImePreedit("SR_PREEDIT_M6", None),
 Frame([A11y(Queue(3, Label("昵称"), SetText("SR_REPLACEMENT_B29"))), A11y(Dispatch)]),
 ImeCommit("SR_COMMIT_P8"), Key(Enter),
]"#;

fn replay(root: &Path, case: &str, scene: &str, script: &str, evidence: bool) -> Value {
    let bin = env!("CARGO_BIN_EXE_me-player");
    let input = format!("{case}.ron");
    let report = format!("{case}.json");
    fs::write(root.join(&input), script).unwrap();
    let mut args = vec!["--nographics", "--project", ".", "--scene", scene, "--width", "640", "--height", "360",
        "--canvas-screen-reader-script", &input, "--canvas-screen-reader-report", &report];
    if evidence { args.push("--canvas-screen-reader-evidence"); }
    let result = Command::new(bin).current_dir(root).env_remove("ME_AUDIO_UE_REPORT").args(&args).output().unwrap();
    fs::write(root.join(format!("{case}.stdout.log")), &result.stdout).unwrap();
    fs::write(root.join(format!("{case}.stderr.log")), &result.stderr).unwrap();
    let run = json!({ "cwd": root, "argv": std::iter::once(bin).chain(args.iter().copied()).collect::<Vec<_>>(), "exit_code": result.status.code() });
    fs::write(root.join(format!("{case}.run.json")), serde_json::to_vec_pretty(&run).unwrap()).unwrap();
    assert_eq!(result.status.code(), Some(0), "{case} failed, logs in {}", root.display());
    let saved = fs::read_to_string(root.join(report)).unwrap();
    for private in ["SR_PRIVATE_A17", "SR_Z4", "SR_PREEDIT_M6", "SR_REPLACEMENT_B29", "SR_COMMIT_P8", "••", "**", r"\u2022"] {
        assert!(!saved.contains(private), "private data reached the report in {case}");
        assert!(!String::from_utf8_lossy(&result.stdout).contains(private) && !String::from_utf8_lossy(&result.stderr).contains(private), "private data reached a log in {case}");
    }
    serde_json::from_str(&saved).unwrap()
}

fn raw(frame: &Value) -> TreeUpdate { serde_json::from_value(frame["evidence"]["tree_update"].clone()).unwrap() }

fn node<'a>(tree: &'a TreeUpdate, label: &str) -> (NodeId, &'a Node) {
    tree.nodes.iter().find(|(_, node)| node.label() == Some(label)).map(|(id, node)| (*id, node)).unwrap()
}

#[test]
fn player_cli_keeps_v1_schema_and_captures_private_safe_screen_reader_evidence() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root = repo.join(format!("tmp/docs-artifacts/testing-batches/canvas-screen-reader/task_62f14019/player-{nonce}"));
    fs::create_dir_all(root.join("assets/canvas-screen-reader/scenes")).unwrap();
    let source = fs::read_to_string(repo.join(SCENE)).unwrap();
    fs::write(root.join(SCENE), &source).unwrap();
    let mut race = replay(&root, "race-pointer", SCENE, RACE, true);
    let default = replay(&root, "race-default", SCENE, RACE, false);
    assert_eq!(default["version"], 1);
    for frame in default["frames"].as_array().unwrap() {
        let fields = frame.as_object().unwrap();
        assert_eq!(fields.len(), 4);
        assert!(["focus", "nodes", "events", "receipts"].iter().all(|field| fields.contains_key(*field)));
    }
    let frames = race["frames"].as_array_mut().unwrap();
    assert_eq!(frames.len(), 14);
    assert_eq!(frames.iter().map(|f| f["events"]["clicks"].as_u64().unwrap()).collect::<Vec<_>>(), [0, 0, 0, 1, 1, 2, 2, 3, 3, 3, 3, 3, 3, 3]);
    let (a11y_first, physical_first) = (&frames[3], &frames[7]);
    assert_eq!(a11y_first["receipts"][1]["outcome"]["status"], "applied");
    assert_eq!(a11y_first["receipts"][3]["outcome"]["status"], "duplicate");
    assert_eq!(physical_first["receipts"][1]["outcome"]["status"], "no_change");
    for (frame, count) in [(3, 1), (5, 2), (7, 3)] {
        let callbacks = frames[frame]["evidence"]["callbacks"].as_array().unwrap();
        assert_eq!(callbacks.len(), 1);
        assert_eq!(callbacks[0]["kind"], "click");
        assert_eq!(callbacks[0]["count"], count);
    }
    assert_eq!(frames[4]["evidence"]["callbacks"], json!([]));
    let callbacks = frames[8]["evidence"]["callbacks"].as_array().unwrap();
    assert_eq!(callbacks.len(), 2);
    assert_eq!(callbacks[0]["kind"], "toggle_value_changed");
    assert_eq!(callbacks[0]["value"], true);
    assert_eq!(callbacks[1]["kind"], "slider_value_changed");
    assert_eq!(callbacks[1]["value"], 6.0);
    for (frame, kind) in [(11, "text_value_changed"), (12, "text_submitted")] {
        let callbacks = frames[frame]["evidence"]["callbacks"].as_array().unwrap();
        assert_eq!(callbacks.len(), 1);
        assert_eq!(callbacks[0]["kind"], kind);
        assert_eq!(callbacks[0]["value"], "阿青");
    }

    let first = raw(&frames[0]);
    let moved = raw(&frames[9]);
    let (id, start) = node(&moved, "开始");
    assert_eq!(node(&first, "开始").0, id);
    assert_eq!(first.nodes[0].1.role(), Role::Window);
    assert!(first.nodes[0].1.children().contains(&id));
    assert_eq!(start.bounds(), Some(Rect::new(120.0, 108.0, 270.0, 156.0)));
    assert_eq!(frames[9]["nodes"][0]["bounds"], json!([200.0, 148.0, 150.0, 48.0]));
    assert_eq!(frames[9]["evidence"]["client_origin_px"], json!([80.0, 40.0]));
    assert_eq!(frames[9]["evidence"]["viewport"]["dpi"], 1.5);
    let diff = &frames[9]["evidence"]["tree_diff"];
    assert!(diff["changed"].as_array().unwrap().iter().any(|change| change[0] == json!(id)));
    assert_eq!(diff["focus_before"], json!(raw(&frames[8]).focus));
    assert_eq!(diff["focus_after"], json!(moved.focus));
    assert_eq!(frames[0]["evidence"]["tree_diff"], Value::Null);
    let removed = raw(&frames[13]);
    assert_eq!(removed.nodes.len(), 1);
    assert_eq!(removed.focus, removed.nodes[0].0);
    assert!(removed.nodes[0].1.children().is_empty());
    assert!(frames[13]["evidence"]["tree_diff"]["removed"].as_array().unwrap().contains(&json!(id)));
    for frame in frames { frame.as_object_mut().unwrap().remove("evidence"); }
    assert_eq!(race, default);

    for (name, private) in [("password-short", "SR_Z4"), ("password-long", "SR_PRIVATE_A17")] {
        let path = format!("assets/canvas-screen-reader/scenes/{name}.mscene.ron");
        let mut parsed = me_scene::format::decode_scene_ron(&source).unwrap();
        let field = parsed.entities.iter_mut()
            .find_map(|record| record.ui_input_field.as_mut().filter(|f| f.text == "小雨" && f.character_limit == 8))
            .expect("nickname input field");
        field.text = private.into();
        field.character_limit = 64;
        field.content_type = me_scene::InputContentType::Password;
        let scene = ron::ser::to_string_pretty(&parsed, ron::ser::PrettyConfig::default()).unwrap();
        assert_ne!(scene, source);
        fs::write(root.join(&path), scene).unwrap();
        let report = replay(&root, name, &path, PASSWORD, true);
        let frames = report["frames"].as_array().unwrap();
        assert_eq!(frames[4]["receipts"][0]["outcome"]["status"], "unsupported");
        assert_eq!(frames[4]["evidence"]["callbacks"], json!([]));
        for frame in frames {
            let tree = raw(frame);
            let (_, field) = node(&tree, "昵称");
            assert_eq!(field.role(), Role::PasswordInput);
            assert!(field.value().is_none() && field.text_selection().is_none() && !field.supports_action(Action::SetValue));
        }
        let callbacks: Vec<_> = frames.iter().flat_map(|frame| frame["evidence"]["callbacks"].as_array().unwrap()).collect();
        assert_eq!(callbacks.iter().map(|event| event["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["text_value_changed", "text_submitted"]);
        assert!(callbacks.iter().all(|event| event.get("value").is_none() && event["count"] == 1));
    }
    println!("Player CLI screen reader: four runs exited 0, both confirm orders delivered once, v1 schema unchanged, both password lengths passed; output={}", root.display());
}
