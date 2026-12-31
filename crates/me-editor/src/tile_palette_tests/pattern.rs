use super::*;
use me_ecs::tilemap::{CellCoord, layer_grid_geometry};

fn drag(input: &mut EditorInputController, state: &mut EditorState, app: &mut App, path: &[[i32; 2]]) {
    let mut tree = UiTree::new();
    let root = crate::viewport_tabs::build_scene_pane(&mut tree, app, state, 1200.0, 640.0);
    tree.set_root(root);
    tree.compute_layout(1200.0, 640.0);
    let scene = rect(&tree, "scene_view");
    let camera = state.build_scene_camera(scene.width.round() / scene.height.round());
    let grid = layer_grid_geometry(&app.world, state.tile_brush.target().unwrap()).unwrap();
    let history = app.world.resource::<TransactionLog>().undo_len();
    for (index, &[x, y]) in path.iter().enumerate() {
        let world = grid.cell_world_center(CellCoord::new(x, y)).unwrap();
        let clip = camera.proj * camera.view * world.extend(1.0);
        let x = scene.x + scene.width * (1.0 + clip.x / clip.w) * 0.5;
        let y = scene.y + scene.height * (1.0 - clip.y / clip.w) * 0.5;
        input.handle_cursor_moved(x, y, Some(&tree), state, app);
        if index == 0 { input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, state, app, None); }
        assert!(state.tile_brush.captured());
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    }
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, state, app, None);
}

#[test]
fn palette_copy_transform_stamp_and_random_share_one_patch_per_drag() {
    let (_project, mut state, mut app) = editor();
    let mut input = EditorInputController::default();
    let (_, guid) = source(&mut state);
    let [a, b, c] = ["A", "B", "C"].map(|name| {
        let tile = TileAsset::new(SpriteKey { guid, slice_id: 7 }, "assets/Swatches.png")
            .create(&state.project_root, &format!("assets/{name}.tile.ron")).unwrap();
        TileRef { tile_guid: tile.meta.guid, tile_path: tile.relative }
    });
    state.refresh_assets();
    command(RECT, &mut state, &mut app);
    let layer = state.selected.unwrap();
    for (x, y, tile) in [(-3, -3, &a), (-2, -3, &b), (-3, -2, &c), (0, 1, &a)] {
        app.world.get_mut::<Tilemap>(layer).unwrap().set_tile(CellCoord::new(x, y), Some(tile.clone())).unwrap();
    }
    app.tick_edit_only();
    state.cam_target = me_base::Vec3::ZERO;
    state.cam_distance = 20.0;
    state.scene_dirty = false;
    open(&mut state);
    let history = app.world.resource::<TransactionLog>().undo_len();
    let button = |name: &str, input: &mut EditorInputController, state: &mut EditorState, app: &mut App| {
        let tree = panel(state, app, 200.0, 420.0);
        let r = rect(&tree, name);
        assert!(r.x >= 0.0 && r.x + r.width <= 200.0);
        click(input, &tree, name, state, app);
    };
    button("TilePaletteBucket", &mut input, &mut state, &mut app);
    assert_eq!(state.tile_palette.active_tool(), Some(TileTool::Bucket));
    assert!(!activate_tool(&mut state, &app, TileTool::Random));
    button("TilePaletteCopy", &mut input, &mut state, &mut app);
    drag(&mut input, &mut state, &mut app, &[[-3, -3], [-2, -2]]);
    assert_eq!(state.tile_brush.stamp_size(), 3);
    assert_eq!(state.tile_palette.active_tool(), Some(TileTool::Stamp));
    for name in ["TilePaletteRotate", "TilePaletteFlipX", "TilePaletteFlipY", "TilePaletteStamp"] {
        button(name, &mut input, &mut state, &mut app);
    }
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);
    drag(&mut input, &mut state, &mut app, &[[1, 0]]);
    let at = |app: &App, x, y| app.world.get::<Tilemap>(layer).unwrap().tile_at(CellCoord::new(x, y)).cloned();
    for (x, y, expected) in [(1, 0, &a), (1, 1, &b), (0, 0, &c), (0, 1, &a)] {
        assert_eq!(at(&app, x, y).as_ref(), Some(expected));
    }
    assert_eq!(state.undo(&mut app).as_deref(), Some("Stamp Tiles"));
    assert_eq!(app.world.get::<Tilemap>(layer).unwrap().occupied_count(), 4);
    drag(&mut input, &mut state, &mut app, &[[0, 1], [1, 1]]);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history + 1);
    assert_eq!(at(&app, 0, 1), Some(c.clone()));
    assert_eq!(state.undo(&mut app).as_deref(), Some("Stamp Tiles"));
    assert_eq!(at(&app, 0, 1), Some(a.clone()));
    button("TilePaletteRandom", &mut input, &mut state, &mut app);
    drag(&mut input, &mut state, &mut app, &[[-8, 4], [8, 4], [-8, 4]]);
    let row = |app: &App| (-8..=8).map(|x| at(app, x, 4).unwrap()).collect::<Vec<_>>();
    let painted = row(&app);
    assert!(painted.iter().all(|tile| [&a, &b, &c].contains(&tile)));
    assert!(painted.windows(2).any(|pair| pair[0] != pair[1]));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history + 1);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Random Paint Tiles"));
    assert_eq!(app.world.get::<Tilemap>(layer).unwrap().occupied_count(), 4);
    assert_eq!(state.redo(&mut app).as_deref(), Some("Random Paint Tiles"));
    assert_eq!(row(&app), painted);
    fs::remove_file(state.project_root.join(&b.tile_path)).unwrap();
    state.refresh_assets();
    assert_eq!(state.tile_brush.stamp_size(), 0);
    assert_eq!(state.tile_palette.active_tool(), None);
    assert_eq!(state.tile_brush.mode(), None);
    assert!(!activate_tool(&mut state, &app, TileTool::Stamp));
}
