use super::*;
use crate::{controls::EditorInputController, keyboard::EditorKeyInput};
use me_ui::{UiTree, WidgetKind};
#[cfg(any(unix, windows))]
use crate::{controls::hover_name, workspace::{find_rect, layout_published_workspace}};
#[cfg(any(unix, windows))]
use me_ui::{DockNode, DockTab};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

#[test]
fn project_bookmarks_restore_scope_after_restart_and_follow_an_editor_move() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let assets = root.join("assets");
    let from = assets.join("Scenes");
    let folder = from.join("中文目录");
    fs::create_dir_all(&folder).unwrap();
    let mut state = EditorState::for_project(root.clone(), assets.clone());
    let mut app = crate::build_editor_shell_app(true);
    state.open_folder(folder.clone());
    assert!(command(ADD, &mut state, &mut app));
    state.project_search = "测试".into();
    state.project_type_filter = AssetTypeFilter::Scenes;
    assert!(command(SAVE_SEARCH, &mut state, &mut app));
    assert_eq!(state.project_bookmarks.entries.len(), 2);

    let mut state = EditorState::for_project(root.clone(), assets.clone());
    assert!(command("Fav_User_1", &mut state, &mut app));
    assert_eq!(state.current_dir, folder);
    assert_eq!(state.project_search, "测试");
    assert_eq!(state.project_type_filter, AssetTypeFilter::Scenes);
    let to = assets.join("Renamed");
    fs::rename(&from, &to).unwrap();
    remap_folder(&mut state, &from, &to);
    let mut state = EditorState::for_project(root.clone(), assets.clone());
    state.project_favorite = Some(AssetFavorite::AllTextures);
    state.project_search = "old search".into();
    state.project_type_filter = AssetTypeFilter::Scenes;
    assert!(command("Fav_User_0", &mut state, &mut app));
    assert_eq!(state.project_favorite, None);
    assert_eq!(state.current_dir, to.join("中文目录"));
    assert!(state.project_search.is_empty());
    assert_eq!(state.project_type_filter, AssetTypeFilter::All);

    fs::rename(&to, assets.join("MovedExternally")).unwrap();
    fs::create_dir_all(to.join("中文目录")).unwrap();
    state.open_folder(assets.clone());
    assert!(command("Fav_User_0", &mut state, &mut app));
    assert_eq!(state.current_dir, assets);
    assert!(command("ProjectFavoriteRemove_0", &mut state, &mut app));
    let state = EditorState::for_project(root, assets);
    assert_eq!(state.project_bookmarks.entries.len(), 1);
    assert_eq!(state.project_bookmarks.entries[0].id, 1);
}

#[test]
fn project_bookmark_menu_accepts_mouse_and_keyboard_and_long_crumb_leaf_stays_visible() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let leaf = root.join("一二三四五六七八九十".repeat(8)).join("叶子目录");
    fs::create_dir_all(&leaf).unwrap();
    let mut state = EditorState::for_project(root.clone(), root);
    let mut app = crate::build_editor_shell_app(true);
    state.focus_panel = FocusPanel::Project;
    state.project_two_column = false;
    state.open_folder(leaf);
    let mut input = EditorInputController::default();
    for width in [185.0, 480.0] {
        let mut tree = UiTree::new();
        let panel = crate::project_panel::build_project_body(&mut tree, &state, width, 240.0);
        tree.set_root(panel);
        tree.compute_layout(width, 240.0);
        let row = crate::workspace::find_rect(&tree, "Crumb_2").unwrap();
        assert!(row.width >= 44.0 && row.x + row.width <= width);
        assert!(tree.iter().any(|(_, node)| node.name == "Crumb_2" && matches!(&node.kind, WidgetKind::Button { label, .. } if label == "叶子目录")));
        let rect = crate::workspace::find_rect(&tree, BUTTON).unwrap();
        input.cursor_px = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
        assert_eq!(state.open_menu, OpenMenu::ProjectFavorites);
        state.close_menus();
    }
    input.modifiers = ModifiersState::CONTROL | ModifiersState::ALT;
    input.route_key(EditorKeyInput { code: Some(KeyCode::KeyB), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert_eq!(state.open_menu, OpenMenu::ProjectFavorites);
}

#[cfg(any(unix, windows))]
fn press(
    input: &mut EditorInputController,
    state: &mut EditorState,
    app: &mut App,
    tree: &UiTree,
    name: &str,
    button: MouseButton,
) {
    let rect = find_rect(tree, name).unwrap_or_else(|| panic!("missing {name} in {:?}", state.open_menu));
    let x = rect.x + rect.width * 0.5;
    let y = rect.y + rect.height * 0.5;
    assert_eq!(hover_name(tree, x, y), name);
    input.handle_cursor_moved(x, y, Some(tree), state, app);
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(button, edge, tree, state, app, None);
    }
}

#[cfg(any(unix, windows))]
fn open_context(
    input: &mut EditorInputController,
    state: &mut EditorState,
    app: &mut App,
    path: &Path,
) -> UiTree {
    state.close_menus();
    let index = state.project_items().iter().position(|entry| entry.path == path).unwrap();
    let tree = layout_published_workspace(app, state, 1440.0, 900.0);
    press(input, state, app, &tree, &format!("ProjItem_{index}"), MouseButton::Right);
    assert_eq!(state.open_menu, OpenMenu::ProjectContext);
    assert_eq!(state.selected_asset.as_deref(), Some(path));
    layout_published_workspace(app, state, 1440.0, 900.0)
}

#[cfg(any(unix, windows))]
#[test]
fn project_labels_context_apply_search_restart_move_and_clear() {
    use me_asset::{AssetMeta, ImporterKind};
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let file = assets.join("Panel.prefab.ron");
    fs::write(&file, "()").unwrap();
    AssetMeta::for_path("assets/Panel.prefab.ron", ImporterKind::Prefab).write(&file).unwrap();
    let sidecar = AssetMeta::sidecar_path(&file);
    let original = fs::read(&sidecar).unwrap();
    let mut state = EditorState::for_project(root.clone(), assets.clone());
    state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new("project", "Project", true)], active: 0 };
    state.project_zoom = crate::project_panel::ZOOM_MIN;
    let mut app = crate::build_editor_shell_app(true);
    let mut input = EditorInputController::default();
    let tree = layout_published_workspace(&mut app, &mut state, 1440.0, 900.0);
    press(&mut input, &mut state, &mut app, &tree, BUTTON, MouseButton::Left);
    let tree = layout_published_workspace(&mut app, &mut state, 1440.0, 900.0);
    assert!(find_rect(&tree, REIMPORT_ALL).is_some());
    let menu = open_context(&mut input, &mut state, &mut app, &file);
    press(&mut input, &mut state, &mut app, &menu, EDIT_LABELS, MouseButton::Left);
    assert!(crate::asset_db::labels::editing(&state), "{}", state.status_message);
    assert!(crate::name_edit::insert(&mut state, "UI, Ui，角色"));
    let tree = layout_published_workspace(&mut app, &mut state, 1440.0, 900.0);
    assert!(find_rect(&tree, crate::name_edit::PROJECT).is_some());
    press(&mut input, &mut state, &mut app, &tree, "ProjApplyLabels", MouseButton::Left);
    assert!(!crate::asset_db::labels::editing(&state));
    assert_eq!(fs::read(&sidecar).unwrap(), original);
    state.project_search = "t:prefab l:ui l:角色".into();
    assert_eq!(state.project_matches().unwrap().len(), 1, "{}", state.status_message);
    let moved = assets.join("Renamed.prefab.ron");
    fs::rename(&file, &moved).unwrap();
    fs::rename(&sidecar, AssetMeta::sidecar_path(&moved)).unwrap();
    let mut state = EditorState::for_project(root.clone(), assets.clone());
    state.project_search = "t:prefab l:ui".into();
    assert_eq!(state.project_item(0).unwrap().path, moved);
    state.selected_asset = Some(moved.clone());
    assert!(command(EDIT_LABELS, &mut state, &mut app));
    assert_eq!(state.asset_rename_draft, "ui 角色");
    assert!(crate::name_edit::insert(&mut state, "cancelled"));
    input.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert!(command(EDIT_LABELS, &mut state, &mut app));
    assert_eq!(state.asset_rename_draft, "ui 角色");
    assert!(crate::name_edit::insert(&mut state, " "));
    input.route_key(EditorKeyInput { code: Some(KeyCode::Enter), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert!(state.project_matches().unwrap().is_empty(), "{}", state.status_message);
    let mut state = EditorState::for_project(root, assets);
    state.project_search = "l:ui".into();
    assert!(state.project_matches().unwrap().is_empty());
    assert_eq!(fs::read(AssetMeta::sidecar_path(&moved)).unwrap(), original);
}

#[test]
fn project_labels_reject_replaced_metadata_and_preserve_invalid_settings() {
    use me_asset::{AssetMeta, ImporterKind};
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let path = assets.join("Hud.ts");
    fs::write(&path, "").unwrap();
    AssetMeta::for_path("assets/Hud.ts", ImporterKind::Script).write(&path).unwrap();
    let mut state = EditorState::for_project(root.clone(), assets);
    let mut app = crate::build_editor_shell_app(true);
    state.selected_asset = Some(path.clone());
    assert!(command(EDIT_LABELS, &mut state, &mut app));
    assert!(crate::name_edit::insert(&mut state, "ui"));
    AssetMeta::for_path("assets/Other.ts", ImporterKind::Script).write(&path).unwrap();
    crate::keyboard::finish_text_focus(&mut state, &mut app);
    assert!(state.status_message.contains("metadata changed"), "{}", state.status_message);
    let labels = root.join("ProjectSettings/AssetLabels.ron");
    assert!(!labels.exists());
    fs::create_dir_all(labels.parent().unwrap()).unwrap();
    fs::write(&labels, "broken").unwrap();
    assert!(command(EDIT_LABELS, &mut state, &mut app));
    assert!(!crate::asset_db::labels::editing(&state));
    assert_eq!(fs::read_to_string(labels).unwrap(), "broken");
}

#[cfg(any(unix, windows))]
#[test]
fn project_context_favorites_the_selected_directory_and_rejects_stale_targets() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path().canonicalize().unwrap();
    let assets = root.join("assets");
    let folder = assets.join("收藏目录");
    let other = assets.join("Other");
    let file = assets.join("Note.txt");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir(&other).unwrap();
    fs::write(&file, "A file is not a folder").unwrap();
    let settings = root.join("Library").join(FILE);
    let mut state = EditorState::for_project(root.clone(), assets.clone());
    state.dock.main = DockNode::Tabs {
        tabs: vec![DockTab::new("project", "Project", true)],
        active: 0,
    };
    state.open_folder(assets.clone());
    state.project_zoom = crate::project_panel::ZOOM_MIN;
    let mut app = crate::build_editor_shell_app(true);
    let mut input = EditorInputController::default();

    let file_menu = open_context(&mut input, &mut state, &mut app, &file);
    assert!(find_rect(&file_menu, ADD_SELECTED).is_none());

    let older_menu = open_context(&mut input, &mut state, &mut app, &folder);
    let latest_menu = open_context(&mut input, &mut state, &mut app, &other);
    press(&mut input, &mut state, &mut app, &older_menu, ADD_SELECTED, MouseButton::Left);
    assert!(state.status_message.contains("selection changed"));
    assert!(state.project_bookmarks.entries.is_empty() && !settings.exists());
    assert_eq!(state.selected_asset.as_deref(), Some(other.as_path()));
    press(&mut input, &mut state, &mut app, &latest_menu, ADD_SELECTED, MouseButton::Left);
    let saved = fs::read(&settings).unwrap();
    assert_eq!(state.project_bookmarks.entries.len(), 1);
    assert_eq!(state.project_bookmarks.entries[0].folder.resolve(&assets), Some(other.clone()));
    assert_eq!(state.current_dir, assets);
    let duplicate_menu = open_context(&mut input, &mut state, &mut app, &other);
    press(&mut input, &mut state, &mut app, &duplicate_menu, ADD_SELECTED, MouseButton::Left);
    assert!(state.status_message.contains("already"));
    assert_eq!(fs::read(&settings).unwrap(), saved);

    let folder_menu = open_context(&mut input, &mut state, &mut app, &folder);
    fs::rename(&folder, root.join("Moved")).unwrap();
    fs::create_dir(&folder).unwrap();
    press(&mut input, &mut state, &mut app, &folder_menu, ADD_SELECTED, MouseButton::Left);
    assert!(state.status_message.contains("unavailable or changed"));
    assert_eq!(fs::read(&settings).unwrap(), saved);
    assert_eq!(state.project_bookmarks.entries.len(), 1);

    let folder_menu = open_context(&mut input, &mut state, &mut app, &folder);
    fs::remove_dir(&folder).unwrap();
    fs::write(&folder, "Replacement file").unwrap();
    press(&mut input, &mut state, &mut app, &folder_menu, ADD_SELECTED, MouseButton::Left);
    assert_eq!(fs::read(&settings).unwrap(), saved);
    assert_eq!(state.project_bookmarks.entries.len(), 1);

    let mut reopened = EditorState::for_project(root, assets);
    reopened.dock.main = state.dock.main;
    let tree = layout_published_workspace(&mut app, &reopened, 1440.0, 900.0);
    press(&mut input, &mut reopened, &mut app, &tree, BUTTON, MouseButton::Left);
    assert_eq!(reopened.open_menu, OpenMenu::ProjectFavorites);
    let tree = layout_published_workspace(&mut app, &reopened, 1440.0, 900.0);
    press(&mut input, &mut reopened, &mut app, &tree, "Fav_User_0", MouseButton::Left);
    assert_eq!(reopened.current_dir, other);
}
