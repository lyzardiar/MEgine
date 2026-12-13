use super::*;

#[test]
fn tile_palette_isometric_creation_target_and_recovery() {
    let (_project, mut state, mut app) = editor();
    let mut input = EditorInputController::default();
    open(&mut state);
    let tree = panel(&state, &app, 200.0, 520.0);
    click(&mut input, &tree, "TilePaletteCreate::icon", &mut state, &mut app);
    assert_eq!(state.canvas_picker.as_deref(), Some(CREATE));
    key(&mut input, KeyCode::ArrowDown, ModifiersState::empty(), &mut state, &mut app);
    key(&mut input, KeyCode::End, ModifiersState::empty(), &mut state, &mut app);
    assert!(picker_focused(&state, ISO));
    key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
    let iso = state.selected.unwrap();
    let grid = parent_grid(&app.world, iso).unwrap();
    let expected = Grid2D { layout: GridLayout2D::Isometric, cell_size: [1.0, 0.5] };
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&expected));
    assert_eq!(state.tile_palette.target_layer(&app.world), Some(iso));
    assert_eq!(state.focus_panel, FocusPanel::Scene);
    assert!(state.scene_is_2d && state.dock.is_tab_active(ID));
    assert!(state.tile_palette.active_tool().is_none() && state.tile_brush.mode().is_none());
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);

    command(ISO, &mut state, &mut app);
    let extra = state.selected.unwrap();
    assert_eq!(parent_grid(&app.world, extra), Some(grid));
    state.selected = None;
    command(CREATE, &mut state, &mut app);
    assert_eq!(parent_grid(&app.world, state.selected.unwrap()), Some(grid));
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&expected));

    state.select_entity(None, &app);
    open(&mut state);
    command(CREATE, &mut state, &mut app);
    let mut tree = panel(&state, &app, 420.0, 520.0);
    let root = tree.root().unwrap();
    crate::menus::attach_active_popover(&mut tree, root, &mut app, &state, 420.0, 520.0);
    tree.compute_layout(420.0, 520.0);
    click(&mut input, &tree, RECT, &mut state, &mut app);
    let rect_layer = state.selected.unwrap();
    assert_eq!(app.world.get::<Grid2D>(parent_grid(&app.world, rect_layer).unwrap()), Some(&Grid2D::default()));

    let (_, guid) = source(&mut state);
    let asset = TileAsset::new(SpriteKey { guid, slice_id: 7 }, "assets/Swatches.png")
        .create(&state.project_root, "assets/Pillar.tile.ron").unwrap();
    state.refresh_assets();
    pick_tile(&mut state, Some(TileRef { tile_guid: asset.meta.guid, tile_path: asset.relative }));
    for (layer, tag) in [(rect_layer, "[Rect]"), (iso, "[Iso]")] {
        state.select_entity(Some(layer), &app);
        for width in [200.0, 420.0] {
            let tree = panel(&state, &app, width, 520.0);
            assert!(has_text(&tree, tag));
            assert_eq!(has_text(&tree, "2.00× cell H"), layer == iso);
            let controls = ["TilePaletteTarget", CREATE, "TilePalettePaint", "TilePaletteErase", "TilePalettePick", "TilePaletteBoxFill", "TilePaletteSearch"].map(|id| rect(&tree, id));
            let badge = rect(&tree, "TilePaletteTarget::badge");
            assert!(badge.x >= controls[0].x && badge.x + badge.width <= controls[0].x + controls[0].width);
            for (i, r) in controls.iter().enumerate() {
                assert!(r.width >= 20.0 && r.x >= 0.0 && r.x + r.width <= width);
                for other in &controls[..i] {
                    assert!(r.x + r.width <= other.x || other.x + other.width <= r.x || r.y + r.height <= other.y || other.y + other.height <= r.y);
                }
            }
        }
    }
    let tree = panel(&state, &app, 200.0, 520.0);
    click(&mut input, &tree, "TilePaletteBoxFill::label", &mut state, &mut app);
    assert_eq!(state.tile_palette.active_tool(), Some(TileTool::BoxFill));
    assert_eq!(state.tile_brush.mode(), Some(crate::controls::tile_brush::Mode::BoxFill));
    key(&mut input, KeyCode::ArrowLeft, ModifiersState::empty(), &mut state, &mut app);
    key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
    assert_eq!(state.tile_palette.active_tool(), Some(TileTool::Pick));
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size[1] = 0.0;
    let tree = panel(&state, &app, 200.0, 520.0);
    assert!(has_text(&tree, "[Iso]") && has_text(&tree, "Invalid Grid Cell Size"));
    assert!(state.tile_palette.active_tool().is_none());
    assert!(!activate_tool(&mut state, &app, TileTool::BoxFill));
    let entries = picker_entries(&state, &app, "TilePaletteTarget").unwrap();
    assert!(entries.iter().any(|item| matches!(item, MenuEntry::Item { label, shortcut, .. } if label.starts_with("[Iso]") && shortcut == INVALID_SIZE)));
    click(&mut input, &tree, "TilePaletteSelectGrid::label", &mut state, &mut app);
    assert_eq!(state.selected, Some(grid));
}


#[test]
fn mismatched_child_creation_reprojects_existing_tiles_in_one_reversible_edit() {
    use me_ecs::tilemap::CellCoord;
    use topology::{APPLY_LAYOUT, CANCEL_LAYOUT};

    let (_project, mut state, mut app) = editor();
    let mut input = EditorInputController::default();
    assert!(command(RECT, &mut state, &mut app));
    let layer = state.selected.unwrap();
    let grid = parent_grid(&app.world, layer).unwrap();
    let cell = CellCoord::new(-17, 16);
    // Old scenes can carry a GUID-only reference and an authored non-preset Cell Size.
    let tile = TileRef { tile_guid: me_base::AssetGuid::from_hash(b"old scene tile"), tile_path: String::new() };
    app.world.get_mut::<Tilemap>(layer).unwrap().set_tile(cell, Some(tile.clone())).unwrap();
    app.world.get_mut::<Tilemap>(layer).unwrap().order_in_layer = 17;
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size = [2.5, 1.25];
    app.tick_edit_only();

    let original = *app.world.get::<Grid2D>(grid).unwrap();
    let geometry = |app: &App| me_ecs::tilemap::layer_grid_geometry(&app.world, layer).unwrap();
    let original_center = geometry(&app).cell_world_center(cell).unwrap();
    let assert_existing = |app: &App| {
        let map = app.world.get::<Tilemap>(layer).unwrap();
        assert_eq!(map.occupied_count(), 1);
        assert_eq!(map.tile_at(cell), Some(&tile));
        let scene = app.world.resource::<me_render::ExtractedScene>();
        let rendered = scene.tilemaps.layers.iter().find(|entry| entry.entity == layer).unwrap();
        assert_eq!(rendered.tile_at(cell), Some(&tile));
        assert!(rendered.visible && rendered.issue.is_none());
        rendered.sort_key
    };
    let sort_key = assert_existing(&app);
    let history = app.world.resource::<TransactionLog>().undo_len();
    let entities = app.world.entities().len();
    state.scene_dirty = false;

    assert!(command(ISO, &mut state, &mut app));
    assert_eq!(state.canvas_picker.as_deref(), Some(CREATE));
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&original));
    assert_eq!(app.world.entities().len(), entities);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    let tree = crate::workspace::layout_published_workspace(&mut app, &state, 1200.0, 800.0);
    assert!(has_text(&tree, "Existing layers will use the new layout"));
    click(&mut input, &tree, CANCEL_LAYOUT, &mut state, &mut app);
    assert_eq!(state.open_menu, OpenMenu::None);
    assert!(state.tile_palette.layout_creation.is_none());
    assert!(!state.scene_dirty);
    assert_eq!(state.selected, Some(layer));
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&original));
    assert_eq!(app.world.entities().len(), entities);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);

    // A stale Continue action must not apply a different Grid's settings.
    assert!(command(ISO, &mut state, &mut app));
    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size[0] = 3.0;
    let tree = crate::workspace::layout_published_workspace(&mut app, &state, 1200.0, 800.0);
    click(&mut input, &tree, APPLY_LAYOUT, &mut state, &mut app);
    assert_eq!(app.world.get::<Grid2D>(grid).unwrap().layout, original.layout);
    assert_eq!(app.world.get::<Grid2D>(grid).unwrap().cell_size, [3.0, 1.25]);
    assert_eq!(app.world.entities().len(), entities);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);
    *app.world.get_mut::<Grid2D>(grid).unwrap() = original;

    assert!(command(ISO, &mut state, &mut app));
    key(&mut input, KeyCode::End, ModifiersState::empty(), &mut state, &mut app);
    assert!(picker_focused(&state, APPLY_LAYOUT));
    key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
    let added = state.selected.unwrap();
    assert_ne!(added, layer);
    assert_eq!(parent_grid(&app.world, added), Some(grid));
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&Grid2D { layout: GridLayout2D::Isometric, ..original }));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history + 1);
    assert_eq!(assert_existing(&app), sort_key);
    let changed_center = geometry(&app).cell_world_center(cell).unwrap();
    assert_ne!(changed_center, original_center);
    assert_eq!(geometry(&app).world_to_cell(changed_center), Some(cell));

    key(&mut input, KeyCode::KeyZ, ModifiersState::CONTROL, &mut state, &mut app);
    assert!(app.world.get_entity(added).is_err());
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&original));
    assert_eq!(geometry(&app).cell_world_center(cell), Some(original_center));
    assert_eq!(geometry(&app).world_to_cell(original_center), Some(cell));
    assert_eq!(assert_existing(&app), sort_key);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);

    key(&mut input, KeyCode::KeyY, ModifiersState::CONTROL, &mut state, &mut app);
    assert_eq!(app.world.query::<&Tilemap>().iter(&app.world).count(), 2);
    assert_eq!(geometry(&app).cell_world_center(cell), Some(changed_center));
    assert_eq!(assert_existing(&app), sort_key);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history + 1);
}

#[test]
fn scene_brush_works_with_palette_closed_and_valid_pick_binds_paint_without_authoring() {
    use me_ecs::tilemap::CellCoord;

    let (_project, mut state, mut app) = editor();
    let mut input = EditorInputController::default();
    let (_, guid) = source(&mut state);
    let tile = TileAsset::new(SpriteKey { guid, slice_id: 7 }, "assets/Swatches.png")
        .create(&state.project_root, "assets/Picked.tile.ron").unwrap();
    state.refresh_assets();
    let reference = TileRef { tile_guid: tile.meta.guid, tile_path: tile.relative };
    command(RECT, &mut state, &mut app);
    let layer = state.selected.unwrap();
    let cell = CellCoord::new(-2, -1);
    app.world.get_mut::<Tilemap>(layer).unwrap().set_tile(cell, Some(reference.clone())).unwrap();
    app.tick_edit_only();
    state.dock.main = me_ui::DockNode::Tabs { active: 0, tabs: vec![me_ui::DockTab::new("scene_view", "Scene", true)] };
    state.cam_target = me_base::Vec3::ZERO;
    state.cam_distance = 20.0;
    state.scene_dirty = false;
    assert!(!state.dock.is_tab_present(ID));
    let history = app.world.resource::<TransactionLog>().undo_len();

    let tree = crate::workspace::layout_published_workspace(&mut app, &state, 1200.0, 800.0);
    click(&mut input, &tree, "SceneTileBrush_Pick", &mut state, &mut app);
    assert!(!state.dock.is_tab_present(ID));
    assert_eq!(state.tile_palette.active_tool(), Some(TileTool::Pick));
    assert_eq!(state.focus_panel, FocusPanel::Scene);
    let tree = crate::workspace::layout_published_workspace(&mut app, &state, 1200.0, 800.0);
    let scene = rect(&tree, "scene_view");
    let camera = state.build_scene_camera(scene.width.round().max(64.0) / scene.height.round().max(64.0));
    let world = me_ecs::tilemap::layer_grid_geometry(&app.world, layer).unwrap().cell_world_center(cell).unwrap();
    let clip = camera.proj * camera.view * world.extend(1.0);
    input.cursor_px = [
        scene.x + scene.width * (1.0 + clip.x / clip.w) * 0.5,
        scene.y + scene.height * (1.0 - clip.y / clip.w) * 0.5,
    ];
    assert_eq!(crate::controls_ctx::hover_name(&tree, input.cursor_px[0], input.cursor_px[1]), "scene_view");
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, &tree, &mut state, &mut app, None);
    }

    assert_eq!(state.tile_palette.target_layer(&app.world), Some(layer));
    assert_eq!(state.tile_palette.selected_tile(&state), Some(reference.clone()));
    assert_eq!(state.tile_brush.tile(), Some(&reference));
    assert_eq!(state.tile_palette.active_tool(), Some(TileTool::Paint));
    assert_eq!(state.tile_brush.mode(), Some(TileTool::Paint.brush_mode()));
    assert_eq!(app.world.get::<Tilemap>(layer).unwrap().tile_at(cell), Some(&reference));
    assert_eq!(app.world.get::<Tilemap>(layer).unwrap().occupied_count(), 1);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);
}
