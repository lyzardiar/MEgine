//! Fixed production Game captures for cross-chunk shadows and lit particle ordering.

use super::{Contract, Editor, Emitter, EVIDENCE, PACK, Result, require};
use me_app::Time;
use me_asset::AssetMeta;
use me_ecs::{Entity, tilemap::{CellCoord, TileCellEdit, Tilemap}};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::{Light2D, RenderPipelineAsset, TilemapShadowOutlines2D};
use me_scene::{SceneOp, TransactionBatch, tilemap_physics::solid_cell_outlines};
use serde::Serialize;
use serde_json::json;
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

const SEAM: &str = "assets/lighting-2d-mvp/scenes/TilemapSeam.mscene.ron";
const MIXED: [&str; 5] = ["Mixed", "MixedLegacyDefault", "MixedLit", "MixedLitSwapped", "SeamParticles"];
const ASSETS: [&str; 5] = [
    "assets/tilemap-grid/Tiles/Red.tile.ron", "assets/tilemap-grid/Textures/Swatches.png",
    "assets/tilemap-grid/Textures/Green.png", "assets/lighting-2d-mvp/Tiles/Wall.tile.ron",
    "assets/lighting-2d-mvp/Textures/lighting_sheet.png",
];
type Captures = BTreeMap<String, Capture>;

#[derive(Serialize)]
struct Capture {
    scene: String,
    frame: u64,
    emitters: BTreeMap<String, Emitter>,
}

pub(super) fn run(output: &Path) -> Result {
    let root = std::env::current_dir()?;
    let evidence = root.join(EVIDENCE);
    let output = std::path::absolute(output)?;
    require(output.starts_with(&evidence) && output != evidence && !output.components().any(|part| matches!(part, std::path::Component::ParentDir)),
        format!("output must be a subdirectory of {EVIDENCE}"))?;
    let parent = output.parent().ok_or("missing output parent")?;
    fs::create_dir_all(parent)?;
    require(parent.canonicalize()?.starts_with(evidence.canonicalize()?), "output resolves outside evidence directory")?;
    fs::create_dir(&output)?;
    let project = output.join("project");
    for asset in ASSETS.into_iter().map(PathBuf::from).chain([PathBuf::from(SEAM)]).chain(MIXED.map(particle_scene)) {
        let destination = project.join(&asset);
        fs::create_dir_all(destination.parent().unwrap())?;
        fs::copy(root.join(&asset), &destination)?;
        fs::copy(AssetMeta::sidecar_path(&root.join(&asset)), AssetMeta::sidecar_path(&destination))?;
    }

    let contract: Contract = serde_json::from_slice(&fs::read(root.join(PACK).join("contract.json"))?)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
    let adapter = gpu.adapter.get_info();
    let mut editor = Editor::new(project, output.clone(), contract, gpu)?;
    let mut captures = Captures::new();
    let mut contours = BTreeMap::new();
    let mut cases = BTreeMap::new();
    let mut preview = serde_json::Value::Null;
    for name in MIXED {
        let result = particle_case(&mut editor, &mut captures, name);
        record(&mut cases, name, result);
    }
    let result = seam_edits(&mut editor, &mut captures, &mut contours);
    record(&mut cases, "Tilemap seam transactions and saved replays", result);
    let result = preview_isolation(&mut editor, &mut preview);
    record(&mut cases, "Lit particle Scene preview isolation", result);
    let failed = cases.values().filter(|error| error.is_some()).count();
    let passed = cases.len() - failed;
    let report = json!({
        "engine_version": me_project::ENGINE_VERSION, "build_id": me_project::BUILD_ID,
        "adapter": { "name": adapter.name, "backend": format!("{:?}", adapter.backend), "vendor": adapter.vendor, "device": adapter.device },
        "size": editor.contract.camera.size, "format": editor.contract.camera.format,
        "passed": passed, "failed": failed, "cases": cases, "captures": captures, "contours": contours, "preview_isolation": preview,
    });
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    println!("Particle lighting Editor: {passed} passed, {failed} failed");
    require(failed == 0, "see particle lighting Editor summary.json")
}

fn record(cases: &mut BTreeMap<String, Option<String>>, name: &str, result: Result) {
    let error = result.err().map(|error| error.to_string());
    println!("Particle lighting Editor {name}: {}", error.as_deref().unwrap_or("passed"));
    cases.insert(name.into(), error);
}

fn particle_scene(name: &str) -> PathBuf { Path::new(PACK).join("scenes").join(format!("{name}.mscene.ron")) }

fn open(editor: &mut Editor, scene: &Path) -> Result {
    me_scene::tilemap_physics::set_tilemap_physics_project(&mut editor.app.world, &editor.state.project_root, editor.state.asset_index_revision);
    editor.state.open_scene_document(scene, &mut editor.app)?;
    editor.app.world.resource_mut::<RenderPipelineAsset>().render_scale = 1.0;
    Ok(())
}

fn capture(editor: &mut Editor, captures: &mut Captures, label: &str, scene: &Path, frame: u64) -> Result {
    if frame != 0 {
        editor.state.step_play_frame(&mut editor.app);
        require(editor.state.is_playing && editor.app.world.resource::<Time>().frame_count == frame, format!("{label}: wrong Play frame"))?;
    } else {
        require(!editor.state.is_playing, format!("{label}: expected an edit-time Game capture"))?;
    }
    let (image, emitters) = editor.game()?;
    image.save(editor.output.join(format!("{label}.png")))?;
    captures.insert(label.into(), Capture { scene: scene.to_str().ok_or("non-UTF-8 scene path")?.replace('\\', "/"), frame, emitters });
    if frame != 0 { editor.state.exit_play_mode(&mut editor.app); }
    Ok(())
}

fn particle_case(editor: &mut Editor, captures: &mut Captures, name: &str) -> Result {
    let scene = particle_scene(name);
    open(editor, &scene)?;
    capture(editor, captures, name, &scene, 1)?;
    if matches!(name, "MixedLit" | "SeamParticles") {
        save(editor, &scene)?;
        reopen(editor, &scene)?;
        capture(editor, captures, &format!("{name}-reopened"), &scene, 1)?;
    }
    Ok(())
}

fn save(editor: &mut Editor, scene: &Path) -> Result {
    require(!editor.state.is_playing, "save must use the edit document")?;
    let path = editor.state.project_root.join(scene);
    let sidecar = AssetMeta::sidecar_path(&path);
    let old_meta = if sidecar.is_file() { Some(fs::read(&sidecar)?) } else { None };
    editor.state.active_scene_path = Some(path.clone());
    editor.state.active_scene_name = path.file_name().ok_or("missing scene filename")?.to_string_lossy().into_owned();
    let before = editor.snapshot();
    editor.state.save_current_scene(&mut editor.app);
    require(!editor.state.scene_dirty && me_scene_importer::load_scene_ron(&path)? == before, format!("{}: saved scene differs from Edit document", scene.display()))?;
    let new_meta = fs::read(sidecar)?;
    require(old_meta.is_none_or(|before| before == new_meta), format!("{}: sidecar changed", scene.display()))
}

fn reopen(editor: &mut Editor, scene: &Path) -> Result {
    let saved = me_scene_importer::load_scene_ron(&editor.state.project_root.join(scene))?;
    open(editor, scene)?;
    require(editor.snapshot() == saved, format!("{}: reopening changed author data", scene.display()))
}

fn seam_edits(editor: &mut Editor, captures: &mut Captures, contours: &mut BTreeMap<String, serde_json::Value>) -> Result {
    let scene = Path::new(SEAM);
    open(editor, scene)?;
    let wall = editor.entity("SeamWall")?;
    capture(editor, captures, "TilemapSeam", scene, 0)?;
    check_wall(editor, wall, "TilemapSeam", true, contours)?;

    let coord = CellCoord::new(0, 0);
    let tile = editor.app.world.get::<Tilemap>(wall).and_then(|map| map.tile_at(coord)).cloned().ok_or("missing right SolidCell")?;
    let erase = "Erase right seam cell";
    commit(editor, erase, SceneOp::PatchTileCells { entity_bits: wall.to_bits(), edits: vec![TileCellEdit { coord, before: Some(tile), after: None }] })?;
    let removed = scene.with_file_name("TilemapSeamRemoved.mscene.ron");
    capture(editor, captures, "TilemapSeamRemoved", &removed, 0)?;
    check_wall(editor, wall, "TilemapSeamRemoved", false, contours)?;
    save(editor, &removed)?;

    require(editor.state.undo(&mut editor.app).as_deref() == Some(erase), "undo did not restore the right seam cell")?;
    let restored = scene.with_file_name("TilemapSeamRestored.mscene.ron");
    capture(editor, captures, "TilemapSeamRestored", &restored, 0)?;
    check_wall(editor, wall, "TilemapSeamRestored", true, contours)?;
    save(editor, &restored)?;

    let torch = editor.entity("SeamTorch")?;
    let light = editor.app.world.get::<Light2D>(torch).cloned().ok_or("missing seam point light")?;
    require(light.shadows_enabled, "seam point light started with shadows disabled")?;
    commit(editor, "Disable seam torch shadows", SceneOp::UpdateLight2D { entity_bits: torch.to_bits(), light: Light2D { shadows_enabled: false, ..light } })?;
    let no_shadows = scene.with_file_name("TilemapSeamShadowsOff.mscene.ron");
    capture(editor, captures, "TilemapSeamShadowsOff", &no_shadows, 0)?;
    check_wall(editor, wall, "TilemapSeamShadowsOff", true, contours)?;
    save(editor, &no_shadows)?;

    for (label, replay) in [("TilemapSeamRemoved", removed), ("TilemapSeamRestored", restored), ("TilemapSeamShadowsOff", no_shadows)] {
        reopen(editor, &replay)?;
        capture(editor, captures, &format!("{label}-reopened"), &replay, 0)?;
    }
    Ok(())
}

fn preview_isolation(editor: &mut Editor, report: &mut serde_json::Value) -> Result {
    use super::{DockNode, DockTab, Vec3, Instant, KeyCode, particle_preview};

    open(editor, &particle_scene("MixedLit"))?;
    editor.select("BlueAlpha")?;
    editor.state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new("scene_view", "Scene", false)], active: 0 };
    editor.state.dock.maximized = None;
    editor.state.scene_is_2d = true;
    editor.state.cam_target = Vec3::ZERO;
    editor.state.cam_distance = editor.contract.camera.orthographic_half_height / 0.45;
    editor.app.tick_edit_only();
    editor.game()?;
    let now = Instant::now();
    particle_preview::sync(&mut editor.state, &mut editor.app, now);
    editor.scrub(1, KeyCode::Digit1, now)?;
    let snapshot = editor.snapshot();
    let history = editor.history();
    let scene_on = editor.scene_preview()?;
    let (game_on, emitters_on) = editor.game()?;
    let toggle = |editor: &mut Editor| crate::lighting_2d_actions::command("Btn_SceneToggle2dLighting", &mut editor.state, &mut editor.app);
    require(editor.state.scene_lighting_2d && toggle(editor) && !editor.state.scene_lighting_2d, "Scene failed to disable lighting")?;
    let scene_off = editor.scene_preview()?;
    let (game_off, emitters_off) = editor.game()?;
    require(toggle(editor) && editor.state.scene_lighting_2d, "Scene failed to restore lighting")?;
    let scene_restored = editor.scene_preview()?;
    let (game_restored, emitters_restored) = editor.game()?;
    let changed = |a: &image::RgbaImage, b: &image::RgbaImage| a.pixels().zip(b.pixels()).filter(|(a, b)| a != b).count();
    let scene_diffs = [changed(&scene_on, &scene_off), changed(&scene_on, &scene_restored)];
    let game_diffs = [changed(&game_on, &game_off), changed(&game_on, &game_restored)];
    *report = json!({ "scene_off_restored_pixel_diffs": scene_diffs, "game_off_restored_pixel_diffs": game_diffs });
    require(scene_diffs[0] > 0 && scene_diffs[1] == 0 && game_diffs == [0, 0], "Lit particle Scene/Game pixels changed unexpectedly")?;
    require(emitters_on.is_empty() && emitters_off.is_empty() && emitters_restored.is_empty(), "Scene particle emitted in Edit Game")?;
    require(editor.snapshot() == snapshot && editor.history() == history && !editor.state.scene_dirty, "Scene light toggle modified the document")
}

fn commit(editor: &mut Editor, label: &str, op: SceneOp) -> Result {
    require(editor.state.commit_tx(&mut editor.app, TransactionBatch { label: label.into(), ops: vec![op] }).is_some(), format!("transaction failed: {label}"))
}

fn check_wall(editor: &mut Editor, wall: Entity, label: &str, right: bool, contours: &mut BTreeMap<String, serde_json::Value>) -> Result {
    require(editor.entity("SeamWall")? == wall, format!("{label}: seam wall entity was replaced"))?;
    let world = &editor.app.world;
    let map = world.get::<Tilemap>(wall).ok_or("missing wall Tilemap")?;
    let mut chunks: Vec<_> = map.chunks().map(|(coord, _)| coord).collect();
    chunks.sort_unstable();
    let outlines = solid_cell_outlines(world, wall).ok_or("missing production solid-cell outlines")?;
    let rings: Vec<_> = outlines.chunks().values().flat_map(|chunk| chunk.rings.iter()).map(|ring| {
        let mut points = outlines.world_ring(ring);
        points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        points
    }).collect();
    let published = world.get::<TilemapShadowOutlines2D>(wall).is_some();
    let expected_chunks = if right { vec![[-1, 0], [0, 0]] } else { vec![[-1, 0]] };
    let max_x = if right { 1.0 } else { 0.0 };
    let expected_rings = vec![vec![[-1.0, 0.0], [-1.0, 1.0], [max_x, 0.0], [max_x, 1.0]]];
    let cells = map.occupied_count();
    let expected_cells = expected_chunks.len();
    let revisions: Vec<_> = outlines.chunks().iter().map(|(coord, chunk)| (*coord, chunk.revision)).collect();
    contours.insert(label.into(), json!({
        "entity": wall.to_bits(), "actual": { "chunks": chunks, "rings": rings, "cells": cells, "published": published, "revisions": revisions },
        "expected": { "chunks": expected_chunks, "rings": expected_rings, "cells": expected_cells, "published": true },
    }));
    require(chunks == expected_chunks && rings == expected_rings && cells == expected_cells && published,
        format!("{label}: unexpected SolidCell chunks or contours, see summary.json"))
}
