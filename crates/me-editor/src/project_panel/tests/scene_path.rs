use super::*;
use crate::{
    controls::EditorInputController, keyboard::EditorKeyInput, project_panel::rows::Cursor,
    state::ActiveModal, viewport_tabs::build_vp_breadcrumb,
};
use me_app::App;
use winit::{
    event::{ElementState, MouseButton},
    keyboard::KeyCode,
};

fn breadcrumb(state: &EditorState, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let bar = build_vp_breadcrumb(&mut tree, state, width);
    tree.set_root(bar);
    tree.compute_layout(width, 24.0);
    tree
}

fn segment(tree: &UiTree, up: usize) -> String {
    tree.iter()
        .find(|(_, node)| {
            node.name.starts_with("ScenePath_") && node.name.ends_with(&format!("_{up}"))
        })
        .expect("visible scene path segment")
        .1
        .name
        .clone()
}

fn press(tree: &UiTree, state: &mut EditorState, app: &mut App, up: usize) {
    let id = segment(tree, up);
    let rect = find_rect(tree, &id).unwrap();
    let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, x, y), id);
    let mut input = EditorInputController::default();
    input.cursor_px = [x, y];
    for event in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, event, tree, state, app, None);
    }
}

fn key(state: &mut EditorState, app: &mut App, code: KeyCode) {
    EditorInputController::default().route_key(
        EditorKeyInput {
            code: Some(code),
            pressed: true,
            repeat: false,
            text: None,
        },
        state,
        app,
        None,
    );
}

#[test]
fn scene_path_mouse_reveals_dirty_file_and_parent_without_stale_shortcut_targets() {
    let stage = stage();
    let root = stage.path().join("assets");
    let parent = root.join("World");
    let folder = parent.join("Outdoor");
    fs::create_dir_all(&folder).unwrap();
    for i in 0..42 {
        fs::write(folder.join(format!("A{i:02}.mscene.ron")), b"placeholder").unwrap();
    }
    let scene = folder.join("Z.mscene.ron");
    fs::write(&scene, b"not a scene: must not reload").unwrap();
    let mut state = EditorState::for_project(stage.path().to_owned(), root.clone());
    let mut app = crate::build_editor_app(true);
    state.scene_is_2d = false;
    state.active_scene_path = Some(scene.clone());
    state.scene_dirty = true;
    state.project_two_column = true;
    state.project_zoom = ZOOM_MIN;
    state.project_search = "no match".into();
    state.project_type_filter = AssetTypeFilter::Textures;
    state.project_favorite = Some(AssetFavorite::AllTextures);
    state.project_sprite_slice = 8;
    state.project_keyboard_cursor = Some(Cursor::Asset(parent.clone()));
    state.script_ui.project_scroll.set(Some(123.0));
    state.project_scroll = 90.0;
    let bar = breadcrumb(&state, 760.0);
    press(&bar, &mut state, &mut app, 0);
    assert_eq!(state.focus_panel, FocusPanel::Project);
    assert_eq!(state.current_dir, folder);
    assert!(state.project_search.is_empty() && state.project_favorite.is_none());
    assert_eq!(state.project_type_filter, AssetTypeFilter::All);
    assert_eq!(state.project_sprite_slice, 0);
    assert_eq!(state.selected_asset.as_ref(), Some(&scene));
    assert_eq!(
        state.project_keyboard_cursor,
        Some(Cursor::Asset(scene.clone()))
    );
    assert_eq!(selection::count(&state), 1);
    assert!(!selection::has_foreign_target(&state));
    let grid = panel(&state, 202.0);
    let file = state
        .disk_entries
        .iter()
        .position(|e| e.path == scene)
        .unwrap();
    assert!(file > 20);
    assert!(find_rect(&grid, &format!("ProjItem_{file}")).is_some());
    assert!(state.script_ui.project_scroll.get().unwrap() > 0.0);
    key(&mut state, &mut app, KeyCode::Delete);
    assert_eq!(state.active_modal, ActiveModal::None);
    key(&mut state, &mut app, KeyCode::ArrowUp);
    assert_eq!(
        state.project_keyboard_cursor,
        Some(Cursor::Asset(state.disk_entries[file - 1].path.clone()))
    );
    let adjacent = state.disk_entries[file - 1].path.clone();
    assert!(!selection::has_foreign_target(&state));
    assert_eq!(state.selected_asset.as_ref(), Some(&adjacent));
    assert_eq!(state.active_scene_path.as_ref(), Some(&scene));
    key(&mut state, &mut app, KeyCode::Delete);
    assert_eq!(state.active_modal, ActiveModal::AssetDelete);
    let mut dialog = UiTree::new();
    let parent = dialog.spawn("Test", me_ui::WidgetKind::Panel, Default::default());
    crate::asset_db::trash::build(&mut dialog, parent, &state, 700.0);
    assert!(dialog.iter().any(|(_, n)| n.name == "AssetDeletePath"
        && matches!(&n.kind, me_ui::WidgetKind::Label { text, .. } if *text == state.asset_rel(&adjacent))));
    key(&mut state, &mut app, KeyCode::Escape);
    assert_eq!(state.active_modal, ActiveModal::None);
    assert_eq!(fs::read(adjacent).unwrap(), b"placeholder");
    press(&bar, &mut state, &mut app, 2);
    assert_eq!(state.current_dir, parent);
    assert!(state.selected_asset.is_none() && state.project_keyboard_cursor.is_none());
    assert_eq!(selection::count(&state), 0);
    assert!(state.script_ui.project_scroll.get().is_none());
    assert_eq!(state.project_scroll, 0.0);
    let folders = panel(&state, 150.0);
    let index = state
        .asset_index
        .iter()
        .position(|e| e.path == parent)
        .unwrap();
    assert!(find_rect(&folders, &format!("ProjDir_{index}")).is_some());
    key(&mut state, &mut app, KeyCode::Delete);
    assert_eq!(state.active_modal, ActiveModal::None);
    press(&bar, &mut state, &mut app, 3);
    assert_eq!(state.current_dir, root);
    assert!(state.scene_dirty);
    assert_eq!(state.active_scene_path.as_ref(), Some(&scene));
    assert_eq!(fs::read(&scene).unwrap(), b"not a scene: must not reload");
}

#[test]
fn scene_path_narrow_dirty_label_and_2d_tools_do_not_steal_hits() {
    let stage = stage();
    let root = stage.path().join("assets");
    let scene = root
        .join("Long folder")
        .join("A-very-long-active-scene-file-name.mscene.ron");
    fs::create_dir_all(scene.parent().unwrap()).unwrap();
    fs::write(&scene, b"placeholder").unwrap();
    let mut state = EditorState::for_project(stage.path().to_owned(), root.clone());
    state.active_scene_path = Some(scene.clone());
    state.scene_dirty = true;
    state.scene_is_2d = false;
    let bar = breadcrumb(&state, 135.0);
    let id = segment(&bar, 0);
    let rect = find_rect(&bar, &id).unwrap();
    assert!(rect.x + rect.width <= 135.0);
    assert!(
        bar.iter().any(
            |(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text.ends_with("…*"))
        )
    );
    let mut app = crate::build_editor_app(true);
    press(&bar, &mut state, &mut app, 0);
    assert_eq!(state.selected_asset, Some(scene));
    state.scene_is_2d = true;
    for width in [240.0, 560.0] {
        let bar = breadcrumb(&state, width);
        let path = find_rect(&bar, "SceneBreadcrumbPath").unwrap();
        for control in [
            "SceneLocalePreviewBtn",
            "Btn_SceneToggleMaskClip",
            crate::viewport_tabs::canvas_image_mask_gizmos::TOGGLE,
        ] {
            let rect = find_rect(&bar, control).unwrap();
            assert!(rect.x >= path.x + path.width - 0.01);
            assert_eq!(
                hover_name(&bar, rect.x + rect.width * 0.5, rect.y + rect.height * 0.5),
                control
            );
        }
    }
    for path in [
        None,
        Some(stage.path().join("external.mscene")),
        Some(root.join("../outside.mscene")),
    ] {
        state.active_scene_path = path;
        let bar = breadcrumb(&state, 760.0);
        assert!(
            !bar.iter()
                .any(|(_, node)| node.name.starts_with("ScenePath_"))
        );
        assert!(bar.iter().any(
            |(_, n)| matches!(&n.kind, WidgetKind::Label { text, .. } if text.ends_with('*'))
        ));
    }
}

#[test]
fn scene_path_old_tree_and_deferred_draft_cannot_redirect_to_another_scene() {
    let stage = stage();
    let root = stage.path().join("assets");
    let first = root.join("Levels/A.mscene.ron");
    let second = root.join("Levels/B.mscene.ron");
    fs::create_dir_all(first.parent().unwrap()).unwrap();
    fs::write(&first, b"A").unwrap();
    fs::write(&second, b"B").unwrap();
    let sprite = root.join("sprite.png");
    RgbaImage::new(8, 8).save(&sprite).unwrap();
    let mut state = EditorState::for_project(stage.path().to_owned(), root.clone());
    state.scene_is_2d = false;
    state.active_scene_path = Some(first.clone());
    crate::control_actions::inspect_asset(&mut state, sprite.clone());
    state
        .sprite_import
        .as_mut()
        .unwrap()
        .settings
        .pixels_per_unit += 1.0;
    let mut app = crate::build_editor_app(true);
    let bar = breadcrumb(&state, 740.0);
    press(&bar, &mut state, &mut app, 0);
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    assert_eq!(state.current_dir, root);
    assert_eq!(state.selected_asset.as_ref(), Some(&sprite));
    state.active_scene_path = Some(second.clone());
    crate::sprite_draft_leave::command("SpriteDraftDiscard", &mut state, &mut app, None);
    assert_eq!(state.current_dir, root);
    assert_eq!(state.selected_asset.as_ref(), Some(&sprite));
    press(&bar, &mut state, &mut app, 0);
    assert_eq!(state.selected_asset.as_ref(), Some(&sprite));
    let current = breadcrumb(&state, 740.0);
    fs::remove_file(second).unwrap();
    press(&current, &mut state, &mut app, 0);
    assert_eq!(state.selected_asset, Some(sprite));
    assert_eq!(state.current_dir, root);
}
