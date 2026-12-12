use super::*;
use crate::{controls::EditorInputController, keyboard::EditorKeyInput};
use me_ui::{UiTree, WidgetKind};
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
