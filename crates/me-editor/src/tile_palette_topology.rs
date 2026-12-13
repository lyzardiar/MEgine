//! Topology-aware Tilemap creation and target layer picker.

use super::{*, assets};
use crate::{menu_engine::{item, item_ex}, state::ViewportTab};
use me_ui::icons::lucide as ic;

pub(super) const CREATE: &str = "TilePaletteCreate";
pub(super) const RECT: &str = "Menu_CreateTilemap_Rect";
pub(super) const POINTY: &str = "Menu_CreateTilemap_Pointy";
pub(super) const FLAT: &str = "Menu_CreateTilemap_Flat";
pub(super) const ISO: &str = "Menu_CreateTilemap_Iso";
pub(crate) const INVALID_SIZE: &str = "(Invalid Grid Cell Size)";
pub(super) const TARGET_PAGE_SIZE: usize = 10;

pub(crate) fn creation_entries(playing: bool) -> Vec<MenuEntry> {
    vec![item_ex(RECT, None, "Rectangular", "", !playing, false),
        item_ex(POINTY, None, "Hexagonal Pointy Top", "", !playing, false), item_ex(FLAT, None, "Hexagonal Flat Top", "", !playing, false),
        item_ex(ISO, None, "Isometric", "", !playing, false)]
}

pub(crate) fn choose_creation_in_palette(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(CREATE)
        && matches!(name, RECT | ISO | POINTY | FLAT) && command(name, state, app)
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

pub(super) fn create_layer(state: &mut EditorState, app: &mut App, grid: Option<Entity>, layout: GridLayout2D) {
    let Some(layer) = crate::inspector_tilemap::spawn_with_layout(state, app, grid, layout) else { return };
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
    if picker == CREATE { return Some(creation_entries(state.is_playing)); }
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
