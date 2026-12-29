use super::*;
use me_base::AssetGuid;
use me_project::StagingDir;
use serde_json::json;

#[path = "tests/desktop.rs"]
mod desktop_tests;

pub(super) fn staging() -> StagingDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-build-tests");
    fs::create_dir_all(&base).unwrap();
    StagingDir::new(&base).unwrap()
}

fn scene(path: &str) -> ProjectSceneEntry {
    ProjectSceneEntry { path: path.into(), guid: AssetGuid::from_hash(path.as_bytes()), enabled: true }
}

fn finish_fixture(state: &mut EditorState, target: BuildTarget, result: Result<PathBuf, BuildFailure>) {
    let (_notify, started) = mpsc::channel();
    state.player_build.job = Some(Job {
        project: state.project_root.clone(), target, started, clear_before: None,
        worker: thread::spawn(move || result),
    });
    assert!(published_player(state).is_none());
    while state.player_build.running() {
        finish(state);
        thread::yield_now();
    }
}

#[cfg(windows)]
#[test]
fn published_player_actions_fit_and_use_exact_unicode_executable_path() {
    use crate::{
        asset_db::file_actions::FILE_MANAGER_COMMANDS,
        controls::EditorInputController,
        inspector_panel::script_console::TEST_CLIPBOARD_WRITE,
        workspace::{build_editor_ui_tree, find_rect},
    };
    use std::ffi::OsStr;
    use winit::event::{ElementState, MouseButton};

    let tmp = staging();
    let root = tmp.path().canonicalize().unwrap();
    let project = root.join("Project");
    let output = root.join("构建结果 & 带空格,玩家").join("Player");
    fs::create_dir_all(project.join("assets")).unwrap();
    fs::create_dir_all(&output).unwrap();
    let player = output.join("me-player.exe");
    fs::write(&player, b"fixture only").unwrap();
    let mut state = EditorState::for_project(project.clone(), project.join("assets"));
    let mut app = crate::build_editor_shell_app(true);
    let theme = crate::theme_ext::build_ide_theme();
    state.active_modal = ActiveModal::BuildSettings;
    let selected = project.join("assets/source.png");
    state.selected_asset = Some(selected.clone());

    let initial = build_editor_ui_tree(&theme, &mut app, &state, 360.0, 400.0);
    assert!(find_rect(&initial, "BuildRevealPlayer").is_none());
    assert!(find_rect(&initial, "BuildCopyPlayerPath").is_none());
    finish_fixture(&mut state, BuildTarget::WindowsX64, Ok(player.clone()));
    assert_eq!(published_player(&state), Some(player.as_path()));

    for width in [360.0, 800.0] {
        let tree = build_editor_ui_tree(&theme, &mut app, &state, width, 400.0);
        let dialog = find_rect(&tree, "ModalDialog").unwrap();
        let summary = find_rect(&tree, "BuildPublished::summary").unwrap();
        let reveal = find_rect(&tree, "BuildRevealPlayer").unwrap();
        let copy = find_rect(&tree, "BuildCopyPlayerPath").unwrap();
        assert!(summary.y + summary.height <= reveal.y);
        assert!(reveal.x + reveal.width <= copy.x);
        for rect in [summary, reveal, copy] {
            assert!(rect.x >= dialog.x && rect.x + rect.width <= dialog.x + dialog.width);
            assert!(rect.y >= dialog.y && rect.y + rect.height <= dialog.y + dialog.height);
        }
    }

    let _ = FILE_MANAGER_COMMANDS.take();
    TEST_CLIPBOARD_WRITE.set(Some(|_| true));
    let mut input = EditorInputController::default();
    for id in ["BuildRevealPlayer", "BuildCopyPlayerPath"] {
        let tree = build_editor_ui_tree(&theme, &mut app, &state, 360.0, 400.0);
        let rect = find_rect(&tree, id).unwrap();
        input.handle_cursor_moved(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    }
    TEST_CLIPBOARD_WRITE.set(None);
    let display = to_display_path(&player);
    let requests = FILE_MANAGER_COMMANDS.take();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].get_program(), OsStr::new("explorer.exe"));
    assert_eq!(requests[0].get_args().collect::<Vec<_>>(), [OsStr::new("/select,"), display.as_os_str()]);
    assert_eq!(state.clipboard_text, display.to_string_lossy());
    assert_eq!(state.selected_asset, Some(selected));
    assert_eq!(fs::read(&player).unwrap(), b"fixture only");

    fs::remove_file(&player).unwrap();
    reveal_player(&mut state);
    assert!(FILE_MANAGER_COMMANDS.take().is_empty());
    assert!(published_player(&state).is_none());
    assert!(state.player_build.status.contains("is missing"));
}

#[test]
fn published_player_actions_discard_outdated_result_context() {
    let tmp = staging();
    let root = tmp.path().canonicalize().unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    state.active_modal = ActiveModal::BuildSettings;
    select_target(&mut state, BuildTarget::WindowsX64);
    let player = root.join("me-player.exe");
    let mut app = crate::build_editor_shell_app(true);
    let publish = |state: &mut EditorState| finish_fixture(state, BuildTarget::WindowsX64, Ok(player.clone()));

    publish(&mut state);
    assert_eq!(published_player(&state), Some(player.as_path()));
    assert!(crate::tool_actions::handle_tool_command("BuildTarget_Win", &mut state, &mut app));
    assert!(published_player(&state).is_some(), "reselecting the same target must preserve the result");
    for id in ["BuildTarget_Wasm", "BuildTarget_Win"] {
        assert!(crate::tool_actions::handle_tool_command(id, &mut state, &mut app));
        assert!(published_player(&state).is_none());
        assert!(!state.player_build.status.contains("Built Player:"));
    }

    // A Windows job may finish after the user selects a different platform.
    select_target(&mut state, BuildTarget::AndroidApk);
    publish(&mut state);
    select_target(&mut state, BuildTarget::WindowsX64);
    assert!(published_player(&state).is_none());

    publish(&mut state);
    finish_fixture(&mut state, BuildTarget::WindowsX64, Err("fixture failure".into()));
    assert!(published_player(&state).is_none());
    publish(&mut state);
    state.scene_dirty = true;
    start(&mut state);
    assert!(published_player(&state).is_none() && !state.player_build.running());
    state.scene_dirty = false;

    publish(&mut state);
    state.project_root = root.join("Other Project");
    assert!(published_player(&state).is_none());
    let replacement = EditorState::for_project(root.clone(), root.join("assets"));
    assert!(published_player(&replacement).is_none());
}

#[test]
fn command_preserves_paths_and_only_sets_a_supported_profile() {
    let root = Path::new("My Project");
    let out = Path::new("Player Package");
    for (target, development, profile) in [
        (BuildTarget::WindowsX64, true, None), (BuildTarget::WindowsX64, false, None),
        (BuildTarget::WebWasm, false, Some("--release")), (BuildTarget::WebWasm, true, Some("--debug")),
        (BuildTarget::AndroidApk, true, Some("--debug")), (BuildTarget::AndroidApk, false, Some("--release")),
    ] {
        let request = Request { project: root.into(), parent: out.into(), target, development, single_js: false, web_preset: WebEnginePreset::Auto, windows: Default::default(), manifest: vec![], scenes: vec![] };
        let cmd = request.command(Path::new("Trusted Tools/me-cli"), root, Path::new("Scene Inputs"), out);
        let mut expected = vec!["editor-build", "Scene Inputs", "My Project", "--target", target.cli_name(), "--out", "Player Package"];
        if target == BuildTarget::WebWasm {
            expected.extend(["--preset", "auto"]);
        }
        expected.extend(profile);
        assert_eq!(cmd.get_args().map(|arg| arg.to_str().unwrap()).collect::<Vec<_>>(), expected);
        assert_eq!(cmd.get_current_dir(), Some(Path::new("Trusted Tools")));
    }
    let request = Request { project: root.into(), parent: out.into(), target: BuildTarget::WebWasm, development: false,
        single_js: true, web_preset: WebEnginePreset::Game3d, windows: Default::default(), manifest: vec![], scenes: vec![] };
    let cmd = request.command(Path::new("Trusted Tools/me-cli"), root, Path::new("Scene Inputs"), out);
    let path = out.join("game.js");
    assert_eq!(cmd.get_args().map(|arg| arg.to_str().unwrap()).collect::<Vec<_>>(),
        ["editor-build", "Scene Inputs", "My Project", "--target", "web-wasm", "--single-js", "--out", path.to_str().unwrap(), "--preset", "game-3d", "--release"]);
}

#[test]
fn windows_export_arguments_preserve_paths_and_do_not_reach_other_targets() {
    let root = Path::new("My Project");
    let out = Path::new("Player Package");
    let settings = windows::Settings {
        exe_name: "霜境 Demo.exe".into(), player: Some("LAN Player/me-player.exe".into()),
        runtimes: vec!["LAN Player/Runtime.dll".into(), "Extra Runtime/Graphics.DLL".into()],
    };
    for target in [BuildTarget::WindowsX64, BuildTarget::Linux, BuildTarget::MacOs, BuildTarget::WebWasm, BuildTarget::AndroidApk] {
        let request = Request { project: root.into(), parent: out.into(), target, development: false, single_js: false,
            web_preset: WebEnginePreset::Auto, windows: settings.clone(), manifest: vec![], scenes: vec![] };
        let command = request.command(Path::new("Trusted Tools/me-cli"), root, Path::new("Scene Inputs"), out);
        let args = command.get_args().map(|arg| arg.to_str().unwrap()).collect::<Vec<_>>();
        let suffix = match target {
            BuildTarget::WindowsX64 => &["--exe-name", "霜境 Demo.exe", "--player", "LAN Player/me-player.exe", "--runtime", "LAN Player/Runtime.dll", "--runtime", "Extra Runtime/Graphics.DLL"][..],
            BuildTarget::Linux | BuildTarget::MacOs => &[][..],
            BuildTarget::WebWasm => &["--preset", "auto", "--release"][..],
            BuildTarget::AndroidApk => &["--release"][..],
        };
        assert_eq!(&args[7..], suffix);
    }
}

#[cfg(windows)]
#[test]
fn windows_export_exe_name_is_saved_from_the_build_settings_input() {
    use crate::{controls::EditorInputController, keyboard::EditorKeyInput, workspace::{build_editor_ui_tree, find_rect}};
    use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

    let tmp = staging();
    let root = tmp.path().canonicalize().unwrap();
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let theme = crate::theme_ext::build_ide_theme();
    let mut input = EditorInputController::default();
    open(&mut state);
    select_target(&mut state, BuildTarget::WindowsX64);
    let tree = build_editor_ui_tree(&theme, &mut app, &state, 800.0, 720.0);
    let edit = find_rect(&tree, "BuildWindowsExeName").unwrap();
    let dialog = find_rect(&tree, "ModalDialog").unwrap();
    for id in ["BuildWindowsPlayerPick", "BuildWindowsRuntimePick", "RunBuildBtn"] {
        let rect = find_rect(&tree, id).unwrap();
        assert!(dialog.contains(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5), "{id}");
    }
    input.cursor_px = [edit.x + edit.width * 0.5, edit.y + edit.height * 0.5];
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, &tree, &mut state, &mut app, None);
    }
    assert!(windows::editing(&state));
    input.handle_ime_commit("霜境 Demo", &mut state);
    input.route_key(EditorKeyInput { code: Some(KeyCode::Enter), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert!(!windows::editing(&state));
    assert_eq!(state.player_build.windows.settings.output_name().unwrap(), "霜境 Demo.exe");

    let mut reopened = EditorState::for_project(root.clone(), root.join("assets"));
    open(&mut reopened);
    assert_eq!(reopened.player_build.windows.settings.output_name().unwrap(), "霜境 Demo.exe");
    select_target(&mut reopened, BuildTarget::WebWasm);
    let tree = build_editor_ui_tree(&theme, &mut app, &reopened, 800.0, 720.0);
    assert!(find_rect(&tree, "BuildWindowsExeName").is_none());
    assert!(find_rect(&tree, "BuildWindowsRuntimePick").is_none());
}

#[test]
fn web_single_js_toggle_keeps_the_three_cards_and_locks_during_build() {
    use crate::workspace::{build_editor_ui_tree, find_rect};
    let mut state = EditorState::default();
    let mut app = crate::build_editor_shell_app(true);
    let theme = crate::theme_ext::build_ide_theme();
    let toggle = "BuildWebSingleJsToggle";
    let action = |id, state: &mut EditorState, app: &mut me_app::App| assert!(crate::tool_actions::handle_tool_command(id, state, app));
    state.active_modal = ActiveModal::BuildSettings;
    action(toggle, &mut state, &mut app);
    assert!(!state.player_build.web_single_js());
    let tree = build_editor_ui_tree(&theme, &mut app, &state, 360.0, 400.0);
    assert!(find_rect(&tree, toggle).is_none());
    action("BuildTarget_Wasm", &mut state, &mut app);
    assert!(!state.player_build.web_single_js());
    action(toggle, &mut state, &mut app);
    assert!(state.player_build.web_single_js());
    for width in [360.0, 800.0] {
        let tree = build_editor_ui_tree(&theme, &mut app, &state, width, 400.0);
        for card in [BuildTarget::default().desktop_card(), "BuildTarget_Wasm", "BuildTarget_Android"] { assert!(find_rect(&tree, card).is_some()); }
        let dev = find_rect(&tree, "BuildDevToggle").unwrap();
        let rect = find_rect(&tree, toggle).unwrap();
        let label = find_rect(&tree, "BuildWebSingleJsToggle::lbl").unwrap();
        let dialog = find_rect(&tree, "ModalDialog").unwrap();
        assert!(dev.x + dev.width <= rect.x && rect.x + rect.width <= label.x);
        assert!(label.x + label.width <= dialog.x + dialog.width);
    }
    let (_notify, started) = mpsc::channel();
    state.player_build.job = Some(Job { project: state.project_root.clone(), target: BuildTarget::WebWasm, started, clear_before: None,
        worker: thread::spawn(|| Err("fixture".into())) });
    action(toggle, &mut state, &mut app);
    assert!(state.player_build.web_single_js());
    let tree = build_editor_ui_tree(&theme, &mut app, &state, 360.0, 400.0);
    let (_, node) = tree.iter().find(|(_, node)| node.name == toggle).unwrap();
    assert!(node.style.hit_test_transparent);
    assert!(matches!(node.kind, me_ui::WidgetKind::Panel));
    assert_eq!(state.player_build.web_preset(), WebEnginePreset::Auto);
    action("BuildWebPresetButton", &mut state, &mut app);
    assert_eq!(state.player_build.web_preset(), WebEnginePreset::Auto);
    let (_, preset_node) = tree.iter().find(|(_, node)| node.name == "BuildWebPresetButton").unwrap();
    assert!(preset_node.style.hit_test_transparent);
    state.player_build.job = None;
    for expected in [WebEnginePreset::Full, WebEnginePreset::Game3d, WebEnginePreset::Game2d, WebEnginePreset::MinimalScene, WebEnginePreset::Auto] {
        action("BuildWebPresetButton", &mut state, &mut app);
        assert_eq!(state.player_build.web_preset(), expected);
    }
}

#[test]
fn quick_start_uses_debug_siblings_and_no_project_or_quick_shadow_cli() {
    let tmp = staging();
    let quick = tmp.path().join("target/editor-quick");
    let debug = tmp.path().join("target/debug");
    let editor = quick.join(format!("me-editor{}", std::env::consts::EXE_SUFFIX));
    let name = format!("me-cli{}", std::env::consts::EXE_SUFFIX);
    fs::create_dir_all(&quick).unwrap();
    fs::create_dir(&debug).unwrap();
    fs::write(&editor, b"fixture").unwrap();
    fs::write(quick.join(&name), b"shadow").unwrap();
    fs::write(tmp.path().join(&name), b"shadow").unwrap();
    assert!(resolve_cli(&editor).is_err());
    for pkg in ["me-editor", "me-cli"] {
        let path = tmp.path().join("crates").join(pkg);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("Cargo.toml"), "").unwrap();
    }
    assert!(resolve_cli(&editor).is_err());
    fs::write(debug.join(&name), b"installed").unwrap();
    assert_eq!(resolve_cli(&editor).unwrap(), debug.join(&name).canonicalize().unwrap());
    fs::write(debug.join("me-editor"), b"fixture").unwrap();
    assert_eq!(resolve_cli(&debug.join("me-editor")).unwrap(), debug.join(&name).canonicalize().unwrap());
}

#[test]
fn output_is_disjoint_and_each_job_reserves_a_new_directory() {
    let tmp = staging();
    let root = tmp.path().join("Game");
    let assets = root.join("assets");
    fs::create_dir_all(&assets).unwrap();
    assert!(validate_parent(&root, &root).is_err());
    assert!(validate_parent(&root, &assets).is_err());
    let parent = validate_parent(&root, tmp.path()).unwrap();
    let first = reserve_directory(&parent, &root, BuildTarget::WebWasm).unwrap();
    fs::write(first.join("keep"), b"previous player").unwrap();
    let second = reserve_directory(&parent, &root, BuildTarget::WebWasm).unwrap();
    assert_ne!(first, second);
    assert_eq!(fs::read(first.join("keep")).unwrap(), b"previous player");
    assert!(!second.join("Player").exists());
}

fn web_fixture(expected: &[ProjectSceneEntry]) -> (serde_json::Value, std::collections::BTreeMap<String, Vec<u8>>) {
    let mut app = crate::build_editor_app(true);
    let mut payloads = std::collections::BTreeMap::from([
        ("pkg/me_web_player.js".to_owned(), b"export class WebBundleBuilder {}\nexport function boot_web_player() { return Promise.resolve(); }\n".to_vec()),
        ("pkg/me_web_player_bg.wasm".to_owned(), b"\0asm\x01\0\0\0\0\x02\x01x".to_vec()),
        ("scripts/主.js".to_owned(), b"export const value = 1;\n".to_vec()),
    ]);
    let scenes: Vec<_> = expected.iter().enumerate().map(|(index, row)| {
        let path = row.path.replace(".ron", ".bin");
        let doc = me_scene::capture_scene_document(&mut app.world, &row.path);
        let bytes = payloads.entry(path.clone()).or_insert_with(|| me_scene::format::encode_scene_bin(&doc).unwrap());
        json!({"build_index":index,"guid":row.guid.to_string(),"short_name":row.path,"source_path":row.path,
            "bundle_path":path,"bytes":bytes.len(),"blake3":blake3::hash(bytes).to_hex().as_str()})
    }).collect();
    let files: Vec<_> = payloads.iter().map(|(path, bytes)| json!({"path":path,"required":true,"vfs":!path.starts_with("pkg/"),
        "bytes":bytes.len(),"blake3":blake3::hash(bytes).to_hex().as_str()})).collect();
    let count: usize = payloads.values().map(Vec::len).sum();
    (json!({"schema_version":1,"project_name":"Test","engine_version":"2","graphics_api":"webgpu","target":"web-wasm",
        "build_id":"web-wasm-debug-abc","startup_scene":scenes[0]["bundle_path"],"startup_build_index":0,"scenes":scenes,
        "total_bytes":count,"required_bytes":count,"script_entry":"scripts/主.js","files":files}), payloads)
}

#[test]
fn web_verification_requires_ordered_scenes_profile_and_real_player_files() {
    use me_project::web_bundle::host;
    let tmp = staging();
    let root = tmp.path();
    let expected = [scene("scenes/B.mscene.ron"), scene("scenes/A.mscene.ron")];
    let (mut manifest, payloads) = web_fixture(&expected);
    let write = |value: &serde_json::Value| fs::write(root.join("mengine-web-manifest.json"), value.to_string()).unwrap();
    let verify = |dev| package::verify(root, BuildTarget::WebWasm, dev, false, &expected, &Default::default());
    write(&manifest);
    assert!(verify(true).is_err());
    for (path, data) in payloads {
        let dest = root.join(path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, data).unwrap();
    }
    fs::write(root.join("index.html"), host::directory_html()).unwrap();
    fs::write(root.join("mengine-web-host.js"), host::SCRIPT).unwrap();
    assert_eq!(verify(true).unwrap(), root.join("index.html").canonicalize().unwrap());
    assert!(verify(false).is_err());
    manifest["scenes"].as_array_mut().unwrap().reverse();
    write(&manifest);
    assert!(verify(true).is_err());
    manifest["scenes"].as_array_mut().unwrap().reverse();
    write(&manifest);
    fs::write(root.join("scripts/主.js"), "changed").unwrap();
    assert!(verify(true).unwrap_err().contains("scripts/主.js"));
}

#[test]
fn web_single_js_verifies_digest_manifest_scenes_and_embedded_entries() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use me_project::web_bundle::{self, host};
    use std::io::Write;
    let tmp = staging();
    let root = tmp.path().canonicalize().unwrap();
    let expected = [scene("scenes/开始.mscene.ron"), scene("scenes/Next.mscene.ron")];
    let (manifest, payloads) = web_fixture(&expected);
    let mut module = host::single_preamble(serde_json::to_string).unwrap();
    for (path, raw) in &payloads {
        let gzip = path.ends_with(".bin");
        let data = if gzip {
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            encoder.write_all(raw).unwrap();
            STANDARD.encode(encoder.finish().unwrap())
        } else { STANDARD.encode(raw) };
        module.push_str(&format!("{},\n", json!([path, [gzip, data]])));
    }
    module.push_str("]);\n");
    module.push_str(host::LOADER);
    let path = root.join("game.js");
    let write = |literal: &str, body: &str| {
        let mut source = web_bundle::begin(literal);
        source.push_str(body);
        web_bundle::seal(&mut source);
        fs::write(&path, source).unwrap();
    };
    let literal = |manifest: &serde_json::Value| serde_json::to_string(&manifest.to_string()).unwrap();
    let verify = |dev| package::verify(&root, BuildTarget::WebWasm, dev, true, &expected, &Default::default());
    assert!(verify(true).is_err());
    write(&manifest.to_string(), &module);
    assert!(verify(true).unwrap_err().contains("manifest literal"));
    for invalid in ["export {};\n".into(), module.replace(host::LOADER, "export function mount() {}\n"),
        module.replace(&host::single_preamble(serde_json::to_string).unwrap(), "const html = \"\";\nconst runtime = \"boot_web_player()\";\nconst files = new Map([\n"),
        module.replacen(&STANDARD.encode(&payloads["pkg/me_web_player.js"]), &STANDARD.encode(b"different"), 1),
        module.replace("pkg/me_web_player_bg.wasm", "missing.wasm"), module.replacen("[true,", "[\"unknown\",", 1)] {
        write(&literal(&manifest), &invalid);
        assert!(verify(true).is_err());
    }
    for (pointer, value) in [("/schema_version", json!(2)), ("/graphics_api", json!("webgl")), ("/files/0/required", json!(false)),
        ("/files/0/vfs", json!(true)), ("/total_bytes", json!(0)), ("/scenes/0/bytes", json!(8)),
        ("/startup_scene", json!("scenes/Next.mscene.bin")), ("/script_entry", json!("scripts\\主.js"))] {
        let mut bad = manifest.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        write(&literal(&bad), &module);
        assert!(verify(true).is_err(), "{pointer}");
    }
    write(&literal(&manifest), &module);
    assert_eq!(verify(true).unwrap(), path);
    assert!(verify(false).unwrap_err().contains("profile"));
    assert!(package::verify(&root, BuildTarget::WebWasm, true, false, &expected, &Default::default()).is_err());
    fs::write(root.join("unexpected.js"), b"extra").unwrap();
    assert!(verify(true).unwrap_err().contains("extra artifact"));
    fs::remove_file(root.join("unexpected.js")).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    bytes.push(b' ');
    fs::write(&path, bytes).unwrap();
    assert!(verify(true).unwrap_err().contains("unmodified"));
}

#[test]
fn android_requires_a_valid_package_entry_in_the_output_folder() {
    let tmp = staging();
    let row = scene("scenes/Start.mscene.ron");
    let mut manifest = json!({"target":"android-apk","cargo_profile":"release","debuggable":false,
        "startup_scene":"scenes/Start.mscene.bin","startup_build_index":0,"scenes":[{"build_index":0,
        "guid":row.guid.to_string(),"source_path":row.path,"bundle_path":"scenes/Start.mscene.bin"}],
        "apk_file":"demo-debug.apk","apk_bytes":8});
    let root = tmp.path();
    let verify = |manifest: &serde_json::Value| {
        fs::write(root.join("mengine-android-manifest.json"), manifest.to_string()).unwrap();
        package::verify(root, BuildTarget::AndroidApk, false, false, std::slice::from_ref(&row), &Default::default())
    };
    assert!(verify(&manifest).is_err());
    let stub = b"PK\x03\x04test";
    fs::write(root.join("demo-debug.apk"), stub).unwrap();
    use sha2::{Digest, Sha256};
    manifest["abis"] = json!(["arm64-v8a"]);
    manifest["signing_schemes"] = json!(["v1", "v2"]);
    manifest["assets"] = json!(["meproject.ron", "asset-index.ron", "build-manifest.ron", "ProjectSettings/AndroidSettings.ron", "scenes/Start.mscene.bin"]
        .map(|path| json!({"vfs_path":path,"bytes":1,"blake3":"x"})));
    manifest["native_libs"] = json!([{"abi":"arm64-v8a","apk_entry":"lib/arm64-v8a/libme_android_player.so",
        "bytes":1,"blake3":"x","min_pt_load_align":16384}]);
    manifest["apk_sha256"] = "incorrect".into();
    assert!(verify(&manifest).unwrap_err().contains("SHA-256"));
    manifest["apk_sha256"] = format!("{:x}", Sha256::digest(stub)).into();
    assert!(verify(&manifest).unwrap_err().contains("Invalid signed Android Player"));
    manifest["abis"] = json!(["x86_64"]);
    assert!(verify(&manifest).unwrap_err().contains("ARM64"));
    manifest["abis"] = json!(["arm64-v8a"]);
    manifest["assets"].as_array_mut().unwrap().pop();
    assert!(verify(&manifest).unwrap_err().contains("Missing APK scene"));
    manifest["apk_file"] = "../other.apk".into();
    assert!(verify(&manifest).is_err());
}

#[test]
fn desktop_player_requires_x64_pe_not_just_an_exe_filename() {
    let tmp = staging();
    let path = tmp.path().join("me-player.exe");
    assert!(package::require_x64_player(&path).is_err());
    let mut header = vec![0; 70];
    header[..2].copy_from_slice(b"MZ");
    header[60..64].copy_from_slice(&64u32.to_le_bytes());
    header[64..].copy_from_slice(b"PE\0\0\x4c\x01");
    fs::write(&path, &header).unwrap();
    assert!(package::require_x64_player(&path).is_err());
    header[68..].copy_from_slice(b"\x64\x86");
    fs::write(&path, header).unwrap();
    package::require_x64_player(&path).unwrap();
}

#[test]
fn active_job_survives_dismissal_and_blocks_duplicate_launch_or_exit_until_polled() {
    let tmp = staging();
    let mut state = EditorState::for_project(tmp.path().into(), tmp.path().join("assets"));
    state.scene_dirty = true;
    assert!(blocked(&state).unwrap().contains("Save the active scene"));
    let (release, wait) = mpsc::channel();
    let (_notify, started) = mpsc::channel();
    state.player_build.job = Some(Job { project: state.project_root.clone(), target: state.build_target, started, clear_before: None, worker: thread::spawn(move || {
        wait.recv().unwrap();
        Err("fixture failure".into())
    }) });
    state.active_modal = ActiveModal::None;
    assert!(wait_before_leave(&mut state));
    assert_eq!(state.active_modal, ActiveModal::BuildSettings);
    start(&mut state);
    assert!(state.player_build.running());
    release.send(()).unwrap();
    while !state.player_build.job.as_ref().unwrap().worker.is_finished() { thread::yield_now(); }
    assert!(!wait_before_leave(&mut state));
    assert!(state.player_build.status.contains("fixture failure"));
}

/// Run after building me-editor, me-cli and me-player in the same Cargo profile.
#[test]
#[ignore = "requires a matching CLI and the release WebAssembly toolchain"]
fn web_build_button_publishes_a_single_module() {
    use std::time::{Duration, Instant};
    let tmp = staging();
    let project = tmp.path().join("Web 游戏");
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    let project = project.canonicalize().unwrap();
    let mut app = crate::build_editor_app(true);
    app.tick_edit_only();
    let path = "assets/scenes/Main.mscene.ron";
    let scene = me_scene::capture_scene_document(&mut app.world, "Main");
    me_scene::save_scene_ron(&project.join(path), &scene).unwrap();
    let meta = me_asset::AssetMeta::for_path(path, me_asset::ImporterKind::Scene);
    meta.write(&project.join(path)).unwrap();
    let entries = [ProjectSceneEntry { guid: meta.guid, path: path.into(), enabled: true }];
    let manifest = format!(r#"(name:"Web example",engine_version:"2.0.0-alpha.0",startup_scene:"{path}",scenes:Some({}))"#, ron::to_string(&entries[..]).unwrap());
    fs::write(project.join(me_project::PROJECT_FILE), &manifest).unwrap();
    let mut state = EditorState::for_project(project.clone(), project.join("assets"));
    state.build_dev = false;
    for command in ["OpenBuildSettingsBtn", "Target_WebWasm", "BuildWebSingleJsToggle", "RunBuildBtn"] {
        assert!(crate::control_actions::handle_unity_command(command, &mut state, &mut app, None), "{command}");
    }
    assert!(state.player_build.running(), "{}", state.player_build.status);
    let started = Instant::now();
    while state.player_build.running() {
        assert!(started.elapsed() < Duration::from_secs(1800), "Web build failed to exit");
        thread::sleep(Duration::from_millis(50));
        poll(&mut state, None);
    }
    let path = state.player_build.status.strip_prefix("Built Player: ").unwrap_or_else(|| {
        let log = state.player_build.log_path.as_ref().and_then(|path| fs::read_to_string(path).ok()).unwrap_or_default();
        panic!("{}\n{log}", state.player_build.status)
    });
    let module = Path::new(path);
    assert!(module.ends_with("Player/game.js"));
    assert_eq!(fs::read_dir(module.parent().unwrap()).unwrap().count(), 1);
    let header = me_project::web_bundle::inspect(module).unwrap();
    assert_eq!(fs::read(project.join(me_project::PROJECT_FILE)).unwrap(), manifest.as_bytes());
    eprintln!("Editor Web module: {} bytes, body BLAKE3 {}", module.metadata().unwrap().len(), header.digest);
}

/// Exercise command dispatch, the worker, publication and a frame from the installed package.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
#[ignore = "requires a matching native CLI, Editor and Player plus a GPU"]
fn windows_build_button_runs_packaged_player() {
    use std::{os::windows::process::CommandExt, time::{Duration, Instant}};
    let tmp = staging();
    let project = tmp.path().join("Two scenes");
    fs::create_dir_all(project.join("assets/scenes")).unwrap();
    let project = project.canonicalize().unwrap();
    let mut app = crate::build_editor_app(true);
    app.tick_edit_only();
    let mut entries = Vec::new();
    for (name, enabled) in [("Second", true), ("Disabled", false), ("First", true)] {
        let path = format!("assets/scenes/{name}.mscene.ron");
        let record = me_scene::capture_scene_document(&mut app.world, name);
        me_scene::save_scene_ron(&project.join(&path), &record).unwrap();
        let meta = me_asset::AssetMeta::for_path(&path, me_asset::ImporterKind::Scene);
        meta.write(&project.join(&path)).unwrap();
        entries.push(ProjectSceneEntry { guid: meta.guid, path, enabled });
    }
    let manifest = format!(
        r#"(name:"Build button",engine_version:"2.0.0-alpha.0",startup_scene:"{}",scenes:Some({}))"#,
        entries[0].path, ron::to_string(&entries).unwrap()
    );
    fs::write(project.join(me_project::PROJECT_FILE), &manifest).unwrap();
    let mut action = |state: &mut EditorState, id: &str| {
        assert!(crate::control_actions::handle_unity_command(id, state, &mut app, None), "{id}");
    };
    let reopen = || EditorState::for_project(project.clone(), project.join("assets"));
    let mut prefs = reopen();
    action(&mut prefs, "ConsoleClearOnBuildBtn");
    assert!(prefs.console_clear_on_build);
    drop(prefs);
    let mut state = reopen();
    assert!(state.console_clear_on_build);
    action(&mut state, "OpenBuildSettingsBtn");
    action(&mut state, "Target_Win64");
    let saw = |state: &EditorState, text: &str| state.console_logs.iter().any(|line| line.message.contains(text));
    state.log("INFO", "previous diagnostic");
    action(&mut state, "BuildOutputBrowse");
    let mut cancelled = false;
    poll_with_picker(&mut state, || {
        cancelled = true;
        Ok(None)
    });
    assert!(cancelled && state.player_build.output.is_none());
    state.scene_dirty = true;
    action(&mut state, "RunBuildBtn");
    assert!(!state.player_build.running() && !state.player_build.has_log());
    assert!(saw(&state, "previous diagnostic") && saw(&state, "Save the active scene"));
    state.scene_dirty = false;

    let wait = |state: &mut EditorState| {
        assert!(state.player_build.running(), "{}", state.player_build.status);
        let start = Instant::now();
        while state.player_build.running() {
            assert!(start.elapsed() < Duration::from_secs(120), "build failed to exit");
            thread::sleep(Duration::from_millis(20));
            poll(state, None);
        }
        assert!(state.player_build.has_log(), "{}", state.player_build.status);
        assert!(saw(state, "Preparing ") && saw(state, "Player build log:"));
    };

    // The worker may start and finish between polls. Only the CLI start
    // receipt authorizes clearing messages older than the build request.
    let input = project.join(&entries[0].path);
    let saved = fs::read(&input).unwrap();
    fs::write(&input, b"(bad-scene").unwrap();
    action(&mut state, "RunBuildBtn");
    assert!(saw(&state, "previous diagnostic"));
    state.log("WARN", "during failed preparation");
    wait(&mut state);
    assert!(!saw(&state, "previous diagnostic") && saw(&state, "during failed preparation"));
    assert!(state.player_build.status.starts_with("Player build failed:"), "{}", state.player_build.status);
    assert!(saw(&state, "Player build failed:"));
    let failed_log = state.player_build.log_path.clone().unwrap();
    assert!(failed_log.is_file() && !failed_log.parent().unwrap().join("Player").exists());
    eprintln!("Rejected corrupt isolated scene after CLI launch: {}", state.player_build.status);

    fs::write(&input, &saved).unwrap();
    action(&mut state, "RunBuildBtn");
    state.log("WARN", "during successful preparation");
    wait(&mut state);
    assert_ne!(state.player_build.log_path.as_deref(), Some(failed_log.as_path()));
    assert!(!saw(&state, "during failed preparation") && !saw(&state, "Player build failed:"));
    assert!(saw(&state, "during successful preparation") && saw(&state, "Built Player:"));
    assert_eq!(fs::read(input).unwrap(), saved);
    eprintln!("Clear on Build verified after reopening, picker cancel, unsaved scene, failed CLI and successful CLI.");
    let path = state.player_build.status.strip_prefix("Built Player: ")
        .unwrap_or_else(|| panic!("{}", state.player_build.status));
    let exe = Path::new(path);
    assert_eq!(to_display_path(published_player(&state).unwrap()), exe);
    let root = exe.parent().unwrap();
    assert!(exe.is_file() && root.join("build-manifest.ron").is_file());
    assert!(!root.join("assets/scenes/Disabled.mscene.bin").exists());
    assert_eq!(fs::read(project.join(me_project::PROJECT_FILE)).unwrap(), manifest.as_bytes());
    let image_path = tmp.path().canonicalize().unwrap().join("frame.png");
    let run = Command::new(exe).creation_flags(0x08000000).current_dir(root)
        .arg("--project").arg(root).arg("--headless-capture").arg(&image_path)
        .args(["--frames", "2", "--width", "480", "--height", "270"]).output().unwrap();
    assert!(run.status.success(), "{:?} {}", run.status, String::from_utf8_lossy(&run.stderr));
    let image = image::open(&image_path).unwrap().to_rgba8();
    assert_eq!(image.dimensions(), (480, 270));
    let first = image[(0,0)];
    assert!(image.pixels().filter(|pixel| **pixel != first).count() > 1000, "blank frame");
    eprintln!("Windows Build Player verified ordered scenes, native executable ({} bytes) and frame {:?}.",
        exe.metadata().unwrap().len(), image.dimensions());
    if std::env::var_os("MENGINE_KEEP_BUILD_PROBE").is_some() {
        let evidence = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2")
            .join(format!("player-{}", me_project::unique_id().unwrap()));
        fs::create_dir_all(&evidence).unwrap();
        for (source, name) in [
            (image_path, "frame.png"), (root.join("build-manifest.ron"), "build-manifest.ron"),
            (failed_log, "rejected-input.log"),
            (root.parent().unwrap().join("build.log"), "build.log")
        ] {
            fs::copy(source, evidence.join(name)).unwrap();
        }
        eprintln!("Player evidence {}", to_display_path(&evidence.canonicalize().unwrap()).display());
    }
}

#[test]
fn snapshots_pin_only_enabled_content_and_reject_manifest_scene_or_sidecar_edits() {
    let tmp = staging();
    let project = tmp.path().join("project");
    fs::create_dir_all(project.join("scenes")).unwrap();
    let root = project.canonicalize().unwrap();
    let row = scene("scenes/Start.mscene.ron");
    let scene_path = root.join(&row.path);
    let sidecar_path = me_asset::AssetMeta::sidecar_path(&scene_path);
    let mut meta = me_asset::AssetMeta::for_path(&row.path, me_asset::ImporterKind::Scene);
    meta.guid = row.guid;
    let manifest = root.join(me_project::PROJECT_FILE);
    fs::write(&manifest, b"manifest A").unwrap();
    fs::write(&scene_path, b"scene A").unwrap();
    meta.write(&scene_path).unwrap();
    let sidecar = fs::read(&sidecar_path).unwrap();
    fs::write(root.join("scenes/Unused.mscene.ron"), b"excluded").unwrap();
    let unused_orca = root.join("scenes/Unused.mscene");
    let unused_orca_meta = me_asset::AssetMeta::sidecar_path(&unused_orca);
    fs::write(&unused_orca, b"excluded Orca").unwrap();
    fs::write(&unused_orca_meta, b"excluded Orca meta").unwrap();
    let snapshot = inputs::Snapshot::capture(&root, tmp.path(), b"manifest A", std::slice::from_ref(&row)).unwrap();
    assert!(!snapshot.path().join("scenes/Unused.mscene.ron").exists());
    fs::write(root.join("scenes/Unused.mscene.ron"), b"new excluded authoring edit").unwrap();
    fs::write(&unused_orca, b"new excluded Orca edit").unwrap();
    fs::remove_file(&unused_orca_meta).unwrap();
    fs::create_dir(root.join("Library")).unwrap();
    fs::write(root.join("Library/changed.cache"), b"derived").unwrap();
    snapshot.verify(&root).unwrap();
    for (path, replacement, original) in [
        (&manifest, b"manifest B".as_slice(), b"manifest A".as_slice()),
        (&scene_path, b"scene B".as_slice(), b"scene A".as_slice()),
        (&sidecar_path, b"new sidecar".as_slice(), sidecar.as_slice()),
    ] {
        fs::write(path, replacement).unwrap();
        assert!(snapshot.verify(&root).unwrap_err().contains("changed"));
        assert_eq!(fs::read(snapshot.path().join(path.strip_prefix(&root).unwrap())).unwrap(), original);
        fs::write(path, original).unwrap();
        snapshot.verify(&root).unwrap();
    }
    fs::remove_file(&sidecar_path).unwrap();
    let staged = tmp.path().join("staged-output");
    fs::create_dir(&staged).unwrap();
    fs::write(staged.join("game.js"), b"fixture").unwrap();
    let output = tmp.path().join("Player");
    assert!(snapshot.publish(&root, &staged, &output).is_err());
    assert!(!output.exists());
    fs::write(&sidecar_path, &sidecar).unwrap();
    fs::create_dir(&output).unwrap();
    fs::write(output.join("previous"), b"preserve").unwrap();
    assert!(snapshot.publish(&root, &staged, &output).is_err());
    assert_eq!(fs::read(output.join("previous")).unwrap(), b"preserve");
    assert_eq!(fs::read(staged.join("game.js")).unwrap(), b"fixture");
    meta.guid = AssetGuid::from_hash(b"changed GUID");
    meta.write(&scene_path).unwrap();
    assert!(inputs::Snapshot::capture(&root, tmp.path(), b"manifest A", &[row]).is_err());
}

#[test]
fn desktop_snapshot_pins_environment_and_optional_sidecars() {
    let tmp = staging();
    let project = tmp.path().join("Game");
    fs::create_dir_all(project.join("scenes")).unwrap();
    fs::create_dir_all(project.join("ProjectSettings")).unwrap();
    fs::create_dir_all(project.join("textures")).unwrap();
    let root = project.canonicalize().unwrap();
    let row = scene("scenes/Start.mscene.ron");
    let scene_path = root.join(&row.path);
    let mut meta = me_asset::AssetMeta::for_path(&row.path, me_asset::ImporterKind::Scene);
    meta.guid = row.guid;
    fs::write(root.join(me_project::PROJECT_FILE), b"manifest").unwrap();
    fs::write(&scene_path, b"scene").unwrap();
    meta.write(&scene_path).unwrap();
    let environment = Path::new(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    let hdr = Path::new("textures/sky HDR.hdr");
    let hdr_meta = me_asset::AssetMeta::sidecar_path(hdr);
    fs::write(root.join(environment), r#"(hdr_texture: Some("textures/sky HDR.hdr"))"#).unwrap();
    fs::write(root.join(hdr), b"hdr").unwrap();
    fs::write(root.join(&hdr_meta), b"hdr meta").unwrap();
    let snapshot = inputs::Snapshot::capture_desktop(&root, tmp.path(), b"manifest", std::slice::from_ref(&row)).unwrap();
    for path in [environment, hdr, &hdr_meta] {
        assert_eq!(fs::read(snapshot.path().join(path)).unwrap(), fs::read(root.join(path)).unwrap());
    }
    assert!(!snapshot.path().join(me_asset::AssetMeta::sidecar_path(environment)).exists());
    fs::write(root.join(hdr), b"changed").unwrap();
    assert!(snapshot.verify(&root).unwrap_err().contains("sky HDR.hdr"));
    fs::remove_file(root.join(hdr)).unwrap();
    assert!(inputs::Snapshot::capture_desktop(&root, tmp.path(), b"manifest", &[row]).err().unwrap().contains("sky HDR.hdr"));
}

#[test]
fn snapshots_reject_added_removed_and_same_length_asset_script_or_prefab_edits() {
    let tmp = staging();
    let project = tmp.path().join("Game");
    fs::create_dir_all(project.join("scenes")).unwrap();
    fs::create_dir_all(project.join("Prefabs")).unwrap();
    fs::create_dir_all(project.join("scripts")).unwrap();
    fs::create_dir_all(project.join("ProjectSettings")).unwrap();
    let root = project.canonicalize().unwrap();
    let row = scene("scenes/Start.mscene.ron");
    let scene_path = root.join(&row.path);
    fs::write(&scene_path, b"scene").unwrap();
    let mut meta = me_asset::AssetMeta::for_path(&row.path, me_asset::ImporterKind::Scene);
    meta.guid = row.guid;
    meta.write(&scene_path).unwrap();
    fs::write(root.join(me_project::PROJECT_FILE), b"manifest").unwrap();

    let prefab = root.join("Prefabs/Hero.prefab.ron");
    let prefab_meta = root.join("Prefabs/Hero.prefab.ron.meta");
    let script = root.join("scripts/main.js");
    let settings = root.join("ProjectSettings/AudioMixer.ron");
    fs::write(&prefab, b"prefab A").unwrap();
    fs::write(&prefab_meta, b"prefab meta A").unwrap();
    fs::write(&script, b"script A").unwrap();
    fs::write(&settings, b"mixer A").unwrap();
    let snapshot = inputs::Snapshot::capture(&root, tmp.path(), b"manifest", &[row]).unwrap();

    fs::write(&prefab, b"prefab B").unwrap();
    assert!(snapshot.verify(&root).unwrap_err().replace('\\', "/").contains("Prefabs/Hero.prefab.ron"));
    fs::write(&prefab, b"prefab A").unwrap();
    fs::write(&prefab_meta, b"prefab meta B").unwrap();
    assert!(snapshot.verify(&root).unwrap_err().contains("Hero.prefab.ron.meta"));
    fs::write(&prefab_meta, b"prefab meta A").unwrap();
    fs::write(&script, b"script B").unwrap();
    assert!(snapshot.verify(&root).unwrap_err().replace('\\', "/").contains("scripts/main.js"));
    fs::write(&script, b"script A").unwrap();
    fs::write(&settings, b"mixer B").unwrap();
    assert!(snapshot.verify(&root).unwrap_err().replace('\\', "/").contains("ProjectSettings/AudioMixer.ron"));
    fs::write(&settings, b"mixer A").unwrap();

    let added = root.join("Prefabs/New.prefab.ron");
    fs::write(&added, b"new prefab").unwrap();
    assert!(snapshot.verify(&root).unwrap_err().contains("added during packaging"));
    fs::remove_file(&added).unwrap();
    fs::remove_file(&prefab_meta).unwrap();
    assert!(snapshot.verify(&root).unwrap_err().contains("removed during packaging"));
    fs::write(&prefab_meta, b"prefab meta A").unwrap();
    snapshot.verify(&root).unwrap();
}

#[test]
fn creator_compiler_snapshot_tracks_source_files_outside_asset_mount() {
    let tmp = staging();
    let root = tmp.path().join("Game");
    fs::create_dir_all(root.join("assets/scenes")).unwrap();
    fs::create_dir_all(root.join("ProjectSettings")).unwrap();
    fs::create_dir_all(root.join(me_project::creator_scripts::SOURCE_DIR)).unwrap();
    fs::create_dir_all(root.join("Migration")).unwrap();
    let root = root.canonicalize().unwrap();
    let row = scene("assets/scenes/Start.mscene.ron");
    let scene_path = root.join(&row.path);
    fs::write(&scene_path, b"scene").unwrap();
    let mut meta = me_asset::AssetMeta::for_path(&row.path, me_asset::ImporterKind::Scene);
    meta.guid = row.guid;
    meta.write(&scene_path).unwrap();
    fs::write(root.join(me_project::PROJECT_FILE), b"manifest").unwrap();
    fs::write(root.join(me_project::creator_scripts::SETTINGS_PATH), b"{}").unwrap();
    let source = root.join(me_project::creator_scripts::SOURCE_DIR).join("Behavior.ts");
    fs::write(&source, b"source A").unwrap();
    let legacy = root.join(me_project::creator_scripts::LEGACY_RESOURCE_MAP_PATH);
    fs::write(&legacy, b"old").unwrap();
    let resource_map = root.join(me_project::creator_scripts::RESOURCE_MAP_PATH);
    fs::write(&resource_map, b"map A").unwrap();
    let snapshot = inputs::Snapshot::capture(&root, tmp.path(), b"manifest", &[row]).unwrap();
    fs::write(&source, b"source B").unwrap();
    assert!(snapshot.verify(&root).unwrap_err().replace('\\', "/").contains("CreatorScripts/Behavior.ts"));
    fs::write(&source, b"source A").unwrap();
    fs::write(&resource_map, b"map B").unwrap();
    assert!(snapshot.verify(&root).unwrap_err().replace('\\', "/").contains(me_project::creator_scripts::RESOURCE_MAP_PATH));
    fs::write(&resource_map, b"map A").unwrap();
    fs::write(&legacy, b"new").unwrap();
    assert!(snapshot.verify(&root).unwrap_err().replace('\\', "/").contains(me_project::creator_scripts::LEGACY_RESOURCE_MAP_PATH));
    fs::write(&legacy, b"old").unwrap();
    snapshot.verify(&root).unwrap();
}

#[test]
fn console_auto_clear_build_requires_cli_start_and_preserves_new_diagnostics() {
    let project = staging();
    let root = project.path().to_owned();
    for (enabled, launched) in [(true, false), (false, true), (true, true)] {
        let mut state = EditorState::for_project(root.clone(), root.join("assets"));
        state.console_clear_on_build = enabled;
        state.log("INFO", "before request");
        let checkpoint = state.console_clear_on_build.then(|| state.console_checkpoint());
        let (send, started) = mpsc::channel();
        let worker = thread::spawn(move || {
            if launched { send.send(PathBuf::from("build.log")).unwrap(); }
            Err("build diagnostic".into())
        });
        state.player_build.job = Some(Job { worker, started, clear_before: checkpoint, project: state.project_root.clone(), target: state.build_target });
        state.log("WARN", "during preparation");
        while state.player_build.running() {
            finish(&mut state);
            thread::yield_now();
        }
        let saw = |message: &str| state.console_logs.iter().any(|log| log.message.contains(message));
        assert_eq!(saw("before request"), !(enabled && launched));
        assert_eq!(saw("Player build log:"), launched);
        assert!(saw("during preparation"));
        assert!(saw("Player build failed: build diagnostic"));
        finish(&mut state);
        assert!(state.console_logs.back().unwrap().message.contains("build diagnostic"));
    }
}

#[test]
fn cli_failure_reads_only_the_terminal_record_after_large_unicode_output() {
    let tmp = staging();
    let path = tmp.path().join("build.log");
    for (target, code, hint) in [
        (BuildTarget::AndroidApk, "GradleAssembleFailed", "检查离线 Gradle 缓存，再重试。"),
        (BuildTarget::WebWasm, "WasmCargoBuildFailed", "Check the me-web-player compiler diagnostics."),
        (BuildTarget::WindowsX64, "SceneFileMissing", "Check the referenced scene and its sidecar."),
    ] {
        let output = format!(
            "MENGINE_EDITOR_BUILD_ERROR [\"Noise\",\"Ignore earlier tool output.\"]\r\n{}\r\nme-cli error [{code}]: token=fixture-secret {}\r\n  hint: {hint}\r\nMENGINE_EDITOR_BUILD_ERROR {}\r\n",
            "资源🔥".repeat(2000), "工具".repeat(1500), serde_json::to_string(&(code, hint)).unwrap(),
        );
        fs::write(&path, output.as_bytes()).unwrap();
        let error = BuildFailure::cli_failed(&path, target, "exit status: 5");
        assert_eq!(error.message, format!("[{code}] {} (exit status: 5)", target.label()));
        assert_eq!(error.hint.as_deref(), Some(hint));
        assert!(error.details.is_none());
        assert_eq!(fs::read(&path).unwrap(), output.as_bytes());
    }
}

#[test]
fn cli_failure_uses_log_guidance_when_no_valid_terminal_record_exists() {
    let tmp = staging();
    let path = tmp.path().join("build.log");
    for output in [
        "me-cli error: token=fixture-secret",
        "MENGINE_EDITOR_BUILD_ERROR [\"EarlierCode\",\"Earlier detail.\"]\nraw tool output",
        "MENGINE_EDITOR_BUILD_ERROR [\"Unexpected Token\",\"Detail.\"]",
        "MENGINE_EDITOR_BUILD_ERROR [\"UnexpectedControl\",\"Detail.\\nMore.\"]",
        "MENGINE_EDITOR_BUILD_ERROR [invalid JSON",
    ] {
        fs::write(&path, output.as_bytes()).unwrap();
        let error = BuildFailure::cli_failed(&path, BuildTarget::WebWasm, "exit status: 1");
        assert!(error.message.starts_with("[BuildProcessFailed]"), "{output}");
        assert!(error.hint.as_deref().unwrap().contains("full build log"), "{output}");
        assert!(error.details.is_none());
    }
    assert!(read_cli_diagnostic(&tmp.path().join("missing.log")).is_none());
}

#[test]
fn build_failure_wraps_in_narrow_settings_and_copies_full_unicode_log_path() {
    use crate::{
        controls::EditorInputController,
        inspector_panel::script_console::TEST_CLIPBOARD_WRITE,
        workspace::{build_editor_ui_tree, find_rect},
    };
    use winit::event::{ElementState, MouseButton};

    let tmp = staging();
    let root = tmp.path().canonicalize().unwrap();
    let mut state = EditorState::for_project(root.clone(), root.join("assets"));
    let mut app = crate::build_editor_shell_app(true);
    state.active_modal = ActiveModal::BuildSettings;
    let theme = crate::theme_ext::build_ide_theme();
    let initial = build_editor_ui_tree(&theme, &mut app, &state, 360.0, 400.0);
    assert!(find_rect(&initial, "BuildCopyLogPath").is_none());

    let mut path = root;
    for component in ["项目输出".repeat(17), "构建结果 & release".repeat(10), "日志归档".repeat(13)] {
        path.push(component);
    }
    fs::create_dir_all(&path).unwrap();
    let path = path.join("build.log");
    let code = "GradleAssembleFailed";
    let hint = "Install the locked Gradle distribution and provision the Android SDK and offline build cache, then retry this Android build.";
    let fixture = format!(
        "tool output with token=fixture-secret\nMENGINE_EDITOR_BUILD_ERROR {}\n",
        serde_json::to_string(&(code, hint)).unwrap(),
    );
    fs::write(&path, fixture.as_bytes()).unwrap();
    state.player_build.log_path = Some(path.clone());
    report_failure(&mut state, BuildFailure::cli_failed(&path, BuildTarget::AndroidApk, "exit status: 5"));
    let console = state.console_logs.back().unwrap();
    assert_eq!(console.level, "ERR");
    let copy_value = to_display_path(&path).to_string_lossy().into_owned();
    assert!(copy_value.contains("构建结果 & release") && copy_value.len() > 260);
    let log_line = format!("Build log: {copy_value}");
    assert_eq!(console.message.lines().collect::<Vec<_>>(), [
        state.player_build.status.as_str(), hint, log_line.as_str(),
    ]);
    assert!(!console.message.contains("fixture-secret"));
    assert!(state.player_build.status.contains(code));

    let tree = build_editor_ui_tree(&theme, &mut app, &state, 360.0, 400.0);
    let dialog = find_rect(&tree, "ModalDialog").unwrap();
    let summary = find_rect(&tree, "BuildFailure::summary").unwrap();
    let hint_rect = find_rect(&tree, "BuildFailure::hint").unwrap();
    let copy = find_rect(&tree, "BuildCopyLogPath").unwrap();
    assert!(hint_rect.height > 20.0, "hint must use more than one line at this width");
    assert!(summary.y + summary.height <= hint_rect.y);
    for rect in [summary, hint_rect, copy] {
        assert!(rect.x >= dialog.x && rect.x + rect.width <= dialog.x + dialog.width);
        assert!(rect.y >= dialog.y && rect.y + rect.height <= dialog.y + dialog.height);
    }

    TEST_CLIPBOARD_WRITE.set(Some(|_| true));
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(copy.x + copy.width * 0.5, copy.y + copy.height * 0.5, Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    TEST_CLIPBOARD_WRITE.set(None);
    assert_eq!(state.clipboard_text, copy_value);
    assert_eq!(state.player_build.hint(), Some(hint));
    assert!(!state.player_build.running());
    assert_eq!(fs::read(&path).unwrap(), fixture.as_bytes());
}
