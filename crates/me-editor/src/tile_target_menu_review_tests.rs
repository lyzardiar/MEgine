use super::*;
use crate::control_actions::handle_unity_command;
use me_scene::SceneName;

fn dispatch(id: &str, state: &mut EditorState, app: &mut App) {
    assert!(handle_unity_command(id, state, app, None), "{id}");
}

fn target_menu(state: &EditorState, app: &App) -> Vec<MenuEntry> {
    assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
    assert_eq!(state.canvas_picker.as_deref(), Some("TilePaletteTarget"));
    crate::inspector_2d_actions::picker_entries(state, app)
}

fn layers_on_page(entries: &[MenuEntry]) -> Vec<&str> {
    entries.iter().filter_map(|entry| match entry {
        MenuEntry::Item { id, .. } if id.starts_with("TilePaletteLayer_") => Some(id.as_str()),
        _ => None,
    }).collect()
}

fn contains(entries: &[MenuEntry], expected: &str) -> bool {
    entries.iter().any(|entry| matches!(entry, MenuEntry::Item { id, .. } if id == expected))
}

fn make_layer(app: &mut App, name: String, parent: Entity) -> Entity {
    app.world.spawn((SceneName(name), ParentEntity(parent), LocalTransform::IDENTITY, Tilemap::default())).id()
}

#[test]
fn unity_wave2_tile_target_picker_pages_keep_previous_target_and_reveal_invalid_layer() {
    let (_project, mut state, mut app) = editor();
    state.scene_is_2d = true;
    open(&mut state);
    let root = app.world.spawn(SceneName("Maps".into())).id();
    let rect = app.world.spawn((
        SceneName("Ground".into()), ParentEntity(root), Grid2D::default(), WorldTransform::IDENTITY,
    )).id();
    let invalid = app.world.spawn((
        SceneName("Upper".into()), ParentEntity(root),
        Grid2D { layout: GridLayout2D::HexagonalPointyTop, cell_size: [0.0, 1.0] },
        WorldTransform::IDENTITY,
    )).id();
    let entities: Vec<_> = (0..11).map(|i| {
        make_layer(&mut app, format!("Layer {i:02}"), if i < 5 { rect } else { invalid })
    }).collect();
    let ids: Vec<_> = entities.iter().map(|layer| format!("TilePaletteLayer_{}", layer.to_bits())).collect();
    let layer_ids: Vec<_> = ids.iter().map(String::as_str).collect();
    state.select_entity(Some(entities[0]), &app);
    assert_eq!(state.tile_palette.target_layer(&app.world), Some(entities[0]));
    assert!(activate_tool(&mut state, &app, TileTool::Pick));
    state.collapsed_nodes.extend([root.to_bits(), invalid.to_bits(), crate::panels::SCENE_ROOT_KEY]);
    let undo = app.world.resource::<TransactionLog>().undo_len();

    dispatch("TilePaletteTarget", &mut state, &mut app);
    let first = target_menu(&state, &app);
    assert_eq!(layers_on_page(&first), &layer_ids[..10]);
    assert_eq!(first.iter().filter(|entry| matches!(entry, MenuEntry::Separator)).count(), 1);
    assert!(matches!(&first[0], MenuEntry::Item { label, checked: true, .. } if label == "[Rect] Maps / Ground / Layer 00"));
    assert!(!contains(&first, "TileTargetPrevious"));
    assert!(contains(&first, "TileTargetNext"));
    state.tile_palette.picker_focus = Some("TileTargetNext".into());
    dispatch("TileTargetNext", &mut state, &mut app);
    assert!(state.tile_palette.picker_focus.is_none());
    let second = target_menu(&state, &app);
    assert_eq!(layers_on_page(&second), &layer_ids[10..]);
    assert!(!second.iter().any(|entry| matches!(entry, MenuEntry::Separator)));
    assert!(contains(&second, "TileTargetPrevious"));
    assert!(!contains(&second, "TileTargetNext"));
    assert!(matches!(&second[0], MenuEntry::Item { label, shortcut, enabled: true, checked: false, .. }
        if label == "[Hex P] Maps / Upper / Layer 10" && shortcut == INVALID_SIZE));
    assert_eq!(state.selected, Some(entities[0]));
    state.tile_palette.picker_focus = Some("TileTargetPrevious".into());
    dispatch("TileTargetPrevious", &mut state, &mut app);
    assert!(state.tile_palette.picker_focus.is_none());
    assert_eq!(layers_on_page(&target_menu(&state, &app)), &layer_ids[..10]);
    assert_eq!(state.tile_palette.target_layer(&app.world), Some(entities[0]));

    dispatch("TileTargetNext", &mut state, &mut app);
    assert_eq!(state.tile_palette.active_tool(), Some(TileTool::Pick));
    dispatch(&ids[10], &mut state, &mut app);
    assert_eq!(state.selected, Some(entities[10]));
    for expanded in [root.to_bits(), invalid.to_bits(), crate::panels::SCENE_ROOT_KEY] {
        assert!(!state.collapsed_nodes.contains(&expanded));
    }
    assert_eq!(state.tile_palette.inactive_target.get(), Some(entities[10]));
    assert!(state.status_message.contains("Grid cell sizes must be finite and positive"));
    assert_eq!(state.tile_palette.target_layer(&app.world), None);
    assert_eq!(state.tile_palette.active_tool(), None);
    assert_eq!(state.tile_brush.target(), None);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), undo);
}

#[test]
fn unity_wave2_tile_target_picker_empty_consumes_navigation_without_creating_layer() {
    let (_project, mut state, mut app) = editor();
    let grid = app.world.spawn((SceneName("Empty Grid".into()), Grid2D::default())).id();
    state.select_entity(Some(grid), &app);
    let before = app.world.entities().len();
    dispatch("TilePaletteTarget", &mut state, &mut app);
    let empty = target_menu(&state, &app);
    assert!(matches!(empty.as_slice(), [MenuEntry::Item { id, label, enabled: false, .. }]
        if id == "TileTargetEmpty" && label == "No Tilemap in this scene"));
    assert!(picker_key(&mut state, &mut app, KeyCode::ArrowDown, false));
    assert!(state.tile_palette.picker_focus.is_none());
    assert!(picker_key(&mut state, &mut app, KeyCode::Enter, false));
    assert!(!handle_unity_command("TileTargetEmpty", &mut state, &mut app, None));
    assert_eq!(state.selected, Some(grid));
    assert_eq!(state.tile_palette.target_layer(&app.world), None);
    assert_eq!(app.world.entities().len(), before);
}

#[test]
fn unity_wave2_tile_target_picker_rejects_entity_without_tilemap_component() {
    let (_project, mut state, mut app) = editor();
    let grid = app.world.spawn((Grid2D::default(), WorldTransform::IDENTITY)).id();
    let stable = make_layer(&mut app, "Stable".into(), grid);
    let removed = make_layer(&mut app, "Removed".into(), grid);
    state.select_entity(Some(stable), &app);
    dispatch("TilePaletteTarget", &mut state, &mut app);
    let stale = format!("TilePaletteLayer_{}", removed.to_bits());
    assert!(contains(&target_menu(&state, &app), &stale));
    app.world.entity_mut(removed).remove::<Tilemap>();
    assert!(app.world.entities().contains(removed));
    dispatch(&stale, &mut state, &mut app);
    assert_eq!(state.selected, Some(stable));
    assert_eq!(state.tile_palette.target_layer(&app.world), Some(stable));
    assert!(!contains(&target_menu(&state, &app), &stale));
}

#[test]
fn unity_wave2_tile_target_previous_uses_displayed_page_after_layer_list_shrinks() {
    let (_project, mut state, mut app) = editor();
    let grid = app.world.spawn((Grid2D::default(), WorldTransform::IDENTITY)).id();
    let layers: Vec<_> = (0..21).map(|i| make_layer(&mut app, format!("Layer {i:02}"), grid)).collect();
    dispatch("TilePaletteTarget", &mut state, &mut app);
    dispatch("TileTargetNext", &mut state, &mut app);
    dispatch("TileTargetNext", &mut state, &mut app);
    assert_eq!(state.tile_palette.layer_page, 2);
    for &removed in &layers[11..] {
        app.world.entity_mut(removed).remove::<Tilemap>();
    }
    let shrunk = target_menu(&state, &app);
    let last = format!("TilePaletteLayer_{}", layers[10].to_bits());
    assert_eq!(layers_on_page(&shrunk), [last.as_str()]);
    assert!(contains(&shrunk, "TileTargetPrevious"));
    dispatch("TileTargetPrevious", &mut state, &mut app);
    let first = target_menu(&state, &app);
    assert_eq!(state.tile_palette.layer_page, 0);
    assert_eq!(layers_on_page(&first).len(), 10);
    assert!(!contains(&first, "TileTargetPrevious"));
    assert!(contains(&first, "TileTargetNext"));
}
