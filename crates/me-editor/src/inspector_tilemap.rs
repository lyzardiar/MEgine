//! Grid and Tilemap inspectors and scene authoring commands.

use crate::{canvas_ops::SORTING_LAYERS, inspector_2d::{action, field, label, picker, section, swatch}, insp_widgets::checkbox_row, state::{EditorState, FocusedInput, OpenMenu}, theme_ext::pk, tile_palette::{self, LayerProblem}};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity, tilemap::{Grid2D, GridLayout2D, Tilemap}};
use me_render::LightMode2D;
use me_scene::{SceneOp, TransactionBatch, transaction::{CanvasComponentEdit, TilemapStyle}};
use me_ui::{UiNodeId, UiTree, icons::lucide as ic};

const GRID_FOLD: &str = "Fold_Grid2D";
const TILEMAP_FOLD: &str = "Fold_Tilemap";

pub(crate) fn spawn_with_layout(state: &mut EditorState, app: &mut App, grid: Option<Entity>, layout: GridLayout2D) -> Option<Entity> {
    let label = if grid.is_some() { "Add Tilemap Layer" } else { "Create Grid and Tilemap" };
    state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SpawnTilemap { grid, layout }] }).and_then(|entities| entities.last().copied())
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity, width: f32) {
    let world = &app.world;
    let disabled = state.is_playing;
    if let Some(grid) = world.get::<Grid2D>(entity)
        && let Some(body) = section(tree, state, parent, GRID_FOLD, "Grid", ic::LAYOUT_GRID, pk::IC_CANVAS)
    {
        summary(tree, body, "GridLayout", "Rectangular", width, pk::HI);
        grid_size(tree, state, body, "TileGridCellX", "Cell Size X", grid.cell_size[0], width, disabled);
        grid_size(tree, state, body, "TileGridCellY", "Cell Size Y", grid.cell_size[1], width, disabled);
        if let Some(problem) = tile_palette::grid_problem(world, entity) { summary(tree, body, "GridProblem", problem.message(), width, pk::WARN); }
        if disabled { summary(tree, body, "GridReadOnly", tile_palette::EDIT_ONLY, width, pk::MUTED); }
    }
    if let Some(tilemap) = world.get::<Tilemap>(entity)
        && let Some(body) = section(tree, state, parent, TILEMAP_FOLD, "Tilemap", ic::LAYERS, pk::IC_CANVAS)
    {
        checkbox_row(tree, body, readonly("TilemapEnabledToggle", disabled), "Enabled", tilemap.enabled);
        picker(tree, state, body, readonly("TilemapSortingLayerPickBtn", disabled), "Sorting Layer", &tilemap.sorting_layer);
        let row = field(tree, state, body, readonly("TilemapOrder", disabled), "Order in Layer", &tilemap.order_in_layer.to_string(), 24.0);
        if !disabled && width >= 285.0 {
            action(tree, state, row, "TilemapOrderDecBtn", "−");
            action(tree, state, row, "TilemapOrderIncBtn", "+");
        }
        let lit = world.get::<LightMode2D>(entity).is_none_or(LightMode2D::is_lit);
        crate::inspector_lighting_2d::light_mode(tree, app, state, body, "Seg_TilemapLightMode", &tilemap.sorting_layer, lit, !disabled);
        swatch(tree, state, body, readonly("OpenColor_Tilemap", disabled), "Color", tilemap.color);
        summary(tree, body, "TilemapCells", &format!("{} cells", tilemap.occupied_count()), width, pk::MUTED);
        summary(tree, body, "TilemapTransformPolicy", "Layer uses identity local Transform. Move, rotate or scale its Grid.", width, pk::MUTED);
        if let Some(problem) = tile_palette::layer_problem(world, entity) {
            summary(tree, body, "TilemapProblem", problem.message(), width, pk::WARN);
            if matches!(problem, LayerProblem::BadGrid(_)) { action(tree, state, body, "TilemapSelectGrid", "Select Grid"); }
        }
        if !disabled && world.get::<LocalTransform>(entity).is_some_and(|local| !tile_palette::unit_trs(local)) {
            action(tree, state, body, "TilemapResetLocalTransform", "Reset Local Transform");
        }
        if disabled { summary(tree, body, "TilemapReadOnly", tile_palette::EDIT_ONLY, width, pk::MUTED); }
        if state.tile_brush.target() == Some(entity) && let Some(cell) = state.tile_brush.scene_cell(app, state) {
            crate::tile_brush_rule_preview::build_scene_cell(tree, state, body, cell, width);
        }
    }
}

fn readonly(id: &str, disabled: bool) -> &str { if disabled { "TilemapInspector::readonly" } else { id } }

fn grid_size(tree: &mut UiTree, state: &EditorState, body: UiNodeId, id: &str, title: &str, value: f32, width: f32, disabled: bool) {
    if disabled { summary(tree, body, title, &format!("{title} · {value}"), width, pk::MUTED); }
    else { field(tree, state, body, id, title, &value.to_string(), 24.0); }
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

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(fold) = [GRID_FOLD, TILEMAP_FOLD].into_iter().find(|id| *id == name) {
        if !state.canvas_fields_folded.remove(fold) { state.canvas_fields_folded.insert(fold); }
        return true;
    }
    let Some(entity) = state.inspected_entity() else { return false; };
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

fn field_value(world: &me_ecs::World, entity: Entity, field: &str) -> Option<String> {
    match field {
        "TileGridCellX" | "TileGridCellY" => Some(world.get::<Grid2D>(entity)?.cell_size[usize::from(field.ends_with('Y'))].to_string()),
        "TilemapOrder" => Some(world.get::<Tilemap>(entity)?.order_in_layer.to_string()),
        _ => None,
    }
}

pub(crate) fn commit_field(state: &mut EditorState, app: &mut App) -> bool {
    if state.focused_input != FocusedInput::InspectorCanvas || !state.numeric_field.as_deref().is_some_and(|field| matches!(field, "TileGridCellX" | "TileGridCellY" | "TilemapOrder")) { return false; }
    let Some(field) = state.numeric_field.take() else { return false; };
    state.focused_input = FocusedInput::None;
    state.canvas_replace_draft = false;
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
        let Ok(value) = state.numeric_draft.trim().parse::<f32>() else { state.log("WARN", "Grid cell sizes must be finite and positive"); return true; };
        if !value.is_finite() || value <= 0.0 { state.log("WARN", "Grid cell sizes must be finite and positive"); return true; }
        if grid.cell_size[axis] != value {
            grid.cell_size[axis] = value;
            state.commit_tx(app, TransactionBatch { label: "Set Grid Cell Size".into(), ops: vec![SceneOp::SetGridCellSize { entity_bits: entity.to_bits(), cell_size: grid.cell_size }] });
        }
    }
    tile_palette::sync(state, app);
    true
}
