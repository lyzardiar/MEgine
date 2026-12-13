use super::*;
use crate::{
    controls::EditorInputController,
    controls_ctx::{hover_name, route_wheel_scroll},
    kit::ROW_H,
    project_panel::{ZOOM_MIN, build_project_body, tests::stage},
    state::{AssetFavorite, DiskAssetEntry, EditorLayout, FocusPanel},
    theme_ext::pk,
    workspace::{find_rect, layout_published_workspace},
};
use me_app::App;
use me_ui::UiTree;
use std::fs;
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

fn folder_row(state: &EditorState, folder: &Path) -> String {
    let index = state.asset_index.iter().position(|entry| entry.path == folder).unwrap();
    format!("ProjDir_{index}")
}

fn assert_visible_folder(tree: &UiTree, state: &EditorState, folder: &Path, fill: [f32; 4]) {
    let name = folder_row(state, folder);
    let row = tree.iter().map(|(_, node)| node).find(|node| node.name == name).unwrap();
    let pane = find_rect(tree, "ProjectFolders").unwrap();
    let rect = row.computed_rect;
    assert!(rect.y >= pane.y && rect.y + rect.height <= pane.y + pane.height + 0.01);
    let [x, y] = point(tree, &name);
    assert_eq!(hover_name(tree, x, y), name);
    assert_eq!(row.style.fill_color, fill);
}

fn click_workspace_control(id: &str, tree: &UiTree, state: &mut EditorState, app: &mut App) {
    let rect = find_rect(tree, id).unwrap();
    let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    assert_eq!(hover_name(tree, x, y), id);
    let mut input = EditorInputController::default();
    input.handle_cursor_moved(x, y, Some(tree), state, app);
    for event in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, event, tree, state, app, None);
    }
}

#[test]
fn project_workspace_keeps_open_folder_in_view_until_the_user_scrolls() {
    const WIDTH: f32 = 1600.0;
    const TALL: f32 = 900.0;
    const SHORT: f32 = 480.0;

    let stage = stage();
    let root = stage.path().join("assets");
    for i in 0..80 {
        fs::create_dir(root.join(format!("Folder_{i:02}"))).unwrap();
    }
    let parent = root.join("Folder_60");
    let folder = parent.join("Textures");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("Example.txt");
    fs::write(&file, b"Project asset").unwrap();
    let mut state = EditorState::for_project(stage.path().to_owned(), root.clone());
    state.apply_layout(EditorLayout::Default);
    state.project_zoom = ZOOM_MIN;
    state.focus_panel = FocusPanel::Project;
    let mut app = crate::build_editor_shell_app(true);

    let two_columns = layout_published_workspace(&mut app, &state, WIDTH, TALL);
    click_workspace_control("ProjColumnsToggle", &two_columns, &mut state, &mut app);
    state.navigate_to_subdir("Folder_60/Textures");
    let one_column = layout_published_workspace(&mut app, &state, WIDTH, TALL);
    assert!(find_rect(&one_column, "ProjectFolders").is_none());
    assert!(find_rect(&one_column, "ProjItem_0").is_some());
    click_workspace_control("ProjColumnsToggle", &one_column, &mut state, &mut app);
    let tall = layout_published_workspace(&mut app, &state, WIDTH, TALL);
    assert_visible_folder(&tall, &state, &folder, pk::SEL);
    let initial_scroll = state.project_folders.scroll.get();
    assert!(initial_scroll > 0.0);

    let short = layout_published_workspace(&mut app, &state, WIDTH, SHORT);
    assert_visible_folder(&short, &state, &folder, pk::SEL);
    let short_scroll = state.project_folders.scroll.get();
    assert!(short_scroll > initial_scroll);
    for i in 0..12 {
        fs::create_dir(root.join(format!("Before_{i:02}"))).unwrap();
    }
    state.refresh_assets();
    let reordered = layout_published_workspace(&mut app, &state, WIDTH, SHORT);
    assert_visible_folder(&reordered, &state, &folder, pk::SEL);
    assert!(state.project_folders.scroll.get() > short_scroll);

    crate::project_panel::hit::locate_reference(&mut state, &mut app, file.clone());
    let located = layout_published_workspace(&mut app, &state, WIDTH, SHORT);
    assert_eq!(state.selected_asset.as_ref(), Some(&file));
    assert!(find_rect(&located, "ProjItem_0").is_some());
    assert_visible_folder(&located, &state, &folder, pk::SEL_UNFOCUSED);
    click_workspace_control("ProjectPathUp", &located, &mut state, &mut app);
    let up = layout_published_workspace(&mut app, &state, WIDTH, SHORT);
    assert_eq!(state.current_dir, parent);
    assert_visible_folder(&up, &state, &parent, pk::SEL);

    let pane = find_rect(&up, "ProjectFolders").unwrap();
    route_wheel_scroll(
        [pane.x + 60.0, pane.y + ROW_H * 0.5],
        MouseScrollDelta::LineDelta(0.0, 999.0),
        Some(&up),
        &mut state,
        &mut app,
    );
    fs::create_dir(root.join("Before_12")).unwrap();
    state.refresh_assets();
    for height in [SHORT, TALL, SHORT] {
        let manual = layout_published_workspace(&mut app, &state, WIDTH, height);
        assert_eq!(state.project_folders.scroll.get(), 0.0);
        assert!(find_rect(&manual, &folder_row(&state, &parent)).is_none());
        assert!(find_rect(&manual, "ProjFavHeader").is_some());
    }
    let manual = layout_published_workspace(&mut app, &state, WIDTH, SHORT);
    click_workspace_control("ProjectPathBack", &manual, &mut state, &mut app);
    let back = layout_published_workspace(&mut app, &state, WIDTH, SHORT);
    assert_visible_folder(&back, &state, &folder, pk::SEL);
}

#[test]
fn project_folder_reveal_follows_navigation_once_even_when_the_tree_was_hidden() {
    let stage = stage();
    let root = stage.path().join("assets");
    for i in 0..48 {
        std::fs::create_dir(root.join(format!("Folder_{i:02}"))).unwrap();
    }
    let leaf = root.join("Folder_38").join("Textures");
    std::fs::create_dir(&leaf).unwrap();
    let mut state = EditorState::for_project(stage.path().into(), root.clone());
    let mut app = crate::build_editor_shell_app(true);
    let id = |path: &Path| {
        let index = state.asset_index.iter().position(|entry| entry.path == path).unwrap();
        format!("ProjDir_{index}")
    };
    let target = id(&leaf);
    let first = id(&root.join("Folder_00"));
    state.open_folder(root.join("Folder_00"));
    state.navigate_to_subdir("Folder_38/Textures");
    assert!(find_rect(&panel(&state, 230.0, 160.0), "ProjectFolders").is_none());
    let visible = panel(&state, 800.0, 160.0);
    let cursor = point(&visible, &target);
    assert_eq!(hover_name(&visible, cursor[0], cursor[1]), target);
    let offset = state.project_folders.scroll.get();
    state.open_folder(leaf.clone());
    panel(&state, 800.0, 160.0);
    assert_eq!(state.project_folders.scroll.get(), offset);
    route_wheel_scroll(
        cursor,
        MouseScrollDelta::LineDelta(0.0, 999.0),
        Some(&visible),
        &mut state,
        &mut app,
    );
    assert!(find_rect(&panel(&state, 800.0, 160.0), &target).is_none());
    assert_eq!(state.project_folders.scroll.get(), 0.0);
    for (command, expected) in [("ProjectPathBack", &first), ("ProjectPathForward", &target)] {
        assert!(crate::project_panel::pathnav::command(command, &mut state, &mut app));
        let current = panel(&state, 800.0, 160.0);
        let [x, y] = point(&current, expected);
        assert_eq!(hover_name(&current, x, y), *expected);
    }
    assert_eq!(state.current_dir, leaf);
}

#[test]
fn project_folder_reveal_waits_for_the_index_and_respects_a_manual_scroll() {
    let stage = stage();
    let root = stage.path().join("assets");
    let mut state = EditorState::for_project(stage.path().into(), root.clone());
    for (i, manual) in [false, true].into_iter().enumerate() {
        let folder = root.join(format!("New_{i}"));
        std::fs::create_dir(&folder).unwrap();
        state.open_folder(folder);
        let before = panel(&state, 800.0, 100.0);
        let count = state.project_folders.rebuilds.get();
        panel(&state, 800.0, 100.0);
        assert_eq!(state.project_folders.rebuilds.get(), count);
        if manual {
            route_wheel_scroll(
                [60.0, 30.0],
                MouseScrollDelta::LineDelta(0.0, 999.0),
                Some(&before),
                &mut state,
                &mut crate::build_editor_shell_app(true),
            );
        }
        state.refresh_assets();
        let after = panel(&state, 800.0, 100.0);
        assert_eq!(find_rect(&after, &format!("ProjDir_{i}")).is_some(), !manual);
    }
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

    // A separately drawn Assets pane has its own position and a much shorter range.
    state.assets_scroll = ROW_H;
    crate::panels::set_scroll_max(&state, 1, ROW_H * 2.0);
    let mut app = crate::build_editor_app(true);
    route_wheel_scroll(
        [60.0, 30.0],
        MouseScrollDelta::LineDelta(0.0, -10_000.0),
        Some(&first),
        &mut state,
        &mut app,
    );
    assert_eq!(state.project_folders.scroll.get(), state.project_folders.scroll_max.get());
    assert_eq!(state.assets_scroll, ROW_H);
    assert_eq!(state.scroll_max.get()[1], ROW_H * 2.0);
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
fn expanded_directory_cache_reuses_ten_thousand_folders_across_scroll_and_refresh() {
    let stage = stage();
    let root = stage.path().join("assets");
    let mut state = EditorState::for_project(stage.path().to_owned(), root.clone());
    for i in 0..5_000 {
        let path = root.join(format!("Parent_{i:04}"));
        state.asset_index.push(entry(path.clone(), true));
        state.expanded_dirs.insert(path);
    }
    for i in 0..5_000 {
        let path = state.asset_index[i].path.clone();
        state.asset_children.insert(path.clone(), vec![5000 + i]);
        state.asset_index.push(entry(path.join("Child"), true));
    }
    state
        .asset_children
        .insert(root.clone(), (0..5000).collect());
    state.refresh_disk_entries();
    state.asset_index_revision += 1;
    let rows = state.project_folders.rows(&state);
    assert_eq!(rows.len(), 10_001);
    assert_eq!(
        &rows[..5],
        &[
            (None, 0),
            (Some(0), 1),
            (Some(5000), 2),
            (Some(1), 1),
            (Some(5001), 2)
        ]
    );
    drop(rows);

    // Exercise the actual folder renderer at widely separated offsets. The last
    // parent has the same number of painted nodes as the first, with no rebuild.
    for start in [9usize, 1_009, 5_009, 9_999] {
        state.project_folders.scroll.set(start as f32 * ROW_H);
        let mut tree = UiTree::new();
        let height = ROW_H * 5.0 + 2.0;
        let pane = crate::project_panel::build_folder_pane(&mut tree, &state, 124.0, height);
        tree.set_root(pane);
        tree.compute_layout(124.0, height);
        let first_parent = (start - 9) / 2;
        assert!(find_rect(&tree, &format!("ProjDir_{first_parent}")).is_some());
        assert_eq!(tree.get(pane).unwrap().children.len(), 5);
        assert_eq!(state.project_folders.rebuilds.get(), 1);
    }

    state.expanded_dirs.remove(&root.join("Parent_0000"));
    assert_eq!(state.project_folders.rows(&state).len(), 10_000);
    assert!(!state.expanded_dirs.remove(&root.join("Parent_0000")));
    assert_eq!(state.project_folders.rows(&state).len(), 10_000);
    assert_eq!(state.project_folders.rebuilds.get(), 2);

    state.asset_children.get_mut(&root).unwrap().swap(0, 1);
    state.asset_index_revision += 1;
    assert_eq!(
        &state.project_folders.rows(&state)[..4],
        &[(None, 0), (Some(1), 1), (Some(5001), 2), (Some(0), 1)]
    );
    assert_eq!(state.project_folders.rebuilds.get(), 3);

    state.project_folders.scroll.set(0.0);
    state.project_favorite = Some(AssetFavorite::AllModels);
    let pane = panel(&state, 800.0, 244.0);
    assert!(find_rect(&pane, "Fav_Models").is_some());
    assert!(find_rect(&pane, "ProjDir_1").is_some());
    assert_eq!(state.project_folders.rebuilds.get(), 3);
}

#[test]
fn narrow_deep_folder_keeps_its_label_and_chevron_clickable_after_scroll() {
    let stage = stage();
    let root = stage.path().join("assets");
    let mut path = root.clone();
    for _ in 0..12 {
        path.push("directory");
    }
    let leaf = path.join("child");
    std::fs::create_dir_all(&leaf).unwrap();
    let mut state = EditorState::for_project(stage.path().to_owned(), root.clone());
    for ancestor in path.ancestors().filter(|p| p.starts_with(&root)).skip(1) {
        state.expanded_dirs.insert(ancestor.to_owned());
    }
    let index = state.asset_index.iter().position(|e| e.path == path).unwrap();
    let row = format!("ProjDir_{index}");
    let fold = format!("AssetFold_{index}");
    // Anchor the viewport above the target so expanding it keeps the row in view.
    state.project_folders.scroll.set(17.0 * ROW_H);
    let size = (343.0, ROW_H * 6.0 + 2.0);
    let mut app = crate::build_editor_app(true);
    let mut controls = EditorInputController::default();
    for click in 0..2 {
        let tree = panel(&state, size.0, size.1);
        let pane = find_rect(&tree, "ProjectFolders").unwrap();
        let label = find_rect(&tree, &format!("{row}::lbl")).unwrap();
        let pos = [label.x + 3.0, label.y + label.height * 0.5];
        assert!(pane.contains(pos[0], pos[1]));
        assert_eq!(hover_name(&tree, pos[0], pos[1]), row);
        controls.cursor_px = pos;
        if click == 1 {
            // Register a preceding press now so slow layout or debug builds do
            // not turn this into two disjoint single clicks.
            state.last_click = Some((row.clone(), std::time::Instant::now()));
        }
        for event in [ElementState::Pressed, ElementState::Released] {
            controls.handle_mouse_button(MouseButton::Left, event, &tree, &mut state, &mut app, None);
        }
        assert_eq!(state.current_dir, path);
        assert!(state.expanded_dirs.contains(&path));
    }
    let tree = panel(&state, size.0, size.1);
    let arrow = find_rect(&tree, &fold).unwrap();
    controls.cursor_px = [arrow.x + arrow.width * 0.5, arrow.y + arrow.height * 0.5];
    assert_eq!(hover_name(&tree, controls.cursor_px[0], controls.cursor_px[1]), fold);
    for event in [ElementState::Pressed, ElementState::Released] {
        controls.handle_mouse_button(MouseButton::Left, event, &tree, &mut state, &mut app, None);
    }
    assert!(!state.expanded_dirs.contains(&path));
    assert_eq!(state.current_dir, path);
}
