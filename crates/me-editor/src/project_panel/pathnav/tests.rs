use super::*;
use crate::{
    controls::EditorInputController,
    controls_ctx::hover_name,
    keyboard::EditorKeyInput,
    project_panel::{build_project_body, tests::stage},
    state::{ActiveModal, AssetTypeFilter},
    workspace::find_rect,
};
use std::fs;
use winit::{
    event::{ElementState, MouseButton},
    keyboard::ModifiersState,
};

fn panel(state: &EditorState, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_project_body(&mut tree, state, width, 320.0);
    tree.set_root(root);
    tree.compute_layout(width, 320.0);
    tree
}

fn press(tree: &UiTree, state: &mut EditorState, app: &mut App, id: &str) {
    let rect = find_rect(tree, id).expect(id);
    let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, x, y), id);
    let mut controls = EditorInputController::default();
    controls.cursor_px = [x, y];
    for event in [ElementState::Pressed, ElementState::Released] {
        controls.handle_mouse_button(MouseButton::Left, event, tree, state, app, None);
    }
}

fn alt(state: &mut EditorState, app: &mut App, code: KeyCode) {
    let mut controls = EditorInputController::default();
    controls.modifiers = ModifiersState::ALT;
    controls.route_key(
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
fn project_path_navigation_keeps_the_tail_hit_and_supports_alt_arrows_in_either_layout() {
    let stage = stage();
    let assets = stage.path().join("assets");
    let parent = assets.join("Long_folder_name_012345678901234567890123456789");
    let middle = parent.join("另一个很长的父目录名称");
    let leaf = middle.join("Current folder with a long name of its own");
    fs::create_dir_all(&leaf).unwrap();
    let mut state = EditorState::for_project(stage.path().to_owned(), assets.clone());
    state.open_folder(parent.clone());
    state.open_folder(middle.clone());
    state.open_folder(leaf.clone());
    state.focus_panel = FocusPanel::Project;
    let mut app = crate::build_editor_shell_app(true);

    for (two_columns, width) in [
        (false, 185.0),
        (false, 480.0),
        (true, 850.0),
        (false, 820.0),
    ] {
        state.project_two_column = two_columns;
        let tree = panel(&state, width);
        let crumb = find_rect(&tree, "Crumb_3").unwrap();
        let bounds = find_rect(&tree, "ProjectBreadcrumbs").unwrap();
        let search = find_rect(&tree, "ProjectSearchInput").unwrap();
        assert!(crumb.width >= 44.0 && crumb.x + crumb.width <= bounds.x + bounds.width + 0.1);
        assert!(search.width >= 96.0, "search width at {width}: {}", search.width);
        assert_eq!(hover_name(&tree, crumb.x + 10.0, crumb.y + 9.0), "Crumb_3");
        assert!(find_rect(&tree, "ProjectPathUp").is_some());
    }

    state.project_search = "keep query".into();
    state.project_type_filter = AssetTypeFilter::Textures;
    state.focused_input = FocusedInput::ProjectSearch;
    alt(&mut state, &mut app, KeyCode::ArrowLeft);
    assert_eq!(state.current_dir, middle);
    assert_eq!(state.project_search, "keep query");
    assert_eq!(state.project_type_filter, AssetTypeFilter::Textures);

    let compact = panel(&state, 185.0);
    press(&compact, &mut state, &mut app, "ProjectPathForward");
    assert_eq!(state.current_dir, leaf);
    alt(&mut state, &mut app, KeyCode::ArrowLeft);
    alt(&mut state, &mut app, KeyCode::ArrowRight);
    assert_eq!(state.current_dir, leaf);

    let compact = panel(&state, 185.0);
    press(&compact, &mut state, &mut app, "ProjectPathUp");
    assert_eq!(state.current_dir, middle);
    alt(&mut state, &mut app, KeyCode::ArrowUp);
    assert_eq!(state.current_dir, parent);
    assert_eq!(state.project_search, "keep query");

    let wide = panel(&state, 820.0);
    press(&wide, &mut state, &mut app, "Crumb_0");
    assert_eq!(state.current_dir, assets);
}

#[test]
fn narrow_project_search_stays_usable_alongside_navigation_and_tools() {
    let stage = stage();
    let assets = stage.path().join("assets");
    let first = assets.join("First");
    let second = assets.join("Second");
    fs::create_dir_all(&first).unwrap();
    fs::create_dir_all(&second).unwrap();
    let mut state = EditorState::for_project(stage.path().to_owned(), assets);
    let mut app = crate::build_editor_shell_app(true);
    state.project_two_column = false;
    state.open_folder(first.clone());
    state.open_folder(second.clone());
    let tree = panel(&state, 185.0);
    let search = find_rect(&tree, "ProjectSearchInput").unwrap();
    assert!(search.width >= 96.0 && search.x + search.width <= 185.0);
    for id in ["ProjectPathBack", "ProjectPathUp", "ProjCreateBtn", "ProjTypeFilterBtn", "AssetRefreshBtn"] {
        let r = find_rect(&tree, id).expect(id);
        assert!(r.x >= 0.0 && r.x + r.width <= 185.0, "{id} is clipped");
        assert_eq!(hover_name(&tree, r.x + r.width * 0.5, r.y + r.height * 0.5), id);
    }
    press(&tree, &mut state, &mut app, "ProjectSearchInput");
    let mut input = EditorInputController::default();
    input.handle_ime_commit("First", &mut state);
    assert_eq!(state.project_search, "First");
    let tree = panel(&state, 185.0);
    press(&tree, &mut state, &mut app, "ProjectPathBack");
    assert_eq!(state.current_dir, first);
    let tree = panel(&state, 185.0);
    press(&tree, &mut state, &mut app, "ProjectPathForward");
    assert_eq!(state.current_dir, second);
    assert_eq!(state.project_search, "First");
}

#[test]
fn draft_protection_and_deleted_directories_do_not_advance_navigation_history() {
    let stage = stage();
    let assets = stage.path().join("assets");
    let first = assets.join("First");
    let next = assets.join("Next");
    fs::create_dir_all(&first).unwrap();
    fs::create_dir_all(&next).unwrap();
    let sprite = next.join("author.png");
    image::RgbaImage::new(16, 16).save(&sprite).unwrap();
    let mut state = EditorState::for_project(stage.path().to_owned(), assets.clone());
    let mut app = crate::build_editor_shell_app(true);
    state.open_folder(first.clone());
    state.open_folder(next.clone());
    state.focus_panel = FocusPanel::Project;
    crate::control_actions::inspect_asset(&mut state, sprite.clone());
    state
        .sprite_import
        .as_mut()
        .unwrap()
        .settings
        .pixels_per_unit += 1.0;

    alt(&mut state, &mut app, KeyCode::ArrowLeft);
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    assert_eq!(state.current_dir.as_path(), next.as_path());
    assert_eq!(
        stack(&state, Action::Back),
        &[assets.clone(), first.clone()]
    );
    crate::sprite_draft_leave::command("SpriteDraftStay", &mut state, &mut app, None);
    assert!(state.sprite_import.as_ref().unwrap().dirty());

    let compact = panel(&state, 210.0);
    press(&compact, &mut state, &mut app, "ProjectPathBack");
    fs::rename(&first, assets.join("MovedFirst")).unwrap();
    fs::create_dir(&first).unwrap();
    crate::sprite_draft_leave::command("SpriteDraftDiscard", &mut state, &mut app, None);
    assert_eq!(state.current_dir, next);
    assert_eq!(state.selected_asset, Some(sprite));
    assert!(stack(&state, Action::Forward).is_empty());

    fs::remove_dir(&first).unwrap();
    // The catalog still contains First until refresh. Rechecking the folder
    // on user input must skip it without redirecting the earlier request.
    alt(&mut state, &mut app, KeyCode::ArrowLeft);
    assert_eq!(state.current_dir, assets);
    assert_eq!(stack(&state, Action::Forward), std::slice::from_ref(&next));

    let other = crate::project_panel::tests::stage();
    state.project_root = other.path().to_owned();
    state.assets_root = other.path().join("assets");
    state.current_dir = state.assets_root.clone();
    state.refresh_assets();
    alt(&mut state, &mut app, KeyCode::ArrowRight);
    assert_eq!(state.current_dir, state.assets_root);
    assert!(stack(&state, Action::Forward).is_empty());
}
