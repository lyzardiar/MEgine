//! Scene authoring state and the single-patch Tile Brush input contract.

use crate::controls_ctx::resolve_hit;
use crate::state::{ActiveModal, EditorState, FocusedInput, OpenMenu};
use crate::tile_brush_rule_preview::{self as rules, SceneCellDiagnostic};
use me_app::App;
use me_base::Mat4;
use me_ecs::tilemap::{CellCoord, GridGeometry2D, GridLayout2D, TileCellEdit, TileRef, Tilemap, layer_grid_geometry};
use me_ecs::{Entity, ParentEntity, WorldTransform};
use me_render::tile_assets::{ReadyTile, TileAssetState, TileAssets};
use me_scene::{SceneOp, TransactionBatch};
use me_ui::{UiRect, UiTree};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[path = "tile_brush_overlay.rs"]
pub(crate) mod overlay;
#[path = "tile_brush_toolbar.rs"]
pub(crate) mod toolbar;
#[path = "tile_brush_pattern.rs"]
mod pattern;
use pattern::{Stamp, MAX_STAMP_CELLS};
pub(crate) use pattern::StampTransform;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Mode { #[default] Paint, Erase, Pick, BoxFill, Bucket, Copy, Stamp, Random }

impl Mode {
    pub(crate) const ALL: [Self; 8] = [Self::Paint, Self::Erase, Self::Pick, Self::BoxFill, Self::Bucket, Self::Copy, Self::Stamp, Self::Random];

    pub(crate) fn uses_tile(self) -> bool { matches!(self, Self::Paint | Self::BoxFill | Self::Bucket) }
    pub(crate) fn uses_stamp(self) -> bool { matches!(self, Self::Stamp | Self::Random) }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Paint => "Paint", Self::Erase => "Erase", Self::Pick => "Pick", Self::BoxFill => "Box Fill",
            Self::Bucket => "Bucket", Self::Copy => "Copy", Self::Stamp => "Stamp", Self::Random => "Random",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Target {
    pub(super) layer: Entity,
    pub(super) grid: GridGeometry2D,
    grid_entity: Entity,
    matrix: Mat4,
    pub(super) color: [f32; 4],
}

#[derive(Debug, PartialEq)]
struct StrokeLock {
    generation: u64,
    target: Target,
    mode: Mode,
    tile: Option<TileRef>,
    sample: Option<Arc<ReadyTile>>,
    rule_revision: Option<u64>,
    stamp: Option<Arc<Stamp>>,
    seed: u64,
}

const MAX_FILL_CELLS: usize = 16_384;

struct Stroke {
    lock: StrokeLock,
    last: Option<CellCoord>,
    anchor: Option<CellCoord>,
    error: Option<String>,
    cells: HashMap<CellCoord, TileCellEdit>,
    chunks: HashMap<[i32; 2], usize>,
    changed: usize,
}

impl Stroke {
    fn new(lock: StrokeLock) -> Self {
        Self { lock, last: None, anchor: None, error: None, cells: HashMap::new(), chunks: HashMap::new(), changed: 0 }
    }

    fn extend(&mut self, cell: Option<CellCoord>, tilemap: &Tilemap) {
        let Some(cell) = cell else { self.last = None; return; };
        let previous = self.last.replace(cell);
        let mode = self.lock.mode;
        if mode == Mode::Bucket {
            if self.anchor.is_none() {
                self.anchor = Some(cell);
                self.flood(cell, tilemap);
            }
        } else if matches!(mode, Mode::BoxFill | Mode::Copy) {
            let anchor = *self.anchor.get_or_insert(cell);
            if previous == Some(cell) { return; }
            let (min_x, max_x) = (anchor.x.min(cell.x), anchor.x.max(cell.x));
            let (min_y, max_y) = (anchor.y.min(cell.y), anchor.y.max(cell.y));
            let limit = if mode == Mode::Copy { MAX_STAMP_CELLS } else { MAX_FILL_CELLS };
            self.error = None;
            if i64::from(max_x - min_x + 1) * i64::from(max_y - min_y + 1) > limit as i64 {
                self.error = Some(format!("{} exceeds {limit} cells", mode.label()));
                return;
            }
            let mut previous = std::mem::take(&mut self.cells);
            self.chunks.clear();
            self.changed = 0;
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let coord = CellCoord::new(x, y);
                    let edit = previous.remove(&coord).unwrap_or_else(|| {
                        let before = tilemap.tile_at(coord).cloned();
                        let after = if mode == Mode::Copy { before.clone() } else { self.lock.tile.clone() };
                        TileCellEdit { coord, before, after }
                    });
                    self.record(edit);
                }
            }
        } else if mode.uses_stamp() {
            self.paint_pattern(previous, cell, tilemap);
        } else {
            self.lock.target.grid.layout().interpolate_stroke(previous.unwrap_or(cell), cell, |coord| {
                if !self.cells.contains_key(&coord) {
                    self.record(TileCellEdit { coord, before: tilemap.tile_at(coord).cloned(), after: self.lock.tile.clone() });
                }
            });
        }
    }

    fn record(&mut self, edit: TileCellEdit) {
        let coord = edit.coord;
        let changed = edit.before != edit.after;
        let was_changed = self.cells.insert(coord, edit).is_some_and(|old| old.before != old.after);
        if was_changed == changed { return; }
        let chunk = coord.split().expect("valid stroke coordinate").0;
        if changed {
            self.changed += 1;
            *self.chunks.entry(chunk).or_default() += 1;
        } else {
            self.changed -= 1;
            let count = self.chunks.get_mut(&chunk).expect("overlapping stamp");
            *count -= 1;
            if *count == 0 { self.chunks.remove(&chunk); }
        }
    }

    fn changes(&self) -> impl Iterator<Item = &TileCellEdit> {
        self.cells.values().filter(|edit| self.error.is_none() && edit.before != edit.after)
    }

    fn status(&self) -> String {
        if let Some(error) = &self.error { return error.clone(); }
        if self.lock.mode == Mode::Copy { return format!("Copy · {} cells selected · release to capture", self.cells.len()); }
        format!("{} in progress · {} changed cells · {} chunks · Esc cancels", self.lock.mode.label(), self.changed, self.chunks.len())
    }
}

#[derive(Default)]
pub(crate) struct TileBrush {
    target: Option<Entity>,
    tile: Option<TileRef>,
    stamp: Option<Arc<Stamp>>,
    seed: u64,
    mode: Option<Mode>,
    pub(crate) menu_open: bool,
    generation: u64,
    sample: Option<Arc<ReadyTile>>,
    rule_revision: Option<u64>,
    pub(super) hover: Option<CellCoord>,
    pinned_cell: Option<CellCoord>,
    cell_diagnostic: Option<(SceneCellDiagnostic, u64, u64)>,
    stroke: Option<Stroke>,
    pointer: Option<[f32; 2]>,
    feedback: Option<String>,
    scroll_until: Option<Instant>,
}

impl TileBrush {
    pub(crate) fn target(&self) -> Option<Entity> { self.target }
    pub(crate) fn tile(&self) -> Option<&TileRef> { self.tile.as_ref() }
    pub(crate) fn can_paint(&self) -> bool { self.sample.is_some() || self.rule_revision.is_some() }
    pub(crate) fn set_rule_state(&mut self, revision: Option<u64>) { self.rule_revision = revision; }
    pub(crate) fn mode(&self) -> Option<Mode> { self.mode }
    pub(crate) fn clear_feedback(&mut self) { self.feedback = None; }
    #[cfg(test)]
    pub(crate) fn hover_cell(&self) -> Option<CellCoord> { self.hover }
    #[cfg(test)]
    pub(crate) fn preview_counts(&self) -> Option<(usize, usize)> { self.stroke.as_ref().map(|stroke| (stroke.changed, stroke.chunks.len())) }
    pub(crate) fn captured(&self) -> bool { self.stroke.is_some() }

    fn diagnostic_coord(&self, state: &EditorState) -> Option<CellCoord> {
        if self.mode == Some(Mode::Pick) || state.is_playing && state.scene_is_2d { self.hover.or(self.pinned_cell) }
        else { self.pinned_cell }
    }

    pub(crate) fn scene_cell(&self, app: &App, state: &EditorState) -> Option<&SceneCellDiagnostic> {
        let (diagnostic, asset_revision, chunk_revision) = self.cell_diagnostic.as_ref()?;
        let cell = self.diagnostic_coord(state)?;
        if diagnostic.cell != cell || *asset_revision != state.asset_index_revision { return None; }
        let map = app.world.get::<Tilemap>(self.target?)?;
        (map.chunk(cell.split()?.0)?.revision() == *chunk_revision).then_some(diagnostic)
    }

    pub(crate) fn set_target(&mut self, layer: Option<Entity>) {
        if self.target == layer { return; }
        self.cancel("Target layer changed");
        self.target = layer;
        self.pinned_cell = None;
        self.cell_diagnostic = None;
        self.feedback = self.feedback.take().filter(|message| message.starts_with("Stroke canceled"));
    }

    pub(crate) fn set_tile(&mut self, tile: Option<TileRef>) {
        if self.tile == tile { return; }
        self.cancel("Tile reference changed");
        self.tile = tile;
        self.sample = None;
        self.rule_revision = None;
        self.feedback = self.feedback.take().filter(|message| message.starts_with("Stroke canceled"));
    }

    pub(crate) fn set_asset_state(&mut self, asset: Option<&TileAssetState>) {
        let ready = match asset { Some(TileAssetState::Ready(tile)) => Some(tile), _ => None };
        if self.sample.as_ref() == ready { return; }
        if self.stroke.as_ref().is_some_and(|stroke| stroke.lock.mode.uses_tile()) {
            self.cancel("Tile reference changed");
        }
        self.sample = ready.cloned();
    }

    pub(crate) fn cancel(&mut self, reason: &str) -> bool {
        self.hover = None;
        if self.stroke.take().is_none() { return false; }
        self.feedback = Some(if reason.is_empty() { "Stroke canceled".into() } else { format!("Stroke canceled · {reason}") });
        true
    }

    pub(crate) fn deactivate(&mut self, reason: &str) {
        let was_active = self.mode.take().is_some();
        if !self.cancel(reason) && was_active { self.clear_feedback(); }
        self.menu_open = false;
        self.pointer = None;
        self.scroll_until = None;
    }

    pub(crate) fn replace_scene(&mut self) {
        if !self.captured() { self.clear_feedback(); }
        self.deactivate("Scene changed");
        self.stamp = None;
        self.generation = self.generation.wrapping_add(1);
        self.set_target(None);
    }

    pub(crate) fn pointer_left(&mut self) {
        self.pointer = None;
        self.hover = None;
        if let Some(stroke) = &mut self.stroke { stroke.last = None; }
    }

    pub(crate) fn begin_scroll(&mut self) {
        self.hover = None;
        self.scroll_until = Some(Instant::now() + Duration::from_millis(120));
        if let Some(stroke) = &mut self.stroke { stroke.last = None; }
    }

    fn target_for(&self, app: &App, state: &EditorState) -> Result<Target, String> {
        let layer = self.target.ok_or("Select a Tilemap layer")?;
        let tilemap = app.world.get::<Tilemap>(layer).ok_or("Select a Tilemap layer")?;
        if !tilemap.enabled || !EditorState::is_entity_active(app, layer) { return Err("Target layer is disabled".into()); }
        if !tilemap.has_valid_color() { return Err("Tilemap color must be finite RGBA in [0, 1]".into()); }
        let grid = layer_grid_geometry(&app.world, layer).map_err(|error| error.to_string())?;
        let grid_entity = app.world.get::<ParentEntity>(layer).expect("validated Grid parent").0;
        let matrix = app.world.get::<WorldTransform>(grid_entity).expect("validated Grid transform").to_mat4();
        if [layer, grid_entity].iter().any(|entity| state.hidden_entities.contains(&entity.to_bits())) { return Err("Target layer is hidden in Scene".into()); }
        if state.locked_entities.contains(&layer.to_bits()) { return Err("Target layer is locked".into()); }
        Ok(Target { layer, grid, grid_entity, matrix, color: tilemap.color })
    }

    pub(crate) fn status(&self, app: &App, state: &EditorState) -> Option<String> {
        let inspecting = state.is_playing && state.scene_is_2d && self.target.is_some();
        if !inspecting && let Some(message) = &self.feedback { return Some(message.clone()); }
        let mode = if inspecting { Mode::Pick } else { self.mode? };
        if inspecting && self.hover.is_none() { return Some("Tile editing is available in Edit Mode".into()); }
        let target = match self.target_for(app, state) { Ok(target) => target, Err(reason) => return Some(reason) };
        let mut text = format!("{} · {}", crate::tile_palette::hierarchy_path(&app.world, target.layer), if inspecting { "Inspect" } else { mode.label() });
        text.push_str(match target.grid.layout() {
            GridLayout2D::Rectangular => "",
            GridLayout2D::Isometric => " · Iso",
            GridLayout2D::HexagonalPointyTop => " · Hex P",
            GridLayout2D::HexagonalFlatTop => " · Hex F",
        });
        if let Some(cell) = self.hover {
            let ([x, y], _) = cell.split()?;
            text.push_str(&format!(" · Cell ({},{}) · Chunk ({x},{y})", cell.x, cell.y));
            let map = self.target.and_then(|layer| app.world.get::<Tilemap>(layer));
            let placed = map.and_then(|layer| layer.tile_at(cell));
            let reference = if mode.uses_tile() { self.tile() } else { placed };
            if let Some(tile) = reference && let Some(readout) = crate::tile_anim_scene_preview::brush_readout(state, tile, cell, crate::tile_anim_scene_preview::view_clock(state, app, crate::state::ViewportTab::Scene)) {
                text.push_str(&format!(" · {readout}"));
            }
            match mode {
                mode if mode.uses_tile() && self.tile.is_none() => text.push_str(" · Select a Tile to paint"),
                mode if mode.uses_tile() && !self.can_paint() => text.push_str(" · Tile reference unavailable"),
                Mode::Copy => text.push_str(" · Drag to copy a stamp"),
                mode if mode.uses_stamp() => text.push_str(&format!(" · {} sampled tiles", self.stamp_size())),
                Mode::Erase | Mode::Pick if placed.is_none() => text.push_str(" · Empty cell"),
                Mode::Pick => if let Some(result) = self.scene_cell(app, state).and_then(|diagnostic| diagnostic.matched) {
                    text.push_str(&format!(" · {}", rules::summary(result)));
                },
                _ => {}
            }
        }
        if let Some(stroke) = &self.stroke { text.push_str(&format!(" · {}", stroke.status())); }
        Some(text)
    }

    fn lock(&self, target: Target, mode: Mode) -> StrokeLock {
        let selected = mode.uses_tile();
        StrokeLock {
            generation: self.generation, target, mode, tile: selected.then(|| self.tile.clone()).flatten(),
            sample: selected.then(|| self.sample.clone()).flatten(), rule_revision: selected.then_some(self.rule_revision).flatten(),
            stamp: mode.uses_stamp().then(|| self.stamp.clone()).flatten(), seed: self.seed,
        }
    }
}

pub(crate) fn sync_scene_cell(state: &mut EditorState, app: &App, assets: &TileAssets) {
    let brush = &state.tile_brush;
    let diagnostic = brush.target.zip(brush.diagnostic_coord(state)).and_then(|(layer, cell)| {
        let map = app.world.get::<Tilemap>(layer)?;
        Some((rules::scene_cell(assets, map, cell)?, state.asset_index_revision, map.chunk(cell.split()?.0)?.revision()))
    });
    state.tile_brush.cell_diagnostic = diagnostic;
}

pub(crate) fn activate(state: &mut EditorState, app: &App, mode: Mode) -> bool {
    if state.is_playing || !state.scene_is_2d || state.tile_brush.target_for(app, state).is_err() { return false; }
    state.skin2d.brush.exit();
    state.tile_brush.cancel("Tool changed");
    state.rect_tool = false;
    state.hovered_gizmo_axis = None;
    state.tile_brush.mode = Some(mode);
    state.tile_brush.feedback = None;
    true
}

pub(crate) fn validate(state: &mut EditorState, app: &App) {
    if !state.scene_is_2d || state.is_playing {
        if state.tile_brush.mode.is_some() { state.tile_brush.deactivate(if state.is_playing { "Play Mode" } else { "Scene 2D closed" }); }
        return;
    }
    if state.tile_brush.mode.is_none() { return; }
    let target = match state.tile_brush.target_for(app, state) {
        Ok(target) => target,
        Err(reason) => {
            let captured = state.tile_brush.captured();
            state.tile_brush.deactivate(&reason);
            if !captured { state.tile_brush.feedback = Some(reason); }
            return;
        }
    };
    if state.tile_brush.stroke.as_ref().is_some_and(|stroke| stroke.lock != state.tile_brush.lock(target, stroke.lock.mode)) {
        state.tile_brush.cancel("Grid or target changed");
    }
}

pub(crate) fn blocked(state: &EditorState) -> bool {
    state.focused_input != FocusedInput::None || state.open_menu != OpenMenu::None
        || state.active_modal != ActiveModal::None || state.rule_tile.create.is_some() || state.anim2d.slice_picker_anchor.is_some() || state.tile_brush.menu_open
}

fn scene_rect(tree: &UiTree, [x, y]: [f32; 2]) -> Option<UiRect> {
    let (hit, rect) = resolve_hit(tree, tree.hit_test(x, y)?)?;
    (hit == "scene_view").then_some(rect)
}

pub(crate) fn update_hover(state: &mut EditorState, app: &App, tree: Option<&UiTree>, cursor: [f32; 2]) {
    let pointer = (!blocked(state)).then_some(cursor);
    if state.tile_brush.pointer != pointer && pointer.is_some() { state.tile_brush.clear_feedback(); }
    state.tile_brush.pointer = pointer;
    refresh_hover(state, app, tree, true);
}

pub(crate) fn sync_hover(state: &mut EditorState, app: &App, tree: &UiTree, cursor: [f32; 2]) {
    state.tile_brush.pointer = (!blocked(state)).then_some(cursor);
    refresh_hover(state, app, Some(tree), false);
}

fn refresh_hover(state: &mut EditorState, app: &App, tree: Option<&UiTree>, extend: bool) {
    validate(state, app);
    let scrolling = state.tile_brush.scroll_until.is_some_and(|end| Instant::now() < end);
    let cell = if (state.tile_brush.mode.is_some() || state.is_playing && state.scene_is_2d) && !scrolling && !blocked(state) && !state.tools.frame_dbg.frozen(0) {
        state.tile_brush.pointer.zip(tree)
            .and_then(|(cursor, tree)| scene_rect(tree, cursor).and_then(|rect| cell_at(state, app, cursor, rect)))
    } else { None };
    let brush = &mut state.tile_brush;
    brush.hover = cell;
    if extend && let Some(stroke) = &mut brush.stroke && let Some(map) = app.world.get::<Tilemap>(stroke.lock.target.layer) {
        stroke.extend(cell, map);
    }
}

fn cell_at(state: &EditorState, app: &App, cursor: [f32; 2], rect: UiRect) -> Option<CellCoord> {
    let target = state.tile_brush.target_for(app, state).ok()?;
    overlay::Projection::from_scene_rect(state, app, rect)?.cell_at(target.grid, cursor)
}

pub(crate) fn press(state: &mut EditorState, app: &App, cursor: [f32; 2], rect: UiRect) -> bool {
    validate(state, app);
    let Some(mode) = state.tile_brush.mode else { return false; };
    if blocked(state) || state.tools.frame_dbg.frozen(0) { return true; }
    state.tile_brush.scroll_until = None;
    let Some(cell) = cell_at(state, app, cursor, rect) else { return true; };
    let Ok(target) = state.tile_brush.target_for(app, state) else { return true; };
    let brush = &mut state.tile_brush;
    let tilemap = app.world.get::<Tilemap>(target.layer).expect("validated target");
    brush.feedback = None;
    brush.pointer = Some(cursor);
    brush.hover = Some(cell);
    match mode {
        Mode::Pick => {
            let tile = tilemap.tile_at(cell).cloned();
            let picked = tile.is_some();
            brush.pinned_cell = picked.then_some(cell);
            let invalid = crate::tile_palette::pick_tile(state, tile);
            if invalid && target.grid.layout() != GridLayout2D::Rectangular {
                crate::tile_palette::focus_diagnostic(state);
            } else if picked && !invalid {
                crate::tile_palette::activate_tool(state, app, crate::tile_palette::TileTool::Paint);
            }
            state.tile_brush.hover = Some(cell);
        }
        mode if mode.uses_tile() && !brush.can_paint() => {}
        mode if mode.uses_stamp() && !brush.has_pattern(mode, target.grid.layout()) => {
            brush.feedback = Some("Copy tiles from this grid layout first".into());
        }
        _ => {
            let mut stroke = Stroke::new(brush.lock(target, mode));
            stroke.extend(Some(cell), tilemap);
            brush.stroke = Some(stroke);
        }
    }
    true
}

pub(crate) fn release(state: &mut EditorState, app: &mut App) {
    validate(state, app);
    let Some(stroke) = state.tile_brush.stroke.take() else { return; };
    if let Some(error) = stroke.error {
        state.tile_brush.feedback = Some(error);
        return;
    }
    let entity = stroke.lock.target.layer;
    let Some(map) = app.world.get::<Tilemap>(entity) else { return; };
    if stroke.lock.mode == Mode::Bucket && stroke.boundary_changed(map) {
        state.tile_brush.feedback = Some("Layer changed · paint again".into());
        return;
    }
    let mut edits: Vec<_> = stroke.cells.into_values().collect();
    edits.sort_unstable_by_key(|edit| (edit.coord.y, edit.coord.x));
    if map.validate_patch(&edits).is_err() {
        state.tile_brush.feedback = Some("Layer changed · paint again".into());
        return;
    }
    if stroke.lock.mode == Mode::Copy {
        pattern::copy(state, app, stroke.lock.target.grid.layout(), stroke.anchor.unwrap(), edits);
        return;
    }
    edits.retain(|edit| edit.before != edit.after);
    if edits.is_empty() {
        state.tile_brush.feedback = Some(if stroke.lock.mode == Mode::Erase { "Empty cell" } else { "No cells changed" }.into());
        return;
    }
    let (label, action) = match stroke.lock.mode {
        Mode::BoxFill => ("Box Fill Tiles", "Filled"),
        Mode::Bucket => ("Bucket Fill Tiles", "Filled"),
        Mode::Stamp => ("Stamp Tiles", "Stamped"),
        Mode::Random => ("Random Paint Tiles", "Painted"),
        Mode::Erase => ("Erase Tiles", "Erased"),
        _ => ("Paint Tiles", "Painted"),
    };
    let summary = format!("{action} {} cells · {} chunks", edits.len(), stroke.chunks.len());
    let batch = TransactionBatch { label: label.into(), ops: vec![SceneOp::PatchTileCells { entity_bits: entity.to_bits(), edits }] };
    state.tile_brush.feedback = Some(if state.commit_tx(app, batch).is_some() {
        if stroke.lock.mode == Mode::Random { state.tile_brush.seed = state.tile_brush.seed.wrapping_add(1); }
        summary
    } else { "Layer changed · paint again".into() });
}

#[cfg(test)]
#[path = "tile_brush_tests.rs"]
mod tests;
