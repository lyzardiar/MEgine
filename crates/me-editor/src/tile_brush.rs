//! Scene authoring state and the single-patch Tile Brush input contract.

use crate::controls_ctx::resolve_hit;
use crate::state::{ActiveModal, EditorState, FocusedInput, OpenMenu};
use me_app::App;
use me_base::Mat4;
use me_ecs::tilemap::{CellCoord, CubeCoord, GridGeometry2D, TileCellEdit, TileRef, Tilemap, layer_grid_geometry};
use me_ecs::{Entity, ParentEntity, WorldTransform};
use me_render::tile_assets::{ReadyTile, TileAssetState};
use me_scene::{SceneName, SceneOp, TransactionBatch};
use me_ui::{UiRect, UiTree};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

#[path = "tile_brush_overlay.rs"]
pub(crate) mod overlay;
#[path = "tile_brush_toolbar.rs"]
pub(crate) mod toolbar;
#[path = "tile_brush_topologies.rs"]
mod topologies;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mode { Paint, Erase, Pick }

impl Mode {
    pub(crate) const ALL: [Self; 3] = [Self::Paint, Self::Erase, Self::Pick];

    pub(crate) fn label(self) -> &'static str {
        match self { Self::Paint => "Paint", Self::Erase => "Erase", Self::Pick => "Pick" }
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
}

struct Stroke {
    lock: StrokeLock,
    last: Option<CellCoord>,
    cells: HashMap<CellCoord, TileCellEdit>,
    chunks: HashSet<[i32; 2]>,
    changed: usize,
}

impl Stroke {
    fn new(lock: StrokeLock) -> Self {
        Self { lock, last: None, cells: HashMap::new(), chunks: HashSet::new(), changed: 0 }
    }

    fn extend(&mut self, cell: Option<CellCoord>, tilemap: &Tilemap) {
        let Some(cell) = cell else { self.last = None; return; };
        let from = self.last.replace(cell).unwrap_or(cell);
        let after = if self.lock.mode == Mode::Paint { self.lock.tile.as_ref() } else { None };
        self.lock.target.grid.layout().interpolate_stroke(from, cell, |coord| {
            self.cells.entry(coord).or_insert_with(|| {
                let before = tilemap.tile_at(coord).cloned();
                if before.as_ref() != after {
                    self.changed += 1;
                    self.chunks.insert(coord.split().expect("valid stroke coordinate").0);
                }
                TileCellEdit { coord, before, after: after.cloned() }
            });
        });
    }

    fn changes(&self) -> impl Iterator<Item = &TileCellEdit> {
        self.cells.values().filter(|edit| edit.before != edit.after)
    }

    fn status(&self) -> String {
        format!("{} in progress · {} changed cells · {} chunks · Esc cancels", self.lock.mode.label(), self.changed, self.chunks.len())
    }
}

#[derive(Default)]
pub(crate) struct TileBrush {
    target: Option<Entity>,
    tile: Option<TileRef>,
    mode: Option<Mode>,
    pub(crate) menu_open: bool,
    generation: u64,
    sample: Option<Arc<ReadyTile>>,
    rule_revision: Option<u64>,
    pub(super) hover: Option<CellCoord>,
    stroke: Option<Stroke>,
    pointer: Option<[f32; 2]>,
    compact_status: bool,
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

    pub(crate) fn set_target(&mut self, layer: Option<Entity>) {
        if self.target == layer { return; }
        self.cancel("Target layer changed");
        self.target = layer;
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
        if self.stroke.as_ref().is_some_and(|stroke| stroke.lock.mode == Mode::Paint) {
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
        self.generation = self.generation.wrapping_add(1);
        self.target = None;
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
        if [layer, grid_entity].iter().any(|entity| state.locked_entities.contains(&entity.to_bits())) { return Err("Target layer is locked".into()); }
        Ok(Target { layer, grid, grid_entity, matrix, color: tilemap.color })
    }

    pub(super) fn layer_name(&self, app: &App, compact: bool) -> Option<String> {
        let layer = self.target?;
        app.world.get::<Tilemap>(layer)?;
        let mut names = Vec::new();
        let mut current = Some(layer);
        for _ in 0..app.world.entities().len() {
            let Some(entity) = current else { break; };
            names.push(app.world.get::<SceneName>(entity).map_or_else(|| format!("Entity#{}", entity.index()), |name| name.0.clone()));
            current = app.world.get::<ParentEntity>(entity).map(|parent| parent.0);
        }
        names.reverse();
        let tag = layer_grid_geometry(&app.world, layer).ok().and_then(|grid| topologies::label(grid.layout()));
        if compact && names.len() > 1 {
            let layer = names.last().expect("layer name");
            return Some(tag.map_or_else(|| format!("…/{layer}"), |tag| format!("[{tag}] …/{layer}")));
        }
        if let Some(tag) = tag {
            let grid_name = names.len().saturating_sub(2);
            names[grid_name].push_str(&format!(" [{tag}]"));
        }
        Some(names.join(" / "))
    }

    pub(crate) fn status(&self, app: &App, state: &EditorState) -> Option<String> {
        if let Some(message) = &self.feedback { return Some(message.clone()); }
        if state.scene_is_2d && self.target.is_some() && state.is_playing { return Some("Tile editing is available in Edit Mode".into()); }
        let mode = self.mode?;
        let target = match self.target_for(app, state) { Ok(target) => target, Err(reason) => return Some(reason) };
        let layout = target.grid.layout();
        let layer = app.world.get::<SceneName>(target.layer).map_or_else(|| format!("Entity#{}", target.layer.index()), |name| name.0.clone());
        let mut text = format!("{layer} · {}", mode.label());
        if !self.compact_status && let Some(tag) = topologies::label(layout) { text.push_str(&format!(" · {tag}")); }
        if let Some(cell) = self.hover {
            let ([x, y], _) = cell.split()?;
            text.push_str(&format!(" · Cell ({}, {})", cell.x, cell.y));
            if !self.compact_status && let Some(CubeCoord { q, r, s }) = CubeCoord::from_cell(layout, cell) {
                text.push_str(&format!(" · Cube ({q:+}, {r:+}, {s:+})"));
            }
            text.push_str(&format!(" · Chunk ({x}, {y})"));
            let map = self.target.and_then(|layer| app.world.get::<Tilemap>(layer));
            let occupied = map.and_then(|layer| layer.tile_at(cell)).is_some();
            match mode {
                Mode::Paint if self.tile.is_none() => text.push_str(" · Select a Tile to paint"),
                Mode::Paint if !self.can_paint() => text.push_str(" · Tile reference unavailable"),
                Mode::Erase | Mode::Pick if !occupied => text.push_str(" · Empty cell"),
                Mode::Pick => if let Some(result) = map.and_then(|map| crate::tile_brush_rule_preview::pick(state, map, cell)) {
                    text.push_str(&format!(" · {}", crate::tile_brush_rule_preview::summary(result)));
                },
                _ => {}
            }
        }
        if let Some(stroke) = &self.stroke { text.push_str(&format!(" · {}", stroke.status())); }
        Some(text)
    }

    fn lock(&self, target: Target, mode: Mode) -> StrokeLock {
        StrokeLock { generation: self.generation, target, mode, tile: self.tile.clone(), sample: (mode == Mode::Paint).then(|| self.sample.clone()).flatten(), rule_revision: (mode == Mode::Paint).then_some(self.rule_revision).flatten() }
    }
}

pub(crate) fn activate(state: &mut EditorState, app: &App, mode: Mode) -> bool {
    if state.is_playing || !state.scene_is_2d || state.tile_brush.target_for(app, state).is_err() { return false; }
    let canceled = state.tile_brush.cancel("Tool changed");
    state.rect_tool = false;
    state.hovered_gizmo_axis = None;
    state.tile_brush.mode = Some(mode);
    if !canceled { state.tile_brush.feedback = None; }
    true
}

pub(crate) fn validate(state: &mut EditorState, app: &App) {
    if !state.scene_is_2d || state.is_playing {
        if state.tile_brush.mode.is_some() { state.tile_brush.deactivate(if state.is_playing { "Play Mode" } else { "Scene 2D closed" }); }
        return;
    }
    if state.tools.frame_dbg.frozen(0) { state.tile_brush.cancel("Scene view frozen"); return; }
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
    if state.tile_brush.stroke.as_ref().is_some_and(|stroke| Some(stroke.lock.mode) != state.tile_brush.mode || stroke.lock != state.tile_brush.lock(target, stroke.lock.mode)) {
        state.tile_brush.cancel("Grid or target changed");
    }
}

pub(crate) fn cancel_key(state: &mut EditorState, code: KeyCode, ctrl: bool) -> bool {
    if !state.tile_brush.captured() { return false; }
    let reason = match code {
        KeyCode::Escape => "Esc",
        KeyCode::KeyZ if ctrl => "Undo",
        KeyCode::KeyY if ctrl => "Redo",
        _ => return false,
    };
    state.tile_brush.cancel(reason)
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
    let hit = state.tile_brush.pointer.zip(tree).and_then(|(cursor, tree)| scene_rect(tree, cursor).map(|rect| (cursor, rect)));
    if let Some((_, rect)) = hit { state.tile_brush.compact_status = toolbar::compact(app, rect.width); }
    let cell = if state.tile_brush.mode.is_some() && !scrolling && !blocked(state) && !state.tools.frame_dbg.frozen(0) {
        hit.and_then(|(cursor, rect)| cell_at(state, app, cursor, rect))
    } else { None };
    let brush = &mut state.tile_brush;
    brush.hover = cell;
    if let Some(stroke) = &mut brush.stroke {
        if cell.is_none() { stroke.last = None; }
        else if extend && let Some(map) = app.world.get::<Tilemap>(stroke.lock.target.layer) { stroke.extend(cell, map); }
    }
}

fn cell_at(state: &EditorState, app: &App, cursor: [f32; 2], rect: UiRect) -> Option<CellCoord> {
    let target = state.tile_brush.target_for(app, state).ok()?;
    overlay::Projection::from_scene_rect(state, app, rect)?.cell_at(target.grid, cursor)
}

pub(crate) fn press(state: &mut EditorState, app: &App, cursor: [f32; 2], rect: UiRect) -> bool {
    validate(state, app);
    let Some(mode) = state.tile_brush.mode else { return false; };
    if blocked(state) || state.tile_brush.captured() || state.tools.frame_dbg.frozen(0) { return true; }
    state.tile_brush.scroll_until = None;
    let Some(cell) = cell_at(state, app, cursor, rect) else { return true; };
    let Ok(target) = state.tile_brush.target_for(app, state) else { return true; };
    let brush = &mut state.tile_brush;
    let tilemap = app.world.get::<Tilemap>(target.layer).expect("validated target");
    brush.feedback = None;
    brush.compact_status = toolbar::compact(app, rect.width);
    brush.pointer = Some(cursor);
    brush.hover = Some(cell);
    match mode {
        Mode::Pick => {
            let tile = tilemap.tile_at(cell).cloned();
            crate::tile_palette::pick_tile(state, tile);
            state.tile_brush.hover = Some(cell);
        }
        Mode::Paint if !brush.can_paint() => {}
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
    let entity = stroke.lock.target.layer;
    let mut edits: Vec<_> = stroke.cells.into_values().collect();
    edits.sort_unstable_by_key(|edit| (edit.coord.y, edit.coord.x));
    let Some(map) = app.world.get::<Tilemap>(entity) else { return; };
    if map.validate_patch(&edits).is_err() {
        state.tile_brush.feedback = Some("Stroke canceled · Layer changed".into());
        return;
    }
    edits.retain(|edit| edit.before != edit.after);
    if edits.is_empty() {
        state.tile_brush.feedback = Some(if stroke.lock.mode == Mode::Erase { "Empty cell" } else { "No cells changed" }.into());
        return;
    }
    let (label, action) = if stroke.lock.mode == Mode::Paint { ("Paint Tiles", "Painted") } else { ("Erase Tiles", "Erased") };
    let summary = format!("{action} {} cells · {} chunks", edits.len(), stroke.chunks.len());
    let batch = TransactionBatch { label: label.into(), ops: vec![SceneOp::PatchTileCells { entity_bits: entity.to_bits(), edits }] };
    state.tile_brush.feedback = Some(if state.commit_tx(app, batch).is_some() { summary } else { "Stroke canceled · Layer changed".into() });
}

#[cfg(test)]
#[path = "tile_brush_tests.rs"]
mod tests;
