//! GT-09 Scene captures and pixel assertions for the tall isometric brush preview.

use super::{Replay, SCENE, Value, VerifyResult, cell_point, geometry, json, open};
use me_base::Vec3;
use me_ecs::tilemap::CellCoord;
use winit::event::ElementState::{Pressed, Released};

const AMBER: &str = "assets/tilemap-topologies/Tiles/IsoTallAmber.tile.ron";

pub(super) fn verify(replay: &mut Replay, report: &mut Value) -> VerifyResult {
    let mut replay = Replay::new(replay.root(), &replay.output.join("tall-brush"), [1024, 720], Some(&replay.ui.gpu))?;
    open(&mut replay, SCENE)?;
    let layer = replay.select_entity("StrokeLayer");
    replay.palette();
    replay.click_palette_search();
    replay.text("IsoTallAmber");
    let amber = replay.guid(AMBER);
    replay.click(&format!("TilePaletteTile_{amber}"));
    replay.tool("Paint");
    replay.ui.state.show_grid = false;

    // The opaque 32 × 32 fixture slice makes the entire 2 × 2 world quad observable.
    let cell = CellCoord::new(-4, 4);
    let grid = geometry(&mut replay);
    assert_eq!(grid.cell_size(), [2., 1.]);
    let bottom = grid.cell_world_corners(cell).unwrap()[0];
    replay.ui.state.cam_target = bottom + Vec3::Y;
    replay.ui.state.cam_distance = 3. / 0.45;
    let point = cell_point(&mut replay, cell.x, cell.y);
    let [left, top] = replay.project(bottom - Vec3::X + Vec3::Y * 2.);
    let [right, base] = replay.project(bottom + Vec3::X);
    let slot = replay.scene_slot();
    assert!(left > slot.x + 4. && right < slot.x + slot.width - 4. && top > slot.y + 4. && base < slot.y + slot.height - 4.);

    replay.move_to([0., 0.]);
    let empty = replay.capture("empty")?;
    let history = replay.history();
    replay.move_to(point);
    assert_eq!(replay.hover_cell(), Some(cell));
    let paint = replay.capture("paint-preview")?;
    assert_eq!((replay.dimensions(layer), replay.history()), ((0, 0), history));
    let [left, right, top, base] = [left, right, top, base].map(|edge| edge.round() as u32);
    let sample_x = left + (right - left) / 4;
    assert_ne!(paint.get_pixel(sample_x, base - 2), empty.get_pixel(sample_x, base - 2), "Paint must reach the ground bottom");
    assert_eq!(paint.get_pixel(sample_x, base + 2), empty.get_pixel(sample_x, base + 2), "Paint must stop at the ground bottom");
    // Scan rows separately so the solid, antialiased sprite edge cannot fill the dash gaps.
    let transitions = (top - 1..=top + 1).map(|y| {
        let changed = |x| paint.get_pixel(x, y) != empty.get_pixel(x, y);
        (left + 8..right - 9).filter(|&x| changed(x) != changed(x + 1)).count()
    }).max().unwrap();
    assert!(transitions >= 6, "Paint top edge must alternate between dashes and gaps, got {transitions} transitions");

    replay.pointer(point, Pressed);
    replay.pointer(point, Released);
    assert_eq!(replay.tile_guid(layer, cell.x, cell.y), Some(amber));
    replay.move_to([0., 0.]);
    let committed = replay.capture("paint-committed")?;
    replay.tool("Erase");
    let history = replay.history();
    replay.move_to(point);
    assert_eq!(replay.hover_cell(), Some(cell));
    let erase = replay.capture("erase-preview")?;
    assert_eq!(replay.tile_guid(layer, cell.x, cell.y), Some(amber));
    assert_eq!(replay.history(), history);
    replay.pointer(point, Pressed);
    replay.pointer(point, Released);
    assert_eq!(replay.tile_guid(layer, cell.x, cell.y), None);
    assert_eq!(replay.history().0, history.0 + 1);
    replay.move_to(point);
    let erased = replay.capture("erase-committed")?;
    let mut masked_pixels = 0;
    for y in top + 2..base - 2 {
        for x in left + 2..right - 2 {
            assert_ne!(committed.get_pixel(x, y), empty.get_pixel(x, y), "fixture did not cover ({x}, {y})");
            assert_eq!(erase.get_pixel(x, y), erased.get_pixel(x, y), "Erase preview left facade pixels at ({x}, {y})");
            masked_pixels += 1;
        }
    }
    report["tall_brush"] = json!({"window": [1024, 720], "cell": [cell.x, cell.y], "quad_px": [left, top, right, base],
        "paint_bottom_aligned": true, "paint_dash_transitions": transitions, "erase_masked_pixels": masked_pixels,
        "frames": ["empty.png", "paint-preview.png", "paint-committed.png", "erase-preview.png", "erase-committed.png"],
        "replay_dir": "events/tall-brush"});
    Ok(())
}
