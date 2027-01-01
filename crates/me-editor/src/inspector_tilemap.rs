//! Grid and Tilemap inspectors and scene authoring commands.

use crate::{canvas_ops::SORTING_LAYERS, insp_widgets::{component_header_checkable, picker_field, property_rows, section_body}, inspector_2d::{action, field_in_row, label, section, swatch}, kit, state::{EditorState, FocusedInput, OpenMenu}, theme_ext::pk, tile_palette::{self, LayerProblem}};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity, tilemap::{Grid2D, GridError2D, GridLayout2D, Tilemap}};
use me_render::LightMode2D;
use me_scene::{SceneOp, TransactionBatch, transaction::{CanvasComponentEdit, TilemapStyle}};
use me_ui::{FontKind, UiNodeId, UiTree, icons::lucide as ic};

mod grid;
mod selection;
pub(crate) use selection::Inspector;

const GRID_FOLD: &str = "Fold_Grid2D";
const TILEMAP_FOLD: &str = "Fold_Tilemap";

const LAYOUT: &str = "TileGridLayoutPickBtn";
const OPTION: &str = "CanvasPick_TileGridLayout_";
const APPLY: &str = "TileGridApplyPresetBtn";
const REPAIR: &str = "TileGridRepairPresetBtn";
const SIZE_ERROR: &str = "Grid cell sizes must be finite and greater than 0.0001";
const LAYOUTS: [GridLayout2D; 4] = [GridLayout2D::Rectangular, GridLayout2D::Isometric, GridLayout2D::HexagonalPointyTop, GridLayout2D::HexagonalFlatTop];

pub(crate) fn creation_grid(world: &me_ecs::World, candidate: Option<Entity>) -> Option<Entity> {
    candidate.and_then(|entity| {
        if world.get::<Grid2D>(entity).is_some() { return Some(entity); }
        me_scene::transaction::tilemap_target_geometry(world, entity).ok()?;
        world.get::<ParentEntity>(entity).map(|parent| parent.0)
    }).filter(|&grid| me_scene::transaction::validate_tilemap_grid(world, grid).is_ok())
}

pub(crate) fn spawn_with_layout(state: &mut EditorState, app: &mut App, grid: Option<Entity>, layout: GridLayout2D) -> Option<Entity> {
    if state.is_playing { return None; }
    let mut ops = Vec::new();
    let label = if let Some(entity) = grid {
        let current = app.world.get::<Grid2D>(entity)?;
        if current.layout != layout {
            ops.push(SceneOp::SetGridLayout { entity_bits: entity.to_bits(), layout });
            "Change Grid Layout and Add Tilemap Layer"
        } else {
            "Add Tilemap Layer"
        }
    } else {
        "Create Grid and Tilemap"
    };
    ops.push(SceneOp::SpawnTilemap { grid, layout });
    state.commit_tx(app, TransactionBatch { label: label.into(), ops }).and_then(|entities| entities.last().copied())
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let world = &app.world;
    let disabled = state.is_playing;
    if let Some(grid) = world.get::<Grid2D>(entity)
        && let Some(body) = section(tree, state, parent, GRID_FOLD, "Grid", ic::LAYOUT_GRID, pk::IC_CANVAS)
    {
        grid::build(tree, state, world, body, entity, *grid, width);
    }
    if let Some(tilemap) = world.get::<Tilemap>(entity) {
        let open = !state.canvas_fields_folded.contains(TILEMAP_FOLD);
        let enabled = if disabled { "TilemapEnabledToggle::readonly" } else { "TilemapEnabledToggle" };
        component_header_checkable(tree, state, parent, TILEMAP_FOLD, enabled, tilemap.enabled, Some((ic::LAYERS, pk::IC_CANVAS)), "Tilemap", open, "CompMenu_Tilemap");
        if !open { return; }
        let body = section_body(tree, "Fold_TilemapBody");
        tree.add_child(parent, body);
        let (layer, order) = crate::inspector_sorting_group::renderer_scope(tree, state, body, world, entity, (&tilemap.sorting_layer, tilemap.order_in_layer), width);
        let picker = readonly("TilemapSortingLayerPickBtn", disabled);
        let min = kit::measure(&tilemap.sorting_layer, 12.0, FontKind::Sans) + 34.0;
        let (_, row) = property_rows(tree, body, &format!("{picker}Row"), layer, min, 5.0);
        let field = picker_field(tree, state, picker, None, &tilemap.sorting_layer, state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(picker));
        tree.add_child(row, field);
        let input = readonly("TilemapOrder", disabled);
        let (_, row) = property_rows(tree, body, &format!("{input}Row"), order, 52.0, 5.0);
        field_in_row(tree, state, row, input, &tilemap.order_in_layer.to_string(), 24.0);
        if !disabled && width >= 285.0 {
            action(tree, state, row, "TilemapOrderDecBtn", "−");
            action(tree, state, row, "TilemapOrderIncBtn", "+");
        }
        let lit = world.get::<LightMode2D>(entity).is_none_or(LightMode2D::is_lit);
        crate::inspector_lighting_2d::light_mode(tree, app, state, body, "Seg_TilemapLightMode", &tilemap.sorting_layer, lit, !disabled, crate::inspector_sorting_group::light_root(world, entity));
        swatch(tree, state, body, readonly("OpenColor_Tilemap", disabled), "Color", tilemap.color);
        let grid = world.get::<ParentEntity>(entity).and_then(|parent| world.get::<Grid2D>(parent.0));
        let mut cells = format!("{} cells · {} chunks", tilemap.occupied_count(), tilemap.chunks().len());
        if let Some(grid) = grid {
            let [w, h] = grid.cell_size;
            cells.push_str(&format!(" · Grid: {} ({w} × {h})", layout_name(grid.layout)));
        }
        summary(tree, body, "TilemapCells", &cells, width, pk::MUTED);
        if world.get::<me_physics::TilemapCollider2D>(entity).is_none() {
            use crate::physics_2d::tile_collider;
            grid::button(tree, state, body, tile_collider::ADD, "Add Tilemap Collider 2D",
                tile_collider::add_hint(state, app, Some(entity)).is_empty(), width < 260.0);
        }
        if grid.is_some_and(|grid| grid.layout != GridLayout2D::Rectangular)
            && world.get::<me_physics::TilemapCollider2D>(entity).is_some_and(|collider| collider.geometry_mode == me_physics::TileColliderGeometryMode::MergedRects) {
            summary(tree, body, "Lbl_TileColliderPolyAuto", "Non-rectangular grids automatically build closed polygon outlines from solid cells.", width, pk::MUTED);
        }
        summary(tree, body, "TilemapTransformPolicy", "Layer uses identity local Transform. Move, rotate or scale its Grid.", width, pk::MUTED);
        if let Some(problem) = tile_palette::layer_problem(world, entity) {
            summary(tree, body, "TilemapProblem", problem.message(), width, pk::WARN);
            if matches!(problem, LayerProblem::BadGrid(_)) { grid::button(tree, state, body, "TilemapSelectGrid", "Select Grid", true, width < 260.0); }
        }
        if !disabled && world.get::<LocalTransform>(entity).is_some_and(|local| !tile_palette::unit_trs(local)) {
            grid::button(tree, state, body, "TilemapResetLocalTransform", "Reset Local Transform", true, width < 260.0);
        }
        if disabled { summary(tree, body, "TilemapReadOnly", tile_palette::EDIT_ONLY, width, pk::MUTED); }
        if state.tile_brush.target() == Some(entity) && let Some(cell) = state.tile_brush.scene_cell(app, state) {
            crate::tile_brush_rule_preview::build_scene_cell(tree, state, body, cell, width);
        }
    }
}

fn readonly(id: &str, disabled: bool) -> &str { if disabled { "TilemapInspector::readonly" } else { id } }

pub(crate) fn layout_name(layout: GridLayout2D) -> &'static str {
    match layout { GridLayout2D::Rectangular => "Rectangular", GridLayout2D::Isometric => "Isometric", GridLayout2D::HexagonalPointyTop => "Hexagonal Pointy Top", GridLayout2D::HexagonalFlatTop => "Hexagonal Flat Top" }
}

fn preset_active(grid: Grid2D) -> bool {
    grid.cell_size.into_iter().zip(grid.layout.preset_cell_size()).all(|(value, preset)| (value - preset).abs() <= 1.0e-6)
}

fn summary(tree: &mut UiTree, body: UiNodeId, id: &str, text: &str, width: f32, color: [f32; 4]) {
    let mut line = String::new();
    let max = ((width - 30.0) / 6.2).max(10.0) as usize;
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + word.chars().count() + 1 > max {
            label(tree, body, &format!("{id}::line"), &line, color);
            line.clear();
        }
        if !line.is_empty() { line.push(' '); }
        line.push_str(word);
    }
    if !line.is_empty() { label(tree, body, &format!("{id}::line"), &line, color); }
}

fn grid_picker(state: &EditorState) -> bool { state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(LAYOUT) }
pub(crate) fn picked(state: &EditorState) -> bool { grid_picker(state) || selection::picked(state) }
pub(crate) fn keep_picker(state: &EditorState, id: &str) -> bool { grid_picker(state) && (id == LAYOUT || id.starts_with(OPTION)) || selection::keep_picker(state, id) }

pub(crate) fn build_shared(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, width: f32) {
    selection::build(tree, app, state, parent, width);
}

pub(crate) fn tab_control(name: &str) -> bool { matches!(name, LAYOUT | APPLY | REPAIR | selection::LAYER) }

pub(crate) fn picker_entries(state: &EditorState, app: &App, anchor: &str) -> Option<Vec<crate::menu_engine::MenuEntry>> {
    if anchor == selection::LAYER { return Some(selection::picker_entries(state, app)); }
    if anchor != LAYOUT { return None; }
    let grid = state.inspected_entity().and_then(|entity| app.world.get::<Grid2D>(entity));
    Some(LAYOUTS.into_iter().enumerate().map(|(i, layout)| {
        crate::menu_engine::item_ex(format!("{OPTION}{i}"), None, layout_name(layout), "", !state.is_playing && grid.is_some_and(|grid| grid.validate().is_ok()), grid.is_some_and(|grid| grid.layout == layout))
    }).collect())
}

fn grid_command(name: &str, state: &mut EditorState, app: &mut App, entity: Entity) -> bool {
    if state.is_playing { return true; }
    let Some(grid) = app.world.get::<Grid2D>(entity).copied() else { return true; };
    state.focus_panel = crate::state::FocusPanel::Inspector;
    if name == LAYOUT {
        if grid_picker(state) { state.close_menus(); }
        else if grid.validate().is_ok() {
            state.canvas_controls.focus = Some(LAYOUT.into());
            state.canvas_picker = Some(LAYOUT.into());
            state.open_menu = OpenMenu::CanvasPicker;
            state.hovered = format!("{OPTION}{}", LAYOUTS.iter().position(|&layout| layout == grid.layout).unwrap());
        }
        return true;
    }
    let entity_bits = entity.to_bits();
    let (label, op) = if matches!(name, APPLY | REPAIR) {
        if preset_active(grid) || name == REPAIR && grid.validate().is_ok() { return true; }
        ("Apply Grid Preset", SceneOp::SetGridCellSize { entity_bits, cell_size: grid.layout.preset_cell_size() })
    } else {
        if !grid_picker(state) { return true; }
        state.close_menus();
        state.canvas_controls.focus = Some(LAYOUT.into());
        let Some(layout) = name.strip_prefix(OPTION).and_then(|i| i.parse::<usize>().ok()).and_then(|i| LAYOUTS.get(i)).copied() else { return true; };
        if layout == grid.layout || grid.validate().is_err() { return true; }
        ("Set Grid Layout", SceneOp::SetGridLayout { entity_bits, layout })
    };
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![op] });
    true
}

pub(crate) fn key(key: winit::keyboard::KeyCode, shift: bool, state: &mut EditorState, app: &mut App) -> bool {
    use winit::keyboard::KeyCode;
    let activate = matches!(key, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space);
    let picker = if grid_picker(state) { Some((OPTION, LAYOUTS.len())) }
        else if selection::picked(state) { Some((selection::LAYER_OPTION, SORTING_LAYERS.len())) }
        else { None };
    if let Some((prefix, count)) = picker {
        match key {
            KeyCode::Tab | KeyCode::Escape => { state.close_menus(); return key == KeyCode::Escape; }
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                let current = state.hovered.strip_prefix(prefix)
                    .and_then(|index| index.parse::<usize>().ok())
                    .filter(|&index| index < count);
                let next = if key == KeyCode::ArrowUp {
                    current.map_or(count - 1, |index| (index + count - 1) % count)
                } else {
                    current.map_or(0, |index| (index + 1) % count)
                };
                state.hovered = format!("{prefix}{next}");
            }
            _ if activate => {
                let option = state.hovered.clone();
                if option.starts_with(prefix) { command(&option, state, app); }
                else { state.close_menus(); }
            }
            _ => return false,
        }
        return true;
    }
    if !activate || shift || state.open_menu != OpenMenu::None || state.focus_panel != crate::state::FocusPanel::Inspector || state.focused_input != FocusedInput::None { return false; }
    let Some(id) = state.canvas_controls.focus.clone().filter(|id| tab_control(id)) else { return false; };
    command(&id, state, app)
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(fold) = [GRID_FOLD, TILEMAP_FOLD].into_iter().find(|id| *id == name) {
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    if selection::command(name, state, app) { return true; }
    let Some(entity) = state.inspected_entity() else { return false; };
    if tab_control(name) || name.starts_with(OPTION) { return grid_command(name, state, app, entity); }
    if let Some(mode) = match name {
        "Seg_TilemapLightMode_Lit" => Some(LightMode2D::Lit),
        "Seg_TilemapLightMode_Unlit" => Some(LightMode2D::Unlit),
        _ => None,
    } {
        if !state.is_playing && app.world.get::<Tilemap>(entity).is_some()
            && app.world.get::<LightMode2D>(entity).copied().unwrap_or_default() != mode
        {
            state.commit_tx(app, TransactionBatch { label: "Edit Tilemap Light Mode".into(), ops: vec![SceneOp::SetCanvasComponent {
                entity_bits: entity.to_bits(), component: Box::new(CanvasComponentEdit::LightMode2D(Some(mode))),
            }] });
        }
        return true;
    }
    if name == "TilemapSelectGrid" {
        if let Some(parent) = app.world.get::<ParentEntity>(entity) {
            state.select_entity(Some(parent.0), app);
            state.selected_asset = None;
            state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
            state.focus_panel = crate::state::FocusPanel::Hierarchy;
        }
        return true;
    }
    if let Some(field) = name.strip_prefix("CanvasEdit_").filter(|field| field_value(&app.world, entity, field).is_some()) {
        if state.is_playing { return true; }
        state.numeric_draft = field_value(&app.world, entity, field).unwrap();
        state.numeric_field = Some(field.into());
        state.focused_input = FocusedInput::InspectorCanvas;
        state.focus_panel = crate::state::FocusPanel::Inspector;
        state.canvas_replace_draft = true;
        return true;
    }
    if !matches!(name, "TilemapEnabledToggle" | "TilemapSortingLayerPickBtn" | "TilemapOrderDecBtn" | "TilemapOrderIncBtn" | "TilemapResetLocalTransform")
        && !name.starts_with("CanvasPick_TilemapSortingLayerPickBtn_") { return false; }
    if state.is_playing { return true; }
    if name == "TilemapSortingLayerPickBtn" {
        state.canvas_picker = Some(name.into());
        state.open_menu = OpenMenu::CanvasPicker;
        return true;
    }
    if name == "TilemapResetLocalTransform" {
        let local = LocalTransform::IDENTITY;
        if app.world.get::<Tilemap>(entity).is_some() && app.world.get::<LocalTransform>(entity).is_some_and(|value| !tile_palette::unit_trs(value)) {
            state.commit_tx(app, TransactionBatch { label: "Reset Tilemap Local Transform".into(), ops: vec![SceneOp::SetTransform {
                entity_bits: entity.to_bits(), translation: local.translation, rotation: local.rotation, scale: local.scale,
            }] });
        }
        tile_palette::sync(state, app);
        return true;
    }
    let Some(layer) = app.world.get::<Tilemap>(entity) else { return true; };
    let before = TilemapStyle::from(layer);
    let mut style = before.clone();
    match name {
        "TilemapEnabledToggle" => style.enabled = !style.enabled,
        "TilemapOrderDecBtn" => style.order_in_layer = style.order_in_layer.saturating_sub(1),
        "TilemapOrderIncBtn" => style.order_in_layer = style.order_in_layer.saturating_add(1),
        _ => {
            let Some(sorting) = name.strip_prefix("CanvasPick_TilemapSortingLayerPickBtn_").and_then(|i| i.parse::<usize>().ok())
                .and_then(|i| SORTING_LAYERS.get(i)) else { return true; };
            style.sorting_layer = (*sorting).into();
        }
    }
    if style != before {
        state.commit_tx(app, TransactionBatch { label: "Edit Tilemap".into(), ops: vec![SceneOp::SetTilemapStyle { entity_bits: entity.to_bits(), style }] });
    }
    tile_palette::sync(state, app);
    true
}

pub(crate) fn set_color(state: &mut EditorState, app: &mut App, entity: Entity, color: [f32; 4]) {
    let Some(layer) = app.world.get::<Tilemap>(entity) else { return; };
    if layer.color == color || state.is_playing || state.is_paused || state.locked_entities.contains(&entity.to_bits()) { return; }
    let style = TilemapStyle { color, ..TilemapStyle::from(layer) };
    state.commit_tx(app, TransactionBatch { label: "Edit Tilemap Color".into(), ops: vec![SceneOp::SetTilemapStyle { entity_bits: entity.to_bits(), style }] });
    tile_palette::sync(state, app);
}

fn field_value(world: &me_ecs::World, entity: Entity, field: &str) -> Option<String> {
    match field {
        "TileGridCellX" | "TileGridCellY" => Some(world.get::<Grid2D>(entity)?.cell_size[usize::from(field.ends_with('Y'))].to_string()),
        "TilemapOrder" => Some(world.get::<Tilemap>(entity)?.order_in_layer.to_string()),
        _ => None,
    }
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App) -> bool {
    if selection::commit_field(state, app) { return true; }
    if state.focused_input != FocusedInput::InspectorCanvas || !state.numeric_field.as_deref().is_some_and(|field| matches!(field, "TileGridCellX" | "TileGridCellY" | "TilemapOrder")) { return false; }
    let Some(field) = state.numeric_field.take() else { return false; };
    state.focused_input = FocusedInput::None;
    state.canvas_replace_draft = false;
    state.ime_preedit.clear();
    if state.is_playing { return true; }
    let Some(entity) = state.inspected_entity() else { return true; };
    if field == "TilemapOrder" {
        let Some(layer) = app.world.get::<Tilemap>(entity) else { return true; };
        let Ok(order) = state.numeric_draft.trim().parse::<i32>() else { state.log("WARN", "Order in Layer requires an integer"); return true; };
        if order != layer.order_in_layer {
            let style = TilemapStyle { order_in_layer: order, ..TilemapStyle::from(layer) };
            state.commit_tx(app, TransactionBatch { label: "Set Tilemap Sorting Order".into(), ops: vec![SceneOp::SetTilemapStyle { entity_bits: entity.to_bits(), style }] });
        }
    } else {
        let Some(mut grid) = app.world.get::<Grid2D>(entity).copied() else { return true; };
        let axis = usize::from(field.ends_with('Y'));
        let previous = grid;
        grid.cell_size[axis] = state.numeric_draft.trim().parse().unwrap_or(f32::NAN);
        if grid.validate().is_err() {
            state.script_ui.flash = Some((format!("CanvasEdit_{field}"), std::time::Instant::now()));
            state.log("WARN", SIZE_ERROR);
            return true;
        }
        if grid != previous {
            state.commit_tx(app, TransactionBatch { label: "Set Grid Cell Size".into(), ops: vec![SceneOp::SetGridCellSize { entity_bits: entity.to_bits(), cell_size: grid.cell_size }] });
        }
    }
    tile_palette::sync(state, app);
    true
}
