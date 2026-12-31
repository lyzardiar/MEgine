use super::*;
use crate::{
    controls_ctx::{hover_name, route_wheel_scroll},
    project_panel::{ZOOM_MIN, build_project_body, project_grid_id},
    workspace::find_rect,
};
use me_ui::UiTree;
use winit::{event::MouseScrollDelta, keyboard::{KeyCode, ModifiersState}};

mod marquee_edge;
mod preview_tests;

fn panel(state: &EditorState, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_project_body(&mut tree, state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn asset(path: PathBuf) -> DiskAssetEntry {
    DiskAssetEntry {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        path,
        is_dir: false,
        ext: "png".into(),
    }
}

fn project_key(state: &mut EditorState, app: &mut me_app::App, code: KeyCode) {
    let mut input = crate::controls::EditorInputController::default();
    input.route_key(crate::keyboard::EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, state, app, None);
}

fn project_key_mods(state: &mut EditorState, app: &mut me_app::App, code: KeyCode, modifiers: ModifiersState) {
    let mut input = crate::controls::EditorInputController::default();
    input.modifiers = modifiers;
    input.route_key(crate::keyboard::EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, state, app, None);
}

#[test]
fn project_keyboard_traversal_uses_real_key_routing_and_auto_reveals_cursor() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.focus_panel = crate::state::FocusPanel::Project;
    state.disk_entries = (0..100).map(|i| asset(root.join(format!("asset-{i:03}.png")))).collect();
    state.asset_index = state.disk_entries.clone();
    let mut app = crate::build_editor_app(true);
    std::fs::write(root.join("asset-000.png"), b"placeholder").unwrap();
    let first = panel(&state, 700.0, 210.0);
    assert!(find_rect(&first, "ProjItem_0").is_some());

    project_key(&mut state, &mut app, KeyCode::Home);
    assert_eq!(state.project_keyboard_cursor, Some(Cursor::Asset(root.join("asset-000.png"))));
    project_key(&mut state, &mut app, KeyCode::ArrowRight);
    assert_eq!(state.project_keyboard_cursor, Some(Cursor::Asset(root.join("asset-001.png"))));
    project_key(&mut state, &mut app, KeyCode::ArrowDown);
    let down = state.project_keyboard_cursor.clone();
    assert_ne!(down, Some(Cursor::Asset(root.join("asset-001.png"))));
    project_key(&mut state, &mut app, KeyCode::End);
    assert_eq!(state.project_keyboard_cursor, Some(Cursor::Asset(root.join("asset-099.png"))));
    assert!(state.project_scroll > 0.0);
    let revealed = panel(&state, 700.0, 210.0);
    let row = find_rect(&revealed, "ProjItem_99").expect("End cursor remains materialized");
    let grid = find_rect(&revealed, &project_grid_id(&state)).unwrap();
    assert!(row.y >= grid.y && row.y + row.height <= grid.y + grid.height,
        "End must reveal the entire tile {row:?} in {grid:?}, scroll {}", state.project_scroll);
    project_key(&mut state, &mut app, KeyCode::PageUp);
    assert_ne!(state.project_keyboard_cursor, Some(Cursor::Asset(root.join("asset-099.png"))));
    project_key(&mut state, &mut app, KeyCode::PageDown);
    project_key(&mut state, &mut app, KeyCode::Home);
    project_key(&mut state, &mut app, KeyCode::Enter);
    assert_eq!(state.selected_asset, Some(root.join("asset-000.png")));
    assert_eq!(state.open_menu, crate::state::OpenMenu::None);

    let cursor = state.project_keyboard_cursor.clone();
    state.focused_input = crate::state::FocusedInput::ProjectSearch;
    project_key(&mut state, &mut app, KeyCode::Home);
    assert_eq!(state.project_keyboard_cursor, cursor, "search input keeps arrow keys");
}

#[test]
fn large_grid_navigation_uses_a_single_position_hint_and_real_page_height() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.focus_panel = crate::state::FocusPanel::Project;
    state.project_zoom = 96.0;
    state.disk_entries = (0..12_000).map(|i| asset(root.join(format!("asset-{i}.png")))).collect();
    let mut app = crate::build_editor_app(true);
    let _ = panel(&state, 880.0, 470.0);
    project_key(&mut state, &mut app, KeyCode::End);
    let last = state.disk_entries.last().unwrap().path.clone();
    assert_eq!(state.project_keyboard_cursor, Some(Cursor::Asset(last)));
    let start = state.project_scroll;
    let view = state.project_rows.0.borrow().as_ref().unwrap().viewport_height;
    project_key(&mut state, &mut app, KeyCode::PageUp);
    assert!(state.project_scroll < start && state.project_scroll >= start - view);
    project_key(&mut state, &mut app, KeyCode::ArrowUp);
    let cache = state.project_rows.0.borrow();
    let layout = cache.as_ref().unwrap();
    assert_eq!(layout.cursor(&state, state.project_view(None), layout.keyboard_position.unwrap()), state.project_keyboard_cursor);
    assert!(layout.reveal.is_none(), "consecutive movement must not search through the directory");
}

#[test]
fn project_cursor_distinguishes_sprite_slices_by_guid_and_slice_id() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let sheet = root.join("sheet.png");
    std::fs::write(&sheet, b"placeholder").unwrap();
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.focus_panel = crate::state::FocusPanel::Project;
    state.disk_entries = vec![asset(sheet.clone()), asset(root.join("tail.png"))];
    state.asset_index = state.disk_entries.clone();
    let guid = me_base::AssetGuid::from_hash(b"keyboard-sheet");
    state.project_sprite_sources.insert(sheet.clone(), crate::asset_db::ProjectSpriteSource {
        index: 0, guid,
        slices: [3, 71].into_iter().map(|id| me_asset::SpriteSlice { id, name: format!("slice-{id}"), rect_px: [0, 0, 8, 8], pivot: None, border: None }).collect(),
    });
    state.expanded_project_sprites.insert(guid);
    let mut app = me_app::App::new();
    let _ = panel(&state, 760.0, 240.0);
    project_key(&mut state, &mut app, KeyCode::Home);
    project_key(&mut state, &mut app, KeyCode::ArrowDown);
    assert_eq!(state.project_keyboard_cursor, Some(Cursor::Slice { path: sheet, key: me_asset::SpriteKey { guid, slice_id: 3 } }));
}

#[test]
fn project_cursor_survives_asset_index_reordering_by_path_identity() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.focus_panel = crate::state::FocusPanel::Project;
    state.disk_entries = (0..3).map(|i| asset(root.join(format!("item-{i}.png")))).collect();
    state.asset_index = state.disk_entries.clone();
    let mut app = crate::build_editor_app(true);
    let _ = panel(&state, 760.0, 240.0);
    state.project_keyboard_cursor = Some(Cursor::Asset(root.join("item-1.png")));
    state.disk_entries.reverse();
    state.asset_index = state.disk_entries.clone();
    state.asset_index_revision = state.asset_index_revision.wrapping_add(1);
    let _ = panel(&state, 760.0, 240.0);
    project_key(&mut state, &mut app, KeyCode::ArrowRight);
    assert_eq!(state.project_keyboard_cursor, Some(Cursor::Asset(root.join("item-0.png"))));
}

#[test]
fn large_sheet_keeps_one_span_and_scrolls_reveals_and_collapses() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let sheet_path = root.join("sheet.png");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.disk_entries = vec![asset(sheet_path.clone()), asset(root.join("tail.png"))];
    state.asset_index = state.disk_entries.clone();
    let guid = me_base::AssetGuid::from_hash(b"large-sheet");
    state.project_sprite_sources.insert(
        sheet_path.clone(),
        crate::asset_db::ProjectSpriteSource {
            index: 0,
            guid,
            slices: (1..=10_000)
                .map(|id| me_asset::SpriteSlice {
                    id,
                    name: format!("slice-{id}"),
                    rect_px: [0, 0, 16, 16],
                    pivot: None,
                    border: None,
                })
                .collect(),
        },
    );
    state.expanded_project_sprites.insert(guid);

    for (width, zoom, columns) in [(800.0, ZOOM_MIN, 1), (800.0, 72.0, 6), (530.0, 72.0, 3)] {
        let height = 253.0;
        state.project_zoom = zoom;
        state.project_scroll = 0.0;
        state.selected_asset = Some(sheet_path.clone());
        state.project_sprite_slice = 9_994;
        state.script_ui.project_reveal.set(true);
        let revealed = panel(&state, width, height);
        let name = "ProjSlice_0-9994";
        let row = find_rect(&revealed, name).expect("selected slice brought into view");
        assert_eq!(hover_name(&revealed, row.x + 52.0, row.y + 11.0), name);
        let cache = state.project_rows.0.borrow();
        let layout = cache.as_ref().unwrap();
        assert_eq!(layout.columns, columns);
        assert_eq!(layout.sheets.len(), 1);
        assert_eq!(layout.total_rows, 10_000 + 2_usize.div_ceil(columns));
        drop(cache);
        let grid = find_rect(&revealed, &project_grid_id(&state)).unwrap();
        // Count only rows. The label, icon, padding and badge all share the row's ID prefix.
        let visible = revealed.iter().find(|(_, node)| node.name == "ProjectGrid::visible_rows")
            .expect("the grid virtualizes its children").1;
        let maximum = (grid.height / crate::kit::ROW_H).ceil() as usize + 1;
        assert!((1..=maximum).contains(&visible.children.len()), "rendered {} rows for {grid:?}", visible.children.len());
        for child in &visible.children {
            let rect = revealed.get(*child).unwrap().computed_rect;
            assert!(rect.y + rect.height >= grid.y && rect.y < grid.y + grid.height, "off-screen row {rect:?} in {grid:?}");
        }
        route_wheel_scroll(
            [grid.x + 50.0, grid.y + 40.0],
            MouseScrollDelta::LineDelta(0.0, -10_000.0),
            Some(&revealed),
            &mut state,
            &mut me_app::App::new(),
        );
        assert_eq!(state.project_scroll, state.scroll_max.get()[2]);
        let end = panel(&state, width, height);
        let grid = find_rect(&end, &project_grid_id(&state)).unwrap();
        let row = find_rect(&end, "ProjSlice_0-10000").expect("last slice is visible");
        assert!(row.y >= grid.y && row.y + row.height <= grid.y + grid.height);
        let tail = find_rect(&end, "ProjItem_1");
        if columns == 1 {
            let tail = tail.expect("final asset row after the sheet is visible");
            assert!(tail.y >= grid.y && tail.y + tail.height <= grid.y + grid.height);
        } else {
            assert!(tail.is_none());
        }
    }

    state.expanded_project_sprites.remove(&guid);
    let collapsed = panel(&state, 800.0, 253.0);
    assert!(
        !collapsed
            .iter()
            .any(|(_, node)| node.name.starts_with("ProjSlice_"))
    );
    assert_eq!(state.scroll_max.get()[2], 0.0);
}

#[test]
fn unrelated_expanded_sheet_does_not_create_rows_in_a_large_folder() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let sheet_path = root.join("other-sheet.png");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    let guid = me_base::AssetGuid::from_hash(b"other-sheet");
    state.project_sprite_sources.insert(
        sheet_path,
        crate::asset_db::ProjectSpriteSource {
            index: 0,
            guid,
            slices: vec![me_asset::SpriteSlice {
                id: 1,
                name: "sprite".into(),
                rect_px: [0, 0, 16, 16],
                pivot: None,
                border: None,
            }],
        },
    );
    state.expanded_project_sprites.insert(guid);
    state.current_dir = root.join("large");
    state.disk_entries = (0..12_000)
        .map(|i| asset(state.current_dir.join(format!("image-{i:05}.png"))))
        .collect();
    state.project_zoom = ZOOM_MIN;
    let tree = panel(&state, 800.0, 197.0);
    assert!(find_rect(&tree, "ProjItem_0").is_some());
    assert!(find_rect(&tree, "ProjItem_11999").is_none());
    state.project_scroll = state.scroll_max.get()[2];
    let tree = panel(&state, 800.0, 197.0);
    let grid = find_rect(&tree, &project_grid_id(&state)).unwrap();
    let last = find_rect(&tree, "ProjItem_11999").unwrap();
    assert!(last.y + last.height <= grid.y + grid.height);
    let cache = state.project_rows.0.borrow();
    let layout = cache.as_ref().unwrap();
    assert_eq!(layout.total_rows, 12_000);
    assert!(layout.sheets.is_empty());
    let visible = tree.iter().find(|(_, node)| node.name == "ProjectGrid::visible_rows").unwrap().1;
    assert!(visible.children.len() <= (grid.height / crate::kit::ROW_H).ceil() as usize + 1);
}

#[test]
fn project_multi_selection_copies_unique_paths_in_visual_order_and_resets_on_filter_change() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let paths = ["z.png", "a.png", "m.png"].map(|name| root.join(name));
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.focus_panel = crate::state::FocusPanel::Project;
    state.disk_entries = paths.iter().cloned().map(asset).collect();
    state.asset_index = state.disk_entries.clone();
    let _ = panel(&state, 700.0, 260.0);

    assert!(super::super::selection::select_all(&mut state));
    assert_eq!(super::super::selection::count(&state), 3);
    assert!(super::super::selection::is_multi(&state));
    let expected = paths.iter().map(|path| state.asset_rel(path)).collect::<Vec<_>>().join("\n");
    let mut copied = String::new();
    assert!(super::super::selection::copy_paths_with(&mut state, |text| { copied = text.to_owned(); true }));
    assert_eq!(copied, expected);
    assert_eq!(state.clipboard_text, expected);

    state.project_search = "a.png".into();
    assert_eq!(super::super::selection::count(&state), 0, "filter revision discards stale selection");
}

#[test]
fn project_copy_path_menu_and_shortcut_share_multi_selection_after_focus_changes() {
    use crate::inspector_panel::script_console::TEST_CLIPBOARD_WRITE;
    use crate::state::FocusPanel;
    use std::cell::Cell;

    std::thread_local! {
        static WRITES: Cell<usize> = const { Cell::new(0) };
    }

    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let paths = ["z.png", "a.png", "m.png"].map(|name| root.join(name));
    let mut state = EditorState::for_project(dir.path().into(), root);
    state.focus_panel = FocusPanel::Project;
    state.disk_entries = paths.iter().cloned().map(asset).collect();
    state.asset_index = state.disk_entries.clone();
    state.selected_asset = Some(paths[0].clone());
    let _ = panel(&state, 700.0, 260.0);
    assert!(super::super::selection::select_all(&mut state));
    let expected = paths.iter().map(|path| state.asset_rel(path)).collect::<Vec<_>>().join("\n");
    let mut app = me_app::App::new();
    let shortcut = ModifiersState::CONTROL | ModifiersState::ALT;

    TEST_CLIPBOARD_WRITE.set(Some(|_| {
        WRITES.set(WRITES.get() + 1);
        true
    }));

    assert!(crate::control_actions::handle_unity_command("AssetCopyPathBtn", &mut state, &mut app, None));
    assert_eq!(state.clipboard_text, expected);
    assert_eq!(WRITES.get(), 1);

    state.clipboard_text.clear();
    project_key_mods(&mut state, &mut app, KeyCode::KeyC, shortcut);
    assert_eq!(state.clipboard_text, expected);
    assert_eq!(WRITES.get(), 2);

    project_key_mods(&mut state, &mut app, KeyCode::Digit4, ModifiersState::CONTROL);
    assert_eq!(state.focus_panel, FocusPanel::Hierarchy);
    assert_eq!(super::super::selection::count(&state), 3);
    state.clipboard_text.clear();
    project_key_mods(&mut state, &mut app, KeyCode::KeyC, shortcut);
    assert_eq!(state.clipboard_text, expected);
    assert_eq!(WRITES.get(), 3);

    super::super::selection::clear(&state);
    state.selected_asset = None;
    project_key_mods(&mut state, &mut app, KeyCode::KeyC, shortcut);
    assert_eq!(state.clipboard_text, state.asset_rel(&state.current_dir));
    assert_eq!(WRITES.get(), 4);
    TEST_CLIPBOARD_WRITE.set(None);
}

#[test]
fn project_multi_selection_refuses_single_target_open_and_single_delete() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.focus_panel = crate::state::FocusPanel::Project;
    state.disk_entries = ["one.png", "two.png"].map(|name| asset(root.join(name))).to_vec();
    state.asset_index = state.disk_entries.clone();
    let _ = panel(&state, 700.0, 260.0);
    assert!(super::super::selection::select_all(&mut state));
    let mut app = me_app::App::new();

    project_key(&mut state, &mut app, KeyCode::Enter);
    assert!(state.status_message.contains("single Project item"));
    assert!(crate::project_panel::selection::block_single_action(&mut state, "Delete"));
    assert!(state.status_message.contains("choose a single item"));
    assert!(state.active_modal != crate::state::ActiveModal::AssetDelete, "single-file delete must stay disabled");
}

#[test]
fn project_ctrl_and_shift_selection_uses_cursor_identity_and_range_order() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let paths = ["a.png", "b.png", "c.png", "d.png"].map(|name| root.join(name));
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.focus_panel = crate::state::FocusPanel::Project;
    state.disk_entries = paths.iter().cloned().map(asset).collect();
    state.asset_index = state.disk_entries.clone();
    let _ = panel(&state, 700.0, 260.0);
    let cursor = |i: usize| Cursor::Asset(paths[i].clone());

    crate::project_panel::selection::modified_click(&mut state, cursor(0), true, false);
    crate::project_panel::selection::modified_click(&mut state, cursor(2), true, false);
    assert_eq!(crate::project_panel::selection::count(&state), 2);
    crate::project_panel::selection::modified_click(&mut state, cursor(3), false, true);
    let copied_paths = crate::project_panel::selection::ordered_paths(&state);
    assert_eq!(copied_paths, paths[..=3]);
}

#[test]
fn project_selection_extends_a_plain_click_without_acting_on_a_deselected_asset() {
    use crate::project_panel::selection;
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let paths = ["a.png", "b.png", "c.png", "d.png"].map(|name| root.join(name));
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.focus_panel = crate::state::FocusPanel::Project;
    state.disk_entries = paths.iter().cloned().map(asset).collect();
    state.asset_index = state.disk_entries.clone();
    let mut app = me_app::App::new();
    let cursor = |i: usize| Cursor::Asset(paths[i].clone());
    state.selected_asset = Some(paths[1].clone());
    let _ = panel(&state, 700.0, 260.0);
    selection::modified_click(&mut state, cursor(3), true, false);
    assert_eq!(selection::ordered_paths(&state), [paths[1].clone(), paths[3].clone()]);
    selection::modified_click(&mut state, cursor(1), true, false);
    assert!(!selection::highlighted(&state, &cursor(1)));
    assert!(selection::highlighted(&state, &cursor(3)));
    assert!(selection::has_foreign_target(&state));
    selection::modified_click(&mut state, cursor(3), true, false);
    assert_eq!(selection::count(&state), 0);
    assert!(!selection::highlighted(&state, &cursor(1)));
    assert!(selection::has_foreign_target(&state));
    project_key(&mut state, &mut app, KeyCode::Delete);
    assert!(state.status_message.contains("choose a single item"));
    selection::clear(&state);
    state.project_keyboard_cursor = None;
    selection::modified_click(&mut state, cursor(3), false, true);
    assert_eq!(selection::ordered_paths(&state), paths[1..=3]);
    selection::clear(&state);
    state.project_keyboard_cursor = None;
    project_key_mods(&mut state, &mut app, KeyCode::ArrowRight, ModifiersState::SHIFT);
    assert_eq!(selection::ordered_paths(&state), paths[1..=2]);
    project_key(&mut state, &mut app, KeyCode::ArrowRight);
    assert_eq!(selection::ordered_paths(&state), paths[3..=3]);
    assert!(selection::has_foreign_target(&state));
    assert_eq!(state.selected_asset.as_ref(), Some(&paths[1]));
}

#[test]
fn project_multi_selection_keyboard_routes_ctrl_a_shift_range_and_delete_guard() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.focus_panel = crate::state::FocusPanel::Project;
    state.disk_entries = ["a.png", "b.png", "c.png"].map(|name| asset(root.join(name))).to_vec();
    for item in &state.disk_entries { std::fs::write(&item.path, b"image").unwrap(); }
    state.asset_index = state.disk_entries.clone();
    let _ = panel(&state, 700.0, 260.0);
    let mut app = me_app::App::new();

    project_key_mods(&mut state, &mut app, KeyCode::KeyA, ModifiersState::CONTROL);
    assert_eq!(crate::project_panel::selection::count(&state), 3);
    let focused = panel(&state, 700.0, 260.0);
    let focus_row = focused.iter().find(|(_, node)| node.name == "ProjItem_2").unwrap().1;
    assert_eq!(focus_row.style.border_color, crate::theme_ext::pk::HI);
    assert!(focus_row.style.border_width >= 2.0, "keyboard focus has an accent outline distinct from selection fill");
    project_key_mods(&mut state, &mut app, KeyCode::ArrowLeft, ModifiersState::SHIFT);
    assert_eq!(crate::project_panel::selection::count(&state), 2);
    project_key(&mut state, &mut app, KeyCode::Delete);
    assert!(find_rect(&panel(&state, 700.0, 260.0), "ProjectBatchReview").is_some());
    assert!(state.active_modal != crate::state::ActiveModal::AssetDelete);
    project_key(&mut state, &mut app, KeyCode::Escape);
    assert!(find_rect(&panel(&state, 700.0, 260.0), "ProjectBatchReview").is_none());
    assert!(state.disk_entries.iter().all(|item| item.path.is_file()));
    std::fs::remove_file(root.join("b.png")).unwrap();
    project_key(&mut state, &mut app, KeyCode::Delete);
    assert!(find_rect(&panel(&state, 700.0, 260.0), "ProjectBatchReview").is_none());
    assert!(root.join("a.png").is_file() && root.join("c.png").is_file());
}

#[test]
fn project_searchperf_footer_does_one_lookup_across_scroll_and_invalidates_on_refresh() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.project_type_filter = crate::state::AssetTypeFilter::Textures;
    state.project_favorite = Some(crate::state::AssetFavorite::AllTextures);
    state.asset_index = (0..20_000)
        .map(|i| asset(root.join(format!("texture-{i:05}.png"))))
        .collect();
    let last = state.asset_index.last().unwrap().path.clone();
    state.selected_asset = Some(last.clone());
    let first = panel(&state, 760.0, 260.0);
    assert!(find_rect(&first, "ProjectFoot::path").is_some());
    for step in 1..8 {
        state.project_scroll = step as f32 * 300.0;
        let _ = panel(&state, 760.0, 260.0);
    }
    assert_eq!(state.project_footer.rebuilds.get(), 1);
    assert!(state.project_footer.selected(&state, &last).label.ends_with("texture-19999.png"));
    state.asset_index_revision += 1;
    let _ = panel(&state, 760.0, 260.0);
    assert_eq!(state.project_footer.rebuilds.get(), 2);
}

#[test]
fn project_searchperf_filtered_sheets_preserve_order_and_ignore_unrelated_expansion() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.asset_index = (0..100)
        .map(|i| asset(root.join(format!("tile-{i:03}.png"))))
        .collect();
    let guid = me_base::AssetGuid::from_hash(b"same source GUID");
    for index in [8, 80, 90] {
        let path = state.asset_index[index].path.clone();
        state.project_sprite_sources.insert(path, crate::asset_db::ProjectSpriteSource {
            index, guid,
            slices: vec![me_asset::SpriteSlice { id: 7, name: "Slice".into(), rect_px: [0, 0, 8, 8], pivot: None, border: None }],
        });
    }
    assert!(state.expanded_project_sprites.insert(guid));
    let expansion = state.expanded_project_sprites.revision;
    assert!(!state.expanded_project_sprites.insert(guid));
    assert_eq!(state.expanded_project_sprites.revision, expansion);
    state.project_search = "tile-08".into();
    let matches = state.project_matches().unwrap();
    let layout = Layout::new(&state, Some(&matches), 2);
    assert_eq!(layout.total_rows, 6);
    assert_eq!(layout.sheets.len(), 1);
    assert_eq!(layout.row(1).0, Row::Slice { item: 0, slice: 0 });

    state.project_search = "tile-0".into();
    let matches = state.project_matches().unwrap();
    let layout = Layout::new(&state, Some(&matches), 2);
    assert_eq!(layout.sheets.iter().map(|sheet| sheet.item).collect::<Vec<_>>(), vec![8, 80, 90]);
    state.expanded_project_sprites.retain(|_| false);
    assert!(!layout.matches(&state, Some(&matches), 2));
    assert_eq!(Layout::new(&state, Some(&matches), 2).total_rows, 50);
}

#[test]
fn project_marquee_reverse_visible_rows_and_modifiers_preserve_inspector() {
    use crate::{
        controls::EditorInputController,
        project_panel::{marquee, selection},
    };
    use winit::event::{ElementState, MouseButton};
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.project_two_column = false;
    state.project_zoom = 54.0;
    state.disk_entries = (0..40)
        .map(|i| asset(root.join(format!("asset-{i:02}.mat.ron"))))
        .collect();
    state.asset_index = state.disk_entries.clone();
    let first = state.disk_entries[0].path.clone();
    let second = state.disk_entries[1].path.clone();
    std::fs::write(&first, b"material").unwrap();
    std::fs::write(&second, b"other material").unwrap();
    state.selected_asset = Some(first.clone());
    state.focus_panel = crate::state::FocusPanel::Project;
    state.locked_asset = crate::inspector_panel::asset_lock::target(&state).unwrap();
    assert!(state.locked_asset.is_some());
    state.inspector_locked = true;
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let tree = panel(&state, 570.0, 250.0);
    let grid = find_rect(&tree, &project_grid_id(&state)).unwrap();
    let start = [grid.x + grid.width - 2.0, grid.y + grid.height - 2.0];
    let end = [grid.x - 32.0, grid.y - 32.0];
    let expected = tree
        .iter()
        .filter_map(|(_, node)| {
            let index: usize = node.name.strip_prefix("ProjItem_")?.parse().ok()?;
            let rect = node.computed_rect;
            (rect.x < start[0]
                && rect.x + rect.width > grid.x
                && rect.y < start[1]
                && rect.y + rect.height > grid.y)
                .then(|| state.disk_entries[index].path.clone())
        })
        .collect::<std::collections::HashSet<_>>();
    assert!(expected.len() > 8 && expected.len() < state.disk_entries.len());
    input.cursor_px = start;
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &tree,
        &mut state,
        &mut app,
        None,
    );
    assert!(marquee::active(&state));
    input.handle_cursor_moved(end[0], end[1], Some(&tree), &mut state, &mut app);
    assert_eq!(selection::count(&state), 0);
    let preview = panel(&state, 570.0, 250.0);
    assert!(find_rect(&preview, "ProjectGrid::marquee").is_some());
    assert_eq!(
        hover_name(&preview, start[0], start[1]),
        project_grid_id(&state)
    );
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Released,
        &preview,
        &mut state,
        &mut app,
        None,
    );
    assert_eq!(
        selection::ordered_paths(&state)
            .into_iter()
            .collect::<std::collections::HashSet<_>>(),
        expected
    );
    assert!(!marquee::active(&state));
    assert_eq!(state.selected_asset.as_ref(), Some(&first));
    assert_eq!(
        state.locked_asset.as_ref().map(|asset| &asset.path),
        Some(&first)
    );

    selection::single(&state, Cursor::Asset(first.clone()));
    for (modifiers, paths) in [
        (ModifiersState::SHIFT, vec![first.clone(), second.clone()]),
        (ModifiersState::CONTROL, vec![first.clone()]),
        (
            ModifiersState::CONTROL | ModifiersState::SHIFT,
            vec![first.clone(), second.clone()],
        ),
        (ModifiersState::empty(), vec![second.clone()]),
    ] {
        let tree = panel(&state, 570.0, 250.0);
        let tile = find_rect(&tree, "ProjItem_1").unwrap();
        input.modifiers = modifiers;
        input.cursor_px = [tile.x - 2.0, tile.y - 2.0];
        input.handle_mouse_button(
            MouseButton::Left,
            ElementState::Pressed,
            &tree,
            &mut state,
            &mut app,
            None,
        );
        assert!(marquee::active(&state));
        input.handle_cursor_moved(
            tile.x + 12.0,
            tile.y + 12.0,
            Some(&tree),
            &mut state,
            &mut app,
        );
        input.handle_mouse_button(
            MouseButton::Left,
            ElementState::Released,
            &tree,
            &mut state,
            &mut app,
            None,
        );
        assert_eq!(selection::ordered_paths(&state), paths);
    }
    assert_eq!(state.selected_asset.as_ref(), Some(&second));
    assert_eq!(state.project_keyboard_cursor, Some(Cursor::Asset(second)));
    assert!(!selection::has_foreign_target(&state));
    assert_eq!(state.locked_asset.as_ref().map(|asset| &asset.path), Some(&first));
}

#[test]
fn project_marquee_cancels_on_escape_focus_loss_and_refresh_and_ignores_non_grid_hits() {
    use crate::{
        controls::EditorInputController,
        project_panel::{marquee, selection},
    };
    use winit::event::{ElementState, MouseButton};
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.project_two_column = true;
    state.project_zoom = 54.0;
    state.disk_entries = (0..24)
        .map(|i| asset(root.join(format!("asset-{i:02}.png"))))
        .collect();
    state.asset_index = state.disk_entries.clone();
    let first = state.disk_entries[0].path.clone();
    let mut input = EditorInputController::default();
    let mut app = crate::build_editor_app(true);
    for cause in 0..3 {
        let tree = panel(&state, 700.0, 250.0);
        selection::single(&state, Cursor::Asset(first.clone()));
        let grid = find_rect(&tree, &project_grid_id(&state)).unwrap();
        input.cursor_px = [grid.x + 2.0, grid.y + 2.0];
        input.handle_mouse_button(
            MouseButton::Left,
            ElementState::Pressed,
            &tree,
            &mut state,
            &mut app,
            None,
        );
        assert!(marquee::active(&state));
        input.handle_cursor_moved(
            grid.x + 165.0,
            grid.y + 92.0,
            Some(&tree),
            &mut state,
            &mut app,
        );
        match cause {
            0 => input.route_key(
                crate::keyboard::EditorKeyInput {
                    code: Some(KeyCode::Escape),
                    pressed: true,
                    repeat: false,
                    text: None,
                },
                &mut state,
                &mut app,
                None,
            ),
            1 => input.handle_window_focus_lost(&mut state, &mut app),
            _ => state.asset_index_revision = state.asset_index_revision.wrapping_add(1),
        }
        input.handle_mouse_button(
            MouseButton::Left,
            ElementState::Released,
            &tree,
            &mut state,
            &mut app,
            None,
        );
        assert!(!marquee::active(&state));
        assert_eq!(selection::count(&state), if cause == 2 { 0 } else { 1 });
    }

    let tree = panel(&state, 700.0, 250.0);
    let divider = find_rect(&tree, crate::project_panel::split::ID).unwrap();
    input.cursor_px = [divider.x + divider.width * 0.5, divider.y + 10.0];
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &tree,
        &mut state,
        &mut app,
        None,
    );
    assert!(state.project_split.dragging() && !marquee::active(&state));
    state.project_split.cancel();
    let item = find_rect(&tree, "ProjItem_0").unwrap();
    input.cursor_px = [item.x + item.width * 0.5, item.y + item.height * 0.5];
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &tree,
        &mut state,
        &mut app,
        None,
    );
    assert!(matches!(
        input.active_drag,
        Some(crate::controls::ActiveDrag::SpriteAsset { .. })
    ));
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Released,
        &tree,
        &mut state,
        &mut app,
        None,
    );
    assert!(!marquee::active(&state));

    let mut covered = panel(&state, 700.0, 250.0);
    let grid = find_rect(&covered, &project_grid_id(&state)).unwrap();
    let popup = covered.spawn(
        "ActivePopoverMenu",
        me_ui::WidgetKind::Panel,
        me_ui::UiStyle {
            width: Some(45.0),
            height: Some(45.0),
            absolute_pos: Some([grid.x, grid.y]),
            popup: true,
            ..Default::default()
        },
    );
    covered.add_child(covered.root().unwrap(), popup);
    covered.compute_layout(700.0, 250.0);
    input.cursor_px = [grid.x + 2.0, grid.y + 2.0];
    assert_eq!(
        hover_name(&covered, input.cursor_px[0], input.cursor_px[1]),
        "ActivePopoverMenu"
    );
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &covered,
        &mut state,
        &mut app,
        None,
    );
    assert!(!marquee::active(&state));

    state.project_zoom = ZOOM_MIN;
    let list = panel(&state, 700.0, 250.0);
    let grid = find_rect(&list, &project_grid_id(&state)).unwrap();
    input.cursor_px = [grid.x + 2.0, grid.y + 2.0];
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &list,
        &mut state,
        &mut app,
        None,
    );
    assert!(!marquee::active(&state));
}

#[test]
fn thumbnail_lookahead_visits_nearest_rows_first_and_respects_view_changes() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.disk_entries = (0..128).map(|i| asset(root.join(format!("{i}.jpg")))).collect();
    let set_view = |columns, backward| {
        let mut layout = Layout::new(&state, None, columns);
        layout.first_visible = 3;
        layout.past_visible = 5;
        layout.backward = backward;
        *state.project_rows.0.borrow_mut() = Some(layout);
    };
    let ahead = |state: &EditorState| {
        let mut paths = Vec::new();
        adjacent_assets(state, |entry| paths.push(entry.path.clone()));
        paths
    };
    let paths = |range: std::ops::Range<usize>| range.map(|i| root.join(format!("{i}.jpg"))).collect::<Vec<_>>();
    set_view(8, false);
    assert_eq!(ahead(&state), paths(40..56));
    set_view(8, true);
    assert_eq!(ahead(&state), [paths(16..24), paths(8..16)].concat());
    set_view(9, false);
    assert_eq!(ahead(&state), paths(45..61));
    set_view(16, false);
    assert_eq!(ahead(&state), paths(80..90));
    set_view(1, false);
    assert_eq!(ahead(&state), paths(5..9));
    state.current_dir = root.join("elsewhere");
    assert!(ahead(&state).is_empty());
}
