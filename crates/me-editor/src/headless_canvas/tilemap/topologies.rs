//! Isometric input and Editor Game evidence for the shared candidate.

mod frames;
mod slope;
mod spatial;
mod tall_brush;
mod ui;

use super::{Replay, VerifyResult, DIMS, copy_fixture};
use me_asset::AssetMeta;
use me_ecs::{Entity, WorldTransform, tilemap::{CellCoord, Grid2D, GridGeometry2D, TileRef}};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};
use winit::{event::ElementState::{Pressed, Released}, keyboard::{KeyCode, ModifiersState}};

const PACK: &str = "assets/tilemap-topologies";
const SCENE: &str = "assets/tilemap-topologies/scenes/Isometric.mscene.ron";
const RED: &str = "assets/tilemap-topologies/Tiles/IsoRed.tile.ron";

pub(in crate::headless_canvas) fn verify(output: &Path, args: &[String]) -> VerifyResult {
    let stages = match args.iter().position(|arg| arg == "--tilemap-topologies-probe") {
        None => &["A1", "Scene", "UI", "Tall Brush", "Table B", "Editor Game"][..],
        Some(index) => match args.get(index + 1).map(String::as_str) {
            Some("ui") => &["UI"],
            Some("slope") => &["SlopeBall"],
            Some("tall-brush") => &["Tall Brush"],
            _ => return Err("--tilemap-topologies-probe expects ui, slope or tall-brush".into()),
        },
    };
    let fixture = match args.iter().position(|arg| arg == "--tilemap-topologies-fixture") {
        Some(index) => PathBuf::from(args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("expected fixture pack directory")?),
        None => std::env::current_dir()?.join(PACK),
    };
    let fixture = fixture.canonicalize().map_err(|error| format!("isometric fixture {}: {error}", fixture.display()))?;
    if !fixture.join("scenes/Isometric.mscene.ron").is_file() { return Err("fixture pack is missing scenes/Isometric.mscene.ron".into()); }
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let root = output.join("project");
    fs::create_dir(&root)?;
    copy_fixture(&fixture, &root.join(PACK))?;
    let mut replay = Replay::new(&root, &output.join("events"), DIMS, None)?;
    let mut report = json!({"schema": 1});
    let mut failures = Vec::new();
    for (id, run) in [
        ("A1", spatial::a1 as fn(&mut Replay, &mut Value) -> VerifyResult),
        ("Scene", spatial::scene),
        ("UI", ui::controls),
        ("Tall Brush", tall_brush::verify),
        ("Table B", table_b),
        ("Editor Game", frames::capture),
        ("SlopeBall", slope::verify),
    ] {
        if !stages.contains(&id) { continue; }
        if let Err(error) = replay.case(id, |replay| run(replay, &mut report)) {
            eprintln!("{error}");
            failures.push(error.to_string());
        }
    }
    report["failures"] = json!(failures);
    report["passed"] = json!(failures.is_empty());
    fs::write(output.join("isometric-report.json"), serde_json::to_vec_pretty(&report)?)?;
    if !failures.is_empty() { return Err(format!("{} stage(s) failed; see isometric-report.json", failures.len()).into()); }
    Ok(())
}

fn open(replay: &mut Replay, relative: &str) -> VerifyResult {
    let path = replay.root().join(relative);
    replay.ui.state.open_scene_document(&path, &mut replay.ui.app)?;
    assert_eq!(replay.ui.state.active_scene_path.as_deref(), Some(path.as_path()));
    assert!(replay.ui.state.scene_is_2d);
    Ok(())
}

fn geometry(replay: &mut Replay) -> GridGeometry2D {
    let entity = replay.ui.entity("IsoGrid");
    let world = &replay.ui.app.world;
    let transform = world.get::<WorldTransform>(entity).unwrap().to_mat4();
    world.get::<Grid2D>(entity).unwrap().geometry(transform).unwrap()
}

fn cell_point(replay: &mut Replay, x: i32, y: i32) -> [f32; 2] {
    let world = geometry(replay).cell_world_center(CellCoord::new(x, y)).unwrap();
    let point = replay.project(world);
    assert_eq!(crate::controls_ctx::hover_name(&replay.ui.tree(), point[0], point[1]), "scene_view", "cell ({x},{y}) must hit Scene");
    point
}

fn select_red(replay: &mut Replay) {
    let red = replay.guid(RED);
    replay.click(&format!("TilePaletteTile_{red}"));
    assert!(replay.selection_available());
}

fn save(replay: &mut Replay) {
    let expected = format!("Saved scene -> {}", replay.ui.state.rel_path(replay.ui.state.active_scene_path.as_ref().unwrap()));
    replay.click("Menu_File");
    replay.click("SaveSceneBtn");
    assert!(!replay.ui.state.scene_dirty, "Editor Save Scene did not finish");
    assert!(replay.ui.state.console_logs.back().is_some_and(|entry| entry.message == expected), "Editor Save Scene did not confirm {expected}");
}

fn cells(replay: &Replay, layer: Entity) -> Vec<([i32; 2], TileRef)> {
    let mut result = Vec::new();
    for (key, chunk) in replay.layer(layer).chunks() {
        for (index, tile) in chunk.cells() {
            let cell = CellCoord::from_chunk_index(key, index).unwrap();
            result.push(([cell.x, cell.y], tile.clone()));
        }
    }
    result.sort_by_key(|(coord, _)| *coord);
    result
}

fn chunks(replay: &Replay, layer: Entity) -> Vec<([i32; 2], usize)> {
    let mut result: Vec<_> = replay.layer(layer).chunks().map(|(key, chunk)| (key, chunk.occupied_count())).collect();
    result.sort_by_key(|(key, _)| *key);
    result
}

fn table_b(replay: &mut Replay, report: &mut Value) -> VerifyResult {
    let output = replay.output.parent().unwrap().to_owned();
    let root = output.join("cases/saved/project");
    copy_fixture(&replay.root().join(PACK), &root.join(PACK))?;
    let mut replay = Replay::new(&root, &output.join("events/stroke"), DIMS, Some(&replay.ui.gpu))?;
    open(&mut replay, SCENE)?;
    let layer = replay.select_entity("StrokeLayer");
    let untouched = ["Base", "SlopeWalls"].map(|name| {
        let entity = replay.ui.entity(name);
        (name, cells(&replay, entity))
    });
    assert_eq!(replay.dimensions(layer), (0, 0));
    replay.palette();
    select_red(&mut replay);
    replay.tool("Paint");
    let slot = replay.scene_slot();
    replay.ui.state.cam_target = me_base::Vec3::ZERO;
    replay.ui.state.cam_distance = (20. * slot.height / slot.width).max(10.) / 0.45;
    let start = cell_point(&mut replay, -17, -1);
    let end = cell_point(&mut replay, 16, -1);
    let history = replay.history();
    assert!(!replay.ui.state.scene_dirty);
    replay.pointer(start, Pressed);
    replay.move_to(end);
    assert_eq!(replay.preview(), Some((34, 4)));
    assert_eq!(replay.dimensions(layer), (0, 0));
    replay.key(KeyCode::Escape, ModifiersState::empty());
    replay.pointer(end, Released);
    assert_eq!(replay.dimensions(layer), (0, 0));
    assert!(!replay.brush_captured());
    let cancel_history_delta = replay.history().0 - history.0;
    let cancel_dirty = replay.ui.state.scene_dirty;
    assert_eq!((replay.history(), cancel_dirty), (history, false));

    replay.pointer(start, Pressed);
    replay.move_to(end);
    replay.pointer(end, Released);
    let written = cells(&replay, layer);
    let coords: Vec<_> = written.iter().map(|(coord, _)| *coord).collect();
    let distribution = chunks(&replay, layer);
    assert_eq!(coords, (-17..=16).map(|x| [x, -1]).collect::<Vec<_>>());
    let red = replay.guid(RED);
    assert!(written.iter().all(|(_, tile)| tile.tile_guid == red));
    assert_eq!(distribution, [([-2, -1], 1), ([-1, -1], 16), ([0, -1], 16), ([1, -1], 1)]);
    let patch_count = replay.history().0 - history.0;
    assert_eq!(patch_count, 1);
    assert_eq!(replay.ui.app.world.resource::<me_scene::TransactionLog>().last_undo_label(), Some("Paint Tiles"));
    assert!(replay.ui.state.scene_dirty);
    replay.undo();
    let undo = replay.dimensions(layer);
    assert_eq!(undo, (0, 0));
    replay.redo();
    let redo = replay.dimensions(layer);
    assert_eq!(redo, (34, 4));
    assert_eq!(cells(&replay, layer), written);
    replay.tool("Erase");
    replay.pointer(end, Pressed);
    replay.pointer(end, Released);
    let erased = replay.dimensions(layer);
    assert_eq!(erased, (33, 3));
    assert_eq!(cells(&replay, layer), written[..33]);
    assert!(replay.layer(layer).chunk([1, -1]).is_none());
    assert_eq!(replay.history().0, history.0 + 2);
    let sidecar = AssetMeta::sidecar_path(&replay.root().join(SCENE));
    let original_meta = fs::read(&sidecar)?;
    save(&mut replay);
    replay.tool("Erase");
    let history = replay.history();
    replay.pointer(end, Pressed);
    replay.pointer(end, Released);
    let noop_history_delta = replay.history().0 - history.0;
    let noop_dirty = replay.ui.state.scene_dirty;
    assert_eq!((replay.history(), noop_dirty), (history, false));
    assert_eq!(cells(&replay, layer), written[..33]);
    assert_eq!(fs::read(&sidecar)?, original_meta);
    report["stroke"] = json!({"cells": coords, "chunks": distribution, "patch_count": patch_count,
        "cancel_history_delta": cancel_history_delta, "cancel_dirty": cancel_dirty, "undo_chunks": undo.1, "redo_chunks": redo.1, "redo_cells": redo.0,
        "erased_chunks": erased.1, "erased_cells": erased.0, "noop_history_delta": noop_history_delta, "noop_dirty": noop_dirty});
    roundtrip(&mut replay, &written[..33], &untouched, &mut report["stroke"])?;
    Ok(())
}

type Cells = Vec<([i32; 2], TileRef)>;

fn roundtrip(replay: &mut Replay, expected: &[([i32; 2], TileRef)], untouched: &[(&str, Cells)], evidence: &mut Value) -> VerifyResult {
    let binary = "archive/Isometric.mscene.bin";
    let path = replay.root().join(binary);
    // The document writer dispatches by destination suffix; use the same Save action for both formats.
    replay.ui.state.active_scene_path = Some(path);
    save(replay);
    for (format, relative) in [("ron", SCENE), ("binary", binary)] {
        let path = replay.root().join(relative);
        let meta = AssetMeta::sidecar_path(&path);
        let original_meta = fs::read(&meta)?;
        let before = hash(&path)?;
        open(replay, relative)?;
        let layer = replay.ui.entity("StrokeLayer");
        let saved = replay.dimensions(layer);
        assert_eq!(saved, (33, 3));
        assert_eq!(cells(replay, layer), expected, "{format}: StrokeLayer coordinates or values changed");
        for (name, expected) in untouched {
            let entity = replay.ui.entity(name);
            assert_eq!(cells(replay, entity), *expected, "{format}: {name} coordinates or values changed");
        }
        save(replay);
        let after = hash(&path)?;
        assert_eq!(before, after, "{format}: resave changed SHA-256");
        assert_eq!(fs::read(&meta)?, original_meta, "{format}: resave changed sidecar");
        evidence["archives"][format] = json!({"path": relative, "first_sha256": before, "second_sha256": after, "meta_sha256": hash(&meta)?});
        evidence["saved_chunks"] = json!(saved.1);
        evidence["saved_cells"] = json!(saved.0);
    }
    evidence["save_hash_equal"] = json!(true);
    Ok(())
}

fn hash(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    Ok(crate::headless_physics_3d::evidence::sha256(fs::File::open(path)?)?)
}
