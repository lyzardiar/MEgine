use super::*;
use crate::{
    controls::EditorInputController,
    controls_ctx::{hover_name, route_wheel_scroll},
    kit::ROW_H,
    project_panel::{ZOOM_MIN, build_project_body, tests::stage},
    state::{AssetFavorite, DiskAssetEntry},
    workspace::find_rect,
};
use me_ui::UiTree;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};

fn panel(state: &EditorState, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_project_body(&mut tree, state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn entry(path: PathBuf, is_dir: bool) -> DiskAssetEntry {
    DiskAssetEntry {
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        ext: if is_dir { String::new() } else { "png".into() },
        path,
        is_dir,
    }
}

fn point(tree: &UiTree, name: &str) -> [f32; 2] {
    let rect = find_rect(tree, name).unwrap();
    [rect.x + 60.0, rect.y + ROW_H * 0.5]
}

#[test]
fn project_folders_reuse_visible_layout_and_keep_files_in_the_asset_pane() {
    let stage = stage();
    let root = stage.path().join("assets");
    let mut state = EditorState::for_project(stage.path().to_owned(), root.clone());
    for i in 0..450 {
        state
            .asset_index
            .push(entry(root.join(format!("Folder_{i:04}")), true));
    }
    for i in 0..12_000 {
        state
            .asset_index
            .push(entry(root.join(format!("Image_{i:05}.png")), false));
    }
    state
        .asset_children
        .insert(root.clone(), (0..state.asset_index.len()).collect());
    let target = root.join("Folder_0449");
    std::fs::create_dir(&target).unwrap();
    let child = target.join("OnlyChild.png");
    std::fs::write(&child, []).unwrap();
    state
        .asset_children
        .insert(target, vec![state.asset_index.len()]);
    state.asset_index.push(entry(child, false));
    state.refresh_disk_entries();
    state.asset_index_revision += 1;
    state.project_zoom = ZOOM_MIN;

    let first = panel(&state, 800.0, 244.0);
    assert!(find_rect(&first, "Fav_Textures").is_some());
    assert_eq!(state.project_folders.rows(&state).len(), 451);
    assert_eq!(state.project_folders.rebuilds.get(), 1);
    // A one-column build still renders the asset browser.
    state.project_two_column = false;
    let single = panel(&state, 800.0, 244.0);
    assert!(find_rect(&single, "ProjectFolders").is_none());
    state.project_two_column = true;

    let mut app = crate::build_editor_app(true);
    route_wheel_scroll(
        [60.0, 30.0],
        MouseScrollDelta::LineDelta(0.0, -10_000.0),
        Some(&first),
        &mut state,
        &mut app,
    );
    assert_eq!(state.assets_scroll, state.scroll_max.get()[1]);
    assert_eq!(state.project_scroll, 0.0);
    let end = panel(&state, 800.0, 244.0);
    let at = point(&end, "ProjDir_449");
    assert_eq!(hover_name(&end, at[0], at[1]), "ProjDir_449");
    assert!(find_rect(&end, "ProjDir_450").is_none());
    assert!(find_rect(&end, "AssetFold_449").is_none());
    // Labels, icons and spacer children share the row's prefix.
    let rows: Vec<_> = end.iter()
        .filter_map(|(_, node)| node.name.strip_prefix("ProjDir_")?.parse::<usize>().ok())
        .collect();
    let visible = ((244.0 - 2.0) / ROW_H).floor() as usize;
    assert_eq!(rows.len(), visible);
    assert!((450 - visible..450).all(|index| rows.contains(&index)));

    state.project_search = "Image_11999".into();
    let results = panel(&state, 800.0, 244.0);
    assert_eq!(state.project_item(0).unwrap().name, "Image_11999.png");
    assert!(find_rect(&results, "ProjItem_0").is_some());
    assert!(find_rect(&results, "ProjDir_449").is_some());
    assert_eq!(state.project_folders.rebuilds.get(), 1);

    state.project_search.clear();
    let browse = panel(&state, 800.0, 244.0);
    let at = point(&browse, "ProjDir_449");
    let mut controls = EditorInputController::default();
    controls.cursor_px = at;
    for event in [ElementState::Pressed, ElementState::Released] {
        controls.handle_mouse_button(
            MouseButton::Left,
            event,
            &browse,
            &mut state,
            &mut app,
            None,
        );
    }
    assert_eq!(state.current_dir.file_name().unwrap(), "Folder_0449");
    assert_eq!(state.disk_entries[0].name, "OnlyChild.png");
    assert_eq!(state.project_folders.rows(&state).len(), 451);
}

#[test]
fn expanded_directory_cache_tracks_collapse_and_catalog_reordering() {
    let stage = stage();
    let root = stage.path().join("assets");
    let mut state = EditorState::for_project(stage.path().to_owned(), root.clone());
    for i in 0..1_200 {
        let path = root.join(format!("Parent_{i:04}"));
        state.asset_index.push(entry(path.clone(), true));
        state.expanded_dirs.insert(path);
    }
    for i in 0..1_200 {
        let path = state.asset_index[i].path.clone();
        state.asset_children.insert(path.clone(), vec![1200 + i]);
        state.asset_index.push(entry(path.join("Child"), true));
    }
    state
        .asset_children
        .insert(root.clone(), (0..1200).collect());
    state.refresh_disk_entries();
    state.asset_index_revision += 1;
    let rows = state.project_folders.rows(&state);
    assert_eq!(rows.len(), 2401);
    assert_eq!(
        &rows[..5],
        &[
            (None, 0),
            (Some(0), 1),
            (Some(1200), 2),
            (Some(1), 1),
            (Some(1201), 2)
        ]
    );
    drop(rows);

    state.expanded_dirs.remove(&root.join("Parent_0000"));
    assert_eq!(state.project_folders.rows(&state).len(), 2400);
    assert!(!state.expanded_dirs.remove(&root.join("Parent_0000")));
    assert_eq!(state.project_folders.rows(&state).len(), 2400);
    assert_eq!(state.project_folders.rebuilds.get(), 2);

    state.asset_children.get_mut(&root).unwrap().swap(0, 1);
    state.asset_index_revision += 1;
    assert_eq!(
        &state.project_folders.rows(&state)[..4],
        &[(None, 0), (Some(1), 1), (Some(1201), 2), (Some(0), 1)]
    );
    assert_eq!(state.project_folders.rebuilds.get(), 3);

    state.assets_scroll = 0.0;
    state.project_favorite = Some(AssetFavorite::AllModels);
    let pane = panel(&state, 800.0, 244.0);
    assert!(find_rect(&pane, "Fav_Models").is_some());
    assert!(find_rect(&pane, "ProjDir_1").is_some());
    assert_eq!(state.project_folders.rebuilds.get(), 3);
}
