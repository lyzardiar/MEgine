//! Tile Palette state and commands. Scene pointer input and the brush overlay are owned by the Scene tool.

#[path = "tile_palette_assets.rs"]
mod assets;
#[path = "tile_inspector_create_dialog.rs"]
mod inspector_create;
use inspector_create::{cancel_create, confirm_create};
pub(crate) use inspector_create::{begin_tile, begin_empty_tile, tile_create_name, set_tile_create_name, tile_sprite_details};
#[path = "tile_palette_ui.rs"]
mod ui;
#[path = "tile_palette_topology.rs"]
mod topology;
use topology::{APPLY_LAYOUT, CANCEL_LAYOUT, CREATE, ISO, RECT, POINTY, FLAT, invalid_grid_parent, parent_grid};
pub(crate) use topology::{INVALID_SIZE, choose_creation_in_palette, creation_entries, picker_entries, target_caption, topology_badge};
#[cfg(test)]
#[path = "tile_palette_tests.rs"]
mod tests;

use crate::{menu_engine::MenuEntry, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, World, WorldTransform, tilemap::{Grid2D, GridLayout2D, TileRef, Tilemap}};
use me_ui::{UiNodeId, UiTree};
use std::cell::{Cell, RefCell};
use winit::keyboard::KeyCode;

pub(crate) use assets::{animation_sprite_frames, begin_animated_create, project_entry};
pub(crate) use ui::{attach_create_dialog, attach_tooltip, build};

pub(crate) const ID: &str = "tile_palette";
pub(crate) const TITLE: &str = "Tile Palette";
pub(crate) const EDIT_ONLY: &str = "Tile editing is available in Edit Mode";

pub(crate) use crate::controls::tile_brush::Mode as TileTool;
use crate::controls::tile_brush::StampTransform;

impl TileTool {
    pub(crate) fn brush_mode(self) -> Self { self }
    fn button(self) -> &'static str {
        match self {
            Self::Paint => "TilePalettePaint", Self::Erase => "TilePaletteErase", Self::Pick => "TilePalettePick", Self::BoxFill => "TilePaletteBoxFill",
            Self::Bucket => "TilePaletteBucket", Self::Copy => "TilePaletteCopy", Self::Stamp => "TilePaletteStamp", Self::Random => "TilePaletteRandom",
        }
    }
}

#[derive(Default)]
pub(crate) struct TilePalette {
    catalog: RefCell<assets::Catalog>,
    chosen: Option<TileRef>,
    target: Cell<Option<Entity>>,
    inactive_target: Cell<Option<Entity>>,
    group: Cell<Option<Entity>>,
    active: Cell<bool>,
    pub(crate) tool: TileTool,
    search: String,
    cursor: usize,
    replace_text: bool,
    focus: Option<String>,
    list_focus: Option<String>,
    scroll: Cell<f32>,
    layout: RefCell<ui::FocusLayout>,
    create: Option<assets::CreateTile>,
    layer_page: usize,
    picker_focus: Option<String>,
    layout_creation: Option<topology::LayoutCreation>,
    project_reveal: RefCell<Option<std::path::PathBuf>>,
    project_reveal_offset: Cell<Option<f32>>,
    reported_errors: std::collections::HashMap<me_base::AssetGuid, (TileRef, String)>,
}

impl TilePalette {
    pub(crate) fn deactivate(&self) { self.active.set(false); }
    pub(crate) fn project_reveal(&self) -> Option<std::path::PathBuf> { self.project_reveal.borrow().clone() }
    pub(crate) fn set_project_reveal_offset(&self, offset: f32) { self.project_reveal_offset.set(Some(offset)); }
    pub(crate) fn take_project_reveal_offset(&self) -> Option<f32> { self.project_reveal.borrow_mut().take(); self.project_reveal_offset.take() }
    pub(crate) fn active_tool(&self) -> Option<TileTool> { self.active.get().then_some(self.tool) }
    pub(crate) fn target_layer(&self, world: &World) -> Option<Entity> {
        self.target.get().filter(|&entity| layer_problem(world, entity).is_none())
    }
    pub(crate) fn selected_tile(&self, state: &EditorState) -> Option<TileRef> {
        let mut catalog = self.catalog.borrow_mut();
        catalog.update(state);
        let reference = catalog.reference(self.chosen.as_ref()?);
        catalog.details(&reference).error.is_none().then_some(reference)
    }
}

pub(crate) fn open(state: &mut EditorState) {
    if !state.dock.is_tab_active(ID) { state.open_dock_panel(ID, TITLE, &["project", "console"]); }
    state.focus_panel = FocusPanel::TilePalette;
}

pub(crate) fn select_from_hierarchy(state: &mut EditorState, world: &World, entity: Option<Entity>) {
    let palette = &state.tile_palette;
    if let Some(layer) = entity.filter(|&e| world.get::<Tilemap>(e).is_some()) {
        palette.group.set(world.get::<ParentEntity>(layer).map(|parent| parent.0));
        set_target(state, world, layer);
    } else {
        palette.target.set(None);
        palette.inactive_target.set(None);
        palette.group.set(entity.filter(|&e| world.get::<Grid2D>(e).is_some()));
        palette.deactivate();
        state.tile_brush.deactivate("Target layer changed");
        state.tile_brush.set_target(None);
    }
}

fn set_target(state: &mut EditorState, world: &World, layer: Entity) {
    let palette = &state.tile_palette;
    if let Some(problem) = layer_problem(world, layer) {
        palette.target.set(None);
        palette.inactive_target.set(Some(layer));
        palette.deactivate();
        state.tile_brush.deactivate("Target layer changed");
        state.tile_brush.set_target(None);
        state.status_message = problem.message().into();
        return;
    }
    palette.target.set(Some(layer));
    palette.inactive_target.set(None);
    state.tile_brush.set_target(Some(layer));
}

pub(crate) fn sync(state: &EditorState, app: &App) {
    let palette = &state.tile_palette;
    if state.is_playing || !state.scene_is_2d { palette.deactivate(); }
    if palette.group.get().is_some_and(|group| app.world.get::<Grid2D>(group).is_none()) { palette.group.set(None); }
    if let Some(entity) = palette.target.get().filter(|&e| layer_problem(&app.world, e).is_some()) {
        palette.inactive_target.set(Some(entity));
        palette.target.set(None);
        palette.deactivate();
    }
}

pub(crate) fn reset_scene(state: &mut EditorState) {
    state.tile_preview_clock = Default::default();
    state.tile_palette.target.set(None);
    state.tile_palette.inactive_target.set(None);
    state.tile_palette.group.set(None);
    state.tile_palette.layout_creation = None;
    state.tile_palette.deactivate();
}

pub(crate) fn rule_play_brush(state: &EditorState) -> Option<(Entity, TileRef, TileTool)> {
    let reference = state.tile_palette.chosen.as_ref()?;
    if !assets::variant_path(&reference.tile_path) && !crate::rule_tile_actions::is_asset(std::path::Path::new(&reference.tile_path)) { return None; }
    Some((state.tile_palette.target.get()?, reference.clone(), state.tile_palette.active_tool()?))
}

pub(crate) fn restore_rule_play_brush(state: &mut EditorState, app: &App, id_map: &std::collections::HashMap<u64, Entity>) {
    let Some((layer, reference, tool)) = state.rule_tile.play_brush.take() else { return };
    let Some(&layer) = id_map.get(&layer.to_bits()) else { return };
    set_target(state, &app.world, layer);
    pick_tile(state, Some(reference));
    activate_tool(state, app, tool);
}

pub(crate) fn choose_created_rule(state: &mut EditorState, reference: TileRef) {
    pick_tile(state, Some(reference));
    if !state.dock.is_tab_active(ID) { open(state); }
}

pub(crate) use assets::{cancel_create_for_play, ping as ping_path, reveal as reveal_path, resolve_rule, rule_atlas_fallback, rule_default_key, rule_sprite_available, with_tile_assets};
pub(crate) use assets::{VariantSpritePreview, variant_sprite_path, variant_sprite_preview};

pub(crate) fn pick_tile(state: &mut EditorState, reference: Option<TileRef>) -> bool {
    let from_scene = state.focus_panel == FocusPanel::Scene;
    let reference = reference.map(|reference| assets::published_reference(state, &reference));
    set_selected(state, reference);
    let invalid = diagnose(state);
    if invalid && from_scene {
        open(state);
        state.focus_panel = FocusPanel::Scene;
    }
    invalid
}

pub(crate) fn focus_diagnostic(state: &mut EditorState) {
    open(state);
    state.tile_palette.scroll.set(0.0);
}

fn resolve_stamp_tile(catalog: &mut assets::Catalog, reference: &TileRef) -> Option<TileRef> {
    let current = catalog.reference(reference);
    catalog.details(&current).error.is_none().then_some(current)
}

pub(crate) fn stamp_tile(state: &EditorState, reference: &TileRef) -> Option<TileRef> {
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    resolve_stamp_tile(&mut catalog, reference)
}

pub(crate) fn refresh_selected(state: &mut EditorState) {
    if state.tile_palette.reported_errors.is_empty() && state.tile_palette.chosen.is_none() && state.tile_brush.stamp_size() == 0 { return; }
    let mut catalog = state.tile_palette.catalog.borrow_mut();
    catalog.update(state);
    state.tile_brush.refresh_stamp(|reference| resolve_stamp_tile(&mut catalog, reference));
    if state.tile_brush.stamp_size() == 0 && state.tile_palette.active_tool().is_some_and(TileTool::uses_stamp) { state.tile_palette.deactivate(); }
    state.tile_palette.reported_errors.retain(|_, (reference, _)| catalog.details(reference).error.is_some());
    let reference = state.tile_palette.chosen.as_ref().map(|reference| catalog.reference(reference));
    drop(catalog);
    if state.tile_palette.chosen != reference { set_selected(state, reference); }
    diagnose(state);
}

fn set_selected(state: &mut EditorState, reference: Option<TileRef>) {
    state.tile_brush.set_tile(reference.clone());
    state.tile_palette.chosen = reference;
}

pub(crate) fn escape(state: &mut EditorState) -> bool {
    if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some("TileCreateFolderPick") {
        state.close_menus();
        state.focused_input = FocusedInput::TileCreateName;
        return true;
    }
    if state.open_menu != OpenMenu::None { return false; }
    if state.tile_palette.create.is_some() { cancel_create(state); return true; }
    if state.focused_input == FocusedInput::TilePaletteSearch {
        state.focused_input = FocusedInput::None;
        state.ime_preedit.clear();
        return true;
    }
    if state.focus_panel == FocusPanel::TilePalette && state.tile_palette.active_tool().is_some() && state.focused_input == FocusedInput::None {
        deactivate_tool(state, "");
        return true;
    }
    false
}

fn diagnose(state: &mut EditorState) -> bool {
    let Some(reference) = state.tile_palette.chosen.clone() else { return false; };
    let error = {
        let mut catalog = state.tile_palette.catalog.borrow_mut();
        catalog.update(state);
        catalog.details(&reference).error
    };
    let Some(error) = error else { state.tile_palette.reported_errors.remove(&reference.tile_guid); return false; };
    if state.tile_palette.reported_errors.get(&reference.tile_guid).is_none_or(|(_, previous)| *previous != error) {
        let variant = assets::variant_path(&reference.tile_path);
        let rule = crate::rule_tile_actions::is_asset(std::path::Path::new(&reference.tile_path));
        let kind = if variant { "RuleTileVariant" } else if rule { "RuleTile" } else { "Tile" };
        let message = format!("{kind} {} · {} · {error}", reference.tile_guid, reference.tile_path);
        state.tile_palette.reported_errors.insert(reference.tile_guid, (reference, error));
        if rule || variant { state.status_message = message; } else { state.log("WARN", message); }
    }
    true
}

#[derive(Clone, Copy)]
pub(crate) enum LayerProblem {
    Missing, Disabled, Inactive, NoParentGrid, NonUnitTransform, BadGrid(me_ecs::tilemap::GridError2D),
}

impl LayerProblem {
    pub(crate) fn message(self) -> &'static str {
        use me_ecs::tilemap::GridError2D::*;
        match self {
            Self::Missing => "Target Layer was removed · Select Layer",
            Self::Disabled => "Layer is disabled · Select Layer",
            Self::Inactive => "Layer or an ancestor is inactive · Select Layer",
            Self::NoParentGrid | Self::BadGrid(MissingParentGrid) => "Layer requires a parent Grid · Reparent in Hierarchy",
            Self::NonUnitTransform | Self::BadGrid(NonIdentityLayerTransform) => "Layer Local Transform must be identity",
            Self::BadGrid(InvalidCellSize) => "Grid cell sizes must be finite and positive",
            Self::BadGrid(NonFiniteMatrix | NonAffineMatrix) => "Grid Transform must be finite and affine",
            Self::BadGrid(TiltedPlane) => "Grid plane must be parallel to world XY",
            Self::BadGrid(DegenerateMatrix) => "Grid Transform must be invertible",
            Self::BadGrid(ShearedMatrix) => "Grid Transform contains shear",
        }
    }
}

pub(crate) fn layer_problem(world: &World, entity: Entity) -> Option<LayerProblem> {
    let Some(layer) = world.get::<Tilemap>(entity) else { return Some(LayerProblem::Missing) };
    if !layer.enabled { return Some(LayerProblem::Disabled); }
    if !ancestors_active(world, entity) { return Some(LayerProblem::Inactive); }
    me_ecs::tilemap::layer_grid_geometry(world, entity).err().map(|error| match error {
        me_ecs::tilemap::GridError2D::MissingParentGrid => LayerProblem::NoParentGrid,
        me_ecs::tilemap::GridError2D::NonIdentityLayerTransform => LayerProblem::NonUnitTransform,
        error => LayerProblem::BadGrid(error),
    })
}

pub(crate) fn unit_trs(local: &LocalTransform) -> bool {
    local.translation == [0.0; 3] && local.scale == [1.0; 3] && (local.rotation == [0.0, 0.0, 0.0, 1.0] || local.rotation == [0.0, 0.0, 0.0, -1.0])
}

pub(crate) fn grid_problem(world: &World, entity: Entity) -> Option<LayerProblem> {
    let grid = world.get::<Grid2D>(entity)?;
    let matrix = world.get::<WorldTransform>(entity).map(WorldTransform::to_mat4)
        .or_else(|| world.get::<LocalTransform>(entity).map(|local| me_base::Mat4::from(local.to_affine()))).unwrap_or(me_base::Mat4::IDENTITY);
    grid.geometry(matrix).err().map(LayerProblem::BadGrid)
}

fn ancestors_active(world: &World, mut entity: Entity) -> bool {
    for _ in 0..world.entities().len() {
        if world.get::<SceneActive>(entity).is_some_and(|active| !active.0) { return false; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return true };
        entity = parent.0;
    }
    false
}

pub(crate) fn hierarchy_path(world: &World, mut entity: Entity) -> String {
    let mut path = Vec::new();
    for _ in 0..world.entities().len() {
        path.push(world.get::<me_scene::SceneName>(entity).map_or_else(|| format!("Entity #{}", entity.index()), |name| name.0.clone()));
        let Some(parent) = world.get::<ParentEntity>(entity) else { break };
        entity = parent.0;
    }
    path.reverse();
    path.join(" / ")
}

pub(super) fn layers(world: &World) -> Vec<Entity> {
    #[allow(deprecated)]
    let mut layers: Vec<_> = world.iter_entities().filter(|entity| entity.contains::<Tilemap>()).map(|entity| entity.id()).collect();
    layers.sort_by_key(|&layer| {
        let mut path = Vec::new();
        let mut entity = layer;
        for _ in 0..world.entities().len() {
            path.push(me_ecs::sibling_sort_key(entity, world.get(entity), world.get(entity)));
            let Some(parent) = world.get::<ParentEntity>(entity) else { break };
            entity = parent.0;
        }
        path.reverse();
        path
    });
    layers
}

fn select_layer(state: &mut EditorState, app: &App, layer: Entity) {
    if !app.world.entities().contains(layer) { return; }
    state.select_entity(Some(layer), app);
    state.selected_asset = None;
    let mut entity = layer;
    for _ in 0..app.world.entities().len() {
        let Some(parent) = app.world.get::<ParentEntity>(entity) else { break };
        entity = parent.0;
        state.collapsed_nodes.remove(&entity.to_bits());
    }
    state.collapsed_nodes.remove(&crate::panels::SCENE_ROOT_KEY);
}

pub(crate) fn deactivate_tool(state: &mut EditorState, reason: &str) {
    state.tile_palette.deactivate();
    state.tile_brush.deactivate(reason);
}

pub(crate) fn activate_tool(state: &mut EditorState, app: &App, tool: TileTool) -> bool {
    sync(state, app);
    if state.is_playing || state.tile_palette.target_layer(&app.world).is_none() || !state.scene_is_2d { return false; }
    if tool.uses_tile() && state.tile_palette.selected_tile(state).is_none() {
        state.status_message = "Select a Tile to paint".into();
        if state.tile_palette.chosen.is_some() { return false; }
    }
    if tool.uses_stamp() && !stamp_available(state, app, tool) {
        state.status_message = "Use Copy to drag a sample in Scene first".into();
        return false;
    }
    if !crate::controls::tile_brush::activate(state, app, tool.brush_mode()) { return false; }
    state.set_rect_tool(false);
    state.gizmo_mode = me_render::GizmoMode::View;
    state.tile_palette.tool = tool;
    state.tile_palette.active.set(true);
    true
}

fn stamp_available(state: &EditorState, app: &App, tool: TileTool) -> bool {
    state.tile_palette.target.get().and_then(|layer| parent_grid(&app.world, layer)).and_then(|grid| app.world.get::<Grid2D>(grid))
        .is_some_and(|grid| state.tile_brush.has_pattern(tool, grid.layout))
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if let Some(tool) = TileTool::ALL.into_iter().find(|tool| tool.button() == name) {
        activate_tool(state, app, tool);
        return true;
    }
    if let Some(bits) = name.strip_prefix("TilePaletteLayer_").and_then(|tail| tail.parse::<u64>().ok()) {
        if !state.is_playing && let Some(layer) = Entity::try_from_bits(bits)
            && app.world.get::<Tilemap>(layer).is_some()
        {
            select_layer(state, app, layer);
        }
        return true;
    }
    if let Some(raw) = name.strip_prefix("TilePaletteTile_").and_then(|raw| raw.parse::<me_base::AssetGuid>().ok()) {
        let reference = state.tile_palette.catalog.borrow().entries(&state.tile_palette.search).into_iter().find(|reference| reference.tile_guid == raw);
        if let Some(reference) = reference { pick_tile(state, Some(reference)); }
        return true;
    }
    if assets::folder_command(state, name) { return true; }
    match name {
        "Win_TilePalette" => open(state),
        "TilePaletteRotate" | "TilePaletteFlipX" | "TilePaletteFlipY" => {
            if !state.is_playing && state.scene_is_2d && stamp_available(state, app, TileTool::Stamp) {
                let action = match name {
                    "TilePaletteRotate" => StampTransform::Rotate,
                    "TilePaletteFlipX" => StampTransform::FlipX,
                    _ => StampTransform::FlipY,
                };
                state.tile_brush.transform_stamp(action);
                activate_tool(state, app, TileTool::Stamp);
            }
        }
        "CreateTilemapBtn" | RECT | ISO | POINTY | FLAT => {
            let picker_open = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(CREATE);
            if picker_open && state.tile_palette.layout_creation.is_some() { return true; }
            let grid = if picker_open { state.tile_palette.group.get() } else { state.selected };
            state.close_menus();
            state.tile_palette.layout_creation = None;
            let layout = match name {
                RECT => Some(GridLayout2D::Rectangular),
                ISO => Some(GridLayout2D::Isometric),
                POINTY => Some(GridLayout2D::HexagonalPointyTop),
                FLAT => Some(GridLayout2D::HexagonalFlatTop),
                _ => None,
            };
            topology::request_creation(state, app, grid, layout);
        }
        APPLY_LAYOUT | CANCEL_LAYOUT => topology::finish_creation(state, app, name == APPLY_LAYOUT),
        CREATE => {
            if state.is_playing { return true; }
            if state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(CREATE)
                && state.tile_palette.layout_creation.is_some()
            {
                topology::finish_creation(state, app, false);
                return true;
            }
            state.tile_palette.layout_creation = None;
            if let Some(grid) = state.tile_palette.group.get().filter(|&grid| me_scene::transaction::validate_tilemap_grid(&app.world, grid).is_ok()) {
                topology::request_creation(state, app, Some(grid), None);
            } else {
                state.tile_palette.picker_focus = None;
                state.canvas_picker = Some(CREATE.into());
                state.open_menu = OpenMenu::CanvasPicker;
            }
        }
        "TilePaletteSelectGrid" => {
            if !state.is_playing && let Some(grid) = state.tile_palette.inactive_target.get().and_then(|layer| invalid_grid_parent(&app.world, layer)) {
                state.focus_panel = FocusPanel::Hierarchy;
                select_layer(state, app, grid);
                state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
            }
        }
        "TilePaletteTarget" | "TileTargetNext" | "TileTargetPrevious" => {
            if state.is_playing { return true; }
            state.tile_palette.layer_page = if name == "TilePaletteTarget" {
                0
            } else {
                let count = app.world.query::<&Tilemap>().iter(&app.world).count();
                let last = count.saturating_sub(1) / topology::TARGET_PAGE_SIZE;
                let current = state.tile_palette.layer_page.min(last);
                if name == "TileTargetNext" { (current + 1).min(last) } else { current.saturating_sub(1) }
            };
            state.tile_palette.picker_focus = None;
            state.canvas_picker = Some("TilePaletteTarget".into());
            state.open_menu = OpenMenu::CanvasPicker;
        }
        "TilePaletteSearch" => {
            state.tile_palette.replace_text = false;
            state.focused_input = FocusedInput::TilePaletteSearch;
            state.tile_palette.cursor = state.tile_palette.search.len();
        }
        "TilePaletteClearFilter" | "TilePaletteClearSelectedFilter" => {
            state.tile_palette.search.clear();
            state.tile_palette.replace_text = false;
            state.tile_palette.cursor = 0;
            state.tile_palette.scroll.set(0.0);
            state.tile_palette.focus = Some("TilePaletteSearch".into());
            state.focused_input = FocusedInput::TilePaletteSearch;
        }
        "TilePaletteSelectLayer" => {
            if let Some(layer) = state.tile_palette.inactive_target.get().filter(|&e| app.world.entities().contains(e)) {
                select_layer(state, app, layer);
                state.open_dock_panel("hierarchy", "Hierarchy", &["scene_view"]);
            } else { return command("TilePaletteTarget", state, app); }
        }
        "TilePaletteProject" => {
            state.open_dock_panel("project", "Project", &[ID, "console"]);
            state.focus_panel = FocusPanel::Project;
        }
        "TilePaletteReimport" if state.is_playing => return true,
        "TileOpenAtlasBtn" if state.focus_panel != FocusPanel::TilePalette => return false,
        "TilePalettePing" | "TilePaletteReimport" | "TilePaletteAtlas" | "TileOpenAtlasBtn" | "RuleTileOpenAtlasBtn" | "TilePaletteEditRulesBtn" | "TilePaletteEditTileBtn" | "TilePaletteInspectVariantBtn" => {
            let Some(reference) = &state.tile_palette.chosen else { return true };
            let path = {
                let mut catalog = state.tile_palette.catalog.borrow_mut();
                catalog.update(state);
                if matches!(name, "TilePaletteAtlas" | "TileOpenAtlasBtn" | "RuleTileOpenAtlasBtn") { catalog.details(reference).fallback }
                else { catalog.ping_path(state, reference) }
            };
            if let Some(path) = path {
                if name == "TilePaletteEditRulesBtn" { crate::rule_tile_actions::edit_rules(state, path); return true; }
                if matches!(name, "TilePaletteEditTileBtn" | "TilePaletteInspectVariantBtn") { assets::edit_tile(state, path); return true; }
                assets::ping(state, path);
                if name == "TilePaletteReimport" && state.reimport_selected_asset() {
                    diagnose(state);
                }
            }
        }
        "AssetCreateTileBtn" => {
            if let Some(path) = state.selected_asset.clone() { assets::begin(state, &path, 0); }
        }
        "SpriteSliceCreateTileBtn" => {
            if let Some(draft) = &state.sprite_import {
                let (path, id) = (draft.path().to_owned(), draft.selected_slice);
                if id != 0 { assets::begin(state, &path, id); }
            }
        }
        "AssetCreate_AnimatedTile" | "AssetCreateAnimTileBtn" | "SpriteSliceCreateAnimTileBtn" => assets::open_animated_dialog(state, name),
        "TileCreateFolderPick" => assets::open_folder_picker(state),
        "TileCreateName" => state.focused_input = FocusedInput::TileCreateName,
        "TileCreateConfirm" => confirm_create(state),
        "TileCreateCancel" => cancel_create(state),
        _ => return false,
    }
    true
}

pub(crate) fn press(name: &str, state: &mut EditorState, app: &mut App) {
    if name == "TilePaletteReimport" && state.is_playing { return; }
    state.release_game_input();
    state.focus_panel = FocusPanel::TilePalette;
    if name != "TilePaletteSearch" { crate::keyboard::finish_text_focus(state, app); }
    if name == CREATE && state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(CREATE)
        && state.tile_palette.layout_creation.is_some()
    {
        topology::finish_creation(state, app, false);
        return;
    }
    state.close_menus();
    state.tile_palette.focus = Some(name.into());
    if name.starts_with("TilePaletteTile_") { state.tile_palette.list_focus = Some(name.into()); }
    command(name, state, app);
}

pub(crate) fn scroll(state: &EditorState, delta: f32) {
    let palette = &state.tile_palette;
    palette.scroll.set((palette.scroll.get() - delta * 30.0).clamp(0.0, palette.layout.borrow().max_scroll));
}

pub(crate) fn text(state: &mut EditorState, text: &str) -> bool {
    let palette = &mut state.tile_palette;
    match state.focused_input {
        FocusedInput::TilePaletteSearch => {
            if std::mem::take(&mut palette.replace_text) { palette.search.clear(); palette.cursor = 0; }
            palette.search.insert_str(palette.cursor, text);
            palette.cursor += text.len();
            palette.scroll.set(0.0);
        }
        FocusedInput::TileCreateName => {
            if let Some(draft) = &mut palette.create {
                if std::mem::take(&mut palette.replace_text) { draft.name.clear(); }
                draft.name.push_str(text);
                draft.error = None;
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn picker_focused(state: &EditorState, id: &str) -> bool {
    state.open_menu == OpenMenu::CanvasPicker && matches!(state.canvas_picker.as_deref(), Some(CREATE | "TilePaletteTarget" | "TileCreateFolderPick"))
        && state.tile_palette.picker_focus.as_deref() == Some(id)
}

fn picker_key(state: &mut EditorState, app: &mut App, code: KeyCode, reverse: bool) -> bool {
    if state.open_menu != OpenMenu::CanvasPicker { return false; }
    let Some(picker @ (CREATE | "TilePaletteTarget" | "TileCreateFolderPick")) = state.canvas_picker.as_deref() else { return false; };
    let ids: Vec<_> = picker_entries(state, app, picker).unwrap_or_default().into_iter().filter_map(|entry| match entry {
        MenuEntry::Item { id, enabled: true, .. } => Some(id), _ => None,
    }).collect();
    if code == KeyCode::Escape && picker == CREATE {
        state.tile_palette.layout_creation = None;
        state.close_menus();
        return true;
    }
    if ids.is_empty() { return true; }
    let focus = state.tile_palette.picker_focus.as_deref().and_then(|focus| ids.iter().position(|id| id == focus));
    match code {
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => {
            let i = focus.unwrap_or(0);
            if picker != CREATE { state.close_menus(); }
            state.tile_palette.picker_focus = None;
            if !command(&ids[i], state, app) { crate::inspector_2d_actions::handle_command(&ids[i], state, app); }
        }
        KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Tab | KeyCode::Home | KeyCode::End => {
            let prev = code == KeyCode::ArrowUp || code == KeyCode::Tab && reverse;
            let index = match code {
                KeyCode::Home => 0,
                KeyCode::End => ids.len() - 1,
                _ if prev => focus.map_or(ids.len() - 1, |i| (i + ids.len() - 1) % ids.len()),
                _ => focus.map_or(0, |i| (i + 1) % ids.len()),
            };
            state.tile_palette.picker_focus = Some(ids[index].clone());
        }
        _ => {}
    }
    true
}

pub(crate) fn key(code: KeyCode, ctrl: bool, shift: bool, alt: bool, state: &mut EditorState, app: &mut App) -> bool {
    if state.open_menu != OpenMenu::None { return picker_key(state, app, code, shift); }
    if state.tile_palette.create.is_some() {
        let palette = &mut state.tile_palette;
        match code {
            KeyCode::Escape => cancel_create(state),
            KeyCode::Enter | KeyCode::NumpadEnter => confirm_create(state),
            KeyCode::KeyA if ctrl => palette.replace_text = true,
            KeyCode::Backspace => if let Some(draft) = &mut palette.create {
                if std::mem::take(&mut palette.replace_text) { draft.name.clear(); } else { draft.name.pop(); }
                draft.error = None;
            },
            _ => return state.focused_input != FocusedInput::TileCreateName,
        }
        return true;
    }
    if state.focus_panel != FocusPanel::TilePalette || !state.dock.is_tab_active(ID) { return false; }
    let search = state.focused_input == FocusedInput::TilePaletteSearch;
    if search && code != KeyCode::Tab {
        let palette = &mut state.tile_palette;
        match code {
            KeyCode::KeyA if ctrl => palette.replace_text = true,
            KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter => state.focused_input = FocusedInput::None,
            KeyCode::ArrowLeft => palette.cursor = palette.search[..palette.cursor].char_indices().next_back().map_or(0, |(i, _)| i),
            KeyCode::ArrowRight => palette.cursor += palette.search[palette.cursor..].chars().next().map_or(0, char::len_utf8),
            KeyCode::Home => palette.cursor = 0,
            KeyCode::End => palette.cursor = palette.search.len(),
            KeyCode::Backspace | KeyCode::Delete => {
                if std::mem::take(&mut palette.replace_text) { palette.search.clear(); palette.cursor = 0; }
                else if code == KeyCode::Backspace {
                    let start = palette.search[..palette.cursor].char_indices().next_back().map_or(0, |(i, _)| i);
                    palette.search.drain(start..palette.cursor);
                    palette.cursor = start;
                } else {
                    let end = palette.cursor + palette.search[palette.cursor..].chars().next().map_or(0, char::len_utf8);
                    palette.search.drain(palette.cursor..end);
                }
                palette.scroll.set(0.0);
            }
            _ => return false,
        }
        return true;
    }
    if ctrl || alt { return false; }
    let palette = &mut state.tile_palette;
    if code == KeyCode::Escape { deactivate_tool(state, ""); return true; }
    let focus = palette.focus.as_deref().unwrap_or("");
    let next = {
        let layout = palette.layout.borrow();
        if code == KeyCode::Tab { layout.tab(focus, shift) } else { layout.direction(focus, code) }
    };
    if let Some(next) = next {
        if next.starts_with("TilePaletteTile_") { palette.list_focus = Some(next.clone()); }
        palette.layout.borrow().reveal(palette, &next);
        palette.focus = Some(next.clone());
        state.focused_input = FocusedInput::None;
        if next == "TilePaletteSearch" { command(&next, state, app); }
        return true;
    }
    if matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) && !shift {
        let focus = focus.to_owned();
        return command(&focus, state, app);
    }
    false
}
