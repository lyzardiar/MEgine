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
