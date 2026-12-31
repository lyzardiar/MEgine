//! Offscreen controls and authoring checks. These tests only compute layout and route input.

use super::*;
use crate::{controls::EditorInputController, keyboard::EditorKeyInput, state::ViewportTab, theme_ext::pk};
use me_asset::{AssetMeta, ImporterKind, SpriteKey, SpriteMode, SpriteSlice, TileAsset};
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

#[path = "tile_palette_tests/variants.rs"]
mod variants;
#[path = "tile_palette_tests/isometric.rs"]
mod isometric;
#[path = "tile_palette_tests/pattern.rs"]
mod pattern;

#[path = "tile_palette_tests/collider_and_refresh.rs"]
mod collider_and_refresh;

#[test]
fn scene_context_fourth_card_flips_left_and_creates_one_undoable_tilemap() {
    let (_project, mut state, mut app) = editor();
    let mut input = EditorInputController::default();
    let (width, height) = (1450.0, 900.0);
    let layout = |app: &mut App, state: &EditorState| crate::workspace::layout_published_workspace(app, state, width, height);
    for keyboard in [false, true] {
        state.dock.main = me_ui::DockNode::Tabs { active: 0, tabs: vec![me_ui::DockTab::new("scene_view", "Scene", true)] };
        state.dock.maximized = None;
        state.scene_is_2d = true;
        let tree = layout(&mut app, &state);
        let scene = rect(&tree, "scene_view");
        input.cursor_px = [scene.x + scene.width - 24.0, scene.y + scene.height * 0.35];
        for edge in [ElementState::Pressed, ElementState::Released] {
            input.handle_mouse_button(MouseButton::Right, edge, &tree, &mut state, &mut app, None);
        }
        assert_eq!(state.open_menu, OpenMenu::SceneContext);
        let point = state.scene_ctx_point_2d.expect("2D context point");
        let tree = layout(&mut app, &state);
        if keyboard {
            // Select each real row using physical navigation keys against a single frame.
            for target in ["MenuSub_scene-create", "MenuNestedSub_go-2d", "MenuBranch_2_TilemapLayout"] {
                for _ in 0..64 {
                    if state.menu_navigation.focus.as_deref() == Some(target) { break; }
                    key(&mut input, KeyCode::ArrowDown, ModifiersState::empty(), &mut state, &mut app);
                }
                assert_eq!(state.menu_navigation.focus.as_deref(), Some(target));
                key(&mut input, KeyCode::ArrowRight, ModifiersState::empty(), &mut state, &mut app);
            }
            key(&mut input, KeyCode::ArrowLeft, ModifiersState::empty(), &mut state, &mut app);
            assert_eq!(state.menu_navigation.focus.as_deref(), Some("MenuBranch_2_TilemapLayout"));
            key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
        } else {
            let row = rect(&tree, "MenuSub_scene-create");
            input.handle_cursor_moved(row.x + 12.0, row.y + 10.0, Some(&tree), &mut state, &mut app);
            let tree = layout(&mut app, &state);
            click(&mut input, &tree, "MenuNestedSub_go-2d", &mut state, &mut app);
            let tree = layout(&mut app, &state);
            let row = rect(&tree, "MenuBranch_2_TilemapLayout");
            input.handle_cursor_moved(row.x + 12.0, row.y + 10.0, Some(&tree), &mut state, &mut app);
        }
        let tree = layout(&mut app, &state);
        let mut previous_x = width;
        for card in ["ActivePopoverMenu", "ActiveSubPopoverMenu", "ActiveNestedPopoverMenu", "ActiveNestedPopoverMenu_3"] {
            let card = rect(&tree, card);
            assert!(card.x < previous_x && card.x >= 4.0 && card.x + card.width <= width);
            previous_x = card.x;
        }
        for id in [RECT, POINTY, FLAT, ISO] {
            let row = rect(&tree, id);
            assert_eq!(crate::controls_ctx::hover_name(&tree, row.x + 12.0, row.y + 10.0), id);
        }
        assert_eq!(state.scene_ctx_point_2d, Some(point));
        if keyboard {
            key(&mut input, KeyCode::End, ModifiersState::empty(), &mut state, &mut app);
            assert_eq!(state.menu_navigation.focus.as_deref(), Some(ISO));
            key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
        } else {
            click(&mut input, &tree, ISO, &mut state, &mut app);
        }
        let layer = state.selected.unwrap();
        let grid = app.world.get::<ParentEntity>(layer).unwrap().0;
        assert_eq!(app.world.get::<Grid2D>(grid).unwrap().layout, GridLayout2D::Isometric);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
        assert_ne!(state.open_menu, OpenMenu::SceneContext);
        assert!(state.scene_ctx_point_2d.is_none());
        state.undo(&mut app).unwrap();
        assert!(app.world.get_entity(layer).is_err() && app.world.get_entity(grid).is_err());
    }
}

#[test]
fn tilemap_isometric_creation_and_grid_inspector() {
    use crate::inspector_tilemap as inspector;
    use me_ecs::tilemap::CellCoord;
    let (_project, mut state, mut app) = editor();
    let mut input = EditorInputController::default();
    for name in ["Menu_GameObject", "MenuSub_go-2d", "MenuNestedSub_TilemapLayout", ISO] {
        let workspace = crate::workspace::layout_published_workspace(&mut app, &state, 1024.0, 720.0);
        click(&mut input, &workspace, name, &mut state, &mut app);
    }
    let layer = state.selected.unwrap();
    let grid = app.world.get::<ParentEntity>(layer).unwrap().0;
    let settings = Grid2D { layout: GridLayout2D::Isometric, cell_size: [1.0, 0.5] };
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&settings));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    assert!(state.scene_is_2d && state.dock.is_tab_active(ID) && state.focus_panel == FocusPanel::Scene);

    assert!(command(ISO, &mut state, &mut app));
    let added = state.selected.unwrap();
    assert_eq!(app.world.get::<ParentEntity>(added), Some(&ParentEntity(grid)));
    assert_eq!(app.world.get::<LocalTransform>(added), Some(&LocalTransform::IDENTITY));
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&settings));
    assert_eq!(state.undo(&mut app).as_deref(), Some("Add Tilemap Layer"));
    assert!(app.world.get_entity(added).is_err());

    let cell = CellCoord::new(-17, 16);
    let tile = TileRef { tile_guid: me_base::AssetGuid::from_hash(b"grid inspector tile"), tile_path: String::new() };
    app.world.get_mut::<Tilemap>(layer).unwrap().set_tile(cell, Some(tile.clone())).unwrap();
    let revision = app.world.get::<Tilemap>(layer).unwrap().chunk([-2, 1]).unwrap().revision();
    state.select_entity(Some(grid), &app);
    for draft in ["", "abc", "0.0001", "NaN", "inf", "-2"] {
        state.scene_dirty = false;
        assert!(inspector::command("CanvasEdit_TileGridCellX", &mut state, &mut app));
        state.numeric_draft = draft.into();
        assert!(inspector::commit_field(&mut state, &mut app));
        assert_eq!(app.world.get::<Grid2D>(grid), Some(&settings));
        assert!(!state.scene_dirty);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    }
    assert!(inspector::command("TileGridLayoutPickBtn", &mut state, &mut app));
    key(&mut input, KeyCode::ArrowUp, ModifiersState::empty(), &mut state, &mut app);
    key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&Grid2D { layout: GridLayout2D::Rectangular, ..settings }));
    assert!(inspector::command("TileGridApplyPresetBtn", &mut state, &mut app));
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&Grid2D::default()));
    assert_eq!(state.undo(&mut app).as_deref(), Some("Apply Grid Preset"));
    assert_eq!(state.undo(&mut app).as_deref(), Some("Set Grid Layout"));

    app.world.get_mut::<Grid2D>(grid).unwrap().cell_size = [0.0, -1.0];
    let mut tree = UiTree::new();
    let root = crate::inspector_panel::build_inspector(&mut tree, &app, &state, 200.0, 720.0);
    tree.set_root(root);
    tree.compute_layout(200.0, 720.0);
    let controls = ["TileGridLayoutPickBtn", "CanvasEdit_TileGridCellX", "CanvasEdit_TileGridCellY", "TileGridApplyPresetBtn", "TileGridRepairPresetBtn"];
    let boxes = controls.map(|id| rect(&tree, id));
    for r in boxes {
        assert!(r.width >= 20.0 && r.x >= 0.0 && r.x + r.width <= 200.1, "{r:?}");
    }
    assert!(boxes.windows(2).all(|pair| pair[0].y + pair[0].height <= pair[1].y));
    assert!(has_text(&tree, "Diag W") && has_text(&tree, "1 occupied cells"));
    assert!(inspector::command("TileGridRepairPresetBtn", &mut state, &mut app));
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&settings));
    state.undo(&mut app).unwrap();
    assert_eq!(app.world.get::<Grid2D>(grid).unwrap().cell_size, [0.0, -1.0]);
    state.redo(&mut app).unwrap();
    let workspace = crate::workspace::layout_published_workspace(&mut app, &state, 1024.0, 720.0);
    {
        let fields = state.canvas_tab_order.borrow();
        let ordered: Vec<_> = fields.1.iter().map(|(id, _)| id.as_str()).filter(|id| id.starts_with("TileGrid")).collect();
        assert_eq!(ordered, ["TileGridLayoutPickBtn", "TileGridCellX", "TileGridCellY"]);
    }
    assert!(crate::workspace::find_rect(&workspace, "TileGridRepairPresetBtn").is_none());
    let map = app.world.get::<Tilemap>(layer).unwrap();
    assert_eq!((map.tile_at(cell), map.chunk([-2, 1]).unwrap().revision()), (Some(&tile), revision));
    assert_eq!(state.undo(&mut app).as_deref(), Some("Apply Grid Preset"));
    assert_eq!(state.undo(&mut app).as_deref(), Some("Create Grid and Tilemap"));
    assert!(app.world.get_entity(grid).is_err() && app.world.get_entity(layer).is_err());
}

#[test]
fn grid_layout_picker_keyboard_reaches_both_hex_layouts() {
    use crate::inspector_tilemap as inspector;
    let (_project, mut state, mut app) = editor();
    let mut input = EditorInputController::default();
    let layer = inspector::spawn_with_layout(&mut state, &mut app, None, GridLayout2D::Rectangular).unwrap();
    let grid = app.world.get::<ParentEntity>(layer).unwrap().0;
    state.select_entity(Some(grid), &app);
    let initial = *app.world.get::<Grid2D>(grid).unwrap();
    let initial_history = app.world.resource::<TransactionLog>().undo_len();
    let workspace = crate::workspace::layout_published_workspace(&mut app, &state, 1024.0, 720.0);
    click(&mut input, &workspace, "TileGridLayoutPickBtn", &mut state, &mut app);
    assert!(inspector::picked(&state));
    let popup = crate::workspace::layout_published_workspace(&mut app, &state, 1024.0, 720.0);
    for index in 0..4 {
        rect(&popup, &format!("CanvasPick_TileGridLayout_{index}"));
    }

    key(&mut input, KeyCode::ArrowUp, ModifiersState::empty(), &mut state, &mut app);
    assert_eq!(state.hovered, "CanvasPick_TileGridLayout_3");
    key(&mut input, KeyCode::ArrowDown, ModifiersState::empty(), &mut state, &mut app);
    assert_eq!(state.hovered, "CanvasPick_TileGridLayout_0");
    key(&mut input, KeyCode::Escape, ModifiersState::empty(), &mut state, &mut app);
    assert!(!inspector::picked(&state));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), initial_history);

    key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
    assert!(inspector::picked(&state));
    for index in 1..=2 {
        key(&mut input, KeyCode::ArrowDown, ModifiersState::empty(), &mut state, &mut app);
        assert_eq!(state.hovered, format!("CanvasPick_TileGridLayout_{index}"));
    }
    key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
    assert!(!inspector::picked(&state));
    assert_eq!(app.world.get::<Grid2D>(grid).unwrap().layout, GridLayout2D::HexagonalPointyTop);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), initial_history + 1);

    key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
    key(&mut input, KeyCode::ArrowDown, ModifiersState::empty(), &mut state, &mut app);
    key(&mut input, KeyCode::Space, ModifiersState::empty(), &mut state, &mut app);
    assert!(!inspector::picked(&state));
    assert_eq!(app.world.get::<Grid2D>(grid).unwrap().layout, GridLayout2D::HexagonalFlatTop);
    assert_eq!(state.undo(&mut app).as_deref(), Some("Set Grid Layout"));
    assert_eq!(state.undo(&mut app).as_deref(), Some("Set Grid Layout"));
    assert_eq!(app.world.get::<Grid2D>(grid), Some(&initial));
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
        assert!(search.y > paint.y);
        if width < 260.0 { assert!(target.y + target.height <= add.y && add.y + add.height <= paint.y); }
        else { assert!(target.x + target.width <= add.x); }
        assert_eq!(list.height, if width >= 420.0 { 50.0 } else { 22.0 });
        for bounds in [target, add, paint, search, list] { assert!(bounds.width >= 20.0 && bounds.x >= 0.0 && bounds.x + bounds.width <= width); }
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

mod rule_tile {
    use super::*;
    use crate::{control_actions::{handle_unity_command, inspect_asset}, rule_tile_actions as author, rule_tile_ui};
    use me_asset::{NeighborCondition, RuleSymmetry, RuleTileAsset, SpriteKey, TilingRule};

    fn dispatch(id: &str, state: &mut EditorState, app: &mut App) {
        assert!(handle_unity_command(id, state, app, None), "unhandled {id}");
    }

    fn inspector(state: &EditorState, w: f32, h: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = rule_tile_ui::build(&mut tree, state, state.selected_asset.as_deref().unwrap(), w, h);
        tree.set_root(root);
        tree.compute_layout(w, h);
        tree
    }

    fn save_rule(state: &mut EditorState, guid: me_base::AssetGuid, name: &str, rules: Vec<TilingRule>) -> me_asset::RuleTileAssetSource {
        let mut asset = RuleTileAsset::new(SpriteKey { guid, slice_id: 7 }, "assets/Swatches.png");
        asset.next_rule_id = rules.iter().map(|rule| rule.id).max().unwrap_or(0) + 1;
        asset.rules = rules;
        let source = asset.create(&state.project_root, &format!("assets/{name}.ruletile.ron")).unwrap();
        state.refresh_assets();
        source
    }

    #[test]
    fn tile_rule_three_creation_entries_preserve_source_identity_and_validate_before_publish() {
        let (_project, mut state, mut app) = editor();
        let mut input = EditorInputController::default();
        dispatch("AssetCreate_RuleTile", &mut state, &mut app);
        key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
        assert!(state.rule_tile.create.as_ref().unwrap().error.as_deref().unwrap().contains("Sprite"));
        key(&mut input, KeyCode::Escape, ModifiersState::empty(), &mut state, &mut app);

        let (path, guid) = source(&mut state);
        dispatch("AssetCreate_RuleTile", &mut state, &mut app);
        let dialog = state.rule_tile.create.as_ref().unwrap();
        assert_eq!(dialog.sprite.as_ref().unwrap().0, SpriteKey { guid, slice_id: 0 });
        assert_eq!(dialog.name, "Swatches");
        let theme = me_ui::Theme::default();
        let tree = crate::workspace::build_editor_ui_tree(&theme, &mut app, &state, 880.0, 640.0);
        for id in ["RuleTileCreateDialog", "RuleTileCreateFolderPick", "RuleTileCreateSpritePick", "RuleTileCreateName", "RuleTileCreateCancel", "RuleTileCreateConfirm"] { rect(&tree, id); }
        click(&mut input, &tree, "RuleTileCreateSpritePick", &mut state, &mut app);
        let tree = crate::workspace::build_editor_ui_tree(&theme, &mut app, &state, 880.0, 640.0);
        let index = state.asset_index.iter().position(|entry| entry.path == path).unwrap();
        let revision = state.asset_index_revision;
        click(&mut input, &tree, &format!("CanvasPick_RuleTileCreateSpritePick_{revision}~{index}-0"), &mut state, &mut app);
        assert_eq!(state.focused_input, FocusedInput::RuleTileCreateName);
        let tree = crate::workspace::build_editor_ui_tree(&theme, &mut app, &state, 880.0, 640.0);
        click(&mut input, &tree, "RuleTileCreateConfirm", &mut state, &mut app);
        let created = state.selected_asset.clone().unwrap();
        assert_eq!(created, state.assets_root.join("Swatches.ruletile.ron"));
        assert!(author::draft(&state).unwrap().author.rules.is_empty());
        assert_eq!(state.focus_panel, FocusPanel::Inspector);
        assert_eq!(state.tile_palette.chosen.as_ref().unwrap().tile_path, "assets/Swatches.ruletile.ron");
        let meta_path = AssetMeta::sidecar_path(&created);
        let unchanged = fs::read(&meta_path).unwrap();

        inspect_asset(&mut state, path.clone());
        dispatch("AssetCreateRuleTileBtn", &mut state, &mut app);
        assert_eq!(state.rule_tile.create.as_ref().unwrap().sprite.as_ref().unwrap().0.slice_id, 0);
        dispatch("RuleTileCreateConfirm", &mut state, &mut app);
        assert!(state.rule_tile.create.as_ref().unwrap().error.is_some());
        state.rule_tile.create.as_mut().unwrap().name = "../invalid".into();
        dispatch("RuleTileCreateConfirm", &mut state, &mut app);
        assert!(state.rule_tile.create.as_ref().unwrap().error.as_deref().unwrap().contains("valid"));
        assert_eq!(fs::read(meta_path).unwrap(), unchanged);
        dispatch("RuleTileCreateCancel", &mut state, &mut app);

        state.project_sprite_slice = 7;
        dispatch("SpriteEditorOpenBtn", &mut state, &mut app);
        dispatch("SpriteSliceCreateRuleTileBtn", &mut state, &mut app);
        let dialog = state.rule_tile.create.as_ref().unwrap();
        assert_eq!(dialog.name, "Blue");
        assert_eq!(dialog.sprite.as_ref().unwrap().0, SpriteKey { guid, slice_id: 7 });
        dispatch("RuleTileCreateConfirm", &mut state, &mut app);
        assert_eq!(author::draft(&state).unwrap().author.default_sprite_slice_id, 7);
    }

    #[test]
    fn tile_rule_hover_hint_does_not_steal_the_next_cell_click() {
        let (_project, mut state, mut app) = editor();
        let (_, guid) = source(&mut state);
        let asset = save_rule(&mut state, guid, "HintOverlap", vec![TilingRule::new(1)]);
        author::edit_rules(&mut state, asset.path);
        let mut tree = inspector(&state, 200.0, 1200.0);
        state.hovered = "RuleCell_0_1".into();
        let root = tree.root().unwrap();
        assert!(rule_tile_ui::attach_tooltip(&mut tree, root, &state, [200.0, 1200.0]));
        tree.compute_layout(200.0, 1200.0);
        let center = rect(&tree, "RuleCenter_0");
        let x = center.x + center.width * 0.5;
        let y = center.y + center.height * 0.5;
        assert!(rect(&tree, "RuleTileTooltip::label").contains(x, y));
        assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), "RuleCenter_0");
        click(&mut EditorInputController::default(), &tree, "RuleCenter_0", &mut state, &mut app);
        assert_eq!(author::draft(&state).unwrap().author.rules[0].symmetry, RuleSymmetry::Rotate90);
    }

    #[test]
    fn tile_rule_narrow_matrix_clicks_bubble_and_palette_filters_both_asset_kinds() {
        let (_project, mut state, mut app) = editor();
        let (_, guid) = source(&mut state);
        TileAsset::new(SpriteKey { guid, slice_id: 7 }, "assets/Swatches.png").create(&state.project_root, "assets/aStatic.tile.ron").unwrap();
        let asset = save_rule(&mut state, guid, "ZRule", vec![TilingRule::new(1), TilingRule::new(2)]);
        let reference = TileRef { tile_guid: asset.meta.guid, tile_path: asset.relative };
        pick_tile(&mut state, Some(reference.clone()));
        author::edit_rules(&mut state, asset.path);
        let mut input = EditorInputController::default();
        let tree = inspector(&state, 200.0, 1200.0);
        let mut y = f32::MIN;
        for slot in 0..8 {
            let name = format!("RuleCell_0_{slot}");
            let cell = rect(&tree, &name);
            assert_eq!([cell.width, cell.height], [26.0, 26.0]);
            assert!(cell.x >= 0.0 && cell.x + cell.width < 200.0 && cell.y >= y);
            y = cell.y;
            let glyph = rect(&tree, &format!("{name}::glyph"));
            let hit = tree.hit_test(glyph.x + 8.0, glyph.y + 8.0).and_then(|id| crate::controls_ctx::resolve_hit(&tree, id));
            assert_eq!(hit.map(|value| value.0).as_deref(), Some(name.as_str()));
        }
        assert!(rect(&tree, "RuleTileDefaultSpritePickBtn").width >= 140.0);
        assert!(rect(&tree, "RuleSpriteSourcePick_0").y >= rect(&tree, "RuleCell_0_5").y + 26.0);
        let warning: Vec<_> = tree.iter().filter(|(_, node)| node.name.starts_with("RuleShadowWarn_1::line")).collect();
        assert!(warning.len() > 1);
        assert!(warning.iter().all(|(_, node)| node.computed_rect.x + node.computed_rect.width <= 194.0));
        click(&mut input, &tree, "RuleCell_0_0::glyph", &mut state, &mut app);
        assert_eq!(author::draft(&state).unwrap().author.rules[0].neighbors[0], NeighborCondition::This);
        let cell = rect(&tree, "RuleCell_0_0");
        input.cursor_px = [cell.x + 5.0, cell.y + 5.0];
        input.handle_mouse_button(MouseButton::Right, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert_eq!(state.canvas_picker.as_deref(), Some("RuleCell_0_0"));
        assert_eq!(author::picker_entries(&state, "RuleCell_0_0").unwrap().len(), 7);
        dispatch("CanvasPick_RuleCell_0_0_4", &mut state, &mut app);
        assert_eq!(author::draft(&state).unwrap().author.rules[0].neighbors[0], NeighborCondition::AnyNonEmpty);
        state.close_menus();
        dispatch("RuleAdvancedCondBtn_0", &mut state, &mut app);
        dispatch("CanvasPick_RuleAdvancedCondBtn_0_6", &mut state, &mut app);
        crate::keyboard::push_text(&mut state, "  城墙  ");
        key(&mut input, KeyCode::Enter, ModifiersState::empty(), &mut state, &mut app);
        assert_eq!(author::draft(&state).unwrap().author.rules[0].neighbors[0], NeighborCondition::MatchGroup("城墙".into()));
        state.close_menus();
        click(&mut input, &tree, "RuleCenter_0::glyph", &mut state, &mut app);
        assert_eq!(author::draft(&state).unwrap().author.rules[0].symmetry, RuleSymmetry::Rotate90);

        open(&mut state);
        let tree = panel(&state, &app, 200.0, 720.0);
        let id = format!("TilePaletteTile_{}", reference.tile_guid);
        let (_, badge) = tree.iter().find(|(_, n)| n.name == format!("{id}::rule_badge")).unwrap();
        assert_eq!([badge.computed_rect.width, badge.computed_rect.height, badge.style.corner_radius], [7.0, 7.0, 0.0]);
        assert_eq!(badge.style.fill_color, crate::theme_ext::pk::IC_CANVAS);
        let title = tree.iter().filter_map(|(_, node)| {
            if node.name.starts_with("TilePaletteBody::selected") && let WidgetKind::Label { text, .. } = &node.kind { Some(text.as_str()) } else { None }
        }).collect::<Vec<_>>().join(" ");
        assert_eq!(title, "ZRule (Rule Tile · 2/2 rules)");
        let refs = state.tile_palette.catalog.borrow().entries("");
        assert_eq!(refs.iter().map(|tile| assets::tile_name(&tile.tile_path)).collect::<Vec<_>>(), ["aStatic", "ZRule"]);
        state.tile_palette.search = "zruLE".into();
        let filtered = panel(&state, &app, 200.0, 720.0);
        assert!(has_text(&filtered, "Rule"));
        assert!(!has_text(&filtered, "aStatic"));
        click(&mut input, &filtered, "TilePaletteEditRulesBtn", &mut state, &mut app);
        assert_eq!(state.focus_panel, FocusPanel::Inspector);
    }

    #[test]
    fn tile_rule_persisted_history_is_independent_from_scene_and_unapplied_redo() {
        let (_project, mut state, mut app) = editor();
        let (_, guid) = source(&mut state);
        let mut rule = TilingRule::new(1);
        rule.neighbors[2] = NeighborCondition::This;
        let asset = save_rule(&mut state, guid, "Wall", vec![rule.clone(), TilingRule { id: 2, ..rule }]);
        let sidecar = AssetMeta::sidecar_path(&asset.path);
        let sidecar_bytes = fs::read(&sidecar).unwrap();
        assert!(command("CreateTilemapBtn", &mut state, &mut app));
        let layer = state.selected.unwrap();
        let cell = me_ecs::tilemap::CellCoord::new(-1, -1);
        let neighbor = me_ecs::tilemap::CellCoord::new(0, 0);
        let reference = TileRef { tile_guid: asset.meta.guid, tile_path: asset.relative };
        for coord in [cell, neighbor] {
            app.world.get_mut::<Tilemap>(layer).unwrap().set_tile(coord, Some(reference.clone())).unwrap();
        }
        let revisions = |app: &App| [cell, neighbor].map(|coord| app.world.get::<Tilemap>(layer).unwrap().chunk(coord.split().unwrap().0).unwrap().revision());
        let original_revisions = revisions(&app);
        author::edit_rules(&mut state, asset.path.clone());
        let mut input = EditorInputController::default();
        let ctrl = ModifiersState::CONTROL;
        let scene_history = app.world.resource::<TransactionLog>().undo_len();
        state.scene_dirty = false;
        dispatch("RulePromoteAbove_1", &mut state, &mut app);
        assert_eq!(author::draft(&state).unwrap().author.rules[0].id, 2);
        key(&mut input, KeyCode::KeyZ, ctrl, &mut state, &mut app);
        assert!(!author::draft(&state).unwrap().dirty());
        key(&mut input, KeyCode::KeyY, ctrl, &mut state, &mut app);
        assert!(author::draft(&state).unwrap().dirty());
        assert_eq!(RuleTileAsset::load(&asset.path).unwrap().rules[0].id, 1);
        assert_eq!(revisions(&app), original_revisions);

        dispatch("RuleTileApplyBtn", &mut state, &mut app);
        assert_eq!(RuleTileAsset::load(&asset.path).unwrap().rules[0].id, 2);
        assert!(revisions(&app).into_iter().zip(original_revisions).all(|(after, before)| after > before));
        let map = app.world.get::<Tilemap>(layer).unwrap();
        let matched = with_tile_assets(&state, |index| {
            let rule = index.resolve_rule_tile(reference.tile_guid, &reference.tile_path).unwrap();
            let groups = me_render::tile_assets::RuleTileGroups::from_index(index);
            me_render::tile_assets::match_rule_tile(&rule.source.asset, reference.tile_guid, cell, |neighbor| map.tile_at(neighbor).map(|tile| tile.tile_guid), &groups)
        }).unwrap();
        assert_eq!(crate::tile_brush_rule_preview::summary(matched), "Rule #0 (ID:2, 0°)");
        key(&mut input, KeyCode::KeyZ, ctrl, &mut state, &mut app);
        assert_eq!(RuleTileAsset::load(&asset.path).unwrap().rules[0].id, 1);
        key(&mut input, KeyCode::KeyY, ctrl, &mut state, &mut app);
        assert_eq!(RuleTileAsset::load(&asset.path).unwrap().rules[0].id, 2);
        assert_eq!(fs::read(&sidecar).unwrap(), sidecar_bytes);
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), scene_history);
        assert!(!state.scene_dirty);

        dispatch("RuleTileAddRuleBtn", &mut state, &mut app);
        let sprite = state.assets_root.join("Swatches.png");
        inspect_asset(&mut state, sprite);
        author::edit_rules(&mut state, asset.path.clone());
        assert!(author::draft(&state).unwrap().dirty());
        pick_tile(&mut state, Some(reference));
        assert!(activate_tool(&mut state, &app, TileTool::Paint));
        state.enter_play_mode(&mut app);
        assert_eq!(state.tile_brush.mode(), None);
        dispatch("RuleTileApplyBtn", &mut state, &mut app);
        assert_eq!(RuleTileAsset::load(&asset.path).unwrap().rules.len(), 2);
        state.exit_play_mode(&mut app);
        assert_eq!(state.tile_brush.mode(), Some(TileTool::Paint.brush_mode()));
        assert_eq!(state.focus_panel, FocusPanel::Inspector);
        assert_eq!(author::draft(&state).unwrap().author.rules.len(), 3);
        dispatch("RuleTileRevertBtn", &mut state, &mut app);
        assert!(!author::draft(&state).unwrap().dirty());
    }
}

#[test]
fn tile_palette_animation_badges_fit_narrow_rows_and_edit_keeps_brush() {
    let (_project, mut state, mut app) = editor();
    let (_, guid) = source(&mut state);
    let sprite = SpriteKey { guid, slice_id: 7 };
    let tile = TileAsset::new(sprite, "assets/Swatches.png");
    let mut refs = Vec::new();
    for (name, enabled, missing) in [("LegacyStone", None, false), ("WaveLoop", Some(true), false), ("Off", Some(false), false), ("MissingFrame", Some(true), true), ("MissingBase", None, true)] {
        let mut asset = tile.clone();
        if let Some(enabled) = enabled {
            let mut animation = me_asset::TileAnimation::from_base_slice(7);
            animation.enabled = enabled;
            for _ in 0..3 { animation.frames.push(me_asset::TileAnimationFrame { sprite_slice_id: if missing { 8 } else { 7 }, ..Default::default() }); }
            asset.animation = Some(animation);
        }
        let source = asset.create(&state.project_root, &format!("assets/{name}.tile.ron")).unwrap();
        if missing && enabled.is_none() {
            asset.sprite_slice_id = 8;
            asset.save(&source.path).unwrap();
        }
        refs.push(TileRef { tile_guid: source.meta.guid, tile_path: source.relative });
    }
    let rule = me_asset::RuleTileAsset::new(sprite, "assets/Swatches.png").create(&state.project_root, "assets/Rule.ruletile.ron").unwrap();
    state.refresh_assets();
    command("CreateTilemapBtn", &mut state, &mut app);
    let target = state.tile_palette.target_layer(&app.world);
    pick_tile(&mut state, Some(refs[1].clone()));
    assert!(activate_tool(&mut state, &app, TileTool::Paint));

    for width in [200.0, 419.0, 420.0] {
        let tree = panel(&state, &app, width, 590.0);
        for (tile, color) in refs.iter().zip([None, Some(pk::OK), Some(pk::DIM), Some(pk::WARN), Some(pk::ERR)]) {
            let row = format!("TilePaletteTile_{}", tile.tile_guid);
            let tile_rect = rect(&tree, &row);
            assert!(tile_rect.x >= 0.0 && tile_rect.x + tile_rect.width <= width);
            if width < 420.0 { assert_eq!(tile_rect.height, 22.0); }
            let badge_id = format!("{row}::anim_badge");
            let badge = tree.iter().find_map(|(_, node)| (node.name == badge_id).then_some(node));
            assert_eq!(badge.map(|node| node.style.fill_color), color);
            if let Some(badge) = badge {
                assert_eq!((badge.style.width, badge.style.height, badge.style.corner_radius), (Some(7.0), Some(7.0), 0.0));
            }
        }
        assert!(tree.iter().any(|(_, node)| node.name == format!("TilePaletteTile_{}::rule_badge", rule.meta.guid) && node.style.fill_color == pk::IC_CANVAS));
        if width < 420.0 { assert!(has_text(&tree, "Anim · 4f") && has_text(&tree, "Anim (Off)") && has_text(&tree, "Anim ⚠")); }
        assert!(rect(&tree, "TilePaletteEditTileBtn").x >= 0.0);
    }
    let history = app.world.resource::<TransactionLog>().undo_len();
    let dirty = state.scene_dirty;
    command("TilePaletteEditTileBtn", &mut state, &mut app);
    assert_eq!(state.tile_palette.target_layer(&app.world), target);
    assert_eq!(state.tile_palette.active_tool(), Some(TileTool::Paint));
    assert_eq!(state.tile_brush.mode(), Some(crate::controls::tile_brush::Mode::Paint));
    assert_eq!(state.selected_asset.as_deref(), Some(state.project_root.join(&refs[1].tile_path).as_path()));
    assert_eq!(state.focus_panel, FocusPanel::Inspector);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert_eq!(state.scene_dirty, dirty);
    state.tile_palette.search = "legacy".into();
    let tree = panel(&state, &app, 200.0, 490.0);
    assert!(crate::workspace::find_rect(&tree, &format!("TilePaletteTile_{}", refs[0].tile_guid)).is_some());
    assert!(crate::workspace::find_rect(&tree, &format!("TilePaletteTile_{}", refs[1].tile_guid)).is_none());
}

#[test]
fn tile_scene_preview_crosses_four_chunks_and_restores_play_state() {
    use crate::tile_anim_scene_preview as preview;
    use me_asset::{TileAnimation, TileAnimationFrame, TilePhaseMode};
    use me_ecs::tilemap::CellCoord;
    let (_project, mut state, mut app) = editor();
    let (_, guid) = source(&mut state);
    let mut tile = TileAsset::new(SpriteKey { guid, slice_id: 7 }, "assets/Swatches.png");
    tile.animation = Some(TileAnimation {
        phase_mode: TilePhaseMode::SpatialLinear { step_ticks_x: 5, step_ticks_y: 10 },
        frames: [7, 7, 8, 7].into_iter().map(|sprite_slice_id| TileAnimationFrame { sprite_slice_id, duration_ticks: 10, ..Default::default() }).collect(),
        ..Default::default()
    });
    let source = tile.create(&state.project_root, "assets/WaveLoop.tile.ron").unwrap();
    let reference = TileRef { tile_guid: source.meta.guid, tile_path: source.relative };
    command("CreateTilemapBtn", &mut state, &mut app);
    state.scene_dirty = false;
    let scene_before = ron::to_string(&me_scene::capture_scene_document(&mut app.world, "Animated Tiles")).unwrap();
    let history = app.world.resource::<TransactionLog>().undo_len();
    assert!(preview::view_clock(&state, &app, ViewportTab::Scene).is_none());
    let probe = CellCoord::new(-17, -1);
    assert!(preview::brush_readout(&state, &reference, probe, None).unwrap().contains("φ=25/40 · Preview Off"));

    assert!(preview::click(preview::TOGGLE, &mut state));
    assert!(preview::view_clock(&state, &app, ViewportTab::Game).is_none());
    let frames = preview::BrushAnimation::for_tile(&state, &reference).unwrap();
    let mut chunks = std::collections::HashSet::new();
    for x in -17..=16 {
        let cell = CellCoord::new(x, -1);
        chunks.insert(cell.split().unwrap().0);
        assert!(frames.frame(cell).is_some());
    }
    assert_eq!(chunks.len(), 4);
    assert_eq!(frames.frame(CellCoord::new(-1, -1)).unwrap().slice_id, 8);
    assert_eq!(frames.frame(CellCoord::new(0, -1)).unwrap().slice_id, 7);
    let readout = preview::brush_readout(&state, &reference, probe, preview::view_clock(&state, &app, ViewportTab::Scene)).unwrap();
    assert!(readout.contains("φ=25/40 · t=0") && readout.contains("Frame #2/4 (Slice #8) · Fallback → Base #7"));

    state.enter_play_mode(&mut app);
    assert_eq!(preview::view_clock(&state, &app, ViewportTab::Scene).unwrap().completed_steps, 0);
    state.toggle_pause();
    app.tick_edit_only();
    assert_eq!(preview::view_clock(&state, &app, ViewportTab::Scene).unwrap().completed_steps, 0);
    state.step_play_frame(&mut app);
    assert_eq!(preview::view_clock(&state, &app, ViewportTab::Scene).unwrap().completed_steps, 1);
    state.exit_play_mode(&mut app);
    assert_eq!(preview::view_clock(&state, &app, ViewportTab::Scene).unwrap().completed_steps, 0);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);
    let layer = state.selected.unwrap();
    assert_eq!(app.world.get::<Tilemap>(layer).unwrap().occupied_count(), 0);
    let scene_after = ron::to_string(&me_scene::capture_scene_document(&mut app.world, "Animated Tiles")).unwrap();
    assert!(scene_after == scene_before, "the authored scene must be byte-identical");
    reset_scene(&mut state);
    assert!(preview::view_clock(&state, &app, ViewportTab::Scene).is_none());
}

#[path = "tile_target_menu_review_tests.rs"]
mod tile_target_menu_review_tests;
