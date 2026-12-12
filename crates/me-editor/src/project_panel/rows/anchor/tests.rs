use super::*;
use crate::{
    control_actions::route_dynamic_click,
    controls::EditorInputController,
    project_panel::{build_project_body, project_grid_id, split},
    state::{AssetFavorite, DiskAssetEntry},
};
use me_ui::UiRect;
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta},
    keyboard::ModifiersState,
};

fn stage() -> (me_project::StagingDir, EditorState) {
    let stage = crate::project_panel::tests::stage();
    let root = stage.path().join("assets");
    let mut state = EditorState::for_project(stage.path().to_owned(), root.clone());
    state.project_two_column = false;
    state.project_zoom = 72.0;
    state.disk_entries = (0..20_000)
        .map(|n| {
            let name = format!("Texture-{n:05}.png");
            DiskAssetEntry {
                path: root.join(&name),
                name,
                is_dir: false,
                ext: "png".into(),
            }
        })
        .collect();
    state.asset_index = state.disk_entries.clone();
    (stage, state)
}

fn panel(state: &EditorState, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_project_body(&mut tree, state, width, 360.0);
    tree.set_root(root);
    tree.compute_layout(width, 360.0);
    tree
}

fn visible_row(tree: &UiTree, state: &EditorState, prefix: &str) -> (String, UiRect) {
    let grid = find_named_rect(tree, &project_grid_id(state)).unwrap();
    tree.iter()
        .filter_map(|(_, node)| {
            let rect = node.computed_rect;
            (node.name.starts_with(prefix)
                && !node.name.contains("::")
                && rect.y >= grid.y
                && rect.y + rect.height <= grid.y + grid.height)
                .then(|| (node.name.clone(), rect))
        })
        .max_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)))
        .expect("a fully visible item")
}

fn inside(tree: &UiTree, state: &EditorState, name: &str) -> UiRect {
    let grid = find_named_rect(tree, &project_grid_id(state)).unwrap();
    let rect = find_named_rect(tree, name).expect("anchored item remains materialized");
    assert!(rect.y < grid.y + grid.height && rect.y + rect.height > grid.y);
    rect
}

#[test]
fn project_zoom_anchor_ctrl_wheel_uses_hovered_item_and_keeps_scrolling_from_reflow() {
    let (_stage, mut state) = stage();
    state.project_scroll = 12_400.0;
    let before = panel(&state, 800.0);
    let (id, rect) = visible_row(&before, &state, "ProjItem_");
    let mut input = EditorInputController::default();
    input.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    input.modifiers = ModifiersState::CONTROL;
    let mut app = me_app::App::new();
    for _ in 0..2 {
        // Multiple wheel events before the next redraw still refer to the same tree.
        input.handle_wheel(
            MouseScrollDelta::LineDelta(0.0, 3.0),
            Some(&before),
            &mut state,
            &mut app,
        );
    }
    assert!(state.project_zoom > 96.0);
    let after = panel(&state, 800.0);
    let item = inside(&after, &state, &id);
    let aligned_y = item.y + item.height * 0.5;
    assert!((aligned_y - input.cursor_px[1]).abs() < 4.0);

    let reflowed = state
        .project_rows
        .0
        .borrow()
        .as_ref()
        .unwrap()
        .previous_scroll;
    assert!((reflowed - state.project_scroll).abs() > 66.0);
    input.modifiers = ModifiersState::empty();
    input.handle_wheel(
        MouseScrollDelta::LineDelta(0.0, -1.0),
        Some(&after),
        &mut state,
        &mut app,
    );
    assert_eq!(state.project_scroll, reflowed + 66.0);
    let _ = panel(&state, 800.0);
    assert_eq!(
        state
            .project_rows
            .0
            .borrow()
            .as_ref()
            .unwrap()
            .previous_scroll,
        reflowed + 66.0
    );
}

#[test]
fn project_zoom_anchor_divider_grid_list_and_compact_layout_keep_visible_selection() {
    let (_stage, mut state) = stage();
    state.project_two_column = true;
    state.project_scroll = 17_500.0;
    let before = panel(&state, 900.0);
    let (id, _) = visible_row(&before, &state, "ProjItem_");
    let item = id
        .strip_prefix("ProjItem_")
        .unwrap()
        .parse::<usize>()
        .unwrap();
    state.selected_asset = Some(state.disk_entries[item].path.clone());
    let divider = find_named_rect(&before, split::ID).unwrap();
    let x = divider.x + divider.width * 0.5;
    let mut input = EditorInputController::default();
    let mut app = crate::build_editor_app(true);
    input.cursor_px = [x, 180.0];
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Pressed,
        &before,
        &mut state,
        &mut app,
        None,
    );
    assert!(state.project_split.dragging());
    for delta in [103.0, 210.0, 300.0] {
        input.handle_cursor_moved(x + delta, 180.0, Some(&before), &mut state, &mut app);
        inside(&panel(&state, 900.0), &state, &id);
    }
    input.handle_mouse_button(
        MouseButton::Left,
        ElementState::Released,
        &before,
        &mut state,
        &mut app,
        None,
    );

    route_dynamic_click("ProjZoomList", false, &mut state, &mut app, None);
    inside(&panel(&state, 900.0), &state, &id);
    route_dynamic_click("ProjZoomGrid", false, &mut state, &mut app, None);
    inside(&panel(&state, 190.0), &state, &id);
    inside(&panel(&state, 900.0), &state, &id);
    assert_eq!(
        state.selected_asset.as_ref(),
        Some(&state.disk_entries[item].path)
    );
}

#[test]
fn project_zoom_anchor_keeps_filtered_slice_and_search_change_resets_anchor() {
    let (_stage, mut state) = stage();
    state.project_favorite = Some(AssetFavorite::AllTextures);
    state.project_search = "Texture-05000".into();
    let index = 5000;
    let path = state.asset_index[index].path.clone();
    let guid = me_base::AssetGuid::from_hash(b"project-zoom-slices");
    state.project_sprite_sources.insert(
        path,
        crate::asset_db::ProjectSpriteSource {
            index,
            guid,
            slices: (1..=10_000)
                .map(|id| me_asset::SpriteSlice {
                    id,
                    name: format!("Slice {id}"),
                    rect_px: [0, 0, 8, 8],
                    pivot: None,
                    border: None,
                })
                .collect(),
        },
    );
    state.expanded_project_sprites.insert(guid);
    state.project_scroll = 40_000.0;
    let before = panel(&state, 820.0);
    let (id, rect) = visible_row(&before, &state, "ProjSlice_");
    let mut input = EditorInputController::default();
    input.cursor_px = [rect.x + 30.0, rect.y + rect.height * 0.5];
    input.modifiers = ModifiersState::CONTROL;
    let mut app = me_app::App::new();
    input.handle_wheel(
        MouseScrollDelta::LineDelta(0.0, -4.0),
        Some(&before),
        &mut state,
        &mut app,
    );
    assert_eq!(state.project_zoom, crate::project_panel::LIST_MODE_ZOOM);
    input.handle_wheel(
        MouseScrollDelta::LineDelta(0.0, -1.0),
        Some(&before),
        &mut state,
        &mut app,
    );
    let after = panel(&state, 820.0);
    inside(&after, &state, &id);

    state.project_search = "Texture-00001".into();
    state.reset_project_scroll();
    let fresh = panel(&state, 820.0);
    assert!(find_named_rect(&fresh, &id).is_none());
    inside(&fresh, &state, "ProjItem_0");
    assert_eq!(
        state
            .project_rows
            .0
            .borrow()
            .as_ref()
            .unwrap()
            .previous_scroll,
        0.0
    );
}
