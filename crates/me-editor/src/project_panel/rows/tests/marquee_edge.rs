use super::*;
use crate::{
    controls::EditorInputController,
    project_panel::{marquee, selection},
};
use winit::event::{ElementState, MouseButton};

const HEIGHT: f32 = 250.0;

fn hold_edge(state: &mut EditorState, tree: &mut UiTree, width: f32, frames: usize) {
    for _ in 0..frames {
        // No additional pointer events. As in the native frame loop, advance
        // from the painted tree and re-layout before the next frame or release.
        marquee::advance(Some(tree), state, 0.05);
        assert!(marquee::active(state));
        *tree = panel(state, width, HEIGHT);
    }
}

#[test]
fn project_marquee_edge_reverse_shrinks_pages_and_ctrl_toggles_only_once() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.project_two_column = false;
    state.project_zoom = 54.0;
    state.disk_entries = (0..200)
        .map(|i| asset(root.join(format!("asset-{i:03}.png"))))
        .collect();
    state.asset_index = state.disk_entries.clone();
    let first = state.disk_entries[0].path.clone();
    state.selected_asset = Some(first.clone());
    selection::single(&state, Cursor::Asset(first.clone()));
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    input.modifiers = ModifiersState::CONTROL;
    let width = 570.0;
    let mut tree = panel(&state, width, HEIGHT);
    let grid = find_rect(&tree, &project_grid_id(&state)).unwrap();
    let tile = find_rect(&tree, "ProjItem_1").unwrap();
    let columns = tree
        .iter()
        .filter(|(_, n)| n.name.starts_with("ProjItem_") && n.computed_rect.y == tile.y)
        .count();
    assert!(columns > 2);
    input.cursor_px = [grid.x + 2.0, grid.y + 2.0];
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &tree,
        &mut state,
        &mut app,
        None,
    );
    input.handle_cursor_moved(
        grid.x + grid.width - 2.0,
        grid.y + grid.height - 1.0,
        Some(&tree),
        &mut state,
        &mut app,
    );
    hold_edge(&mut state, &mut tree, width, 20);
    let peak = state.project_scroll;
    assert!(peak > grid.height * 2.0);
    assert!(find_rect(&tree, "ProjItem_0").is_none());
    let high = tree
        .iter()
        .filter_map(|(_, n)| n.name.strip_prefix("ProjItem_")?.parse::<usize>().ok())
        .min()
        .unwrap();
    // Narrow the rectangle to two columns and pull it back by over a page.
    let x = tile.x + tile.width * 0.5;
    input.handle_cursor_moved(x, grid.y + 1.0, Some(&tree), &mut state, &mut app);
    hold_edge(&mut state, &mut tree, width, 9);
    assert!(state.project_scroll < peak - grid.height && state.project_scroll > grid.height);
    let y = grid.y + grid.height * 0.5;
    input.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
    let still = state.project_scroll;
    hold_edge(&mut state, &mut tree, width, 2);
    assert_eq!(state.project_scroll, still);
    assert_eq!(selection::count(&state), 1);
    let last = tree
        .iter()
        .filter_map(|(_, n)| {
            let i = n.name.strip_prefix("ProjItem_")?.parse::<usize>().ok()?;
            (n.computed_rect.y < y && n.computed_rect.x < x).then_some(i)
        })
        .max()
        .unwrap();
    assert!(last < high && last >= columns * 3);
    assert!(selection::highlighted(
        &state,
        &Cursor::Asset(state.disk_entries[last].path.clone())
    ));
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Released,
        &tree,
        &mut state,
        &mut app,
        None,
    );
    let expected = (1..=last)
        .filter(|i| *i % columns < 2)
        .map(|i| state.disk_entries[i].path.clone())
        .collect::<Vec<_>>();
    assert_eq!(selection::ordered_paths(&state), expected);
    assert_eq!(state.selected_asset, Some(first));
    assert!(selection::has_foreign_target(&state));
    assert!(!marquee::active(&state));
}

#[test]
fn project_marquee_edge_upward_shift_keeps_slice_identity_across_virtual_pages() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let sheet = root.join("sheet.png");
    let tail = root.join("tail.png");
    let mut state = EditorState::for_project(dir.path().into(), root);
    state.project_two_column = true;
    state.project_zoom = 54.0;
    state.disk_entries = vec![asset(sheet.clone()), asset(tail.clone())];
    state.asset_index = state.disk_entries.clone();
    let guid = me_base::AssetGuid::from_hash(b"marquee-sheet");
    state.project_sprite_sources.insert(
        sheet.clone(),
        crate::asset_db::ProjectSpriteSource {
            index: 0,
            guid,
            slices: (1..=100)
                .map(|id| me_asset::SpriteSlice {
                    id: id * 7,
                    name: format!("slice-{id}"),
                    rect_px: [0, 0, 8, 8],
                    pivot: None,
                    border: None,
                })
                .collect(),
        },
    );
    state.expanded_project_sprites.insert(guid);
    selection::single(&state, Cursor::Asset(tail.clone()));
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    input.modifiers = ModifiersState::SHIFT;
    state.project_scroll = 900.0;
    let width = 720.0;
    let mut tree = panel(&state, width, HEIGHT);
    let grid = find_rect(&tree, &project_grid_id(&state)).unwrap();
    let start = grid.y + grid.height - 2.0;
    let end = grid.y + 1.0;
    let last = tree
        .iter()
        .filter_map(|(_, n)| {
            let id = n.name.strip_prefix("ProjSlice_0-")?.parse::<u32>().ok()?;
            (n.computed_rect.y < start).then_some(id)
        })
        .max()
        .unwrap();
    input.cursor_px = [grid.x + 2.0, start];
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &tree,
        &mut state,
        &mut app,
        None,
    );
    input.handle_cursor_moved(
        grid.x + grid.width - 2.0,
        end,
        Some(&tree),
        &mut state,
        &mut app,
    );
    hold_edge(&mut state, &mut tree, width, 16);
    let first = tree
        .iter()
        .filter_map(|(_, n)| {
            let id = n.name.strip_prefix("ProjSlice_0-")?.parse::<u32>().ok()?;
            (n.computed_rect.y + n.computed_rect.height > end).then_some(id)
        })
        .min()
        .unwrap();
    assert!(first + 7 * 12 < last);
    assert_eq!(selection::count(&state), 1);
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Released,
        &tree,
        &mut state,
        &mut app,
        None,
    );
    assert!(selection::highlighted(&state, &Cursor::Asset(tail)));
    let slice = |slice_id| Cursor::Slice {
        path: sheet.clone(),
        key: me_asset::SpriteKey { guid, slice_id },
    };
    for id in (first..=last).step_by(7) {
        assert!(selection::highlighted(&state, &slice(id)));
    }
    assert_eq!(selection::count(&state), ((last - first) / 7) as usize + 2);
    assert_eq!(state.project_keyboard_cursor, Some(slice(last)));
    assert!(selection::has_foreign_target(&state));
}

#[test]
fn project_marquee_edge_cancel_after_scroll_keeps_prior_target() {
    let dir = crate::project_panel::tests::stage();
    let root = dir.path().join("assets");
    let mut state = EditorState::for_project(dir.path().into(), root.clone());
    state.disk_entries = (0..120)
        .map(|i| asset(root.join(format!("asset-{i:03}.png"))))
        .collect();
    state.asset_index = state.disk_entries.clone();
    let prior = state.disk_entries[119].path.clone();
    let mut app = crate::build_editor_app(true);
    let width = 720.0;
    for cause in 0..5 {
        let mut input = EditorInputController::default();
        state.project_two_column = true;
        state.project_zoom = 54.0;
        state.project_scroll = 0.0;
        let mut tree = panel(&state, width, HEIGHT);
        selection::single(&state, Cursor::Asset(prior.clone()));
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
        input.handle_cursor_moved(
            grid.x + 140.0,
            grid.y + grid.height,
            Some(&tree),
            &mut state,
            &mut app,
        );
        hold_edge(&mut state, &mut tree, width, 8);
        assert!(state.project_scroll > grid.height);
        match cause {
            0 => project_key(&mut state, &mut app, KeyCode::Escape),
            1 => input.handle_window_focus_lost(&mut state, &mut app),
            2 => state.project_two_column = false,
            3 => state.project_zoom = ZOOM_MIN,
            _ => tree = panel(&state, width + 100.0, HEIGHT),
        }
        marquee::advance(Some(&tree), &mut state, 0.05);
        assert!(!marquee::active(&state));
        input.handle_mouse_button(
            MouseButton::Left,
            ElementState::Released,
            &tree,
            &mut state,
            &mut app,
            None,
        );
        assert_eq!(selection::ordered_paths(&state), vec![prior.clone()]);
    }
}
