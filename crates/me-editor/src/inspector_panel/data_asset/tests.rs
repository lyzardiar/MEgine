use super::*;
use crate::state::FocusPanel;
use me_app::App;
use me_ui::{UiTree, WidgetKind};
use std::fs;
use winit::event::{ElementState, Ime, MouseButton};

const CONTENT: &[u8] = br#"{"version":1,"schema":"Stats","fields":{"active":"bool"},"values":{"active":true}}"#;

fn stage() -> me_project::StagingDir {
    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/me-editor/data-asset");
    fs::create_dir_all(&output).unwrap();
    me_project::StagingDir::new(&output.canonicalize().unwrap()).unwrap()
}

fn create(root: &Path, name: &str) -> PathBuf {
    let relative = format!("assets/Data/{name}.data.json");
    let path = root.join(&relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, CONTENT).unwrap();
    AssetMeta::load_or_create(&path, &relative, ImporterKind::Raw).unwrap();
    path
}

fn project(root: &Path, selected: &Path) -> EditorState {
    let mut state = EditorState::for_project(root.into(), root.join("assets"));
    state.focus_panel = FocusPanel::Project;
    state.selected_asset = Some(selected.into());
    state
}

fn layout(state: &EditorState, path: &Path, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build(&mut tree, state, path, width, 720.0);
    tree.set_root(root);
    tree.compute_layout(width, 720.0);
    tree
}

fn press(state: &mut EditorState, app: &mut App, tree: &UiTree, id: &str, width: f32) {
    let rect = crate::controls_ctx::find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    assert!(rect.width >= 20.0 && rect.x >= 0.0 && rect.x + rect.width <= width, "{id}: {rect:?}");
    let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(crate::controls_ctx::hover_name(tree, point[0], point[1]), id);
    assert!(pointer(tree, point, MouseButton::Left, ElementState::Pressed, state, app));
}

#[test]
fn typed_data_inspector_edits_each_scalar_and_saves_with_metadata_intact() {
    let stage = stage();
    let path = create(stage.path(), "Stats");
    let meta = AssetMeta::sidecar_path(&path);
    let original_meta = fs::read(&meta).unwrap();
    let mut state = project(stage.path(), &path);
    let mut app = crate::build_editor_shell_app(true);

    for width in [200.0, 368.0] {
        let tree = layout(&state, &path, width);
        press(&mut state, &mut app, &tree, "DataAssetSchema", width);
        assert!(text(&mut state, "NewStats"));
    }
    assert!(command("DataAssetFieldBool_0", &mut state, &mut app));
    for (index, kind, text_value) in [(1, "i32", "-42"), (2, "f32", "2.5"), (3, "string", "短弓")] {
        assert!(command("DataAssetAdd", &mut state, &mut app));
        assert!(command(&format!("DataAssetFieldKind_{index}"), &mut state, &mut app));
        let tree = layout(&state, &path, 200.0);
        press(&mut state, &mut app, &tree, &format!("DataAssetFieldType_{index}_{kind}"), 200.0);
        assert!(command(&format!("DataAssetFieldValue_{index}"), &mut state, &mut app));
        assert!(text(&mut state, text_value));
    }
    assert!(command("DataAssetFieldName_3", &mut state, &mut app));
    assert!(text(&mut state, "title"));
    assert!(command("DataAssetAdd", &mut state, &mut app));
    assert!(command("DataAssetFieldRemove_4", &mut state, &mut app));
    assert_eq!(fs::read(&path).unwrap(), CONTENT);

    state.is_playing = true;
    let tree = layout(&state, &path, 200.0);
    assert!(crate::controls_ctx::find_named_rect(&tree, "DataAssetReadOnly").is_some());
    assert!(crate::controls_ctx::find_named_rect(&tree, "DataAssetSave").is_none());
    assert!(command("DataAssetSave", &mut state, &mut app));
    assert_eq!(fs::read(&path).unwrap(), CONTENT);
    state.is_playing = false;
    let tree = layout(&state, &path, 200.0);
    press(&mut state, &mut app, &tree, "DataAssetSave", 200.0);
    let asset = DataAsset::parse(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(asset.schema, "NewStats");
    assert_eq!(asset.values, BTreeMap::from([
        ("active".into(), Value::Bool(false)), ("field1".into(), Value::from(-42)),
        ("field2".into(), Value::from(2.5)), ("title".into(), Value::from("短弓")),
    ]));
    assert_eq!(fs::read(&meta).unwrap(), original_meta);
    assert!(!state.script_ui.data_asset.drafts.contains_key(&path));
}

#[test]
fn typed_data_inspector_keeps_its_draft_and_refuses_replaced_source_or_metadata() {
    let stage = stage();
    let path = create(stage.path(), "First");
    let other = create(stage.path(), "Second");
    let meta = AssetMeta::sidecar_path(&path);
    let mut state = project(stage.path(), &path);
    let mut app = crate::build_editor_shell_app(true);

    assert!(command("DataAssetFieldBool_0", &mut state, &mut app));
    let tree = layout(&state, &path, 200.0);
    state.selected_asset = Some(other.clone());
    assert!(crate::asset_db::trash::dirty_under(&state, &path));
    assert!(crate::asset_db::trash::dirty_under(&state, path.parent().unwrap()));
    assert!(!crate::asset_db::trash::dirty_under(&state, &other));
    press(&mut state, &mut app, &tree, "DataAssetSave", 200.0);
    assert_eq!(fs::read(&other).unwrap(), CONTENT);
    assert!(state.script_ui.data_asset.drafts.contains_key(&path));
    state.selected_asset = Some(path.clone());

    let mut external = CONTENT.to_vec();
    external.push(b'\n');
    fs::write(&path, &external).unwrap();
    assert!(command("DataAssetSave", &mut state, &mut app));
    assert!(state.status_message.contains("changed externally"));
    assert_eq!(fs::read(&path).unwrap(), external);
    assert!(state.script_ui.data_asset.drafts.contains_key(&path));

    assert!(command("DataAssetReload", &mut state, &mut app));
    assert!(state.script_ui.data_asset.drafts.contains_key(&path));
    assert!(command("DataAssetReload", &mut state, &mut app));
    assert!(!state.script_ui.data_asset.drafts.contains_key(&path));
    assert!(!crate::asset_db::trash::dirty_under(&state, &path));

    assert!(command("DataAssetFieldBool_0", &mut state, &mut app));
    let mut external_meta = fs::read(&meta).unwrap();
    external_meta.push(b'\n');
    fs::write(&meta, &external_meta).unwrap();
    assert!(command("DataAssetSave", &mut state, &mut app));
    assert!(state.status_message.contains("changed externally"));
    assert_eq!(fs::read(&path).unwrap(), external);
    assert_eq!(fs::read(&meta).unwrap(), external_meta);
    assert!(state.script_ui.data_asset.drafts.contains_key(&path));
}

#[test]
fn typed_data_inspector_ime_tracks_the_field_and_discards_uncommitted_text_on_blur() {
    let stage = stage();
    let first = create(stage.path(), "First");
    let second = create(stage.path(), "Second");
    let mut state = project(stage.path(), &first);
    let mut app = crate::build_editor_shell_app(true);
    state.game_window_focus(&mut app, true);
    for path in [&first, &second] {
        state.selected_asset = Some(path.clone());
        assert!(command("DataAssetAdd", &mut state, &mut app));
        assert!(command("DataAssetFieldKind_1", &mut state, &mut app));
        assert!(command("DataAssetFieldType_1_string", &mut state, &mut app));
    }
    state.selected_asset = Some(first.clone());
    assert!(command("DataAssetFieldValue_1", &mut state, &mut app));
    let owner = ime_owner(&state).unwrap();
    state.sync_replay_ime(&mut app);
    state.route_native_ime(&mut app, Ime::Preedit("候选".into(), Some((3, 3))));
    let tree = layout(&state, &first, 200.0);
    assert!(crate::game_input::editor_anchor(&tree, &state).is_some());
    assert!(tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::TextInput { value, .. } if value == "候选")));
    assert!(state.script_ui.data_asset.drafts[&first].form.fields[1].value.is_empty());
    state.route_native_ime(&mut app, Ime::Commit("短弓".into()));
    assert_eq!(state.script_ui.data_asset.drafts[&first].form.fields[1].value, "短弓");

    assert!(command("DataAssetFieldName_1", &mut state, &mut app));
    assert_ne!(ime_owner(&state), Some(owner));
    state.route_native_ime(&mut app, Ime::Commit("迟到".into()));
    assert_eq!(state.script_ui.data_asset.drafts[&first].form.fields[1].name, "field1");
    state.selected_asset = Some(second.clone());
    assert!(command("DataAssetFieldValue_1", &mut state, &mut app));
    assert_eq!(crate::game_input::editor_anchor(&tree, &state), None);
    state.route_native_ime(&mut app, Ime::Commit("迟到".into()));
    assert!(state.script_ui.data_asset.drafts[&second].form.fields[1].value.is_empty());
    state.sync_replay_ime(&mut app);
    state.route_native_ime(&mut app, Ime::Preedit("忽略".into(), None));
    state.game_window_focus(&mut app, false);
    state.route_native_ime(&mut app, Ime::Commit("忽略".into()));
    assert_eq!(ime_owner(&state), None);
    assert!(state.script_ui.data_asset.drafts[&second].form.fields[1].value.is_empty());
    assert_eq!(fs::read(&first).unwrap(), CONTENT);
    assert_eq!(fs::read(&second).unwrap(), CONTENT);
}
