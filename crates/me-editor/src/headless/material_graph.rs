//! Offscreen Material Graph replay through the native Editor input and compositor.

mod modes;
mod v2;

use crate::controls_ctx::{find_named_rect, hover_name};
use crate::headless_lighting_2d::Editor;
use crate::keyboard::EditorKeyInput;
use me_asset::surface_shader::graph::{Graph, Kind, Link, read_graph};
use me_asset::{AssetMeta, ImporterKind};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_project::{PROJECT_FILE, ProjectManifest, StagingDir};
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, path::{Path, PathBuf}, sync::Arc, thread, time::{Duration, Instant}};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FLAG: &str = "--verify-material-graph";
const SCENE: &str = "assets/Replay.mscene.ron";
const PREVIEW: &str = "GraphPreview";
const TINT: &str = "GraphIn_2_0";
const WINDOWS: [[u32; 2]; 2] = [[1280, 800], [820, 520]];

pub(super) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        let output = args.get(index + 1).filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"))
            .map(PathBuf::from).ok_or("Expected --verify-material-graph <new output directory>")?;
        thread::Builder::new().name("material-graph-replay".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Material Graph replay thread panicked")??;
        Ok(())
    })())
}

fn require(condition: bool, message: impl Into<String>) -> Result {
    if condition { Ok(()) } else { Err(message.into().into()) }
}

fn verify(output: &Path) -> Result {
    let requested = std::path::absolute(output)?;
    let parent = requested.parent().ok_or("Expected a new replay directory")?.canonicalize()?;
    let output = parent.join(requested.file_name().ok_or("Expected a new replay directory")?);
    let _parent = me_project::pin_plain_directory(&parent)?;
    fs::create_dir(&output)?;
    let _output = me_project::pin_plain_directory(&output)?;
    let mut report = json!({"test": FLAG, "passed": false, "windows": []});
    let result = (|| -> Result {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
        let adapter = gpu.adapter.get_info();
        report["adapter"] = json!({"name": adapter.name, "backend": format!("{:?}", adapter.backend), "driver": adapter.driver, "driver_info": adapter.driver_info});
        let mut failures = Vec::new();
        for size in WINDOWS {
            let directory = output.join(format!("{}x{}", size[0], size[1]));
            let mut window = json!({"size": size, "previews": [], "mode_previews": [], "mode_comparisons": [], "passed": false});
            let result = (|| -> Result {
                fs::create_dir(&directory)?;
                let _directory = me_project::pin_plain_directory(&directory)?;
                replay(&directory, size, gpu.clone(), &mut window)?;
                let mut v2_report = json!({"passed": false, "mode_previews": [], "mode_comparisons": []});
                let result = v2::replay(&directory.join("v2"), size, gpu.clone(), &mut v2_report);
                v2_report["passed"] = json!(result.is_ok());
                if let Err(error) = &result { v2_report["error"] = json!(error.to_string()); }
                window["v2"] = v2_report;
                result
            })();
            window["passed"] = json!(result.is_ok());
            if let Err(error) = result {
                window["error"] = json!(error.to_string());
                failures.push(format!("{}x{}: {error}", size[0], size[1]));
            }
            report["windows"].as_array_mut().unwrap().push(window);
        }
        require(failures.is_empty(), failures.join("\n"))
    })();
    report["passed"] = json!(result.is_ok());
    if let Err(error) = &result { report["error"] = json!(error.to_string()); }
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    result?;
    println!("Material Graph Editor replay passed ({})", output.display());
    Ok(())
}

fn replay(output: &Path, size: [u32; 2], gpu: Arc<GpuDevice>, report: &mut Value) -> Result {
    let project = StagingDir::new(output)?;
    let root = project.path();
    let mut editor = create_editor(root, size, gpu)?;
    let path = create_graph_asset(&mut editor, &root.join("assets"))?;
    let sidecar = AssetMeta::sidecar_path(&path);
    let meta = fs::read(&sidecar)?;
    let relative = editor.state.rel_path(&path);
    let asset_meta = AssetMeta::read(&path, &relative, ImporterKind::Shader).map_err(|error| error.to_string())?;
    require(asset_meta.importer == ImporterKind::Shader && !asset_meta.guid.is_zero(), "New graph needs Shader metadata and a GUID")?;
    report["asset"] = json!({"path": relative, "guid": asset_meta.guid.to_string()});
    let original = fs::read(&path)?;
    let draft_stamp = modes::asset_stamp(&path, &sidecar)?;
    require(asset_graph(&original)? == Graph::default(), "New graph does not contain the default Color and Tint")?;

    open(&mut editor)?;
    let mut preview = Capture { output, size, report };
    let blue = preview.image(&mut editor, "01-default", Some(1), |rgb| dominant(rgb, 2))?;
    editor.click("GraphAdd_4")?;
    editor.click("GraphFit")?;
    let output_id = added_color(&mut editor)?;
    wire(&mut editor, &format!("GraphOut_{output_id}"), TINT)?;
    let red = preview.image(&mut editor, "02-connected", Some(output_id), |rgb| dominant(rgb, 0) && rgb[0].abs_diff(blue[0]) >= 20)?;

    editor.click(&format!("GraphNode_{output_id}"))?;
    let red_key = modes::drawn_key(&editor, "uv")?;
    let red_uv = modes::frame(&mut preview, &mut editor, "02-a-connected-uv", "uv", modes::Program::Same(red_key), false)?;
    modes::flat_uv(&red_uv, red)?;
    modes::click(&mut editor, "lit")?;
    let red_lit = modes::frame(&mut preview, &mut editor, "02-b-connected-lit", "lit", modes::Program::Same(red_key), false)?;
    number(&mut editor, "GraphValue_0", "0.05")?;
    let green_lit = modes::frame(&mut preview, &mut editor, "02-c-edited-lit", "lit", modes::Program::Changed(red_key), false)?;
    modes::sphere_colors(&red_lit, &green_lit, preview.report)?;
    let green = modes::Program::Same(green_lit.key);

    modes::click(&mut editor, "uv")?;
    let edited = preview.image(&mut editor, "03-edited", Some(output_id), |rgb| dominant(rgb, 1) && red[0].saturating_sub(rgb[0]) >= 20)?;
    let green_uv = modes::frame(&mut preview, &mut editor, "03-a-edited-uv", "uv", green, false)?;
    modes::flat_uv(&green_uv, edited)?;
    modes::click(&mut editor, "lit")?;
    let round_trip = modes::frame(&mut preview, &mut editor, "03-b-lit-round-trip", "lit", green, false)?;
    modes::same_frame(preview.report, "lit_round_trip", &green_lit, &round_trip)?;
    modes::click(&mut editor, "uv")?;
    editor.click("GraphUndo")?;
    preview.image(&mut editor, "04-undo", Some(output_id), |rgb| near(rgb, red))?;
    require(modes::drawn_key(&editor, "uv")? == red_key, "Undo did not restore the original UV Program after switching modes")?;
    editor.click("GraphRedo")?;
    preview.image(&mut editor, "05-redo", Some(output_id), |rgb| near(rgb, edited))?;
    require(modes::drawn_key(&editor, "uv")? == green_lit.key, "Redo did not restore the edited UV Program after switching modes")?;
    require(fs::read(&path)? == original && fs::read(&sidecar)? == meta, "Draft edits changed the WGSL or its sidecar")?;

    let valid = graph_status(&mut editor)?;
    for edge in [ElementState::Pressed, ElementState::Released] { pointer(&mut editor, TINT, MouseButton::Right, edge)?; }
    preview.image(&mut editor, "06-disconnected", None, |rgb| near(rgb, edited))?;
    let invalid_uv = modes::frame(&mut preview, &mut editor, "06-a-disconnected-uv", "uv", green, true)?;
    modes::same_frame(preview.report, "invalid_uv", &green_uv, &invalid_uv)?;
    let disconnected = graph_status(&mut editor)?;
    require(disconnected != valid && disconnected.contains("Connect") && disconnected.contains("Tint"),
        format!("Disconnecting Tint did not report the missing connection: {disconnected}"))?;
    preview.report["disconnected_status"] = json!(disconnected);
    modes::click(&mut editor, "lit")?;
    let invalid_lit = modes::frame(&mut preview, &mut editor, "06-b-disconnected-lit", "lit", green, true)?;
    modes::same_frame(preview.report, "invalid_lit", &green_lit, &invalid_lit)?;
    modes::click(&mut editor, "uv")?;
    let invalid_uv_again = modes::frame(&mut preview, &mut editor, "06-c-disconnected-uv-return", "uv", green, true)?;
    modes::same_frame(preview.report, "invalid_uv_return", &green_uv, &invalid_uv_again)?;
    editor.click("GraphUndo")?;
    preview.image(&mut editor, "07-restored", Some(output_id), |rgb| near(rgb, edited))?;
    let restored_uv = modes::frame(&mut preview, &mut editor, "07-a-restored-uv", "uv", green, false)?;
    modes::same_frame(preview.report, "restored_uv", &green_uv, &restored_uv)?;
    modes::click(&mut editor, "lit")?;
    let restored_lit = modes::frame(&mut preview, &mut editor, "07-b-restored-lit", "lit", green, false)?;
    modes::same_frame(preview.report, "restored_lit", &green_lit, &restored_lit)?;
    modes::click(&mut editor, "uv")?;
    require(fs::read(&path)? == original && fs::read(&sidecar)? == meta && modes::asset_stamp(&path, &sidecar)? == draft_stamp,
        "Preview replay changed the source bytes, timestamps, metadata or asset listing before explicit save")?;
    preview.report["draft_files"] = json!({"wgsl_and_meta_bytes_unchanged": true, "wgsl_and_meta_mtime_unchanged": true,
        "asset_listing_unchanged": true, "asset_entries": draft_stamp.1.iter().map(|entry| entry.to_string_lossy()).collect::<Vec<_>>()});
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    let saved = fs::read(&path)?;
    let graph = asset_graph(&saved)?;
    require(saved != original && graph.links == [Link { from: output_id, to: 2, input: 0 }], "Save did not persist the replacement Tint link")?;
    require(graph.nodes.iter().any(|node| node.id == output_id && node.kind == Kind::Color([0.05, 0.3, 0.15])),
        "Save did not persist the edited Color parameter")?;
    require(fs::read(&sidecar)? == meta, "Saving changed the Shader metadata")?;

    editor.click("GraphClose")?;
    open(&mut editor)?;
    preview.image(&mut editor, "08-reopened", None, |rgb| near(rgb, edited))?;
    editor.click("GraphFit")?;
    editor.click(&format!("GraphNode_{output_id}"))?;
    number(&mut editor, "GraphValue_0", "0.95")?;
    let conflicting = preview.image(&mut editor, "09-conflicting-draft", Some(output_id), |rgb| dominant(rgb, 0))?;
    let valid = graph_status(&mut editor)?;
    me_project::atomic_bytes_checked(&path, root, &original, true, || Ok(()))?;
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    require(fs::read(&path)? == original && fs::read(&sidecar)? == meta, "Conflicting save replaced the external source or its sidecar")?;
    let conflict = graph_status(&mut editor)?;
    require(conflict != valid, "Saving over an external revision did not update Graph Status")?;
    preview.report["conflict_status"] = json!(conflict);
    preview.image(&mut editor, "10-conflict-retained", Some(output_id), |rgb| near(rgb, conflicting))?;
    editor.click("GraphClose")?;
    editor.click("GraphCancel")?;
    require(find_named_rect(&editor.tree(), PREVIEW).is_some(), "Conflict handling discarded the dirty graph")?;
    preview.report["checks"] = json!({"create": true, "wire": true, "edit": true, "undo_redo": true, "invalid_last_good": true,
        "reopened": true, "external_save_refused": true, "source_unchanged_while_drafting": true, "metadata_unchanged": true, "lit_and_uv_replay": true});
    Ok(())
}

fn create_editor(root: &Path, size: [u32; 2], gpu: Arc<GpuDevice>) -> Result<Editor> {
    let assets = root.join("assets");
    fs::create_dir(&assets)?;
    let manifest = ProjectManifest { schema_version: 1, name: "Material Graph Replay".into(), engine_version: env!("CARGO_PKG_VERSION").into(),
        engine_build: None, template: None, startup_scene: SCENE.into(), script_entry: String::new(), scenes: None };
    me_project::atomic_ron(&root.join(PROJECT_FILE), &manifest, false)?;
    let mut editor = Editor::new(root, gpu);
    let scene = root.join(SCENE);
    me_scene::save_scene_ron(&scene, &editor.snapshot())?;
    editor.state.open_scene_document(&scene, &mut editor.app)?;
    editor.layout(size, 300.0);
    editor.state.refresh_assets();
    Ok(editor)
}

fn create_graph_asset(editor: &mut Editor, assets: &Path) -> Result<PathBuf> {
    require(crate::control_actions::handle_unity_command("AssetCreate_MaterialGraph", &mut editor.state, &mut editor.app,
        Some(&mut editor.compositor.scene_renderer)), "Project Create Material Graph did not route")?;
    editor.state.selected_asset.clone().filter(|path| path.parent() == Some(assets) && path.extension().is_some_and(|ext| ext == "wgsl"))
        .ok_or_else(|| "Material Graph creation did not select the new WGSL asset".into())
}

fn asset_graph(bytes: &[u8]) -> Result<Graph> {
    Ok(read_graph(std::str::from_utf8(bytes)?)?.ok_or("WGSL graph marker missing")?)
}

fn open(editor: &mut Editor) -> Result {
    let tree = editor.tree();
    let control = tree.iter().find_map(|(_, node)| node.name.starts_with("SurfacePreviewGraph_").then_some(node.name.clone()))
        .ok_or("Inspector did not expose Open Graph for the created asset")?;
    editor.click(&control)?;
    require(find_named_rect(&editor.tree(), "GraphCanvas").is_some(), "Open Graph did not open the visual workspace")
}

fn added_color(editor: &mut Editor) -> Result<u32> {
    let outputs: Vec<u32> = editor.tree().iter().filter_map(|(_, node)| node.name.strip_prefix("GraphOut_")?.parse().ok()).filter(|id| *id != 1).collect();
    require(outputs.len() == 1, "Adding Color did not expose exactly one new output")?;
    Ok(outputs[0])
}

fn number(editor: &mut Editor, control: &str, text: &str) -> Result {
    editor.click(control)?;
    editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
    editor.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) });
    editor.key(KeyCode::Enter, ModifiersState::empty());
    Ok(())
}

fn wire(editor: &mut Editor, from: &str, to: &str) -> Result {
    pointer(editor, from, MouseButton::Left, ElementState::Pressed)?;
    pointer(editor, to, MouseButton::Left, ElementState::Released)?;
    Ok(())
}

fn pointer(editor: &mut Editor, control: &str, button: MouseButton, edge: ElementState) -> Result {
    let tree = editor.tree();
    let rect = find_named_rect(&tree, control).ok_or_else(|| format!("Missing or clipped control {control}"))?;
    let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
    let hit = hover_name(&tree, x, y);
    require(hit == control, format!("Expected input target {control}, got {hit:?}"))?;
    editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
    let tree = editor.tree();
    editor.controls.handle_mouse_button(button, edge, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
    editor.app.tick_edit_only();
    Ok(())
}

fn graph_status(editor: &mut Editor) -> Result<String> {
    let tree = editor.tree();
    let status = tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == "GraphStatus" && !text.trim().is_empty() => Some(text.to_string()),
        _ => None,
    });
    status.ok_or_else(|| "Missing Graph Status".into())
}

struct Capture<'a> {
    output: &'a Path,
    size: [u32; 2],
    report: &'a mut Value,
}

impl Capture<'_> {
    fn image(&mut self, editor: &mut Editor, phase: &str, direct_color: Option<u32>, expected: impl Fn([u8; 3]) -> bool) -> Result<[u8; 3]> {
        // Preparing the image updates the status for the next layout.
        let tree = editor.tree();
        editor.render(&tree, self.size)?;
        let start = Instant::now();
        loop {
            let tree = editor.tree();
            let rect = preview_rect(&tree)?;
            let image = editor.render(&tree, self.size)?;
            let sample = rgb(&image, rect)?;
            let matched = expected(sample);
            if matched || start.elapsed() >= Duration::from_secs(4) {
                let png = format!("{phase}.png");
                image.save(self.output.join(&png))?;
                let mut swatches = Vec::new();
                if let Some(id) = direct_color {
                    for name in [format!("GraphSwatch_{id}"), "GraphSelectionSwatch".to_owned()] {
                        let rect = find_named_rect(&tree, &name).ok_or_else(|| format!("{phase}: missing {name}"))?;
                        swatches.push(rgb(&image, rect)?);
                    }
                }
                self.report["previews"].as_array_mut().unwrap().push(json!({"phase": phase, "file": png, "rgb": sample,
                    "matched": matched, "swatches": swatches, "rect": [rect.x, rect.y, rect.width, rect.height]}));
                require(matched, format!("{phase}: unexpected preview RGB {sample:?}"))?;
                require(swatches.iter().all(|&color| near(color, sample)), format!("{phase}: swatches {swatches:?} differ from preview {sample:?}"))?;
                return Ok(sample);
            }
            thread::sleep(Duration::from_millis(30));
        }
    }
}

fn preview_rect(tree: &UiTree) -> Result<UiRect> {
    let node = tree.iter().find_map(|(_, node)| (node.name == PREVIEW).then_some(node)).ok_or("Missing Graph Preview")?;
    require(matches!(&node.kind, WidgetKind::ViewportSlot { view_id, .. } if *view_id == crate::surface_preview::VIEW_ID),
        "Graph Preview is not a live Surface viewport")?;
    Ok(node.computed_rect)
}

fn rgb(image: &image::RgbaImage, rect: UiRect) -> Result<[u8; 3]> {
    let x = (rect.x + rect.width * 0.5) as u32;
    let y = (rect.y + rect.height * 0.5) as u32;
    require(rect.width >= 10.0 && rect.height >= 10.0 && x >= 2 && y >= 2 && x + 2 < image.width() && y + 2 < image.height(),
        "Graph Preview sampling area is clipped")?;
    let mut values = [[0; 25]; 3];
    for (index, (x, y)) in (y - 2..=y + 2).flat_map(|y| (x - 2..=x + 2).map(move |x| (x, y))).enumerate() {
        let rgba = image.get_pixel(x, y).0;
        require(rgba[3] == 255, "Graph Preview contains transparent pixels")?;
        for channel in 0..3 { values[channel][index] = rgba[channel]; }
    }
    Ok(values.map(|mut channel| { channel.sort_unstable(); channel[12] }))
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool { a.into_iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2) }

fn dominant(rgb: [u8; 3], channel: usize) -> bool {
    (0..3).filter(|index| *index != channel).all(|index| rgb[channel].saturating_sub(rgb[index]) >= 12)
}
