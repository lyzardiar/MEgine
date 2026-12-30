//! Offscreen replay of the native heightmap-to-terrain workflow.

use crate::controls_ctx::{find_named_rect, hover_name};
use crate::headless_lighting_2d::Editor;
use crate::sprite_importer::terrain;
use me_asset::{AssetMeta, ImporterKind};
use me_base::{AssetGuid, Quat, Vec3};
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_physics::{BodyKind, Collider3D, ColliderGeometry3D, PhysicsWorld3D, RigidBody3D, sync_bodies_and_colliders_3d};
use me_project::{PROJECT_FILE, ProjectManifest};
use me_render::{Camera3D, DirectionalLight, MeshRenderer};
use me_scene::{SceneName, skinning_3d::{StaticMesh3D, UNRESOLVED_MESH}};
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, path::{Path, PathBuf}, thread, time::{Duration, Instant}};
use winit::{event::MouseScrollDelta, keyboard::{KeyCode, ModifiersState}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FLAG: &str = "--verify-terrain";
const SCENE: &str = "assets/Terrain.mscene.ron";
const SOURCE: &str = "assets/Hills.png";
const MODEL: &str = "assets/Hills_Terrain.glb";
const CELLS: usize = 32;
const SIZE: [u32; 2] = [1440, 1000];

pub(super) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"))
            .map(PathBuf::from).ok_or("Expected --verify-terrain <new output directory>")?;
        thread::Builder::new().name("terrain-replay".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Terrain replay thread panicked")??;
        Ok(())
    })())
}

fn verify(requested: &Path) -> Result {
    let requested = std::path::absolute(requested)?;
    let parent = requested.parent().ok_or("Expected a new terrain replay directory")?.canonicalize()?;
    let output = parent.join(requested.file_name().ok_or("Expected a new terrain replay directory")?);
    let _parent = me_project::pin_plain_directory(&parent)?;
    fs::create_dir(&output)?;
    let _output = me_project::pin_plain_directory(&output)?;
    let fixture = output.join("fixture");
    let mut report = json!({"test": FLAG, "passed": false, "fixture": fixture, "manifest": fixture.join(PROJECT_FILE),
        "scene": SCENE, "source": SOURCE, "model": MODEL, "captures": []});
    let result = replay(&output, &fixture, &mut report);
    report["passed"] = json!(result.is_ok());
    if let Err(error) = &result { report["error"] = json!(error.to_string()); }
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    result?;
    println!("Terrain Editor replay passed ({})", output.display());
    Ok(())
}

fn replay(output: &Path, root: &Path, report: &mut Value) -> Result {
    let assets = root.join("assets");
    let source = root.join(SOURCE);
    let scene = root.join(SCENE);
    let model = root.join(MODEL);
    let sidecar = AssetMeta::sidecar_path(&model);
    fs::create_dir(root)?;
    let _root = me_project::pin_plain_directory(root)?;
    fs::create_dir(&assets)?;
    me_project::atomic_ron(&root.join(PROJECT_FILE), &ProjectManifest { schema_version: 1, name: "Terrain Replay".into(),
        engine_version: env!("CARGO_PKG_VERSION").into(), engine_build: None, template: None, startup_scene: SCENE.into(), script_entry: String::new(), scenes: None }, false)?;
    let heightmap = image::ImageBuffer::from_fn(65, 65, |x, z| {
        let [u, v] = [x as f32 / 64.0, z as f32 / 64.0];
        let hill = |a: f32, b: f32, steepness: f32| (-steepness * ((u - a).powi(2) + (v - b).powi(2))).exp();
        image::Luma([((0.08 + 0.63 * hill(0.29, 0.42, 14.0) + 0.48 * hill(0.74, 0.66, 25.0)) * 65535.0) as u16])
    });
    heightmap.save(&source)?;
    AssetMeta::for_path(SOURCE, ImporterKind::TextureColor).write(&source)?;
    let original_source = fs::read(&source)?;
    let source_meta = AssetMeta::sidecar_path(&source);
    let original_source_meta = fs::read(&source_meta)?;

    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
    let adapter = gpu.adapter.get_info();
    report["adapter"] = json!({"name": adapter.name, "backend": format!("{:?}", adapter.backend)});
    let mut editor = Editor::new(root, gpu);
    fixture_scene(&scene)?;
    AssetMeta::for_path(SCENE, ImporterKind::Scene).write(&scene)?;
    let scene_meta = AssetMeta::sidecar_path(&scene);
    let original_scene_meta = fs::read(&scene_meta)?;
    let original_scene = fs::read(&scene)?;
    editor.state.open_scene_document(&scene, &mut editor.app)?;
    editor.state.scene_is_2d = false;
    editor.state.cam_target = Vec3::ZERO;
    editor.state.cam_yaw = 0.55;
    editor.state.cam_pitch = -0.65;
    editor.state.cam_distance = 52.0;
    layout(&mut editor);
    editor.state.refresh_assets();
    let index = editor.state.asset_index.iter().position(|entry| entry.path == source).ok_or("Heightmap missing from Project")?;
    editor.click(&format!("ProjItem_{index}"))?;
    require(editor.state.selected_asset.as_deref() == Some(source.as_path()), "Project click did not select Hills.png")?;
    click_inspector(&mut editor, "TerrainToggle")?;
    click_inspector(&mut editor, "TerrainGrid")?;
    editor.click("SpriteImportPick_TerrainGrid_2")?;
    reveal(&mut editor, "TerrainPrepare")?;
    capture(&mut editor, output, report, "01-parameters.png")?;

    let history = editor.history();
    click_inspector(&mut editor, "TerrainPrepare")?;
    require(terrain::running(&editor.state), "Prepare did not start a background terrain bake")?;
    let deadline = Instant::now() + Duration::from_secs(20);
    while terrain::running(&editor.state) {
        require(Instant::now() < deadline, "Terrain prepare timed out")?;
        terrain::poll(&mut editor.state);
        thread::sleep(Duration::from_millis(10));
    }
    require(!model.exists() && !sidecar.exists() && editor.history() == history && fs::read(&scene)? == original_scene,
        "Prepare wrote the asset, changed scene history or saved the scene")?;
    reveal(&mut editor, "TerrainPlace")?;
    capture(&mut editor, output, report, "02-prepared.png")?;
    click_inspector(&mut editor, "TerrainPlace")?;

    let placed = editor.state.selected.ok_or("Place did not select a scene entity")?;
    let name = editor.app.world.get::<SceneName>(placed).ok_or("Placed terrain has no name")?.0.clone();
    let glb = fs::read(&model)?;
    let meta = fs::read(&sidecar)?;
    let asset = AssetMeta::parse_bytes(&meta)?;
    require(asset.importer == ImporterKind::GltfMesh && !asset.guid.is_zero(), "Placed GLB needs a GltfMesh sidecar and GUID")?;
    let document = gltf::binary::Glb::from_slice(&glb)?;
    let header: Value = serde_json::from_slice(&document.json)?;
    let extras = &header["asset"]["extras"];
    let trees = extras["planted"].as_u64().ok_or("GLB does not report its planted pine count")?;
    require(extras["terrain"]["cells"].as_u64() == Some(CELLS as u64) && trees > 0, "GLB did not use the selected 32-cell grid and default pine preset")?;
    let geometry = binding(&editor, placed, asset.guid)?;
    require(editor.history() == (history.0 + 1, 0) && editor.state.scene_dirty && fs::read(&scene)? == original_scene,
        "Place did not add exactly one unsaved scene transaction")?;

    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    require(editor.entity(&name).is_err() && editor.history() == (history.0, 1), "Undo did not remove the complete terrain entity")?;
    require(fs::read(&model)? == glb && fs::read(&sidecar)? == meta, "Undo changed the GLB or its sidecar")?;
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    let redone = editor.entity(&name)?;
    require(binding(&editor, redone, asset.guid)? == geometry && editor.history() == (history.0 + 1, 0), "Redo did not restore the complete terrain entity")?;
    require(fs::read(&model)? == glb && fs::read(&sidecar)? == meta, "Redo changed the GLB or its sidecar")?;
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    require(!editor.state.scene_dirty && fs::read(&scene)? != original_scene && fs::read(&scene_meta)? == original_scene_meta,
        "Save did not persist the placed terrain with the original scene GUID")?;
    editor.state.open_scene_document(&scene, &mut editor.app)?;
    let reopened = editor.select(&name)?;
    require(binding(&editor, reopened, asset.guid)? == geometry, "Reopen changed the ground collider or model binding")?;
    let ray_height = ray_height(&mut editor, reopened, &geometry)?;
    let outlines = crate::inspector_components::physics_3d::scene_outlines(&editor.app, &editor.state);
    let mut coverage = [false; 4];
    for line in outlines.iter().filter(|line| line.selected).take(512) {
        coverage[usize::from(line.center.x > 0.0) + 2 * usize::from(line.center.z > 0.0)] = true;
    }
    require(coverage == [true; 4], "Selected terrain wireframe does not span all four quadrants")?;
    require(fs::read(&source)? == original_source && fs::read(&source_meta)? == original_source_meta
        && fs::read(&model)? == glb && fs::read(&sidecar)? == meta, "Replay changed an input asset or generated file after placement")?;

    let game = editor.compositor.capture_game(&mut editor.app, &mut editor.state, UiRect { x: 0.0, y: 0.0, width: 960.0, height: 540.0 })?;
    let mesh = editor.app.world.get::<MeshRenderer>(reopened).filter(|mesh| mesh.enabled && mesh.mesh_id != UNRESOLVED_MESH)
        .ok_or("The reopened render binding did not resolve during the Game capture")?.mesh_id;
    let (tree, frame) = capture(&mut editor, output, report, "03-reopened.png")?;
    let meta = crate::mesh_inspector::resolve_mesh_meta(&editor.state, mesh).ok_or("Missing terrain mesh metadata")?;
    require(meta.vertex_count > 0 && !meta.is_builtin && find_named_rect(&tree, "MeshFilterCard").is_some()
        && find_named_rect(&tree, "MeshFilterCard::missing").is_none(), "Inspector did not show the imported mesh statistics")?;
    let sections = header["meshes"][0]["primitives"].as_array().ok_or("Missing terrain primitives")?.len();
    require(sections == 3 && meta.submesh_count as usize == sections
        && tree.iter().any(|(_, node)| node.name == "MeshFilterCard::l0" && matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text.contains("3 mesh sections"))),
        "Inspector did not show the ground, bark and needle sections")?;
    let counts = format!("{}v · {}t", meta.vertex_count, meta.triangle_count);
    require(tree.iter().any(|(_, node)| node.name == "PreviewFooter::lbl" && node.accessible_label.as_ref().is_some_and(|text| text.contains(&counts))),
        "Preview footer does not describe the imported terrain")?;
    let pixels = preview_pixels(&tree, &frame)?;
    game.save(output.join("04-game.png"))?;
    report["captures"].as_array_mut().unwrap().push(json!("04-game.png"));
    report["stats"] = json!({"cells": CELLS, "vertices": (CELLS + 1).pow(2), "triangles": 2 * CELLS.pow(2),
        "trees": trees, "mesh_slot": mesh, "mesh_sections": meta.submesh_count, "model_guid": asset.guid.to_string(), "ray_height_m": ray_height, "preview_pixels": pixels, "outline_segments": outlines.len()});
    report["checks"] = json!({"native_inspector": true, "prepare_no_asset_write": true, "single_scene_transaction": true,
        "undo_redo": true, "saved_reopened": true, "collider_raycast": true, "render_binding": true, "mesh_inspector": true, "wire_coverage": true});
    Ok(())
}

fn fixture_scene(scene: &Path) -> Result {
    let mut app = crate::build_editor_shell_app(true);
    let camera_rotation = Quat::from_rotation_y(0.52) * Quat::from_rotation_x(-0.65);
    let camera_position = Vec3::new(0.0, 1.7, 0.0) + camera_rotation * Vec3::new(0.0, 0.0, 49.0);
    app.world.spawn((SceneName("Main Camera".into()), Camera3D { fov_y_degrees: 47.0, ..Default::default() },
        LocalTransform::from_trs(camera_position, camera_rotation, Vec3::ONE), WorldTransform::IDENTITY));
    let sun_rotation = Quat::from_rotation_y(-0.48) * Quat::from_rotation_x(-0.95);
    app.world.spawn((SceneName("Sun".into()), DirectionalLight::default(),
        LocalTransform::from_trs(Vec3::new(0.0, 15.0, 0.0), sun_rotation, Vec3::ONE), WorldTransform::IDENTITY));
    app.tick_edit_only();
    let document = me_scene::format::capture_scene_document(&mut app.world, "Terrain");
    me_scene::save_scene_ron(scene, &document)?;
    Ok(())
}

fn layout(editor: &mut Editor) {
    editor.layout(SIZE, 370.0);
    let tabs = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
    if let DockNode::Split { second, .. } = &mut editor.state.dock.main
        && let DockNode::Split { first, .. } = second.as_mut()
    {
        *first = Box::new(DockNode::Split { axis: SplitAxis::Vertical, ratio: 0.75,
            first: tabs("scene_view", "Scene"), second: tabs("project", "Project") });
    }
}

fn reveal(editor: &mut Editor, id: &str) -> Result<UiTree> {
    let tree = editor.tree();
    let rect = |tree: &UiTree, name: &str| find_named_rect(tree, name).ok_or_else(|| format!("Missing terrain replay control {name}"));
    let body = rect(&tree, "SpriteImporter")?;
    let target = rect(&tree, id)?;
    let shift = (target.y - body.y - 2.0).min(0.0) + (target.y + target.height + 2.0 - body.y - body.height).max(0.0);
    if shift.abs() <= 0.5 { return Ok(tree); }
    let [x, y] = [body.x + 3.0, body.y + body.height * 0.5];
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -shift / crate::sprite_authoring_ui::ROW), Some(&tree), &mut editor.state, &mut editor.app);
    Ok(editor.tree())
}

fn click_inspector(editor: &mut Editor, id: &str) -> Result {
    let tree = reveal(editor, id)?;
    let [x, y] = center(find_named_rect(&tree, id).ok_or_else(|| format!("Missing terrain replay control {id}"))?);
    let hit = hover_name(&tree, x, y);
    require(hit == id, format!("Expected terrain input target {id}, got {hit:?}"))?;
    editor.click_at([x, y]);
    Ok(())
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn capture(editor: &mut Editor, output: &Path, report: &mut Value, file: &str) -> Result<(UiTree, image::RgbaImage)> {
    crate::mesh_inspector::sync_mesh_inspector(&mut editor.state, &mut editor.compositor.scene_renderer);
    let tree = editor.tree();
    let frame = editor.render(&tree, SIZE)?;
    frame.save(output.join(file))?;
    report["captures"].as_array_mut().unwrap().push(json!(file));
    Ok((tree, frame))
}

fn preview_pixels(tree: &UiTree, frame: &image::RgbaImage) -> Result<usize> {
    let rect = find_named_rect(tree, "MaterialPreviewViewport").ok_or("Missing Inspector mesh preview")?;
    let [x, y, w, h] = [rect.x, rect.y, rect.width, rect.height].map(|v| v.round() as u32);
    require(w > 4 && h > 4 && x + w <= frame.width() && y + h <= frame.height(), "Invalid mesh preview bounds")?;
    let clear = frame.get_pixel(x + 2, y + 2);
    let pixels = (y + 2..y + h - 2).map(|row| (x + 2..x + w - 2).filter(|&col| frame.get_pixel(col, row) != clear).count()).sum();
    require(pixels > 500, "Empty terrain mesh preview")?;
    Ok(pixels)
}

fn binding(editor: &Editor, entity: Entity, guid: AssetGuid) -> Result<ColliderGeometry3D> {
    let world = &editor.app.world;
    let mesh = world.get::<StaticMesh3D>(entity).ok_or("Terrain has no static model binding")?;
    require(mesh.model_path == MODEL && mesh.model_guid == Some(guid), "Terrain static binding does not identify the generated GLB")?;
    require(world.get::<MeshRenderer>(entity).is_some_and(|mesh| mesh.enabled), "Terrain has no enabled MeshRenderer")?;
    require(world.get::<RigidBody3D>(entity).is_some_and(|body| body.enabled && body.kind == BodyKind::Fixed), "Terrain needs a fixed rigid body")?;
    require(world.get::<Collider3D>(entity).is_some_and(|collider| collider.enabled && !collider.is_sensor), "Terrain needs an enabled solid collider")?;
    require(world.get::<LocalTransform>(entity) == Some(&LocalTransform::IDENTITY), "Terrain was not placed at the origin")?;
    let geometry = world.get::<ColliderGeometry3D>(entity).ok_or("Terrain collider has no explicit geometry")?;
    let ColliderGeometry3D::TriMesh { vertices, indices } = geometry else { return Err("Terrain collider must be TriMesh".into()); };
    require(vertices.len() == (CELLS + 1).pow(2) && indices.len() == 2 * CELLS.pow(2) && geometry.is_valid_authoring(),
        "Ground-only collider has invalid geometry or an unexpected grid size")?;
    Ok(geometry.clone())
}

fn ray_height(editor: &mut Editor, entity: Entity, geometry: &ColliderGeometry3D) -> Result<f32> {
    let ColliderGeometry3D::TriMesh { vertices, indices } = geometry else { return Err("Expected terrain TriMesh".into()); };
    sync_bodies_and_colliders_3d(&mut editor.app.world);
    let physics = editor.app.world.get_resource::<PhysicsWorld3D>().ok_or("PhysicsWorld3D is unavailable")?;
    let sample = |face: usize| -> Result<f32> {
        let [a, b, c] = indices[face].map(|index| Vec3::from_array(vertices[index as usize]));
        let point = (a + b + c) / 3.0;
        let hit = physics.raycast(point + Vec3::Y * 20.0, -Vec3::Y, 40.0).ok_or("Downward ray missed the reopened terrain")?;
        require(hit.entity == Some(entity) && hit.point.distance(point) < 0.001, "Downward ray did not match the reopened terrain surface")?;
        Ok(hit.point.y)
    };
    for corner in [0, 2 * CELLS - 1, indices.len() - 2 * CELLS, indices.len() - 1] { sample(corner)?; }
    sample(CELLS * CELLS + CELLS)
}

fn require(condition: bool, message: impl Into<String>) -> Result {
    if condition { Ok(()) } else { Err(message.into().into()) }
}
