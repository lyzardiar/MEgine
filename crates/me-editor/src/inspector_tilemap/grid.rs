//! Responsive Grid settings and recovery card.

use super::*;
use me_ui::{Align, FlexDir, FontKind, UiStyle, WidgetKind};

fn grid_row(tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str, width: f32) -> UiNodeId {
    let name = format!("{id}Row");
    let narrow = width < 260.0;
    let row = if narrow {
        tree.spawn(&name, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 2.0, flex_shrink: 0.0, ..Default::default() })
    } else { crate::kit::row(tree, &name, 24.0, 5.0, [0.0, 0.0]) };
    let title = crate::kit::text(tree, format!("{name}::lbl"), title, 11.0, pk::MUTED, FontKind::Sans, (!narrow).then_some((width - 38.0) * 0.38));
    tree.add_child(row, title);
    tree.add_child(parent, row);
    row
}

pub(super) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, enabled: bool, narrow: bool) {
    let button = crate::kit::text_btn(tree, state, id, None, title, false, 24.0, true, false, if enabled { pk::HI } else { pk::DIM });
    let style = tree.get(button).unwrap().style;
    let focused = enabled && state.focus_panel == crate::state::FocusPanel::Inspector && state.canvas_controls.focus.as_deref() == Some(id);
    tree.set_style(button, UiStyle { width: if narrow { None } else { style.width }, hit_test_transparent: !enabled, border_color: if focused { pk::PINK } else { style.border_color }, ..style });
    if narrow { tree.add_child(parent, button); }
    else {
        let row = tree.spawn(format!("{id}::row"), WidgetKind::Panel, UiStyle { direction: FlexDir::Row, height: Some(24.0), justify: Some(Align::End), ..Default::default() });
        tree.add_child(row, button);
        tree.add_child(parent, row);
    }
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, world: &me_ecs::World, body: UiNodeId, entity: Entity, grid: Grid2D, width: f32) {
    let narrow = width < 260.0;
    let read_only = state.is_playing;
    let invalid = grid.validate() == Err(GridError2D::InvalidCellSize);
    crate::insp_widgets::compact_inspector_section(tree, body, width);
    let row = grid_row(tree, body, LAYOUT, "Layout", width);
    if read_only {
        label(tree, row, "TileGridLayoutPickBtn::value", layout_name(grid.layout), pk::MUTED);
    } else {
        let open = state.open_menu == OpenMenu::CanvasPicker && state.canvas_picker.as_deref() == Some(LAYOUT);
        let button = crate::insp_widgets::picker_field(tree, state, LAYOUT, None, layout_name(grid.layout), open);
        let style = tree.get(button).unwrap().style;
        let focused = state.focus_panel == crate::state::FocusPanel::Inspector && state.canvas_controls.focus.as_deref() == Some(LAYOUT);
        tree.set_style(button, UiStyle { width: if narrow { None } else { style.width }, flex_grow: if narrow { 0.0 } else { style.flex_grow }, hit_test_transparent: invalid, border_color: if focused && !invalid { pk::PINK } else { style.border_color }, ..style });
        tree.add_child(row, button);
    }
    let (titles, geometry) = match grid.layout {
        GridLayout2D::Rectangular => (["Width", "Height"], "Rectangle full W × H"),
        GridLayout2D::HexagonalPointyTop | GridLayout2D::HexagonalFlatTop => (["Hex W", "Hex H"], "Hexagon full W × H"),
        GridLayout2D::Isometric => (["Diag W", "Diag H"], "Diamond full diag W × H"),
    };
    for ((id, axis), (title, value)) in [("TileGridCellX", "X"), ("TileGridCellY", "Y")].into_iter().zip(titles.into_iter().zip(grid.cell_size)) {
        let row = grid_row(tree, body, id, &format!("Cell Size {axis} ({title})"), width);
        if read_only { label(tree, row, &format!("{id}::value"), &value.to_string(), pk::MUTED); }
        else { crate::inspector_2d::field_in_row(tree, state, row, id, &value.to_string(), 24.0); }
    }
    let [w, h] = grid.layout.preset_cell_size();
    let ratio = if grid.layout == GridLayout2D::Isometric { " (2:1)" } else { "" };
    summary(tree, body, "GridGeometry", &format!("{geometry} · Preset [{w:.1}, {h:.1}]{ratio}"), width, pk::MUTED);
    let active = preset_active(grid);
    let preset = if active { "Preset Active".into() } else if narrow { "Apply Preset".into() } else { format!("Apply Preset ({w:.1} × {h:.1})") };
    button(tree, state, body, APPLY, &preset, !read_only && !active, narrow);
    let mut occupied = 0;
    let mut layers = 0;
    if let Some(mut query) = world.try_query::<(&ParentEntity, &Tilemap)>() {
        for (_, map) in query.iter(world).filter(|(parent, _)| parent.0 == entity) {
            occupied += map.occupied_count();
            layers += 1;
        }
    }
    if occupied > 0 {
        let notice = tree.spawn("GridReprojectNotice", WidgetKind::Panel, UiStyle { gap: 0.0, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(body, notice);
        summary(tree, notice, "GridReprojectNotice", &format!("{occupied} occupied cells across {layers} layer(s) kept their (x, y) coordinates under the current topology."), width, pk::IC_CANVAS);
    }
    if invalid {
        let card = tree.spawn("GridInvalidSizeCard", WidgetKind::Panel, UiStyle { gap: 3.0, pad: Some([5.0, 4.0, 5.0, 4.0]), border_width: 1.0, border_color: pk::WARN, corner_radius: 4.0, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(body, card);
        summary(tree, card, "GridInvalidSizeCard::warning", &format!("Invalid Grid Cell Size. {SIZE_ERROR}."), width - 10.0, pk::WARN);
        button(tree, state, card, REPAIR, "Reset to Topology Preset", !read_only, narrow);
    } else if let Some(problem) = tile_palette::grid_problem(world, entity) {
        summary(tree, body, "GridProblem", problem.message(), width, pk::WARN);
    }
    if read_only { summary(tree, body, "GridReadOnly", tile_palette::EDIT_ONLY, width, pk::MUTED); }
}
