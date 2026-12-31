use super::*;
use crate::{control_actions::handle_unity_command, keyboard::EditorKeyInput, workspace::find_rect};
use me_asset::{AssetMeta, ImporterKind};
use me_project::StagingDir;
use me_ui::{UiStyle, UiTree, WidgetKind};
use std::{fs, time::Duration};
use winit::keyboard::{KeyCode, ModifiersState};

mod atlas;

#[cfg(windows)]
pub(crate) fn junction(root: &Path, link: &'static str, target: &'static str) {
    use std::os::windows::process::CommandExt;
    let (link_arg, target_arg) = (link.replace('/', "\\"), target.replace('/', "\\"));
    let output = std::process::Command::new("cmd.exe").creation_flags(0x08000000)
        .current_dir(me_project::cache_paths::to_display_path(root))
        .args(["/d", "/c", "mklink", "/J", &link_arg, &target_arg]).output().unwrap();
    assert!(output.status.success(), "fixture junction: {}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(root.join(link).canonicalize().unwrap(), root.join(target).canonicalize().unwrap());
}

fn workspace() -> StagingDir {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-asset-transfer");
    fs::create_dir_all(&dir).unwrap();
    StagingDir::new(&dir.canonicalize().unwrap()).unwrap()
}

fn editor(root: PathBuf) -> EditorState {
    let assets = root.join("assets");
    fs::create_dir_all(&assets).unwrap();
    EditorState::for_project(root, assets)
}

fn source(root: &Path) -> EditorState {
    let project = root.join("Source");
    let folder = project.join("assets/Models");
    fs::create_dir_all(&folder).unwrap();
    for (name, text, importer) in [
        ("Pilot.gltf", r#"{"asset":{"version":"2.0"},"buffers":[{"uri":"Pilot.bin","byteLength":4}]}"#, ImporterKind::GltfMesh),
        ("Pilot.bin", "abcd", ImporterKind::Raw),
        ("Unused.txt", "ignored", ImporterKind::Raw),
    ] {
        let path = folder.join(name);
        fs::write(&path, text).unwrap();
        AssetMeta::for_path(&format!("assets/Models/{name}"), importer).write(&path).unwrap();
    }
    let mut state = editor(project);
    state.selected_asset = Some(folder.join("Pilot.gltf"));
    state
}

fn finish(state: &mut EditorState, app: &mut App) {
    let (wake, done) = mpsc::channel();
    poll(state, app, Some(move || { let _ = wake.send(()); }));
    if state.asset_transfer.worker.is_some() {
        done.recv_timeout(Duration::from_secs(20)).unwrap();
        poll(state, app, None::<fn()>);
    }
}

fn phase(state: &EditorState) -> &Phase {
    &state.asset_transfer.session.as_ref().unwrap().phase
}

fn review(state: &EditorState) -> &job::Plan {
    match phase(state) {
        Phase::Review(plan) => plan,
        Phase::Failed(error) => panic!("preview failed: {error}"),
        _ => panic!("no preview"),
    }
}

fn dialog(state: &EditorState, app: &App, w: f32, h: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("Workspace", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), ..Default::default() });
    tree.set_root(root);
    crate::modal_windows::attach_active_modal(&mut tree, root, app, state, w, h);
    tree.compute_layout(w, h);
    tree
}

#[test]
fn asset_transfer_menu_roundtrip_preserves_sidecars_and_never_overwrites() {
    let stage = workspace();
    let mut from = source(stage.path());
    let mut app = crate::build_editor_shell_app(true);
    let MenuEntry::Submenu { children, .. } = menu(&from) else { panic!("missing package menu") };
    assert!(children.iter().any(|e| matches!(e, MenuEntry::Item { id, enabled: true, .. } if id == "AssetExportPackage")));
    assert!(handle_unity_command("AssetExportPackage", &mut from, &mut app, None));
    assert!(crate::modal_windows::blocks_workspace(&from));
    finish(&mut from, &mut app);
    let out = review(&from).path.clone();
    assert!(review(&from).report.contains("Dependency  assets/Models/Pilot.bin"));
    assert!(!review(&from).report.contains("Unused"));
    assert!(!out.exists());
    for (w, h) in [(328.0, 260.0), (940.0, 690.0)] {
        let tree = dialog(&from, &app, w, h);
        for id in ["TransferPath", "TransferPreview", "TransferConfirm", "TransferClose"] {
            let r = find_rect(&tree, id).unwrap();
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.width <= w && r.y + r.height <= h, "{id} outside dialog at {w}");
            assert_eq!(crate::controls_ctx::hover_name(&tree, r.x + r.width / 2.0, r.y + r.height / 2.0), id);
        }
    }
    command("TransferConfirm", &mut from);
    command("TransferConfirm", &mut from);
    command("CloseModalBtn", &mut from);
    assert_eq!(from.active_modal, ActiveModal::AssetTransfer);
    finish(&mut from, &mut app);
    if let Phase::Failed(reason) = phase(&from) { panic!("{reason}"); }
    assert!(out.is_file() && matches!(phase(&from), Phase::Done(_)));

    let mut to = editor(stage.path().join("Target"));
    assert!(handle_unity_command("AssetImportPackage", &mut to, &mut app, None));
    crate::keyboard::handle_ime_commit(&mut to, &format!("\"{}\"", job::display_path(&out)));
    key(EditorKeyInput { code: Some(KeyCode::Enter), pressed: true, repeat: false, text: None }, ModifiersState::empty(), &mut to);
    finish(&mut to, &mut app);
    assert!(review(&to).summary.contains("2 new"));
    assert!(!to.assets_root.join("Models").exists());
    command("TransferConfirm", &mut to);
    finish(&mut to, &mut app);
    if let Phase::Failed(reason) = phase(&to) { panic!("{reason}"); }
    assert!(matches!(phase(&to), Phase::Done(_)));
    assert!(to.asset_index.iter().any(|entry| entry.path.ends_with("Pilot.gltf")));
    for item in ["Pilot.bin", "Pilot.bin.meta", "Pilot.gltf", "Pilot.gltf.meta"] {
        let path = format!("Models/{item}");
        assert_eq!(fs::read(to.assets_root.join(&path)).unwrap(), fs::read(from.assets_root.join(path)).unwrap());
    }
    assert!(!to.assets_root.join("Models/Unused.txt").exists());
    command("TransferClose", &mut to);
    open(&mut to, &mut app, false, Some(&out));
    finish(&mut to, &mut app);
    assert!(review(&to).summary.contains("0 new · 2 identical"));
    let bin = to.assets_root.join("Models/Pilot.bin");
    fs::write(&bin, "edit").unwrap();
    command("TransferConfirm", &mut to);
    finish(&mut to, &mut app);
    assert!(matches!(phase(&to), Phase::Failed(_)));
    assert_eq!(fs::read(&bin).unwrap(), b"edit");
}

#[test]
fn asset_transfer_reopens_scene_script_dependencies_in_an_empty_project() {
    use me_script::source_revision::{ScriptDependencyGraph, ScriptReloadEntry, ScriptSourceSnapshot};
    let stage = workspace();
    let mut from = editor(stage.path().join("ScriptSource"));
    let mut app = crate::build_editor_shell_app(true);
    let main = "assets/Scripts/Actor.ts";
    let helper = "assets/Shared/Step.js";
    let scene = "assets/Room.mscene.ron";
    let source = format!(r#"(schema_version:{}, name:"Room", entities:[(
        stable_id:1, name:"Actor", tag:"", parent_id:None,
        translation:(0.,0.,0.), rotation:(0.,0.,0.,1.), scale:(1.,1.,1.),
        scripts:[(slot_id:1, script_path:"{main}")],
    )])"#, me_scene::SCENE_SCHEMA_VERSION);
    let files = [
        (scene, source.as_str(), ImporterKind::Scene),
        (main, "import type {Speed} from './Types.ts'; import {step} from './Bridge.mjs'; export default { step };", ImporterKind::Script),
        ("assets/Scripts/Types.ts", "export type Speed = number;", ImporterKind::Script),
        ("assets/Scripts/Bridge.mjs", "export {step} from '../Shared/Step.js';", ImporterKind::Script),
        (helper, "import '../Scripts/Bridge.mjs'; export const step = () => 1;", ImporterKind::Script),
    ];
    for (name, text, importer) in files {
        let path = from.project_root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        AssetMeta::for_path(name, importer).write(&path).unwrap();
    }
    from.selected_asset = Some(from.project_root.join(scene));
    open(&mut from, &mut app, true, None);
    finish(&mut from, &mut app);
    let package = review(&from).path.clone();
    assert!(review(&from).summary.contains("5 assets"));
    assert!(review(&from).report.contains(&format!("Dependency  {helper}")));
    command("TransferConfirm", &mut from);
    finish(&mut from, &mut app);
    assert!(matches!(phase(&from), Phase::Done(_)));
    let mut to = editor(stage.path().join("ScriptTarget"));
    open(&mut to, &mut app, false, Some(&package));
    finish(&mut to, &mut app);
    assert!(review(&to).summary.contains("5 new"));
    command("TransferConfirm", &mut to);
    finish(&mut to, &mut app);
    assert!(matches!(phase(&to), Phase::Done(_)));
    for (name, text, _) in files {
        assert_eq!(fs::read_to_string(to.project_root.join(name)).unwrap(), text);
        assert_eq!(fs::read(AssetMeta::sidecar_path(&to.project_root.join(name))).unwrap(), fs::read(AssetMeta::sidecar_path(&from.project_root.join(name))).unwrap());
    }
    let entry = ScriptReloadEntry::new(None, main);
    let snapshot = ScriptSourceSnapshot::capture(&to.project_root, std::slice::from_ref(&entry), None, &ScriptDependencyGraph::default()).unwrap();
    assert_eq!(snapshot.entry_fault(&entry), None);
    assert_eq!(snapshot.dependency_graph().edges().count(), 3);

    command("TransferClose", &mut to);
    to.selected_asset = Some(to.project_root.join(scene));
    for (source, expected) in [("import './Missing.ts';", "assets/Scripts/Missing.ts"), ("import '../../External.js';", "escapes assets/")] {
        fs::write(to.project_root.join(main), source).unwrap();
        open(&mut to, &mut app, true, None);
        finish(&mut to, &mut app);
        assert!(matches!(phase(&to), Phase::Failed(reason) if reason.contains(expected)));
        command("TransferClose", &mut to);
    }
}

#[test]
fn asset_transfer_rejects_changed_sources_archives_and_stale_windows() {
    let stage = workspace();
    let mut from = source(stage.path());
    let mut app = crate::build_editor_shell_app(true);
    open(&mut from, &mut app, true, None);
    finish(&mut from, &mut app);
    let output = review(&from).path.clone();
    fs::write(from.assets_root.join("Models/Pilot.bin"), b"efgh").unwrap();
    command("TransferConfirm", &mut from);
    finish(&mut from, &mut app);
    assert!(matches!(phase(&from), Phase::Failed(reason) if reason.contains("changed")));
    assert!(!output.exists());
    command("TransferPreview", &mut from);
    finish(&mut from, &mut app);
    command("TransferConfirm", &mut from);
    finish(&mut from, &mut app);
    let mut to = editor(stage.path().join("Receiver"));
    open(&mut to, &mut app, false, Some(&output));
    finish(&mut to, &mut app);
    assert!(review(&to).report.contains("Pilot.bin"));
    let mut entries = archive::read(&output).unwrap();
    entries[0].bytes.push(0);
    fs::remove_file(&output).unwrap();
    archive::write(&output, &entries).unwrap();
    command("TransferConfirm", &mut to);
    finish(&mut to, &mut app);
    assert!(matches!(phase(&to), Phase::Failed(reason) if reason.contains("changed")));
    command("TransferPreview", &mut to);
    finish(&mut to, &mut app);
    to.project_root = stage.path().join("Other");
    command("TransferConfirm", &mut to);
    assert_eq!(to.active_modal, ActiveModal::None);
    assert!(!to.assets_root.join("Models").exists());
}

#[test]
fn asset_transfer_modal_cancels_previews_and_disallows_play_or_slices() {
    let stage = workspace();
    let mut state = source(stage.path());
    let mut app = crate::build_editor_shell_app(true);
    state.is_playing = true;
    open(&mut state, &mut app, false, None);
    assert_eq!(state.active_modal, ActiveModal::None);
    state.is_playing = false;
    state.project_sprite_slice = 7;
    open(&mut state, &mut app, true, None);
    assert_eq!(state.active_modal, ActiveModal::None);
    state.project_sprite_slice = 0;
    open(&mut state, &mut app, true, None);
    let (notify, received) = mpsc::channel();
    poll(&mut state, &mut app, Some(move || notify.send(()).unwrap()));
    command("TransferClose", &mut state);
    open(&mut state, &mut app, false, None);
    received.recv_timeout(Duration::from_secs(20)).unwrap();
    poll(&mut state, &mut app, None::<fn()>);
    assert!(matches!(phase(&state), Phase::Input));
    insert(&mut state, "../Escape.mepackage");
    command("TransferPreview", &mut state);
    finish(&mut state, &mut app);
    assert!(matches!(phase(&state), Phase::Failed(_)));
    command("TransferClose", &mut state);
    assert!(!state.project_root.join("Exports").exists());
}

#[test]
fn asset_transfer_keeps_long_input_intact_and_exports_outside_the_mount() {
    let stage = workspace();
    let mut state = source(stage.path());
    let mut app = crate::build_editor_shell_app(true);
    open(&mut state, &mut app, true, None);
    finish(&mut state, &mut app);
    let original = state.asset_transfer.session.as_ref().unwrap().field.path.clone();
    insert(&mut state, &format!("{}.mepackage", "数".repeat(me_ui::text_edit::MAX_TEXT_CHARS)));
    assert!(matches!(phase(&state), Phase::Failed(reason) if reason.contains("exceeds")));
    assert_eq!(state.asset_transfer.session.as_ref().unwrap().field.path, original);
    insert(&mut state, "assets/Models/新目录/图集.mepackage");
    command("TransferPreview", &mut state);
    finish(&mut state, &mut app);
    assert!(matches!(phase(&state), Phase::Failed(reason) if reason.contains("outside")));
    assert!(!state.assets_root.join("Models/新目录").exists());
}
