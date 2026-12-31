use std::{fs, path::Path};

use crate::{controls_ctx::{find_named_rect, hover_name}, state::EditorState};
use me_app::App;
use me_ui::{UiTree, WidgetKind};

fn project() -> (me_project::StagingDir, EditorState) {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711_code_explorer");
    fs::create_dir_all(&parent).unwrap();
    let stage = me_project::StagingDir::new(&parent.canonicalize().unwrap()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let assets = root.join("assets");
    fs::create_dir_all(assets.join("scripts")).unwrap();
    let mut state = EditorState::for_replay(&root);
    super::super::show(&mut state);
    (stage, state)
}

fn ui(state: &EditorState, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = super::super::build(&mut tree, state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn click(state: &mut EditorState, tree: &UiTree, id: &str) {
    click_with_app(state, &mut App::new(), tree, id);
}

fn click_with_app(state: &mut EditorState, app: &mut App, tree: &UiTree, id: &str) {
    let rect = find_named_rect(tree, id).unwrap_or_else(|| panic!("Missing {id}"));
    let xy = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, xy[0], xy[1]), id);
    assert!(super::super::press(state, app, tree, id, xy, false, false));
}

#[test]
fn explorer_opens_project_files_and_keeps_each_draft_and_view() {
    let (_stage, mut state) = project();
    let alpha = "CodeExplorerFile_assets/scripts/alpha.ts";
    let beta = "CodeExplorerFile_assets/scripts/beta.js";
    let scripts = "CodeExplorerDir_assets/scripts";
    fs::write(state.assets_root.join("scripts/alpha.ts"), "hello\n".repeat(60)).unwrap();
    fs::write(state.assets_root.join("scripts/beta.js"), "let beta = 2;").unwrap();
    fs::write(state.assets_root.join("scripts/texture.png"), "not source").unwrap();
    fs::create_dir(state.assets_root.join("tmp")).unwrap();
    fs::write(state.assets_root.join("tmp/hidden.js"), "let hidden = 1;").unwrap();
    state.refresh_assets();

    let tree = ui(&state, 920.0, 360.0);
    assert!(find_named_rect(&tree, "CodeEmpty").is_some());
    assert!(find_named_rect(&tree, alpha).is_none());
    click(&mut state, &tree, scripts);
    let tree = ui(&state, 920.0, 360.0);
    assert!(find_named_rect(&tree, "CodeExplorerFile_assets/scripts/texture.png").is_some());
    assert!(find_named_rect(&tree, "CodeExplorerDir_assets/tmp").is_none());
    click(&mut state, &tree, alpha);
    let doc = state.code.current().unwrap();
    doc.buffer.set(182, false);
    doc.buffer.insert("draft");
    doc.top = 27;
    doc.left = 2;

    let tree = ui(&state, 920.0, 360.0);
    click(&mut state, &tree, beta);
    assert_eq!(state.code.docs.len(), 2);
    let tree = ui(&state, 920.0, 360.0);
    assert!(find_named_rect(&tree, "CodeExplorerOpen_0::dirty").is_some());
    click(&mut state, &tree, "CodeExplorerOpen_0");
    let doc = state.code.current().unwrap();
    assert_eq!(doc.buffer.caret, 187);
    assert_eq!((doc.top, doc.left), (27, 2));
    assert!(doc.dirty());
    assert_eq!(fs::read_to_string(&doc.path).unwrap(), "hello\n".repeat(60));
    let tree = ui(&state, 920.0, 360.0);
    assert!(find_named_rect(&tree, "CodeExplorerFile_assets/scripts/alpha.ts::active").is_some());
}

#[test]
fn wide_explorer_leaves_room_for_the_nested_script_name_and_chat_button() {
    let (_stage, mut state) = project();
    let path = state.assets_root.join("scripts/player/CharacterMotor.ts");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "class CharacterMotor {}").unwrap();
    state.refresh_assets();
    super::super::open(&mut state, &path);
    let tree = ui(&state, 1418.0, 720.0);
    let label = find_named_rect(&tree, "CodeExplorerFile_assets/scripts/player/CharacterMotor.ts::label").unwrap();
    let button = find_named_rect(&tree, "CodeExplorerAttachFile_assets/scripts/player/CharacterMotor.ts").unwrap();
    assert!(label.width >= crate::kit::measure("CharacterMotor.ts", 12.0, me_ui::FontKind::Sans));
    assert!(label.x + label.width <= button.x);
    assert_eq!(state.code.explorer.layout(920.0).sidebar, super::SIDEBAR);
    assert_eq!(state.code.explorer.layout(2400.0).sidebar, 252.0);
}

#[test]
fn compact_explorer_preserves_document_width_and_scrolls_to_offscreen_files() {
    let (_stage, mut state) = project();
    let scripts = "CodeExplorerDir_assets/scripts";
    let last = "CodeExplorerFile_assets/scripts/file_19.rs";
    for i in 0..20 { fs::write(state.assets_root.join(format!("scripts/file_{i:02}.rs")), "").unwrap(); }
    state.refresh_assets();

    let tree = ui(&state, 580.0, 194.0);
    let editor = find_named_rect(&tree, "CodeDocument").unwrap();
    assert!(find_named_rect(&tree, "CodeExplorer").is_none());
    click(&mut state, &tree, super::OPEN_EMPTY);
    let tree = ui(&state, 580.0, 194.0);
    assert_eq!(find_named_rect(&tree, "CodeDocument").unwrap().width, editor.width);
    click(&mut state, &tree, scripts);
    let tree = ui(&state, 580.0, 194.0);
    assert!(find_named_rect(&tree, last).is_none());
    let bounds = find_named_rect(&tree, "CodeExplorerRows").unwrap();
    assert!(super::super::wheel(&mut state, &tree, [bounds.x + 10.0, bounds.y + 10.0], 0.0, -20.0, false));
    let tree = ui(&state, 580.0, 194.0);
    click(&mut state, &tree, last);
    assert_eq!(state.code.current().unwrap().name, "file_19.rs");
    assert!(find_named_rect(&ui(&state, 580.0, 194.0), "CodeExplorer").is_none());
    let tree = ui(&state, 920.0, 194.0);
    assert!(find_named_rect(&tree, last).is_some());
}

#[test]
fn compact_explorer_keeps_open_files_disclosure_visible_while_scrolling() {
    let (_stage, mut state) = project();
    let scripts = "CodeExplorerDir_assets/scripts";
    let last = "CodeExplorerFile_assets/scripts/file_19.ts";
    for i in 0..20 {
        let path = state.assets_root.join(format!("scripts/file_{i:02}.ts"));
        fs::write(&path, "").unwrap();
        if i < 12 { super::super::open(&mut state, &path); }
    }
    state.refresh_assets();

    let tree = ui(&state, 580.0, 194.0);
    click(&mut state, &tree, super::TOGGLE);
    let tree = ui(&state, 580.0, 194.0);
    let header = find_named_rect(&tree, super::OPEN_FILES).unwrap();
    let rows = find_named_rect(&tree, "CodeExplorerRows").unwrap();
    let scroll = [rows.x + 10.0, rows.y + 10.0];
    assert!(super::super::wheel(&mut state, &tree, scroll, 0.0, -32.0, false));
    let tree = ui(&state, 580.0, 194.0);
    assert_eq!(find_named_rect(&tree, super::OPEN_FILES).unwrap().y, header.y);
    click(&mut state, &tree, super::OPEN_FILES);

    let tree = ui(&state, 580.0, 194.0);
    assert!(find_named_rect(&tree, "CodeExplorerOpen_11").is_none());
    assert!(super::super::wheel(&mut state, &tree, scroll, 0.0, 32.0, false));
    let tree = ui(&state, 580.0, 194.0);
    assert!(find_named_rect(&tree, super::PROJECT).is_some());
    if find_named_rect(&tree, last).is_none() && !state.code.explorer.catalog.borrow().expanded(Path::new("assets/scripts")) {
        click(&mut state, &tree, scripts);
    }
    let tree = ui(&state, 580.0, 194.0);
    assert!(super::super::wheel(&mut state, &tree, scroll, 0.0, -32.0, false));
    let tree = ui(&state, 580.0, 194.0);
    assert!(find_named_rect(&tree, last).is_some());
    click(&mut state, &tree, super::OPEN_FILES);
    let tree = ui(&state, 580.0, 194.0);
    assert!(find_named_rect(&tree, "CodeExplorerOpen_0").is_some());
    assert_eq!(state.code.active, 11);
}

#[test]
fn explorer_adds_whole_open_and_closed_files_to_chat_without_activating_them() {
    use crate::state::FocusedInput;

    let (_stage, mut state) = project();
    let alpha = state.assets_root.join("scripts/alpha.ts");
    let beta = state.assets_root.join("scripts/beta.ts");
    let gamma = state.assets_root.join("scripts/gamma.ts");
    for path in [&alpha, &beta, &gamma] { fs::write(path, "first\nsecond\n").unwrap(); }
    state.refresh_assets();
    super::super::open(&mut state, &alpha);
    let draft = &mut state.code.current().unwrap().buffer;
    draft.insert("draft\n");
    draft.set(0, false);
    draft.set(5, true);
    super::super::open(&mut state, &beta);
    let active = &mut state.code.current().unwrap().buffer;
    active.set(1, false);
    active.set(4, true);
    state.agent.draft = "Explain these files".into();

    let tree = ui(&state, 920.0, 360.0);
    if !state.code.explorer.catalog.borrow().expanded(Path::new("assets/scripts")) {
        click(&mut state, &tree, "CodeExplorerDir_assets/scripts");
    }
    let open_action = "CodeExplorerAttachOpen_assets/scripts/alpha.ts";
    let tree = ui(&state, 920.0, 360.0);
    assert!(find_named_rect(&tree, open_action).is_none());
    state.hovered = "CodeExplorerOpen_0".into();
    let tree = ui(&state, 920.0, 360.0);
    assert!(find_named_rect(&tree, open_action).is_some());
    state.hovered = open_action.into();
    let tree = ui(&state, 920.0, 360.0);
    click(&mut state, &tree, open_action);
    assert_eq!(state.agent.ui.code.context.len(), 1);
    assert_eq!(state.agent.ui.code.context[0].label, "file · alpha.ts");
    assert_eq!(state.focused_input, FocusedInput::AgentPrompt);
    assert!(state.dock.is_tab_active("copilot"));

    // The on-disk file and selection fit. Only the complete unsaved buffer exceeds the limit.
    let draft = &mut state.code.docs[0].buffer;
    draft.set(0, false);
    draft.insert(&"x".repeat(64 * 1024));
    draft.set(5, false);
    draft.set(8, true);

    for (path, count) in [("alpha.ts", 1), ("gamma.ts", 2)] {
        super::super::show(&mut state);
        state.hovered = format!("CodeExplorerFile_assets/scripts/{path}");
        let tree = ui(&state, 920.0, 360.0);
        click(&mut state, &tree, &format!("CodeExplorerAttachFile_assets/scripts/{path}"));
        assert_eq!(state.agent.ui.code.context.len(), count);
        if count == 1 { assert!(state.agent.ui.status.contains("64 KiB")); }
        else { assert_eq!(state.agent.ui.code.context[1].label, "file · gamma.ts"); }
    }
    assert_eq!(state.code.active, 1);
    assert_eq!(state.code.docs.len(), 2);
    assert_eq!(state.code.docs[0].buffer.selection(), 5..8);
    assert_eq!(state.code.docs[1].buffer.selection(), 1..4);
    assert_eq!(fs::read_to_string(alpha).unwrap(), "first\nsecond\n");
    assert_eq!(state.agent.draft, "Explain these files");
    assert!(state.agent.orchestrator.sessions.active().turns.is_empty());
    assert!(!state.agent_busy());
}

#[test]
fn explorer_rejects_unavailable_and_ineligible_chat_attachments() {
    let (_stage, mut state) = project();
    let source = state.assets_root.join("scripts/alpha.ts");
    fs::write(&source, "text").unwrap();
    fs::write(state.assets_root.join("scripts/preview.png"), "bytes").unwrap();
    state.refresh_assets();
    let tree = ui(&state, 920.0, 360.0);
    click(&mut state, &tree, "CodeExplorerDir_assets/scripts");
    state.hovered = "CodeExplorerFile_assets/scripts/preview.png".into();
    let tree = ui(&state, 920.0, 360.0);
    assert!(find_named_rect(&tree, "CodeExplorerAttachFile_assets/scripts/preview.png").is_none());

    let mut app = App::new();
    let file_action = "CodeExplorerAttachFile_assets/scripts/alpha.ts";
    state.agent.orchestrator.run_state = me_agent::AgentRunState::Running;
    assert!(super::press(&mut state, &mut app, file_action));
    state.agent.orchestrator.run_state = me_agent::AgentRunState::Idle;
    assert!(state.agent.ui.code.context.is_empty());
    state.code.close = true;
    assert!(super::press(&mut state, &mut app, file_action));
    state.code.close = false;
    assert!(state.agent.ui.code.context.is_empty());

    fs::remove_file(source).unwrap();
    for id in [
        file_action,
        "CodeExplorerAttachOpen_assets/scripts/alpha.ts",
        "CodeExplorerAttachFile_assets/scripts/preview.png",
        "CodeExplorerAttachFile_assets/scripts",
        "CodeExplorerAttachFile_assets/scripts/../alpha.ts",
    ] {
        assert!(super::press(&mut state, &mut app, id));
    }
    assert!(state.agent.ui.code.context.is_empty());
    assert!(state.code.docs.is_empty());
    assert!(!state.dock.is_tab_active("copilot"));
}

#[test]
fn explorer_uses_manifest_title_and_disambiguates_open_paths() {
    let (_stage, mut state) = project();
    me_project::atomic_ron(&state.project_root.join(me_project::PROJECT_FILE), &me_project::ProjectManifest {
        schema_version: 1, name: "Code Workspace Replay".into(), engine_version: env!("CARGO_PKG_VERSION").into(),
        engine_build: None, template: None, startup_scene: "assets/start.scene.ron".into(), script_entry: String::new(), scenes: None,
    }, false).unwrap();
    let first = "assets/scripts/first/common_prefix_for_an_unusually_long_file_name.ts";
    let second = "assets/scripts/second/common_prefix_for_an_unusually_long_file_name.ts";
    for path in [first, second] {
        let absolute = state.project_root.join(path);
        fs::create_dir(absolute.parent().unwrap()).unwrap();
        fs::write(&absolute, "").unwrap();
        super::super::open(&mut state, &absolute);
    }
    state.refresh_assets();
    state.hovered = "CodeExplorerOpen_0".into();
    let tree = ui(&state, 920.0, 360.0);
    for (id, expected) in [
        ("CodeExplorerProject::label", "Code Workspace Replay"),
        ("CodeExplorerOpen_0::label", "common_prefix_for_an_unusually_long_file_name.ts · assets/scripts/first"),
        ("CodeExplorerOpen_1::label", "common_prefix_for_an_unusually_long_file_name.ts · assets/scripts/second"),
        ("CodeExplorerPathHint", first),
    ] {
        let (_, node) = tree.iter().find(|(_, node)| node.name == id).unwrap();
        assert!(matches!(&node.kind, WidgetKind::Label { text, .. } if text == expected));
    }
    let (_, project) = tree.iter().find(|(_, node)| node.name == super::PROJECT).unwrap();
    assert_eq!(project.accessible_label.as_deref(), Some("Code Workspace Replay"));
    click(&mut state, &tree, "CodeExplorerOpen_1");
}

#[test]
fn explorer_locates_indexed_assets_and_keeps_code_and_empty_folders() {
    let (_stage, mut state) = project();
    let asset = state.assets_root.join("Models/mesh.bin");
    fs::create_dir(asset.parent().unwrap()).unwrap();
    fs::create_dir(state.assets_root.join("Audio")).unwrap();
    fs::create_dir(state.assets_root.join("Library")).unwrap();
    fs::create_dir(state.assets_root.join(".hidden")).unwrap();
    fs::write(&asset, [1, 2, 3]).unwrap();
    fs::write(state.assets_root.join("Models/mesh.bin.META"), "sidecar").unwrap();
    let script = state.assets_root.join("scripts/keep.ts");
    fs::write(&script, "let value = 1;").unwrap();
    super::super::open(&mut state, &script);
    state.code.current().unwrap().buffer.insert("// draft");
    state.code.review = Some("preserved-review".into());
    state.refresh_assets();

    let tree = ui(&state, 920.0, 360.0);
    assert!(find_named_rect(&tree, "CodeExplorerDir_assets/Audio").is_some());
    assert!(find_named_rect(&tree, "CodeExplorerDir_assets/Library").is_none());
    assert!(find_named_rect(&tree, "CodeExplorerDir_assets/.hidden").is_none());
    click(&mut state, &tree, "CodeExplorerDir_assets/Models");
    let tree = ui(&state, 920.0, 360.0);
    let file = "CodeExplorerFile_assets/Models/mesh.bin";
    assert!(find_named_rect(&tree, "CodeExplorerFile_assets/Models/mesh.bin.META").is_none());
    click(&mut state, &tree, file);
    assert_eq!(state.selected_asset.as_deref(), Some(asset.as_path()));
    assert_eq!(state.current_dir, asset.parent().unwrap());
    assert!(state.script_ui.project_reveal.get());
    assert!(state.dock.is_tab_active("code_editor"));
    assert_eq!(state.code.docs.len(), 1);
    assert_eq!(state.code.current().unwrap().path, script);
    assert!(state.code.current().unwrap().dirty());
    assert_eq!(state.code.review.as_deref(), Some("preserved-review"));

    let tree = ui(&state, 920.0, 360.0);
    assert!(find_named_rect(&tree, &format!("{file}::active")).is_some());
    fs::remove_file(&asset).unwrap();
    click(&mut state, &tree, file);
    assert!(state.code.status.contains("Asset is no longer available"));
    assert!(find_named_rect(&ui(&state, 920.0, 360.0), file).is_none());
}

#[cfg(unix)]
#[test]
fn explorer_does_not_follow_an_asset_folder_replaced_by_a_link() {
    let (_stage, mut state) = project();
    let folder = state.assets_root.join("Models");
    let asset = folder.join("mesh.bin");
    fs::create_dir(&folder).unwrap();
    fs::write(&asset, [1]).unwrap();
    state.refresh_assets();

    let tree = ui(&state, 920.0, 360.0);
    click(&mut state, &tree, "CodeExplorerDir_assets/Models");
    let tree = ui(&state, 920.0, 360.0);
    let outside = state.project_root.join("outside");
    fs::rename(&folder, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &folder).unwrap();
    let file = "CodeExplorerFile_assets/Models/mesh.bin";
    click(&mut state, &tree, file);
    assert!(state.selected_asset.is_none());
    assert!(state.code.status.contains("Asset is no longer available"));
    assert!(find_named_rect(&ui(&state, 920.0, 360.0), file).is_none());
}

#[test]
fn explorer_initializes_audio_and_preserves_project_selection_until_discard() {
    use crate::{project_panel::rows::Cursor, state::{AssetFavorite, AssetTypeFilter, audio}};

    let (_stage, mut state) = project();
    let mut app = crate::build_editor_shell_app(true);
    let folder = state.assets_root.join("scripts");
    let wave = folder.join("tone.wav");
    let vorbis = folder.join("music.ogg");
    let texture = folder.join("preview.png");
    audio::production_tests::wav(&wave, 480);
    fs::write(&vorbis, include_bytes!("../../../../me-asset/tests/fixtures/bgm_horizon_stream.ogg")).unwrap();
    fs::write(&texture, include_bytes!("../../../../../assets/tilemap-grid/Textures/Green.png")).unwrap();
    fs::write(folder.join("script.ts"), "").unwrap();
    state.refresh_assets();

    let tree = ui(&state, 920.0, 360.0);
    click_with_app(&mut state, &mut app, &tree, "CodeExplorerDir_assets/scripts");
    let tree = ui(&state, 920.0, 360.0);
    for (id, path) in [
        ("CodeExplorerFile_assets/scripts/tone.wav", &wave),
        ("CodeExplorerFile_assets/scripts/music.ogg", &vorbis),
    ] {
        click_with_app(&mut state, &mut app, &tree, id);
        assert_eq!(state.selected_asset.as_deref(), Some(path.as_path()));
        let draft = state.audio.draft.as_ref().expect("Code Explorer should load the audio importer");
        assert_eq!(&draft.path, path);
        assert!(draft.settings.is_some());
    }

    let draft = state.audio.draft.as_mut().unwrap();
    let settings = draft.settings.as_mut().unwrap();
    settings.force_to_mono = !settings.force_to_mono;
    assert!(draft.dirty());
    click_with_app(&mut state, &mut app, &tree, "CodeExplorerFile_assets/scripts/music.ogg");
    assert!(state.audio.deferred.is_none());
    assert!(state.audio.draft.as_ref().unwrap().dirty());
    state.project_favorite = Some(AssetFavorite::AllScripts);
    state.project_search = "script".into();
    let previous_cursor = state.project_keyboard_cursor.clone();
    assert!(!state.project_items().iter().any(|item| item.path == texture));

    let tree = ui(&state, 920.0, 360.0);
    click_with_app(&mut state, &mut app, &tree, "CodeExplorerFile_assets/scripts/preview.png");
    assert!(state.audio.deferred.is_some());
    assert_eq!(state.selected_asset.as_deref(), Some(vorbis.as_path()));
    assert_eq!(state.project_keyboard_cursor, previous_cursor);
    assert_eq!(state.current_dir, folder);
    assert_eq!(state.project_favorite, Some(AssetFavorite::AllScripts));
    assert_eq!(state.project_search, "script");

    assert!(audio::importer::command("AudioImportDirtyStayBtn", &mut state, &mut app, None));
    assert!(state.audio.draft.as_ref().unwrap().dirty());
    assert_eq!(state.selected_asset.as_deref(), Some(vorbis.as_path()));
    assert_eq!(state.project_favorite, Some(AssetFavorite::AllScripts));

    click_with_app(&mut state, &mut app, &tree, "CodeExplorerFile_assets/scripts/preview.png");
    assert!(audio::importer::command("AudioImportDirtyDiscardBtn", &mut state, &mut app, None));
    assert!(state.audio.deferred.is_none());
    assert!(state.audio.draft.is_none());
    assert_eq!(state.selected_asset.as_deref(), Some(texture.as_path()));
    assert!(matches!(&state.project_keyboard_cursor, Some(Cursor::Asset(path)) if path == &texture));
    assert!(state.project_favorite.is_none());
    assert_eq!(state.project_type_filter, AssetTypeFilter::All);
    assert!(state.project_search.is_empty());
    assert!(state.project_items().iter().any(|item| item.path == texture));
    assert!(state.script_ui.project_reveal.get());
    assert!(state.dock.is_tab_active("code_editor"));
}

#[test]
fn explorer_filter_matches_nested_files_without_losing_expansion_state() {
    use crate::{keyboard::EditorKeyInput, state::FocusedInput};
    use winit::keyboard::{KeyCode, ModifiersState};

    let (_stage, mut state) = project();
    let nested = state.assets_root.join("scripts/player/HeroMotor.ts");
    let other = state.assets_root.join("scripts/enemy/Drone.js");
    fs::create_dir_all(nested.parent().unwrap()).unwrap();
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&nested, "export class HeroMotor {}").unwrap();
    fs::write(&other, "export class Drone {}").unwrap();
    state.refresh_assets();

    let tree = ui(&state, 920.0, 360.0);
    assert!(!state.code.explorer.catalog.borrow().expanded(Path::new("assets/scripts")));
    click(&mut state, &tree, super::FILTER);
    assert_eq!(state.focused_input, FocusedInput::CodeEditor);
    assert_eq!(state.code.anchor(), super::FILTER);
    super::super::insert(&mut state, "heromotor");
    let tree = ui(&state, 920.0, 360.0);
    let hero = "CodeExplorerFile_assets/scripts/player/HeroMotor.ts";
    let drone = "CodeExplorerFile_assets/scripts/enemy/Drone.js";
    assert!(find_named_rect(&tree, hero).is_some());
    assert!(find_named_rect(&tree, drone).is_none());
    assert!(find_named_rect(&tree, super::FILTER_CLEAR).is_some());

    // A miss shows an explicit empty-filter message.
    super::super::insert(&mut state, "_missing");
    let tree = ui(&state, 920.0, 360.0);
    let (_, empty) = tree.iter().find(|(_, node)| node.name == "CodeExplorerEmpty::label").unwrap();
    assert!(matches!(&empty.kind, WidgetKind::Label { text, .. } if text == "No matching files"));

    // Clear restores the original collapsed folders without mutating them.
    click(&mut state, &tree, super::FILTER_CLEAR);
    assert!(state.code.explorer.filter.is_empty());
    let tree = ui(&state, 920.0, 360.0);
    assert!(find_named_rect(&tree, hero).is_none());
    assert!(!state.code.explorer.catalog.borrow().expanded(Path::new("assets/scripts")));

    // Filter also works inside the narrow 360px overlay and Escape clears before closing.
    let tree = ui(&state, 360.0, 360.0);
    click(&mut state, &tree, super::TOGGLE);
    let tree = ui(&state, 360.0, 360.0);
    let filter_rect = find_named_rect(&tree, super::FILTER).unwrap();
    let pane_rect = find_named_rect(&tree, "CodeExplorer").unwrap();
    assert!(filter_rect.x + filter_rect.width <= pane_rect.x + pane_rect.width);
    click(&mut state, &tree, super::FILTER);
    super::super::insert(&mut state, "HERO");
    let tree = ui(&state, 360.0, 360.0);
    assert!(find_named_rect(&tree, hero).is_some());
    super::super::key(&mut state, EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, ModifiersState::empty());
    assert!(state.code.explorer.filter.is_empty() && state.code.explorer.is_open());
    super::super::key(&mut state, EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, ModifiersState::empty());
    assert!(!state.code.explorer.is_open());
    let tree = ui(&state, 360.0, 360.0);
    click(&mut state, &tree, super::TOGGLE);
    let tree = ui(&state, 360.0, 360.0);
    click(&mut state, &tree, super::FILTER);
    super::super::insert(&mut state, "hero");
    let tree = ui(&state, 360.0, 360.0);
    click(&mut state, &tree, hero);
    assert_eq!(state.code.current().unwrap().name, "HeroMotor.ts");
    assert_eq!(state.code.explorer.filter, "hero");
}

#[test]
fn tab_close_buttons_preserve_active_draft_and_guard_unsaved_tabs() {
    let (_stage, mut state) = project();
    let a = state.assets_root.join("scripts/a.ts");
    let b = state.assets_root.join("scripts/b.ts");
    let c = state.assets_root.join("scripts/c.ts");
    for (path, body) in [(&a, "a"), (&b, "b"), (&c, "c")] {
        fs::write(path, body).unwrap();
        super::super::open(&mut state, path);
    }
    // Edit tab 0 (a.ts), leave tab 1 (b.ts) and tab 2 (c.ts) clean, active = 2.
    state.code.activate(0);
    state.code.current().unwrap().buffer.insert("// dirty");
    state.code.activate(2);

    // At 360px narrow width all 3 tabs fit with close buttons inside CodeTabs.
    let narrow = ui(&state, 360.0, 300.0);
    let bar = find_named_rect(&narrow, "CodeTabs").unwrap();
    for i in 0..3 {
        let close = find_named_rect(&narrow, &format!("CodeTabClose_{i}")).unwrap();
        assert!(close.x + close.width <= bar.x + bar.width + 0.5);
    }
    // Closing inactive clean tab 1 preserves active c.ts.
    click(&mut state, &narrow, "CodeTabClose_1");
    assert_eq!(state.code.docs.len(), 2);
    assert_eq!(state.code.current().unwrap().path, c);

    // Closing inactive dirty tab 0 activates it and opens unsaved confirmation.
    let tree = ui(&state, 920.0, 300.0);
    click(&mut state, &tree, "CodeTabClose_0");
    assert!(state.code.close && state.code.active == 0);
    assert_eq!(state.code.current().unwrap().path, a);
    let tree = ui(&state, 920.0, 300.0);
    click(&mut state, &tree, "CodeCancel");
    assert!(!state.code.close && state.code.docs.len() == 2);
    let tree = ui(&state, 920.0, 300.0);
    click(&mut state, &tree, "CodeTabClose_0");
    let tree = ui(&state, 920.0, 300.0);
    click(&mut state, &tree, "CodeDiscard");
    assert_eq!(state.code.docs.len(), 1);
    assert_eq!(state.code.current().unwrap().path, c);
}
