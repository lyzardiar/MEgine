use super::*;
use crate::{
    context_menus::build_project_context_menu,
    controls::EditorInputController,
    keyboard::EditorKeyInput,
    menu_engine::MenuEntry,
    project_panel::{ZOOM_MIN, build_project_body, tests::stage},
    state::{ActiveModal, AssetTypeFilter, FocusedInput},
    workspace::find_rect,
};
use me_asset::{AssetMeta, ImporterKind, SpriteMode};
use std::fs;
use winit::{
    event::{ElementState, MouseButton},
    keyboard::KeyCode,
};

fn panel(state: &EditorState) -> UiTree {
    let mut tree = UiTree::new();
    let panel = build_project_body(&mut tree, state, 800.0, 310.0);
    tree.set_root(panel);
    tree.compute_layout(800.0, 310.0);
    tree
}

fn point(tree: &UiTree, name: &str) -> [f32; 2] {
    let rect = find_rect(tree, name).unwrap();
    [rect.x + 60.0, rect.y + rect.height * 0.5]
}

fn right(tree: &UiTree, at: [f32; 2], state: &mut EditorState, app: &mut App) {
    let mut controls = EditorInputController::default();
    controls.cursor_px = at;
    controls.handle_mouse_button(
        MouseButton::Right,
        ElementState::Pressed,
        tree,
        state,
        app,
        None,
    );
}

fn assert_stale(
    tree: &UiTree,
    state: &mut EditorState,
    app: &mut App,
    name: &str,
    old_target: &Path,
) {
    assert_ne!(state.project_item(0).unwrap().path, old_target);
    let selected = state.selected_asset.clone();
    let cursor = point(tree, name);
    let mut controls = EditorInputController::default();
    controls.cursor_px = cursor;
    for button in [MouseButton::Left, MouseButton::Right] {
        controls.handle_mouse_button(button, ElementState::Pressed, tree, state, app, None);
        assert_eq!(state.selected_asset, selected);
        assert!(controls.active_drag.is_none());
        assert_eq!(state.open_menu, OpenMenu::None);
    }
}

#[test]
fn old_project_rows_cannot_select_or_drag_reused_indices() {
    let dir = stage();
    let root = dir.path().join("assets");
    let one = root.join("one");
    let two = root.join("two");
    fs::create_dir(&one).unwrap();
    fs::create_dir(&two).unwrap();
    for path in [
        one.join("a-old.png"),
        one.join("b-new.png"),
        one.join("replace.js"),
        two.join("last.png"),
    ] {
        fs::write(path, []).unwrap();
    }
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(dir.path().to_owned(), root);
    state.project_zoom = ZOOM_MIN;
    state.open_folder(one.clone());
    state.project_search = "a-old".into();
    let old_target = state.project_item(0).unwrap().path;
    let old = panel(&state);
    state.project_search = "b-new".into();
    assert_stale(&old, &mut state, &mut app, "ProjItem_0", &old_target);

    state.project_search.clear();
    state.project_type_filter = AssetTypeFilter::Textures;
    let old = panel(&state);
    state.project_type_filter = AssetTypeFilter::Scripts;
    assert_stale(&old, &mut state, &mut app, "ProjItem_0", &old_target);

    state.project_type_filter = AssetTypeFilter::All;
    let old = panel(&state);
    state.open_folder(two);
    assert_stale(&old, &mut state, &mut app, "ProjItem_0", &old_target);

    state.open_folder(one.clone());
    let old = panel(&state);
    fs::write(one.join("0-first.png"), []).unwrap();
    state.refresh_assets();
    assert_stale(&old, &mut state, &mut app, "ProjItem_0", &old_target);

    let current = panel(&state);
    right(
        &current,
        point(&current, "ProjItem_0"),
        &mut state,
        &mut app,
    );
    assert_eq!(state.selected_asset, Some(one.join("0-first.png")));
    assert_eq!(state.open_menu, OpenMenu::ProjectContext);

    state.close_menus();
    state.begin_rename_selected_asset();
    state.asset_rename_draft = "zz-renamed.png".into();
    let renaming = panel(&state);
    let mut controls = EditorInputController::default();
    controls.cursor_px = point(&renaming, "ProjItem_1");
    controls.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &renaming,
        &mut state,
        &mut app,
        None,
    );
    assert_eq!(state.selected_asset, Some(one.join("zz-renamed.png")));
    assert!(
        controls.active_drag.is_none(),
        "the same press cannot act on the previous index"
    );
}

#[test]
fn refresh_does_not_retarget_slice_selection_to_another_sheet_or_parent() {
    let dir = stage();
    let root = dir.path().join("assets");
    let source = root.join("sheet.png");
    image::RgbaImage::new(32, 32).save(&source).unwrap();
    let mut meta = AssetMeta::for_path("sheet.png", ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    let id = meta.sprite.add_slice("Head".into(), [0, 0, 16, 16]).unwrap();
    meta.write(&source).unwrap();
    let mut state = EditorState::for_project(dir.path().to_owned(), root);
    for replaced in [true, false] {
        crate::sprite_draft_leave::select_slice(&mut state, source.clone(), id);
        state.refresh_assets();
        assert_eq!(state.selected_asset.as_ref(), Some(&source));
        assert_eq!(state.project_sprite_slice, id);
        if replaced {
            meta.guid = AssetMeta::for_path("other.png", ImporterKind::Sprite).guid;
        } else {
            meta.sprite.mode = SpriteMode::Single;
        }
        meta.write(&source).unwrap();
        state.refresh_assets();
        assert!(state.selected_asset.is_none());
        assert_eq!(state.project_sprite_slice, 0);
        state.delete_selected_asset();
        assert_eq!(state.active_modal, ActiveModal::None);
    }
}

#[test]
fn slice_context_replays_a_stable_target_after_draft_discard_and_blocks_file_edits() {
    let dir = stage();
    let root = dir.path().join("assets");
    let source = root.join("z-sliced.png");
    let dirty = root.join("y-draft.png");
    let image = image::RgbaImage::new(32, 32);
    image.save(&source).unwrap();
    image.save(&dirty).unwrap();
    let mut sheet = AssetMeta::for_path("z-sliced.png", ImporterKind::Sprite);
    sheet.sprite.mode = SpriteMode::Multiple;
    let slice = sheet
        .sprite
        .add_slice("Sprite".into(), [8, 8, 16, 16])
        .unwrap();
    sheet.write(&source).unwrap();

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(dir.path().to_owned(), root.clone());
    state.project_zoom = ZOOM_MIN;
    state.expanded_project_sprites.insert(sheet.guid);
    inspect_asset(&mut state, dirty.clone());
    state
        .sprite_import
        .as_mut()
        .unwrap()
        .settings
        .pixels_per_unit += 1.0;
    assert!(state.sprite_import.as_ref().unwrap().dirty());

    // Left-click also defers selection. Replacing the sheet while that prompt
    // is open must not discard the draft or inspect the replacement's slice.
    crate::sprite_draft_leave::select_slice(&mut state, source.clone(), slice);
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    let mut other = AssetMeta::for_path("other.png", ImporterKind::Sprite);
    other.sprite = sheet.sprite.clone();
    other.write(&source).unwrap();
    state.refresh_assets();
    assert!(crate::sprite_draft_leave::command("SpriteDraftDiscard", &mut state, &mut app, None));
    assert_eq!(state.active_modal, ActiveModal::None);
    assert_eq!(state.selected_asset.as_ref(), Some(&dirty));
    assert!(state.sprite_import.as_ref().unwrap().dirty());
    sheet.write(&source).unwrap();
    state.refresh_assets();
    state.expanded_project_sprites.insert(sheet.guid);

    let tree = panel(&state);
    let source_index = state
        .asset_index
        .iter()
        .position(|entry| entry.path == source)
        .unwrap();
    let name = format!("ProjSlice_{source_index}-{slice}");
    let at = point(&tree, &name);
    right(&tree, at, &mut state, &mut app);
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    assert_eq!(state.selected_asset.as_ref(), Some(&dirty));
    crate::sprite_draft_leave::command("SpriteDraftStay", &mut state, &mut app, None);
    assert!(state.sprite_import.as_ref().unwrap().dirty());

    right(&tree, at, &mut state, &mut app);
    fs::write(root.join("a-shift.png"), []).unwrap();
    state.refresh_assets();
    assert_eq!(state.active_modal, ActiveModal::SpriteDraftLeave);
    assert!(crate::sprite_draft_leave::command(
        "SpriteDraftDiscard",
        &mut state,
        &mut app,
        None
    ));
    assert_eq!(state.selected_asset.as_ref(), Some(&source));
    assert_eq!(state.project_sprite_slice, slice);
    assert_eq!(state.open_menu, OpenMenu::ProjectContext);
    assert_eq!(state.context_pos, at);

    let menu = build_project_context_menu(&state);
    let enabled = |target: &str| {
        menu.iter()
            .find_map(|entry| match entry {
                MenuEntry::Item { id, enabled, .. } if id == target => Some(*enabled),
                _ => None,
            })
            .unwrap()
    };
    for action in [
        "AssetDelBtn",
        "AssetRenameBtn",
        "AssetDupBtn",
        "AssetOpenSelectedBtn",
        "AssetReimportBtn",
    ] {
        assert!(!enabled(action), "{action}");
    }
    for action in ["AssetPlaceSpriteBtn", "AssetFindRefsBtn", "Win_Inspector"] {
        assert!(enabled(action), "{action}");
    }
    state.close_menus();
    let mut controls = EditorInputController::default();
    controls.route_key(
        EditorKeyInput {
            code: Some(KeyCode::F2),
            pressed: true,
            repeat: false,
            text: None,
        },
        &mut state,
        &mut app,
        None,
    );
    assert_ne!(state.focused_input, FocusedInput::ProjectRename);
    assert!(state.rename_asset_path.is_none());
    assert_eq!(state.project_sprite_slice, slice);

    inspect_asset(&mut state, source.clone());
    controls.route_key(
        EditorKeyInput {
            code: Some(KeyCode::F2),
            pressed: true,
            repeat: false,
            text: None,
        },
        &mut state,
        &mut app,
        None,
    );
    assert_eq!(state.focused_input, FocusedInput::ProjectRename);
    assert_eq!(state.rename_asset_path, Some(source));
}
