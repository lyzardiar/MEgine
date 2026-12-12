use super::*;
use crate::{
    controls_ctx::{hover_name, route_wheel_scroll},
    project_panel::{ZOOM_MIN, build_project_body, project_grid_id},
    workspace::find_rect,
};
use me_ui::UiTree;
use winit::event::MouseScrollDelta;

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
