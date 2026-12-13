//! Topology-aware Tilemap creation and target layer picker.

use super::{*, assets};
use crate::{inspector_tilemap as inspector, menu_engine::{item, item_ex}, state::ViewportTab};
use me_ui::icons::lucide as ic;

pub(super) const CREATE: &str = "TilePaletteCreate";
pub(super) const RECT: &str = "Menu_CreateTilemap_Rect";
pub(super) const POINTY: &str = "Menu_CreateTilemap_Pointy";
pub(super) const FLAT: &str = "Menu_CreateTilemap_Flat";
pub(super) const ISO: &str = "Menu_CreateTilemap_Iso";
pub(crate) const INVALID_SIZE: &str = "(Invalid Grid Cell Size)";
pub(super) const TARGET_PAGE_SIZE: usize = 10;
pub(super) const APPLY_LAYOUT: &str = "TilePaletteApplyCreationLayout";
pub(super) const CANCEL_LAYOUT: &str = "TilePaletteCancelCreationLayout";

#[derive(Clone, Copy)]
pub(super) struct LayoutCreation {
    grid: Entity,
    before: Grid2D,
    layout: GridLayout2D,
}

pub(crate) fn creation_entries(playing: bool) -> Vec<MenuEntry> {
    vec![item_ex(RECT, None, "Rectangular", "", !playing, false),
        item_ex(POINTY, None, "Hexagonal Pointy Top", "", !playing, false), item_ex(FLAT, None, "Hexagonal Flat Top", "", !playing, false),
        item_ex(ISO, None, "Isometric", "", !playing, false)]
}

pub(crate) fn choose_creation_in_palette(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(CREATE)
        && matches!(name, RECT | ISO | POINTY | FLAT | APPLY_LAYOUT | CANCEL_LAYOUT)
        && command(name, state, app)
}

pub(super) fn parent_grid(world: &World, layer: Entity) -> Option<Entity> {
    let grid = world.get::<ParentEntity>(layer)?.0;
    world.get::<Grid2D>(grid).map(|_| grid)
}

pub(super) fn invalid_grid_parent(world: &World, layer: Entity) -> Option<Entity> {
    parent_grid(world, layer).filter(|&grid| matches!(grid_problem(world, grid), Some(LayerProblem::BadGrid(me_ecs::tilemap::GridError2D::InvalidCellSize))))
}

pub(crate) fn topology_badge(tag: &str) -> Option<[f32; 4]> {
    match tag {
        "[Rect]" => Some([121.0 / 255.0, 192.0 / 255.0, 1.0, 1.0]),
        "[Hex P]" | "[Hex F]" => Some([0.55, 0.88, 0.7, 1.0]),
        "[Iso]" => Some([242.0 / 255.0, 204.0 / 255.0, 96.0 / 255.0, 1.0]),
        _ => None,
    }
}

pub(crate) fn target_caption(world: &World, entity: Entity, is_layer: bool) -> (&'static str, String) {
    let grid = if is_layer { parent_grid(world, entity) } else { Some(entity) };
    let tag = match grid.and_then(|grid| world.get::<Grid2D>(grid)).map(|grid| grid.layout) {
        Some(GridLayout2D::Rectangular) => "[Rect]",
        Some(GridLayout2D::HexagonalPointyTop) => "[Hex P]",
        Some(GridLayout2D::HexagonalFlatTop) => "[Hex F]",
        Some(GridLayout2D::Isometric) => "[Iso]",
        None => "",
    };
    (tag, hierarchy_path(world, entity))
}

pub(super) fn request_creation(state: &mut EditorState, app: &mut App, candidate: Option<Entity>, requested: Option<GridLayout2D>) {
    if state.is_playing { return; }
    let grid = inspector::creation_grid(&app.world, candidate);
    let current = grid.and_then(|entity| app.world.get::<Grid2D>(entity).copied());
    let layout = requested.or(current.map(|grid| grid.layout)).unwrap_or(GridLayout2D::Rectangular);
    if let Some((grid, before)) = grid.zip(current).filter(|(_, grid)| grid.layout != layout) {
        open(state);
        state.tile_palette.layout_creation = Some(LayoutCreation { grid, before, layout });
        state.tile_palette.picker_focus = None;
        state.canvas_picker = Some(CREATE.into());
        state.open_menu = OpenMenu::CanvasPicker;
        return;
    }
    create_layer(state, app, grid, layout);
}

pub(super) fn finish_creation(state: &mut EditorState, app: &mut App, apply: bool) {
    if state.open_menu != OpenMenu::CanvasPicker || state.canvas_picker.as_deref() != Some(CREATE) { return; }
    let Some(pending) = state.tile_palette.layout_creation.take() else { return };
    state.close_menus();
    if !apply || state.is_playing { return; }
    if app.world.get::<Grid2D>(pending.grid) != Some(&pending.before)
        || inspector::creation_grid(&app.world, state.selected) != Some(pending.grid)
    {
        state.status_message = "Target Grid changed. Choose the Tilemap layout again.".into();
        return;
    }
    create_layer(state, app, Some(pending.grid), pending.layout);
}

fn create_layer(state: &mut EditorState, app: &mut App, grid: Option<Entity>, layout: GridLayout2D) {
    let Some(layer) = inspector::spawn_with_layout(state, app, grid, layout) else { return };
    deactivate_tool(state, "Target layer changed");
    select_layer(state, app, layer);
    state.scene_is_2d = true;
    state.set_rect_tool(false);
    state.viewport_tab = ViewportTab::Scene;
    state.open_dock_panel("scene_view", "Scene", &["game_view"]);
    open(state);
    state.focus_panel = FocusPanel::Scene;
}

pub(crate) fn picker_entries(state: &EditorState, app: &App, picker: &str) -> Option<Vec<MenuEntry>> {
    if picker == "TileCreateFolderPick" { return Some(assets::folders(state)); }
    if picker == CREATE {
        if let Some(pending) = state.tile_palette.layout_creation {
            let from = inspector::layout_name(pending.before.layout);
            let to = inspector::layout_name(pending.layout);
            return Some(vec![
                item_ex("TilePaletteLayoutChangeNotice", None, format!("Grid Layout   {from} → {to}"), "", false, false),
                item_ex("TilePaletteLayoutChangeChildren", None, "Existing layers will use the new layout", "", false, false),
                MenuEntry::Separator,
                item(CANCEL_LAYOUT, None, "Cancel", ""),
                item_ex(APPLY_LAYOUT, None, "Change Layout and Add Layer", "", !state.is_playing, false),
            ]);
        }
        return Some(creation_entries(state.is_playing));
    }
    if picker != "TilePaletteTarget" { return None; }
    let layers = layers(&app.world);
    let page = state.tile_palette.layer_page.min(layers.len().saturating_sub(1) / TARGET_PAGE_SIZE);
    let mut entries = Vec::new();
    let mut previous_grid = None;
    for &layer in layers.iter().skip(page * TARGET_PAGE_SIZE).take(TARGET_PAGE_SIZE) {
        let grid = app.world.get::<ParentEntity>(layer).map(|parent| parent.0);
        if !entries.is_empty() && previous_grid != grid { entries.push(MenuEntry::Separator); }
        previous_grid = grid;
        let (tag, path) = target_caption(&app.world, layer, true);
        let path = format!("{tag} {path}").trim_start().to_owned();
        let problem = layer_problem(&app.world, layer);
        let hint = if invalid_grid_parent(&app.world, layer).is_some() { INVALID_SIZE } else { problem.map_or("", LayerProblem::message) };
        entries.push(item_ex(format!("TilePaletteLayer_{}", layer.to_bits()), Some(ic::LAYERS), path, hint, !state.is_playing, state.tile_palette.target.get() == Some(layer)));
    }
    if page > 0 { entries.push(item("TileTargetPrevious", None, "Previous", "")); }
    if layers.len() > (page + 1) * TARGET_PAGE_SIZE { entries.push(item("TileTargetNext", None, "Next", "")); }
    if entries.is_empty() { entries.push(item_ex("TileTargetEmpty", None, "No Tilemap in this scene", "", false, false)); }
    Some(entries)
}
