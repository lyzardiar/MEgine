//! Offscreen controls and authoring checks. These tests only compute layout and route input.

use super::*;
use crate::{controls::EditorInputController, keyboard::EditorKeyInput, theme_ext::pk};
use me_asset::{AssetMeta, ImporterKind, SpriteMode, SpriteSlice, TileAsset};
use me_scene::TransactionLog;
use me_ui::{UiRect, WidgetKind};
use std::{fs, path::PathBuf};
use winit::{event::{ElementState, MouseButton}, keyboard::ModifiersState};

struct Project(PathBuf);
impl Drop for Project { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

fn editor() -> (Project, EditorState, App) {
    let nonce = format!("{}-{:?}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/tile-palette-tests").join(nonce);
    fs::create_dir_all(root.join("assets")).unwrap();
    let root = root.canonicalize().unwrap();
    let state = EditorState::for_project(root.clone(), root.join("assets"));
    (Project(root), state, crate::build_editor_app(true))
}

fn panel(state: &EditorState, app: &App, w: f32, h: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build(&mut tree, app, state, w, h);
    tree.set_root(root);
    tree.compute_layout(w, h);
    tree
}

fn rect(tree: &UiTree, name: &str) -> UiRect { crate::workspace::find_rect(tree, name).unwrap_or_else(|| panic!("missing {name}")) }
fn has_text(tree: &UiTree, needle: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains(needle)))
}

fn click(input: &mut EditorInputController, tree: &UiTree, name: &str, state: &mut EditorState, app: &mut App) {
    let r = rect(tree, name);
    input.cursor_px = [r.x + r.width * 0.5, r.y + r.height * 0.5];
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, tree, state, app, None);
    }
}

fn key(input: &mut EditorInputController, code: KeyCode, modifiers: ModifiersState, state: &mut EditorState, app: &mut App) {
    input.modifiers = modifiers;
    for pressed in [true, false] {
        input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, state, app, None);
    }
}

fn source(state: &mut EditorState) -> (PathBuf, me_base::AssetGuid) {
    let rel = "assets/Swatches.png";
    let path = state.project_root.join(rel);
    image::RgbaImage::from_pixel(4, 4, image::Rgba([35, 64, 220, 255])).save(&path).unwrap();
    let mut meta = AssetMeta::for_path(rel, ImporterKind::Sprite);
    meta.sprite.mode = SpriteMode::Multiple;
    meta.sprite.next_slice_id = 8;
    meta.sprite.slices.push(SpriteSlice { id: 7, name: "Blue".into(), rect_px: [0, 0, 2, 2], pivot: None, border: None });
    meta.write(&path).unwrap();
    state.refresh_assets();
    (path, meta.guid)
}

#[test]
fn tile_palette_creation_and_repair_use_one_transaction_each() {
    let (_project, mut state, mut app) = editor();
    assert!(command("CreateTilemapBtn", &mut state, &mut app));
    let base = state.selected.unwrap();
    let grid = app.world.get::<ParentEntity>(base).unwrap().0;
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&Grid2D::default()));
    assert_eq!(app.world.get::<LocalTransform>(base), Some(&LocalTransform::IDENTITY));
    assert_eq!(state.focus_panel, FocusPanel::Scene);
    assert!(state.scene_is_2d && state.dock.is_tab_active(ID));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);

    state.select_entity(Some(grid), &app);
    assert!(state.tile_palette.target_layer(&app.world).is_none());
    command("CreateTilemapBtn", &mut state, &mut app);
    let front = state.selected.unwrap();
    assert_eq!(app.world.get::<ParentEntity>(front).unwrap().0, grid);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 2);
    state.undo(&mut app).unwrap();
    assert!(app.world.get::<Tilemap>(front).is_none());
    state.redo(&mut app).unwrap();
    assert_eq!(app.world.query::<&Tilemap>().iter(&app.world).count(), 2);

    let cell = me_ecs::tilemap::CellCoord::new(-1, 0);
    let tile = TileRef { tile_guid: me_base::AssetGuid::from_hash(b"fixture tile"), tile_path: "assets/Fixture.tile.ron".into() };
    app.world.get_mut::<Tilemap>(base).unwrap().set_tile(cell, Some(tile.clone())).unwrap();
    app.world.get_mut::<LocalTransform>(base).unwrap().translation[0] = 2.0;
    state.select_entity(Some(base), &app);
    assert!(matches!(layer_problem(&app.world, base), Some(LayerProblem::NonUnitTransform)));
    assert!(crate::inspector_tilemap::command("TilemapResetLocalTransform", &mut state, &mut app));
    assert_eq!(app.world.get::<LocalTransform>(base), Some(&LocalTransform::IDENTITY));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 3);
    assert!(state.tile_palette.target_layer(&app.world).is_none());
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<LocalTransform>(base).unwrap().translation[0], 2.0);
    assert_eq!(app.world.get::<Tilemap>(base).unwrap().tile_at(cell), Some(&tile));

    state.select_entity(Some(grid), &app);
    for (draft, expected) in [("NaN", 1.0), ("0", 1.0), ("-1", 1.0), ("2.5", 2.5)] {
        assert!(crate::inspector_tilemap::command("CanvasEdit_TileGridCellX", &mut state, &mut app));
        state.numeric_draft = draft.into();
        assert!(crate::inspector_tilemap::commit_field(&mut state, &mut app));
        assert_eq!(app.world.get::<Grid2D>(grid).unwrap().cell_size, [expected, 1.0]);
    }

    state.select_entity(Some(base), &app);
    crate::inspector_tilemap::command("TilemapResetLocalTransform", &mut state, &mut app);
    state.select_entity(Some(base), &app);
    assert!(activate_tool(&mut state, &app, TileTool::Erase));
    state.enter_play_mode(&mut app);
    assert!(state.tile_palette.active_tool().is_none());
    assert!(!activate_tool(&mut state, &app, TileTool::Erase));
    assert!(has_text(&panel(&state, &app, 420.0, 260.0), EDIT_ONLY));
    state.exit_play_mode(&mut app);
    let restored = state.selected.unwrap();
    assert_eq!(app.world.get::<Tilemap>(restored).unwrap().tile_at(cell), Some(&tile));
    assert!(state.tile_palette.active_tool().is_none());
    assert!(activate_tool(&mut state, &app, TileTool::Erase));
}

#[test]
fn tile_palette_asset_pair_selection_conflict_and_recovery() {
    let (_project, mut state, mut app) = editor();
    let (sprite, guid) = source(&mut state);
    crate::control_actions::inspect_asset(&mut state, sprite.clone());
    assert!(project_entry(&state).is_some());
    command("AssetCreateTileBtn", &mut state, &mut app);
    state.tile_palette.create.as_mut().unwrap().name = "Whole".into();
    command("TileCreateConfirm", &mut state, &mut app);
    let whole = state.assets_root.join("Whole.tile.ron");
    let whole_ref = state.tile_palette.chosen.clone().unwrap();
    assert_eq!(TileAsset::load(&whole).unwrap().sprite_key(), me_asset::SpriteKey { guid, slice_id: 0 });
    assert!(AssetMeta::sidecar_path(&whole).is_file());

    assert!(crate::sprite_importer::handle_command("SpriteEditorOpenBtn", &mut state, &mut app));
    state.sprite_import.as_mut().unwrap().selected_slice = 7;
    command("SpriteSliceCreateTileBtn", &mut state, &mut app);
    command("TileCreateConfirm", &mut state, &mut app);
    let blue = state.assets_root.join("Blue.tile.ron");
    let blue_ref = state.tile_palette.chosen.clone().unwrap();
    assert_eq!(TileAsset::load(&blue).unwrap().sprite_key(), me_asset::SpriteKey { guid, slice_id: 7 });
    let meta = AssetMeta::sidecar_path(&blue);
    let original = fs::read(&blue).unwrap();
    let sidecar = fs::read(&meta).unwrap();
    assert_ne!(whole_ref.tile_guid, blue_ref.tile_guid);
    command("AssetCreateTileBtn", &mut state, &mut app);
    state.tile_palette.create.as_mut().unwrap().name = "Blue".into();
    command("TileCreateConfirm", &mut state, &mut app);
    assert!(state.tile_palette.create.as_ref().unwrap().error.as_ref().unwrap().contains("already exists"));
    assert_eq!(fs::read(&blue).unwrap(), original);
    assert_eq!(fs::read(&meta).unwrap(), sidecar);
    assert_eq!(state.tile_palette.chosen.as_ref(), Some(&blue_ref));
    command("TileCreateCancel", &mut state, &mut app);
    command("TilePalettePing", &mut state, &mut app);
    assert_eq!(state.selected_asset.as_ref(), Some(&blue));

    fs::remove_file(&blue).unwrap();
    state.refresh_assets();
    pick_tile(&mut state, Some(blue_ref.clone()));
    assert!(state.tile_palette.selected_tile(&state).is_none());
    let errors = state.tile_palette.reported_errors.len();
    pick_tile(&mut state, None);
    pick_tile(&mut state, Some(blue_ref.clone()));
    assert_eq!(state.tile_palette.reported_errors.len(), errors);
    fs::write(&blue, &original).unwrap();
    state.refresh_assets();
    assert_eq!(state.tile_palette.selected_tile(&state), Some(blue_ref));
    assert!(state.tile_palette.reported_errors.is_empty());
    let moved = state.assets_root.join("Moved.tile.ron");
    fs::rename(&blue, &moved).unwrap();
    fs::rename(&meta, AssetMeta::sidecar_path(&moved)).unwrap();
    state.refresh_assets();
    assert_eq!(state.tile_palette.selected_tile(&state).unwrap().tile_path, "assets/Moved.tile.ron");
    command("TilePalettePing", &mut state, &mut app);
    assert_eq!(state.selected_asset.as_ref(), Some(&moved));

    let atlas_path = state.assets_root.join("Fixture.spriteatlas.ron");
    let atlas = me_asset::SpriteAtlas { entries: vec![me_asset::SpriteAtlasEntry::Sprite { guid, path: "assets/Swatches.png".into(), slice_id: 7 }], ..Default::default() };
    atlas.write(&atlas_path).unwrap();
    AssetMeta::for_path("assets/Fixture.spriteatlas.ron", ImporterKind::SpriteAtlas).write(&atlas_path).unwrap();
    me_asset::bake_sprite_atlases(&state.project_root, false).unwrap();
    let sprites = me_asset::SpriteAssetIndex::scan(&state.project_root).unwrap();
    let catalog = me_asset::SpriteAtlasCatalog::open(&state.project_root, &sprites).unwrap();
    let (manifest, slice) = catalog.lookup(me_asset::SpriteKey { guid, slice_id: 7 }).unwrap();
    let page = catalog.page_path(manifest, slice.page_index).unwrap();
    let page_bytes = fs::read(&page).unwrap();
    fs::remove_file(&page).unwrap();
    state.refresh_assets();
    open(&mut state);
    assert!(has_text(&panel(&state, &app, 420.0, 400.0), "Source Sprite fallback"));
    assert!(state.tile_palette.selected_tile(&state).is_some());
    fs::write(page, page_bytes).unwrap();
    state.refresh_assets();
    assert!(!has_text(&panel(&state, &app, 420.0, 400.0), "Source Sprite fallback"));
}

#[test]
fn tile_palette_geometry_focus_and_hit_routing() {
    let (_project, mut state, mut app) = editor();
    let (sprite, _) = source(&mut state);
    crate::control_actions::inspect_asset(&mut state, sprite);
    command("AssetCreateTileBtn", &mut state, &mut app);
    command("TileCreateConfirm", &mut state, &mut app);
    let guid = state.tile_palette.chosen.as_ref().unwrap().tile_guid;
    let tile = format!("TilePaletteTile_{guid}");
    command("CreateTilemapBtn", &mut state, &mut app);
    open(&mut state);
    let mut input = EditorInputController::default();
    for width in [200.0, 259.0, 260.0, 419.0, 420.0, 880.0] {
        let tree = panel(&state, &app, width, 235.0);
        let target = rect(&tree, "TilePaletteTarget");
        let add = rect(&tree, "TilePaletteCreate");
        let paint = rect(&tree, "TilePalettePaint");
        let search = rect(&tree, "TilePaletteSearch");
        let list = rect(&tree, &tile);
        assert_eq!(paint.y == target.y, width >= 420.0);
        assert!(search.y > paint.y && target.x + target.width <= add.x);
        assert_eq!(list.height, if width >= 420.0 { 50.0 } else { 22.0 });
        for bounds in [target, add, paint, search, list] { assert!(bounds.x >= 0.0 && bounds.x + bounds.width <= width); }
        click(&mut input, &tree, "TilePaletteTarget::icon", &mut state, &mut app);
        assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
        state.close_menus();
        let thumb = rect(&tree, &format!("{tile}::thumbnail"));
        assert_eq!(crate::controls_ctx::hover_name(&tree, thumb.x + 2.0, thumb.y + 2.0), tile);
    }

    state.tile_palette.focus = None;
    let expected = ["TilePaletteTarget", "TilePaletteCreate", "TilePalettePaint", "TilePaletteSearch", &tile];
    for name in expected {
        let _ = panel(&state, &app, 200.0, 130.0);
        key(&mut input, KeyCode::Tab, ModifiersState::empty(), &mut state, &mut app);
        assert_eq!(state.tile_palette.focus.as_deref(), Some(name));
    }
    let tree = panel(&state, &app, 200.0, 130.0);
    let row = tree.iter().find(|(_, node)| node.name == tile).unwrap().1;
    assert_eq!(row.style.border_color, pk::PINK);
    assert!(row.computed_rect.y + row.computed_rect.height <= 130.0);
    key(&mut input, KeyCode::Tab, ModifiersState::empty(), &mut state, &mut app);
    let tree = panel(&state, &app, 200.0, 130.0);
    assert_eq!(state.tile_palette.focus.as_deref(), Some("TilePalettePing"));
    assert!(state.tile_palette.scroll.get() > 0.0 && rect(&tree, "TilePalettePing").y + 22.0 <= 130.0);
    key(&mut input, KeyCode::Tab, ModifiersState::SHIFT, &mut state, &mut app);
    key(&mut input, KeyCode::Space, ModifiersState::SHIFT, &mut state, &mut app);
    assert_eq!(state.dock.maximized.as_ref().unwrap().id, ID);
    key(&mut input, KeyCode::Space, ModifiersState::SHIFT, &mut state, &mut app);
    assert!(state.dock.maximized.is_none());
    key(&mut input, KeyCode::Tab, ModifiersState::SHIFT, &mut state, &mut app);
    assert_eq!(state.focused_input, FocusedInput::TilePaletteSearch);
    input.handle_ime_commit("no match 瓦片", &mut state);
    let tree = panel(&state, &app, 200.0, 245.0);
    assert!(has_text(&tree, "No matching Tiles") && has_text(&tree, "Selected tile is filtered"));
    click(&mut input, &tree, "TilePaletteClearFilter", &mut state, &mut app);
    assert!(state.tile_palette.search.is_empty());
    assert_eq!(state.tile_palette.chosen.as_ref().unwrap().tile_guid, guid);
}
