use super::{PACK, Replay, SCENE, Value, VerifyResult, cell_point, cells, copy_fixture, json, open, select_red};
use crate::controls::tile_brush::Mode;
use crate::{controls_ctx::hover_name, state::{EditorLayout, FocusedInput}};
use me_ecs::{ParentEntity, tilemap::{Grid2D, GridLayout2D}};
use me_ui::{UiRect, dock::{DockNode, DockTab, SplitAxis}};
use std::{fs, io::Write};
use winit::{event::ElementState::{Pressed, Released}, keyboard::{KeyCode, ModifiersState}};

pub(super) fn controls(replay: &mut Replay, report: &mut Value) -> VerifyResult {
    let mut failures = Vec::new();
    let directory = replay.output.join("ui-inspector");
    let project = directory.join("project");
    copy_fixture(&replay.root().join(PACK), &project.join(PACK))?;
    let mut author = Replay::new(&project, &directory, super::DIMS, Some(&replay.ui.gpu))?;
    for (id, run) in [("isometric menu", create as fn(&mut Replay) -> VerifyResult), ("grid inspector", inspector)] {
        match author.case(id, run) {
            Ok(()) => report["ui"][id] = json!(true),
            Err(error) => failures.push(error.to_string()),
        }
    }
    let mut narrow = Vec::new();
    let mut normal = Replay::new(replay.root(), &replay.output.join("ui-normal-1600x900"), super::DIMS, Some(&replay.ui.gpu))?;
    match normal.case("Normal Inspector and Palette", |child| sidebar_case(child, 320., Some(false))) {
        Ok(()) => report["ui"]["normal"] = sidebar_evidence(&mut normal, super::DIMS, Some(false)),
        Err(error) => failures.push(error.to_string()),
    }
    for (size, layout) in [([1600, 900], EditorLayout::TwoByThree), ([1024, 720], EditorLayout::Default), ([880, 640], EditorLayout::Default)] {
        let mut child = Replay::new(replay.root(), &replay.output.join(format!("ui-{}x{}", size[0], size[1])), size, Some(&replay.ui.gpu))?;
        child.ui.state.apply_layout(layout);
        let compact = (size == [880, 640]).then_some(true);
        match child.case("200 px Inspector and Palette", |child| sidebar_case(child, 200., compact)) {
            Ok(()) => narrow.push(sidebar_evidence(&mut child, size, compact)),
            Err(error) => failures.push(format!("{size:?} {error}")),
        }
    }
    report["ui"]["narrow"] = json!(narrow);
    if !failures.is_empty() { return Err(failures.join(" | ").into()); }
    Ok(())
}

fn sidebar_evidence(replay: &mut Replay, size: [u32; 2], compact: Option<bool>) -> Value {
    let mut frames = vec!["grid.png", "layer.png", "stroke.png"];
    let mut brush = Value::Null;
    if let Some(compact) = compact {
        if compact { frames.push("brush-menu.png"); }
        frames.push("brush-first-stroke.png");
        brush = json!({"compact": compact, "row_px": replay.rect("SceneTileBrushRow").width, "first_stroke": [-1, -1]});
    }
    json!({"window": size, "inspector_px": replay.rect("InspectorOuter").width, "palette_px": replay.palette_bounds().width,
        "focus_isolated": true, "replay_dir": replay.output.file_name().unwrap().to_string_lossy(),
        "scene_brush": brush, "frames": frames})
}

fn create(replay: &mut Replay) -> VerifyResult {
    open(replay, SCENE)?;
    // A non-grid selection takes the standalone creation path.
    replay.select_entity("MainCamera2D");
    let before = replay.ui.snapshot();
    let history = replay.history();
    replay.click("Menu_GameObject");
    replay.click("MenuSub_go-2d");
    if replay.has("MenuNestedSub_TilemapLayout") { replay.click("MenuNestedSub_TilemapLayout"); }
    replay.click("Menu_CreateTilemap_Iso");
    let check = |replay: &Replay| {
        let layer = replay.ui.state.selected.expect("created Tilemap selection");
        let world = &replay.ui.app.world;
        let grid = world.get::<ParentEntity>(layer).unwrap().0;
        let grid = world.get::<Grid2D>(grid).unwrap();
        assert_eq!((grid.layout, grid.cell_size), (GridLayout2D::Isometric, [1., 0.5]));
        assert_eq!(replay.dimensions(layer), (0, 0));
    };
    check(replay);
    assert_eq!(replay.history().0, history.0 + 1);
    assert!(replay.ui.state.dock.is_tab_active("tile_palette"));
    let created = replay.ui.snapshot();
    replay.undo();
    assert_eq!(replay.ui.snapshot(), before);
    replay.redo();
    assert_eq!(replay.ui.snapshot(), created);
    Ok(())
}

fn inspector(replay: &mut Replay) -> VerifyResult {
    open(replay, SCENE)?;
    let entity = replay.select_entity("IsoGrid");
    expand(replay, "Fold_Grid2D", "TileGridCellX");
    let base = replay.ui.entity("Base");
    let tiles = cells(replay, base);
    let history = replay.history();
    replay.click("TileGridLayoutPickBtn");
    replay.click("CanvasPick_TileGridLayout_0");
    assert_grid(replay, entity, GridLayout2D::Rectangular, [2., 1.]);
    assert!(replay.has("GridReprojectNotice") || replay.has_text("kept their (x, y)"));
    replay.click("TileGridApplyPresetBtn");
    assert_grid(replay, entity, GridLayout2D::Rectangular, [1., 1.]);
    assert_eq!(replay.history().0, history.0 + 2);
    assert_eq!(cells(replay, base), tiles);
    replay.undo();
    assert_grid(replay, entity, GridLayout2D::Rectangular, [2., 1.]);
    replay.undo();
    assert_grid(replay, entity, GridLayout2D::Isometric, [2., 1.]);
    for value in ["0", "-2", "1e-5", "NaN"] {
        replay.click("CanvasEdit_TileGridCellX");
        replay.key(KeyCode::KeyA, ModifiersState::CONTROL);
        replay.text(value);
        replay.key(KeyCode::Enter, ModifiersState::empty());
        assert_grid(replay, entity, GridLayout2D::Isometric, [2., 1.]);
        assert_eq!(replay.history().0, history.0);
    }

    let invalid = "assets/tilemap-topologies/scenes/InvalidSize.mscene.ron";
    let source = fs::read_to_string(replay.root().join(SCENE))?;
    let altered = source.replace("cell_size: (2.0, 1.0)", "cell_size: (0.0, -1.0)");
    assert_ne!(source, altered, "fixture no longer matches invalid-size injection");
    fs::write(replay.root().join(invalid), altered)?;
    open(replay, invalid)?;
    let entity = replay.select_entity("IsoGrid");
    expand(replay, "Fold_Grid2D", "TileGridCellX");
    assert_grid(replay, entity, GridLayout2D::Isometric, [0., -1.]);
    let invalid_quads = game_tile_quads(replay)?;
    assert_eq!(invalid_quads, 0, "invalid grid must hide all fixture tile layers");
    replay.click("TileGridRepairPresetBtn");
    assert_grid(replay, entity, GridLayout2D::Isometric, [1., 0.5]);
    let base = replay.ui.entity("Base");
    assert_eq!(cells(replay, base), tiles);
    assert!(game_tile_quads(replay)? > invalid_quads, "repair must restore tile drawing");
    assert_eq!(replay.history().0, 1);
    replay.undo();
    assert_grid(replay, entity, GridLayout2D::Isometric, [0., -1.]);
    Ok(())
}

fn game_tile_quads(replay: &mut Replay) -> Result<usize, Box<dyn std::error::Error>> {
    let ui = &mut replay.ui;
    let slot = UiRect { x: 0., y: 0., width: 320., height: 180. };
    let (scene, width, height) = ui.compositor.prepare_game_capture(&mut ui.app, &mut ui.state, slot).ok_or("Editor Game unavailable")?;
    let (_, stats) = ui.compositor.capture_prepared_game_with_stats(&scene, width, height)?;
    Ok(stats.tilemap.quads)
}

fn sidebar_case(replay: &mut Replay, width: f32, compact: Option<bool>) -> VerifyResult {
    open(replay, SCENE)?;
    replay.palette();
    dock_sidebars(replay, width);
    let grid = replay.select_entity("IsoGrid");
    expand(replay, "Fold_Grid2D", "TileGridCellX");
    let inspector = replay.rect("InspectorOuter");
    let palette = replay.palette_bounds();
    for pane in [inspector, palette] { assert!((pane.width - width).abs() <= 1., "expected {width} px dock, got {pane:?}"); }
    assert_geometry(replay, inspector, &["TileGridLayoutPickBtn", "CanvasEdit_TileGridCellX", "CanvasEdit_TileGridCellY", "TileGridApplyPresetBtn"]);
    replay.click("CanvasEdit_TileGridCellX");
    assert_eq!(replay.ui.state.focused_input, FocusedInput::InspectorCanvas);
    replay.key(KeyCode::Tab, ModifiersState::empty());
    assert_eq!(replay.ui.state.numeric_field.as_deref(), Some("TileGridCellY"), "Tab from Grid X");
    replay.key(KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(replay.ui.state.numeric_field.as_deref(), Some("TileGridCellX"), "Shift+Tab from Grid Y");
    let history = replay.history();
    for key in [KeyCode::KeyB, KeyCode::KeyE, KeyCode::Delete, KeyCode::Backspace] { replay.key(key, ModifiersState::empty()); }
    assert_eq!(replay.history(), history);
    assert_eq!(replay.ui.state.selected, Some(grid));
    replay.key(KeyCode::Escape, ModifiersState::empty());
    assert_grid(replay, grid, GridLayout2D::Isometric, [2., 1.]);
    replay.capture("grid")?;

    replay.target("StrokeLayer");
    let layer = replay.ui.entity("StrokeLayer");
    assert_geometry(replay, palette, &["TilePaletteTarget", "TilePaletteCreate", "TilePalettePaint", "TilePaletteErase", "TilePalettePick", "TilePaletteBoxFill", "TilePaletteSearch"]);
    expand(replay, "Fold_Tilemap", "CanvasEdit_TilemapOrder");
    assert_geometry(replay, inspector, &["TilemapEnabledToggle", "TilemapSortingLayerPickBtn", "CanvasEdit_TilemapOrder"]);
    assert_eq!(replay.has("TilemapOrderIncBtn"), width >= 300.);
    replay.click("CanvasEdit_TilemapOrder");
    replay.key(KeyCode::Delete, ModifiersState::empty());
    assert_eq!(replay.ui.state.selected, Some(layer));
    assert_eq!(replay.history(), history);
    replay.key(KeyCode::Escape, ModifiersState::empty());
    select_red(replay);
    replay.tool("BoxFill");
    let mode = replay.ui.state.tile_brush.mode();
    assert!(mode.is_some(), "Box Fill must activate a brush mode");
    replay.capture("layer")?;
    replay.click_palette_search();
    replay.keyboard_text(KeyCode::KeyE, "e");
    replay.keyboard_text(KeyCode::Digit2, "2");
    replay.key(KeyCode::Backspace, ModifiersState::empty());
    replay.key(KeyCode::Delete, ModifiersState::empty());
    assert_eq!(replay.palette_search(), "e");
    assert_eq!(replay.ui.state.tile_brush.mode(), mode);
    assert_eq!(replay.ui.state.selected, Some(layer));
    replay.ui.state.cam_target = me_base::Vec3::ZERO;
    replay.ui.state.cam_distance = 8.;
    let point = cell_point(replay, -1, -1);
    replay.pointer(point, Pressed);
    replay.pointer(point, Released);
    assert_eq!((replay.dimensions(layer), replay.history(), replay.ui.state.scene_dirty), ((0, 0), history, false));
    replay.pointer(point, Pressed);
    let end = cell_point(replay, 0, 0);
    replay.move_to(end);
    replay.pointer(end, Released);
    assert_eq!(cells(replay, layer).iter().map(|(coord, _)| *coord).collect::<Vec<_>>(), [[-1, -1], [-1, 0], [0, -1], [0, 0]]);
    assert_eq!(replay.history().0, history.0 + 1);
    replay.capture("stroke")?;
    replay.undo();
    if let Some(compact) = compact { scene_brush(replay, layer, compact)?; }
    Ok(())
}

fn scene_brush(replay: &mut Replay, layer: me_ecs::Entity, compact: bool) -> VerifyResult {
    const TOOLS: &[&str] = &["SceneTileBrush_Paint", "SceneTileBrush_Erase", "SceneTileBrush_Pick", "SceneTileBrush_Box Fill"];
    let row = replay.rect("SceneTileBrushRow");
    assert_eq!(replay.has("SceneTileBrushMenu"), compact, "Scene brush at {row:?}");
    assert!(!replay.has("SceneTileBrushPopup"));
    if compact {
        assert_geometry(replay, row, &["SceneTileBrushMenu"]);
        assert!(TOOLS.iter().all(|name| !replay.has(name)), "closed menu must hide inline tools");
        replay.click("SceneTileBrushMenu");
        assert!(replay.ui.state.tile_brush.menu_open);
        let popup = replay.rect("SceneTileBrushPopup");
        assert_geometry(replay, popup, TOOLS);
        replay.capture("brush-menu")?;
        replay.click("SceneTileBrush_Erase");
        assert_eq!(replay.ui.state.tile_brush.mode(), Some(Mode::Erase));
        assert!(!replay.has("SceneTileBrushPopup"));
        replay.click("SceneTileBrushMenu");
    } else {
        assert_geometry(replay, row, TOOLS);
    }
    replay.click("SceneTileBrush_Paint");
    assert_eq!(replay.ui.state.tile_brush.mode(), Some(Mode::Paint));
    assert!(!replay.ui.state.tile_brush.menu_open && !replay.has("SceneTileBrushPopup"));
    let history = replay.history().0;
    let point = cell_point(replay, -1, -1);
    replay.pointer(point, Pressed);
    assert!(replay.ui.state.tile_brush.captured(), "first press after tool selection must start the stroke");
    replay.pointer(point, Released);
    assert_eq!(cells(replay, layer).iter().map(|(coord, _)| *coord).collect::<Vec<_>>(), [[-1, -1]]);
    assert_eq!(replay.history().0, history + 1);
    replay.capture("brush-first-stroke")?;
    replay.undo();
    Ok(())
}

fn dock_sidebars(replay: &mut Replay, width: f32) {
    let tab = |id, title| DockNode::Tabs { tabs: vec![DockTab::new(id, title, false)], active: 0 };
    let split = |first, second| DockNode::Split { axis: SplitAxis::Horizontal, ratio: 0.5, first: Box::new(first), second: Box::new(second) };
    let views = split(tab("scene_view", "Scene"), tab("inspector", "Inspector"));
    let left = DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.31, first: Box::new(tab("hierarchy", "Hierarchy")), second: Box::new(tab("tile_palette", "Tile Palette")) };
    replay.ui.state.dock.main = split(left, views);
    replay.ui.state.dock.maximized = None;
    drag_sidebar(replay, "r", true, width);
    drag_sidebar(replay, "r1", false, width);
}

fn drag_sidebar(replay: &mut Replay, path: &str, left: bool, sidebar_width: f32) {
    let from = super::super::center(replay.rect(&format!("DockSplit_{path}")));
    let bounds = replay.ui.state.dock_split_rects.borrow().iter().find(|(id, _, _)| id == path).unwrap().2;
    let total = bounds.width - crate::dock_host::DOCK_SPLIT_PX;
    let width = if left { sidebar_width } else { total - sidebar_width };
    let to = [bounds.x + (width + 0.25) / total * bounds.width, from[1]];
    replay.pointer(from, Pressed);
    replay.move_to(to);
    replay.pointer(to, Released);
}

fn expand(replay: &mut Replay, fold: &str, field: &str) {
    if !replay.has(field) && !replay.has(&format!("CanvasEdit_{field}")) { replay.click(fold); }
}

fn assert_grid(replay: &Replay, entity: me_ecs::Entity, layout: GridLayout2D, cell_size: [f32; 2]) {
    let grid = replay.ui.app.world.get::<Grid2D>(entity).unwrap();
    assert_eq!((grid.layout, grid.cell_size), (layout, cell_size));
}

fn assert_geometry(replay: &mut Replay, pane: UiRect, names: &[&str]) {
    let mut controls: Vec<(&str, UiRect)> = Vec::new();
    for name in names {
        let r = replay.rect(name);
        assert!(r.width >= 20. && r.x >= pane.x - 0.5 && r.x + r.width <= pane.x + pane.width + 0.5, "{name} outside {pane:?}: {r:?}");
        let [x, y] = super::super::center(r);
        assert_eq!(hover_name(&replay.ui.tree(), x, y), *name, "{name} must be directly hittable");
        for (other, previous) in &controls {
            let overlap_x = (r.x + r.width).min(previous.x + previous.width) - r.x.max(previous.x);
            let overlap_y = (r.y + r.height).min(previous.y + previous.height) - r.y.max(previous.y);
            assert!(overlap_x <= 0.5 || overlap_y <= 0.5, "{name} overlaps {other}");
        }
        writeln!(replay.trace, "geometry\t{name}\t{r:?}\twithin={pane:?}").unwrap();
        controls.push((name, r));
    }
}
