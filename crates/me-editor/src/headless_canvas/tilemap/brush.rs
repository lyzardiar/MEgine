use super::{BLUE, RED, Replay, VerifyResult};
use crate::tile_palette::TileTool;
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, SceneActive, tilemap::{CELL_MAX, CellCoord, Grid2D, TileRef}};
use std::io::Write;
use std::path::Path;
use winit::event::ElementState::{Pressed, Released};
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) fn pick_layer(replay: &mut Replay) -> VerifyResult {
    let base = replay.select_entity("Base");
    let data = replay.ui.snapshot();
    let history = replay.history();
    let dirty = replay.ui.state.scene_dirty;
    pick_and_ping(replay, BLUE);
    replay.target("Front");
    pick_and_ping(replay, RED);

    replay.tool("Pick");
    replay.click_cell(1, 1);
    assert!(!replay.selection_available(), "consecutive Pick on an empty cell must clear selection");
    let state = &replay.ui.state;
    assert_eq!(state.tile_palette.selected_tile(state), None, "empty cell must clear the Palette tile");
    assert_eq!(state.tile_brush.tile(), None, "empty cell must clear the brush tile");
    assert_eq!(state.tile_palette.active_tool(), Some(TileTool::Pick));
    assert_eq!(state.tile_brush.mode(), Some(TileTool::Pick.brush_mode()));
    assert_eq!(replay.ui.snapshot(), data);
    assert_eq!(replay.history(), history);
    assert_eq!(replay.ui.state.scene_dirty, dirty);
    assert_eq!(replay.dimensions(base), (7, 5));
    replay.capture("TP-03-pick")?;
    Ok(())
}

fn pick_and_ping(replay: &mut Replay, tile: &str) {
    // A successful Pick activates Paint with the sampled tile.
    replay.tool("Pick");
    assert_eq!(replay.ui.state.tile_brush.mode(), Some(TileTool::Pick.brush_mode()));
    replay.click_cell(15, 0);

    let expected = TileRef { tile_guid: replay.guid(tile), tile_path: tile.into() };
    let state = &replay.ui.state;
    assert_eq!(state.tile_palette.selected_tile(state).as_ref(), Some(&expected), "Palette tile after Pick");
    assert_eq!(state.tile_brush.tile(), Some(&expected), "brush tile after Pick");
    assert_eq!(state.tile_palette.active_tool(), Some(TileTool::Paint));
    assert_eq!(state.tile_brush.mode(), Some(TileTool::Paint.brush_mode()));
    replay.assert_selected_asset(&replay.root().join(tile));
}

pub(super) fn coordinate_projection(replay: &mut Replay) -> VerifyResult {
    replay.select_entity("Base");
    replay.tool("Pick");
    let grid = replay.ui.entity("Grid");
    let transformed = LocalTransform::from_trs(Vec3::new(3.0, 5.0, 0.0), Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(2.0, 3.0, 1.0));
    for (index, (transform, world, expected)) in [
        (transformed, Vec3::new(1.5, 4.0, 0.0), (-1, 0)),
        (LocalTransform { scale: [-2.0, 3.0, 1.0], ..transformed }, Vec3::new(1.5, 6.0, 0.0), (-1, 0)),
        (LocalTransform::default(), Vec3::new(-0.125, 0.5, 0.0), (-1, 0)),
        (LocalTransform::default(), Vec3::new(0.0, 0.5, 0.0), (0, 0)),
    ].into_iter().enumerate() {
        *replay.ui.app.world.get_mut::<LocalTransform>(grid).unwrap() = transform;
        replay.ui.app.tick_edit_only();
        let point = replay.project(world);
        replay.move_to(point);
        let cell = CellCoord { x: expected.0, y: expected.1 };
        assert_eq!(replay.hover_cell(), Some(cell), "projection case {index} at {world:?}");
        let (chunk, _) = cell.split().unwrap();
        assert!(replay.brush_status().contains(&format!("Chunk ({},{})", chunk[0], chunk[1]))
            || replay.brush_status().contains(&format!("Chunk ({}, {})", chunk[0], chunk[1])), "missing projected chunk {chunk:?}");
        writeln!(replay.trace, "projection\t{index}\tworld={world:?}\tcell={cell:?}\tchunk={chunk:?}")?;
        let grid_settings = replay.ui.app.world.get::<Grid2D>(grid).unwrap();
        let matrix = me_base::Mat4::from_scale_rotation_translation(Vec3::from_array(transform.scale), Quat::from_array(transform.rotation), Vec3::from_array(transform.translation));
        let geometry = grid_settings.geometry(matrix).unwrap();
        assert_eq!(geometry.ray_to_cell(world, Vec3::X), None, "ray parallel to grid plane");
        assert_eq!(geometry.ray_to_cell(matrix.transform_point3(Vec3::new((CELL_MAX + 32) as f32, 0.5, 1.0)), Vec3::NEG_Z),
            None, "ray intersects outside the Grid authoring domain");
        let outline = geometry.cell_world_corners(cell).unwrap().map(|corner| replay.project(corner));
        let image = replay.capture(&format!("TP-04-projection-{index}"))?;
        replay.assert_outline(&image, &outline);
    }
    replay.move_to([0.0, 0.0]);
    assert_eq!(replay.hover_cell(), None, "outside Scene content");
    Ok(())
}

pub(super) fn cross_chunk_paint(replay: &mut Replay) -> VerifyResult {
    replay.select_entity("Base");
    let base = replay.ui.entity("Base");
    replay.choose_tile("Red");
    replay.tool("Paint");
    replay.frame_cells();
    assert_eq!(replay.dimensions(base), (7, 5));
    let initial = replay.history().0;
    let dirty = replay.ui.state.scene_dirty;
    let start = replay.cell_point(-17, -1);
    let end = replay.cell_point(16, -1);
    replay.pointer(start, Pressed);
    replay.move_to(end);
    assert_eq!(replay.preview(), Some((34, 4)), "preview must include both drag endpoints and all crossed chunks");
    assert_eq!(replay.dimensions(base), (7, 5));
    assert_eq!(replay.history().0, initial);
    assert_eq!(replay.ui.state.scene_dirty, dirty);
    replay.capture("TP-05-preview")?;

    replay.pointer(end, Released);
    assert_eq!(replay.preview(), None);
    assert_eq!(replay.dimensions(base), (41, 9));
    assert_eq!(replay.history().0, initial + 1);
    assert!(replay.ui.state.scene_dirty);
    let red = replay.guid(RED);
    for x in -17..=16 { assert_eq!(replay.tile_guid(base, x, -1), Some(red), "written cell {x},-1"); }
    let revisions = [-2, -1, 0, 1].map(|x| replay.layer(base).chunk([x, -1]).unwrap().revision());
    replay.undo();
    assert_eq!(replay.dimensions(base), (7, 5));
    for x in -2..=1 { assert!(replay.layer(base).chunk([x, -1]).is_none()); }
    replay.redo();
    assert_eq!(replay.dimensions(base), (41, 9));
    for (index, x) in (-2..=1).enumerate() {
        assert!(replay.layer(base).chunk([x, -1]).unwrap().revision() > revisions[index], "recreated chunk revision");
    }
    replay.capture("TP-05-committed")?;
    Ok(())
}

pub(super) fn erase_and_overwrite(replay: &mut Replay) -> VerifyResult {
    let base = replay.ui.entity("Base");
    let before = replay.history().0;
    replay.tool("Erase");
    replay.click_cell(16, -1);
    assert_eq!(replay.dimensions(base), (40, 8));
    assert!(replay.layer(base).chunk([1, -1]).is_none());
    assert_eq!(replay.history().0, before + 1);
    replay.click_cell(16, -1);
    assert_eq!(replay.history().0, before + 1, "erasing empty should have no transaction");
    replay.undo();
    assert_eq!(replay.dimensions(base), (41, 9));
    replay.redo();
    assert_eq!(replay.dimensions(base), (40, 8));

    replay.choose_tile("Red");
    replay.tool("Paint");
    assert_eq!(replay.tile_guid(base, -17, 0), Some(replay.guid(BLUE)));
    replay.click_cell(-17, 0);
    assert_eq!(replay.tile_guid(base, -17, 0), Some(replay.guid(RED)));
    replay.undo();
    assert_eq!(replay.tile_guid(base, -17, 0), Some(replay.guid(BLUE)));
    assert_eq!(replay.history().0, before + 1);
    replay.capture("TP-06-erased")?;
    Ok(())
}

pub(super) fn out_of_bounds(replay: &mut Replay) -> VerifyResult {
    let base = paint_setup(replay);
    let initial = replay.history().0;
    let slot = replay.scene_slot();
    let outside = [slot.x + slot.width * 0.5, slot.y - 4.0];
    let start = replay.cell_point(-3, 2);
    replay.pointer(start, Pressed);
    let left = replay.cell_point(-2, 2);
    replay.move_to(left);
    replay.move_to(outside);
    assert_eq!(replay.preview(), Some((2, 1)));
    replay.capture("TP-07-outside")?;
    let reenter = replay.cell_point(2, 2);
    replay.move_to(reenter);
    let end = replay.cell_point(3, 2);
    replay.move_to(end);
    replay.move_to(outside);
    replay.pointer(outside, Released);
    assert_eq!(replay.history().0, initial + 1);
    let red = replay.guid(RED);
    for x in -3..=3 {
        let expected = [-3, -2, 2, 3].contains(&x).then_some(red);
        assert_eq!(replay.tile_guid(base, x, 2), expected, "out-of-bounds gap at {x},2");
    }
    assert!(replay.preview().is_none());
    replay.capture("TP-07-release-outside-content")?;
    Ok(())
}

pub(super) fn cancel_cases(replay: &Replay, fixture: &Path) -> VerifyResult {
    for kind in ["escape", "focus", "play", "replace", "disabled", "grid", "conflict", "undo"] {
        replay.isolated(fixture, kind, |child| verify_cancel(child, kind))?;
    }
    Ok(())
}

fn verify_cancel(replay: &mut Replay, kind: &str) -> VerifyResult {
    let base = paint_setup(replay);
    if kind == "undo" {
        replay.click_cell(1, 2);
        assert_eq!(replay.history(), (1, 0), "establish one committed entry before active undo");
    }
    let before = replay.dimensions(base);
    let history = replay.history();
    let original_scene = replay.ui.snapshot();
    let dirty = replay.ui.state.scene_dirty;
    let start = replay.cell_point(-17, -1);
    let end = replay.cell_point(16, -1);
    replay.pointer(start, Pressed);
    replay.move_to(end);
    assert_eq!(replay.preview(), Some((34, 4)), "{kind}: active stroke before cancellation");
    match kind {
        "escape" => replay.key(KeyCode::Escape, ModifiersState::empty()),
        "focus" => replay.focus_lost(),
        "play" => replay.key(KeyCode::KeyP, ModifiersState::CONTROL),
        "replace" => replay.open_fixture(),
        "disabled" => { replay.ui.app.world.entity_mut(base).insert(SceneActive(false)); }
        "grid" => {
            let grid = replay.ui.entity("Grid");
            replay.ui.app.world.get_mut::<LocalTransform>(grid).unwrap().translation[0] += 1.0;
        }
        "conflict" => {
            let blue = me_ecs::tilemap::TileRef { tile_guid: replay.guid(BLUE), tile_path: BLUE.into() };
            replay.ui.app.world.get_mut::<me_ecs::tilemap::Tilemap>(base).unwrap()
                .set_tile(CellCoord { x: 0, y: -1 }, Some(blue)).unwrap();
        }
        "undo" => replay.undo(),
        _ => unreachable!(),
    }
    replay.ui.app.tick_edit_only();
    if kind == "play" {
        assert!(replay.ui.state.is_playing);
        assert_eq!(replay.preview(), None, "Play did not clear preview");
        replay.key(KeyCode::KeyP, ModifiersState::CONTROL);
    }
    replay.pointer(end, Released);
    assert_eq!(replay.preview(), None, "{kind}: stale preview after release");
    assert!(!replay.brush_captured(), "{kind}: stale pointer capture");
    assert_eq!(replay.history(), history, "{kind}: cancellation changed history");
    if matches!(kind, "escape" | "focus" | "play" | "undo") {
        assert!(replay.ui.snapshot() == original_scene, "{kind}: cancellation changed the authored scene");
        assert_eq!(replay.ui.state.scene_dirty, dirty, "{kind}: cancellation changed the dirty flag");
    }
    let base = replay.ui.entity("Base");
    let expected = if kind == "conflict" { (before.0 + 1, before.1 + 1) } else { before };
    assert_eq!(replay.dimensions(base), expected, "{kind}: cancellation changed unrelated cells");
    for x in -17..=16 {
        let tile = (kind == "conflict" && x == 0).then(|| replay.guid(BLUE));
        assert_eq!(replay.tile_guid(base, x, -1), tile, "{kind}: wrong cell at {x},-1");
    }
    if kind == "conflict" { assert!(replay.brush_status().contains("Layer changed"), "conflict recovery feedback"); }
    replay.capture(&format!("TP-08-{kind}"))?;
    Ok(())
}

fn paint_setup(replay: &mut Replay) -> me_ecs::Entity {
    replay.open_fixture();
    let layer = replay.select_entity("Base");
    replay.palette();
    replay.choose_tile("Red");
    replay.tool("Paint");
    layer
}
