//! Offscreen Editor replay for the B19 reflection probe fixture.

use crate::controls_ctx::{hover_name, region_at};
use crate::headless_lighting_2d::Editor;
use crate::keyboard::EditorKeyInput;
use crate::lighting_panel::probe::Phase;
use crate::{preview_lighting, workspace};
use me_asset::AssetMeta;
use me_ecs::LocalTransform;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::reflection_probe::{BakedReflectionProbes, reflection_probe_paths, validate_reflection_probe};
use me_render::{DebugViewMode, ExtractedScene, decode_radiance_hdr_rgba32f};
use me_scene::{SceneOp, TransactionBatch, TransactionLog};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, io, path::{Path, PathBuf}, thread, time::{Duration, Instant}};
use winit::{event::MouseScrollDelta, keyboard::{KeyCode, ModifiersState}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
type HistoryEntries = Vec<(u64, String)>;
const FLAG: &str = "--verify-reflection-probe";
const WIDE: [u32; 2] = [1600, 900];
const NARROW: [u32; 2] = [880, 360];
const PREVIEW: &str = "Library/EditorLayouts/render-preview.ron";
const POSITIONS: [[f32; 3]; 2] = [[-2.4, 1.5, -4.5], [2.4, 1.5, -4.5]];
const RADIUS: f32 = 5.5;
const RESOLUTION: u32 = 64;
const SLOT_THREE: ([f32; 3], f32, u32) = ([0.5, 2.0, -2.0], 4.25, 32);

pub(super) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    args.iter().find(|arg| *arg == FLAG)?;
    Some((|| {
        let path = |flag| args.iter().position(|arg| arg == flag).and_then(|i| args.get(i + 1))
            .filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
            .map(PathBuf::from).ok_or_else(|| format!("Expected {flag} <path>"));
        let (output, project, scene) = (path(FLAG)?, path("--project")?, path("--scene")?);
        thread::Builder::new().name("reflection-probe-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output, &project, &scene).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Reflection probe replay thread panicked")??;
        Ok(())
    })())
}

fn require(condition: bool, message: impl Into<String>) -> Result {
    if condition { Ok(()) } else { Err(message.into().into()) }
}

fn copy_fixture(source: &Path, target: &Path) -> io::Result<()> {
    if fs::symlink_metadata(source)?.is_dir() {
        let _directory = me_project::pin_plain_directory(source)?;
        fs::create_dir(target)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_fixture(&entry.path(), &target.join(entry.file_name()))?;
        }
    } else {
        io::copy(&mut me_project::open_plain_file(source, false, false)?, &mut fs::File::create_new(target)?)?;
    }
    Ok(())
}

fn verify(output: &Path, project: &Path, scene: &Path) -> Result {
    let source = me_project::Project::open(project)?;
    let scene = source.scene(Some(scene), me_project::Role::Editor, true)?;
    let ron_scene = scene.relative.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(".mscene.ron"));
    require(ron_scene && scene.relative.starts_with("assets"), "Expected a project-relative .mscene.ron fixture under assets")?;
    let source_pair = reflection_probe_paths(&scene.absolute);
    for path in source_pair.iter().flat_map(|path| [path.clone(), AssetMeta::sidecar_path(path)]) {
        require(!path.try_exists()?, format!("Expected an unbaked fixture: {} already exists", path.display()))?;
    }
    let output = std::path::absolute(output)?;
    let parent = output.parent().ok_or("Expected a new output directory")?.canonicalize()?;
    let output = parent.join(output.file_name().ok_or("Expected a new output directory")?);
    require(!output.starts_with(&source.root), "Place the replay output outside the source fixture")?;
    fs::create_dir(&output)?;
    let mut report = json!({"fixture": source.root, "scene": scene.relative, "passed": false});
    let result = (|| -> Result {
        let stage = me_project::StagingDir::new(&output)?;
        let project = stage.path().join("project");
        fs::create_dir(&project)?;
        for path in [me_project::PROJECT_FILE, "assets", "ProjectSettings"] {
            if path != "ProjectSettings" || source.root.join(path).try_exists()? {
                copy_fixture(&source.root.join(path), &project.join(path))?;
            }
        }
        replay(&output, &project, &scene.relative, &mut report)
    })();
    report["passed"] = json!(result.is_ok());
    if let Err(error) = &result { report["error"] = json!(error.to_string()); }
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    result?;
    println!("Reflection probe Editor replay passed ({})", output.display());
    Ok(())
}

fn replay(output: &Path, project: &Path, relative: &Path, report: &mut Value) -> Result {
    let scene = project.join(relative);
    let mut editor = Editor::new(project, GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?);
    preview_lighting::bind_project_shadows(&mut editor.state, &mut editor.app);
    editor.state.load_launch_scene(&scene, false, &mut editor.app, Some(&mut editor.compositor.scene_renderer))?;
    preview_lighting::restore(&mut editor.state, &mut editor.app);
    seed_history(&mut editor)?;
    let scene_environment = preview_lighting::viewport_environment(&editor.state);
    require(preview_lighting::command(&mut editor.state, &mut editor.app, "PreviewToneMappingToggle"), "Could not set up preview override")?;
    let preview = preview_lighting::viewport_environment(&editor.state);
    require(preview.tone_mapping != scene_environment.tone_mapping, "Preview override did not take effect")?;

    editor.state.open_dock_panel("lighting", "Lighting", &["inspector"]);
    editor.click("LightTab_Env")?;
    editor.click("ViewMode_ShadedWire")?;
    let shading = editor.app.world.resource::<ExtractedScene>().debug_mode;
    require(shading == DebugViewMode::ShadedWireframe, "Lighting shading control did not take effect")?;
    click(&mut editor, "LightSec_Probe", false)?;
    require(workspace::find_rect(&editor.tree(), "LightProbeBody").is_none(), "Probe section did not collapse")?;
    click(&mut editor, "LightSec_Probe", false)?;
    require(editor.state.tools.reflection_probe.phase() == Phase::Idle, "Expected idle probe controls before baking")?;

    let original_history = history(&editor);
    let snapshot = editor.snapshot();
    let paths = [scene.clone(), AssetMeta::sidecar_path(&scene), project.join(me_project::PROJECT_FILE),
        project.join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH), project.join(PREVIEW)];
    let before = paths.each_ref().map(|path| fs::read(path)).into_iter().collect::<io::Result<Vec<_>>>()?;
    report["gpu"] = json!(crate::gpu_label(&editor.gpu));

    // The disabled button uses the same action node and must not receive a hit.
    editor.state.scene_dirty = true;
    let (dirty_tree, dirty_button, dirty_at) = reveal(&mut editor, "LightProbeBake", true)?;
    check_status(&dirty_tree, "Save the scene to bake.")?;
    require(hover_name(&dirty_tree, dirty_at[0], dirty_at[1]) != dirty_button, "The dirty scene Bake action is still clickable")?;
    editor.click_at(dirty_at);
    require(editor.state.tools.reflection_probe.phase() == Phase::Idle, "A dirty scene started a bake")?;
    editor.state.scene_dirty = false;
    report["dirty_scene_guard"] = json!(true);

    save_panel(&mut editor, output, "editor-before", WIDE, "No saved probe.")?;
    let mut frames = vec![game(&mut editor, output, "game-before")?];
    let mut revision = renderer_revision(&editor)?;
    let pair = reflection_probe_paths(&scene);
    let sidecars = pair.each_ref().map(|path| AssetMeta::sidecar_path(path));
    report["initial_renderer_revision"] = json!(revision);
    report["bakes"] = json!([]);
    let mut first: Option<([String; 2], [Vec<u8>; 2])> = None;
    for (index, position) in POSITIONS.into_iter().enumerate() {
        let size = if index == 0 { WIDE } else {
            editor.layout(NARROW, 220.0);
            editor.state.open_dock_panel("lighting", "Lighting", &["inspector"]);
            NARROW
        };
        let scroll_start = editor.state.tools.light_scroll.get();
        for (field, value) in ["LightProbeX", "LightProbeY", "LightProbeZ", "LightProbeRadius"].into_iter().zip([position[0], position[1], position[2], RADIUS]) {
            edit_probe_number(&mut editor, field, value)?;
        }
        click(&mut editor, "LightProbeRes32", true)?;
        require(editor.state.tools.reflection_probe.draft().1 == 32, "Probe resolution did not switch to 32")?;
        click(&mut editor, "LightProbeRes64", true)?;
        let (draft, resolution) = editor.state.tools.reflection_probe.draft();
        require(draft.position == position && draft.radius == RADIUS && resolution == RESOLUTION, format!("Bake {} controls did not commit: {draft:?} at {resolution}", index + 1))?;
        if index == 1 {
            save_panel(&mut editor, output, "editor-rebake-scrolled", size, "Saved probe available.")?;
            let scroll = editor.state.tools.light_scroll.get();
            require(scroll > scroll_start, "The narrow panel did not scroll to the Bake action")?;
            report["narrow_scroll"] = json!({"before": scroll_start, "after": scroll});
        }
        click(&mut editor, "LightProbeBake", true)?;
        require(editor.state.tools.reflection_probe.phase() == Phase::Baking, console_feedback(&editor))?;
        let baking_tree = editor.tree();
        control(&baking_tree, "LightProbeCancel", true)?;
        check_status(&baking_tree, "Baking probe…")?;
        wait_for_bake(&mut editor)?;
        save_panel(&mut editor, output, &format!("editor-bake-{}", index + 1), size, "Probe baked.")?;
        require(editor.state.tools.reflection_probe.phase() == Phase::Succeeded, console_feedback(&editor))?;
        let next_revision = renderer_revision(&editor)?;
        require(next_revision > revision, format!("Bake {} did not refresh renderer resources for the open scene", index + 1))?;
        revision = next_revision;
        frames.push(game(&mut editor, output, &format!("game-bake-{}", index + 1))?);

        let [descriptor, radiance] = [fs::read(&pair[0])?, fs::read(&pair[1])?];
        let (saved, resolution) = validate_reflection_probe(&descriptor, &radiance)?;
        require(saved.position == position && saved.radius == RADIUS && resolution == RESOLUTION, format!("Bake {} saved incorrect values", index + 1))?;
        let digests = [descriptor, radiance].each_ref().map(|bytes| blake3::hash(bytes).to_hex().to_string());
        let meta = [fs::read(&sidecars[0])?, fs::read(&sidecars[1])?];
        if let Some((first_digests, first_meta)) = &first {
            require(digests.iter().zip(first_digests).all(|(current, first)| current != first), "The second bake did not replace both files")?;
            require(&meta == first_meta, "Rebaking changed probe asset sidecars")?;
        }
        report["bakes"].as_array_mut().unwrap().push(json!({"position": position, "radius": saved.radius, "resolution": resolution,
            "renderer_revision": revision, "descriptor_blake3": digests[0], "radiance_blake3": digests[1]}));
        first = Some((digests, meta));
        require(editor.state.active_scene_path.as_deref() == Some(scene.as_path()) && !editor.state.scene_dirty && editor.snapshot() == snapshot,
            format!("Bake {} changed the open scene", index + 1))?;
        require(history(&editor) == original_history, format!("Bake {} changed transaction history", index + 1))?;
        require(preview_lighting::viewport_environment(&editor.state) == preview && editor.app.world.resource::<ExtractedScene>().debug_mode == shading,
            format!("Bake {} changed Editor preview settings", index + 1))?;
        for (path, original) in paths.iter().zip(&before) { require(fs::read(path)? == *original, format!("Bake changed {}", path.display()))?; }
    }
    report["unchanged"] = json!({"scene": true, "undo": original_history.0.len(), "redo": original_history.1.len(), "preview": true, "shading": "Shaded Wireframe"});
    report["probe_paths"] = json!(reflection_probe_paths(relative));
    verify_pixels(&frames, report)?;

    bake_slot_three(&mut editor, output, &scene, report)?;
    require(editor.state.active_scene_path.as_deref() == Some(scene.as_path()) && !editor.state.scene_dirty && editor.snapshot() == snapshot,
        "Adding a probe slot changed the open scene")?;
    require(history(&editor) == original_history, "Adding a probe slot changed transaction history")?;
    require(preview_lighting::viewport_environment(&editor.state) == preview && editor.app.world.resource::<ExtractedScene>().debug_mode == shading,
        "Adding a probe slot changed Editor preview settings")?;
    for (path, original) in paths.iter().zip(&before) { require(fs::read(path)? == *original, format!("Adding a probe slot changed {}", path.display()))?; }
    reopen_probe_slots(&mut editor, output, &scene, report)
}

fn edit_probe_number(editor: &mut Editor, field: &str, value: f32) -> Result {
    click(editor, field, true)?;
    let value = value.to_string();
    editor.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(&value) });
    editor.key(KeyCode::Enter, ModifiersState::empty());
    Ok(())
}

fn expect_probe_draft(editor: &Editor, expected: ([f32; 3], f32, u32), context: &str) -> Result {
    let (probe, resolution) = editor.state.tools.reflection_probe.draft();
    require((probe.position, probe.radius, resolution) == expected, format!("{context}: expected {expected:?}, found ({probe:?}, {resolution})"))
}

fn bake_slot_three(editor: &mut Editor, output: &Path, scene: &Path, report: &mut Value) -> Result {
    let [descriptor, radiance] = reflection_probe_paths(scene);
    let [descriptor_meta, radiance_meta] = [AssetMeta::sidecar_path(&descriptor), AssetMeta::sidecar_path(&radiance)];
    let meta = [fs::read(&descriptor_meta)?, fs::read(&radiance_meta)?];
    let old_radiance = fs::read(&radiance)?;
    let (width, height, slot_zero_pixels) = decode_radiance_hdr_rgba32f(&old_radiance)?;
    let slot_zero = (POSITIONS[1], RADIUS, RESOLUTION);
    expect_probe_draft(editor, slot_zero, "Slot 0 before selecting slot 3")?;
    let revision = renderer_revision(editor)?;
    let scroll_before = editor.state.tools.light_scroll.get();
    click(editor, "LightProbeSlot3", true)?;
    let slot_scroll = editor.state.tools.light_scroll.get();
    let (tree, _, _) = reveal(editor, "LightProbeStatus", false)?;
    check_status(&tree, "No saved probe.")?;
    expect_probe_draft(editor, ([0.0; 3], 10.0, 64), "Empty slot 3")?;
    let (position, radius, resolution) = SLOT_THREE;
    for (field, value) in ["LightProbeX", "LightProbeY", "LightProbeZ", "LightProbeRadius"].into_iter().zip([position[0], position[1], position[2], radius]) {
        edit_probe_number(editor, field, value)?;
    }
    click(editor, "LightProbeRes32", true)?;
    expect_probe_draft(editor, SLOT_THREE, "Slot 3 controls before Bake")?;
    click(editor, "LightProbeBake", true)?;
    require(editor.state.tools.reflection_probe.phase() == Phase::Baking, console_feedback(editor))?;
    wait_for_bake(editor)?;
    save_panel(editor, output, "editor-slot-3-baked", NARROW, "Probe baked.")?;
    let next_revision = renderer_revision(editor)?;
    require(next_revision > revision, "Adding slot 3 did not refresh renderer resources")?;

    let [config, packed] = [fs::read(&descriptor)?, fs::read(&radiance)?];
    let probes = BakedReflectionProbes::decode(&config, &packed)?;
    let saved: Vec<_> = probes.iter().map(|(slot, probe, size)| (slot, (probe.position, probe.radius, size))).collect();
    require(saved.as_slice() == [(0, slot_zero), (3, SLOT_THREE)], format!("Unexpected published slots: {saved:?}"))?;
    let (packed_width, packed_height, packed_pixels) = decode_radiance_hdr_rgba32f(&packed)?;
    require((width, height) == (RESOLUTION * 4, RESOLUTION * 2) && (packed_width, packed_height) == (width, height + resolution * 2), "Unexpected probe atlas dimensions")?;
    require(packed_pixels.get(..slot_zero_pixels.len()) == Some(slot_zero_pixels.as_slice()), "Baking slot 3 changed the radiance of slot 0")?;
    require([fs::read(descriptor_meta)?, fs::read(radiance_meta)?] == meta, "Baking slot 3 changed the probe asset sidecars")?;

    click(editor, "LightProbeSlot0", true)?;
    expect_probe_draft(editor, slot_zero, "Slot 0 after switching back")?;
    let (tree, _, _) = reveal(editor, "LightProbeStatus", false)?;
    check_status(&tree, "Saved probe available.")?;
    report["multislot"] = json!({"viewport": NARROW, "slot_scroll": [scroll_before, slot_scroll], "slots": saved, "slot_0_texels_unchanged": width * height,
        "slot_0_sidecars_unchanged": true, "renderer_revisions": [revision, next_revision], "descriptor_blake3": blake3::hash(&config).to_hex().to_string(),
        "radiance_blake3": blake3::hash(&packed).to_hex().to_string(), "switched_back": true});
    Ok(())
}

fn reopen_probe_slots(editor: &mut Editor, output: &Path, scene: &Path, report: &mut Value) -> Result {
    let pair = reflection_probe_paths(scene);
    let [descriptor, radiance] = [fs::read(&pair[0])?, fs::read(&pair[1])?];
    click(editor, "LightProbeSlot3", true)?;
    edit_probe_number(editor, "LightProbeRadius", SLOT_THREE.1 + 1.0)?;
    expect_probe_draft(editor, (SLOT_THREE.0, SLOT_THREE.1 + 1.0, SLOT_THREE.2), "Unsaved slot 3 draft before reopening")?;

    editor.state.load_launch_scene(scene, false, &mut editor.app, Some(&mut editor.compositor.scene_renderer))?;
    editor.state.open_dock_panel("lighting", "Lighting", &["inspector"]);
    expect_probe_draft(editor, (POSITIONS[1], RADIUS, RESOLUTION), "Reopened default slot 0")?;
    click(editor, "LightProbeSlot3", true)?;
    expect_probe_draft(editor, SLOT_THREE, "Reopened saved slot 3")?;
    let (tree, _, _) = reveal(editor, "LightProbeStatus", false)?;
    check_status(&tree, "Saved probe available.")?;
    let (tree, _, _) = reveal(editor, "LightProbeSlot3", true)?;
    editor.render(&tree, NARROW)?.save(output.join("editor-slot-3-reopened.png"))?;
    click(editor, "LightProbeSlot0", true)?;
    expect_probe_draft(editor, (POSITIONS[1], RADIUS, RESOLUTION), "Reopened saved slot 0")?;
    require(fs::read(&pair[0])? == descriptor && fs::read(&pair[1])? == radiance && !editor.state.scene_dirty, "Reopening or switching slots changed the saved probe pair or scene")?;
    report["multislot"]["reopened"] = json!(true);
    Ok(())
}

fn seed_history(editor: &mut Editor) -> Result {
    let entity = editor.entity("Smooth Metal")?;
    let world = &mut editor.app.world;
    let transform = world.get::<LocalTransform>(entity).ok_or("Smooth Metal has no transform")?;
    let (original, rotation, scale) = (transform.translation, transform.rotation, transform.scale);
    let mut moved = original;
    moved[1] += 1.0;
    let mut log = world.remove_resource::<TransactionLog>().ok_or("Transaction log unavailable")?;
    for (label, translation) in [("Replay move", moved), ("Replay restore", original), ("Replay redo entry", moved)] {
        log.apply(world, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetTransform { entity_bits: entity.to_bits(), translation, rotation, scale }] })?;
    }
    log.undo(world)?;
    let seeded = log.undo_len() == 2 && log.redo_len() == 1;
    world.insert_resource(log);
    editor.app.tick_edit_only();
    require(seeded && !editor.state.scene_dirty, "Could not seed the clean scene transaction history")
}

fn history(editor: &Editor) -> (HistoryEntries, HistoryEntries) {
    let log = editor.app.world.resource::<TransactionLog>();
    (log.undo_labels(), log.redo_labels())
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    workspace::find_rect(tree, id).ok_or_else(|| format!("Missing Editor UI node {id}").into())
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn control<'a>(tree: &'a UiTree, name: &str, epoch: bool) -> Result<(&'a str, UiRect)> {
    tree.iter().find(|(_, node)| if epoch {
        node.name.split_once("::").is_some_and(|(prefix, suffix)| prefix == name && suffix.parse::<u64>().is_ok())
    } else { node.name == name }).map(|(_, node)| (node.name.as_str(), node.computed_rect))
        .ok_or_else(|| format!("Missing Reflection Probe control {name}").into())
}

fn reveal(editor: &mut Editor, name: &str, epoch: bool) -> Result<(UiTree, String, [f32; 2])> {
    let mut tree = editor.tree();
    let view = rect(&tree, "LightingScroll")?;
    let (_, target) = control(&tree, name, epoch)?;
    let low = target.y - view.y - 2.0;
    let high = target.y + target.height + 2.0 - view.y - view.height;
    let displacement = low.min(0.0) + high.max(0.0);
    if displacement.abs() > 0.5 {
        let [x, y] = center(view);
        require(region_at(&tree, x, y, &["LightingScroll"]).is_some(), "The Lighting scroll area did not receive the pointer")?;
        editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
        editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -displacement / 66.0), Some(&tree), &mut editor.state, &mut editor.app);
        tree = editor.tree();
    }
    let (id, target) = control(&tree, name, epoch)?;
    let (id, at) = (id.to_owned(), center(target));
    require(target.width > 0.0 && target.height > 0.0 && region_at(&tree, at[0], at[1], &["LightingScroll"]).is_some(), format!("{id} is outside the visible Lighting scroll area"))?;
    Ok((tree, id, at))
}

fn click(editor: &mut Editor, id: &str, epoch: bool) -> Result {
    let (tree, id, [x, y]) = reveal(editor, id, epoch)?;
    let hit = hover_name(&tree, x, y);
    require(hit == id, format!("Expected click target {id}, got {hit:?}"))?;
    editor.click_at([x, y]);
    Ok(())
}

fn save_panel(editor: &mut Editor, output: &Path, file: &str, size: [u32; 2], expected_status: &str) -> Result {
    reveal(editor, "LightProbeBake", true)?;
    let (tree, _, _) = reveal(editor, "LightProbeStatus", false)?;
    check_status(&tree, expected_status)?;
    editor.render(&tree, size)?.save(output.join(format!("{file}.png")))?;
    Ok(())
}

fn check_status(tree: &UiTree, expected: &str) -> Result {
    let status = tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == "LightProbeStatus" => Some(text.as_str()),
        _ => None,
    });
    require(status == Some(expected), format!("Expected status {expected:?}, got {status:?}"))
}

fn wait_for_bake(editor: &mut Editor) -> Result {
    let start = Instant::now();
    while matches!(editor.state.tools.reflection_probe.phase(), Phase::Baking | Phase::Cancelling) {
        require(start.elapsed() < Duration::from_secs(240), "Timed out waiting for reflection probe bake")?;
        if !editor.state.poll_reflection_probe_bake() { thread::sleep(Duration::from_millis(25)); }
    }
    require(editor.state.tools.reflection_probe.phase() == Phase::Succeeded, console_feedback(editor))
}

fn console_feedback(editor: &Editor) -> String {
    let phase = editor.state.tools.reflection_probe.phase();
    let detail = editor.state.console_logs.iter().rev().find(|entry| entry.message.contains("reflection probe"));
    format!("Probe phase {phase:?}: {}", detail.map_or("no Console feedback", |entry| &entry.message))
}

fn renderer_revision(editor: &Editor) -> Result<u64> {
    editor.compositor.scene_renderer.static_preview_resources(0, [0.0; 4]).map(|revisions| revisions[1]).ok_or_else(|| "Renderer preview resources unavailable".into())
}

fn game(editor: &mut Editor, output: &Path, file: &str) -> Result<image::RgbaImage> {
    let frame = editor.compositor.capture_game(&mut editor.app, &mut editor.state, UiRect { x: 0.0, y: 0.0, width: 640.0, height: 400.0 })?;
    frame.save(output.join(format!("{file}.png")))?;
    Ok(frame)
}

fn verify_pixels(frames: &[image::RgbaImage], report: &mut Value) -> Result {
    let measure = |before: usize, after: usize, [x0, y0, x1, y1]: [f32; 4], threshold: u8| {
        let (w, h) = (frames[before].width() as f32, frames[before].height() as f32);
        let mut count = 0;
        for y in (y0 * h) as u32..(y1 * h) as u32 {
            for x in (x0 * w) as u32..(x1 * w) as u32 {
                let (a, b) = (frames[before].get_pixel(x, y), frames[after].get_pixel(x, y));
                if (0..3).any(|channel| a[channel].abs_diff(b[channel]) >= threshold) { count += 1; }
            }
        }
        count
    };
    let mut changes = Vec::new();
    for (before, after) in [(0, 1), (0, 2), (1, 2)] {
        require(frames[before].dimensions() == frames[after].dimensions(), "Game capture dimensions changed")?;
        let smooth = measure(before, after, [0.25, 0.40, 0.36, 0.60], 4);
        let rough = measure(before, after, [0.64, 0.40, 0.75, 0.60], 4);
        let sky = measure(before, after, [0.32, 0.05, 0.68, 0.19], 2);
        changes.push(json!({"frames": [before, after], "smooth_delta_ge_4": smooth, "rough_delta_ge_4": rough, "sky_delta_ge_2": sky}));
    }
    report["game_pixels"] = json!(changes);
    require(changes.iter().all(|entry| entry["sky_delta_ge_2"] == 0), "Game sky changed during probe baking")?;
    for region in ["smooth_delta_ge_4", "rough_delta_ge_4"] {
        require(changes[..2].iter().any(|entry| entry[region].as_u64().unwrap() >= 16), format!("Reflection probe did not visibly affect the metal region {region}"))?;
    }
    require(changes[2]["smooth_delta_ge_4"].as_u64().unwrap() + changes[2]["rough_delta_ge_4"].as_u64().unwrap() >= 16,
        "Rebaking at the same path did not change the Game reflections")
}
