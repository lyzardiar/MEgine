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
        state.delete_selected_asset(&me_app::App::new());
        assert_eq!(state.active_modal, ActiveModal::None);
    }
}

#[test]
fn project_sprite_and_slice_drag_create_root_sprites_at_the_scene_drop_point() {
    use crate::controls_ctx::hover_name;
    use me_base::Vec3;
    use me_ecs::{LocalTransform, ParentEntity};
    use me_render::SpriteRenderer;
    use me_scene::TransactionLog;

    let dir = stage();
    let root = dir.path().join("assets");
    let whole_path = root.join("whole.png");
    let sheet_path = root.join("sheet.png");
    let image = image::RgbaImage::from_pixel(32, 32, image::Rgba([255; 4]));
    image.save(&whole_path).unwrap();
    image.save(&sheet_path).unwrap();
    let whole = AssetMeta::for_path("assets/whole.png", ImporterKind::Sprite);
    whole.write(&whole_path).unwrap();
    let mut sheet = AssetMeta::for_path("assets/sheet.png", ImporterKind::Sprite);
    sheet.sprite.mode = SpriteMode::Multiple;
    let slice = sheet.sprite.add_slice("Offset".into(), [8, 8, 16, 16]).unwrap();
    sheet.write(&sheet_path).unwrap();

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(dir.path().to_owned(), root.clone());
    state.new_2d_scene(&mut app);
    state.open_folder(root);
    state.project_zoom = ZOOM_MIN;
    state.expanded_project_sprites.insert(sheet.guid);
    state.snap_enabled = false;
    state.cam_target = Vec3::new(3.0, -2.0, 0.0);
    state.cam_distance = 20.0;
    let asset_index = |path: &Path| state.asset_index.iter().position(|entry| entry.path == path).unwrap();
    let cases = [
        (format!("ProjItem_{}", asset_index(&whole_path)), "whole", whole.guid, 0, 1.0, Vec3::new(4.8, -2.9, 0.0)),
        (format!("ProjSlice_{}-{slice}", asset_index(&sheet_path)), "sheet", sheet.guid, slice, -1.0, Vec3::new(1.2, -1.1, 0.0)),
    ];
    let assert_sprite = |app: &App, entity, name: &str, guid, slice_id, expected| {
        let sprite = app.world.get::<SpriteRenderer>(entity).unwrap();
        assert_eq!((sprite.sprite_guid, sprite.sprite_slice_id), (Some(guid), slice_id));
        assert_eq!(sprite.sprite_path, format!("assets/{name}.png"));
        assert!(app.world.get::<ParentEntity>(entity).is_none());
        let position = app.world.get::<LocalTransform>(entity).unwrap().translation_vec();
        assert!(position.abs_diff_eq(expected, 0.0001), "{position:?} != {expected:?}");
    };
    let history = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    let mut input = EditorInputController::default();
    for (source, name, guid, slice_id, direction, expected) in &cases {
        let tree = crate::workspace::layout_published_workspace(&mut app, &state, 1600.0, 1000.0);
        let from = point(&tree, source);
        let viewport = find_rect(&tree, "scene_view").unwrap();
        let to = [
            viewport.x + viewport.width * 0.5 + direction * viewport.height * 0.1,
            viewport.y + viewport.height * 0.5 + direction * viewport.height * 0.05,
        ];
        assert_eq!(hover_name(&tree, from[0], from[1]), *source);
        assert_eq!(hover_name(&tree, to[0], to[1]), "scene_view");
        let before = history(&app);
        input.handle_cursor_moved(from[0], from[1], Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert!(matches!(input.active_drag, Some(crate::controls::ActiveDrag::SpriteAsset { .. })));
        input.handle_cursor_moved(to[0], to[1], Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);

        let entity = state.selected.unwrap();
        assert_sprite(&app, entity, name, *guid, *slice_id, *expected);
        assert!(state.rect_tool);
        assert_eq!(history(&app), before + 1);
        assert_eq!(state.undo(&mut app).as_deref(), Some("Create Sprite"));
        assert!(app.world.get_entity(entity).is_err());
        assert_eq!(history(&app), before);
        assert_eq!(state.redo(&mut app).as_deref(), Some("Create Sprite"));
        state.select_by_name(&mut app, name);
        assert_sprite(&app, state.selected.unwrap(), name, *guid, *slice_id, *expected);
    }

    assert!(state.try_save_current_scene(&mut app));
    let path = state.active_scene_path.clone().unwrap();
    state.open_scene_document(&path, &mut app).unwrap();
    for (_, name, guid, slice_id, _, expected) in &cases {
        state.select_by_name(&mut app, name);
        assert_sprite(&app, state.selected.unwrap(), name, *guid, *slice_id, *expected);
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
