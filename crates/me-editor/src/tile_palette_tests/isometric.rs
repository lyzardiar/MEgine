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

    command(RECT, &mut state, &mut app);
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
