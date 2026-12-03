//! Compact Scene tool row shared with the active Tile Palette tool.

use super::Mode;
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_app::App;
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const HEIGHT: f32 = 28.0;
const NARROW: f32 = 420.0;
const MENU_ID: &str = "SceneTileBrushMenu";
const MODE_PREFIX: &str = "SceneTileBrush_";

fn compact(app: &App, width: f32) -> bool {
    width / crate::game_input::game_viewport_metrics(&app.world).dpi_scale.max(0.5) < NARROW
}

pub(crate) fn visible(state: &EditorState) -> bool {
    state.scene_is_2d && state.tile_brush.target().is_some() && !state.tools.frame_dbg.frozen(0)
}

pub(crate) fn row(tree: &mut UiTree, app: &App, state: &EditorState, w: f32) -> UiNodeId {
    let row = tree.spawn("SceneTileBrushRow", WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(HEIGHT), direction: FlexDir::Row, flex_shrink: 0.0, gap: 4.0,
        align_items: Some(Align::Center), pad: Some([8.0, 0.0, 8.0, 0.0]), fill_color: pk::EDITOR, clip_children: true,
        ..Default::default()
    });
    let enabled = !state.is_playing && state.tile_brush.target_for(app, state).is_ok();
    let narrow = compact(app, w);
    if narrow {
        let color = if enabled { pk::TEXT } else { pk::DIM };
        let button = kit::text_btn(tree, state, MENU_ID, None, "Tile Brush ▾", true, 22.0, true, state.tile_brush.menu_open, color);
        if !enabled { tree.get_mut(button).unwrap().kind = WidgetKind::Panel; }
        tree.add_child(row, button);
    } else {
        for mode in Mode::ALL { add_mode(tree, row, state, mode, enabled, None); }
    }
    if state.is_playing && !narrow {
        let status = kit::text_grow(tree, "SceneTileBrushRow::status", crate::tile_palette::EDIT_ONLY, 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(row, status);
    } else if let Some(layer) = state.tile_brush.target() {
        let (tag, path) = crate::tile_palette::target_caption(&app.world, layer, true);
        if let Some(color) = crate::tile_palette::topology_badge(tag) {
            let badge = kit::text(tree, "SceneTileBrushRow::badge", tag, 12.0, color, FontKind::Sans, None);
            tree.add_child(row, badge);
        }
        let label = if narrow { path.rsplit_once(" / ").map_or(path.as_str(), |(_, leaf)| leaf) } else { &path };
        let name = kit::text_grow(tree, "SceneTileBrushRow::target", label, 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(row, name);
    }
    row
}

pub(crate) fn popup(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, w: f32, y: f32) {
    if !state.tile_brush.menu_open || !compact(app, w) || state.tile_brush.target_for(app, state).is_err() || state.is_playing { return; }
    let menu = tree.spawn("SceneTileBrushPopup", WidgetKind::Panel, UiStyle {
        absolute_pos: Some([8.0, y]), width: Some(112.0), height: Some(22.0 * Mode::ALL.len() as f32 + 12.0),
        direction: FlexDir::Column, pad: Some([3.0; 4]), gap: 2.0,
        border_width: 1.0, border_color: pk::FLOAT_BORDER, corner_radius: 4.0, fill_color: pk::FLOAT_BG, popup: true,
        ..Default::default()
    });
    for mode in Mode::ALL { add_mode(tree, menu, state, mode, true, Some(106.0)); }
    tree.add_child(parent, menu);
}

fn add_mode(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, mode: Mode, enabled: bool, width: Option<f32>) {
    let active = state.tile_brush.mode() == Some(mode);
    let color = if !enabled { pk::DIM } else if active { pk::PINK } else { pk::TEXT };
    let button = kit::text_btn(tree, state, &format!("{MODE_PREFIX}{}", mode.label()), None, mode.label(), false, 22.0, false, active, color);
    if !enabled { tree.get_mut(button).unwrap().kind = WidgetKind::Panel; }
    if let Some(width) = width { tree.set_style(button, UiStyle { width: Some(width), ..tree.get(button).unwrap().style }); }
    tree.add_child(parent, button);
}

pub(crate) fn click(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if name == MENU_ID {
        if !state.is_playing && state.tile_brush.target_for(app, state).is_ok() { state.tile_brush.menu_open = !state.tile_brush.menu_open; }
        return true;
    }
    if let Some(mode) = name.strip_prefix(MODE_PREFIX).and_then(|label| Mode::ALL.into_iter().find(|mode| mode.label() == label)) {
        state.tile_brush.menu_open = false;
        use crate::tile_palette::TileTool;
        let tool = match mode { Mode::Paint => TileTool::Paint, Mode::Erase => TileTool::Erase, Mode::Pick => TileTool::Pick, Mode::BoxFill => TileTool::BoxFill };
        crate::tile_palette::activate_tool(state, app, tool);
        return true;
    }
    false
}
