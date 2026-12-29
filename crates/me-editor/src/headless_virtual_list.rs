//! Editor Game and document gates for the fixed Canvas Virtual List fixture.

mod authoring;

use crate::{compositor::EditorCompositor, headless_input_actions::Replay};
use me_asset::{AssetMeta, ImporterKind};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_scene::{SceneAsset, VirtualListRowInstance, capture_scene_document, load_scene_bin, load_scene_ron, save_scene_bin, save_scene_ron};
use me_ui_bridge::{CanvasRuntime, CanvasVirtualListScroll, canvas_virtual_list_replay::{self as replay, Probe}};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const PACK: &str = "assets/canvas-virtual-list";
const SCENE: &str = "assets/canvas-virtual-list/scenes/Main.mscene.ron";
const SIDECARS: [(&str, ImporterKind, [u8; 16]); 5] = [
    ("scenes/Main.mscene.ron", ImporterKind::Scene, [219, 143, 122, 245, 112, 147, 92, 139, 138, 128, 7, 47, 11, 218, 121, 208]),
    ("prefabs/VirtualRowItem.prefab.ron", ImporterKind::Raw, [71, 163, 95, 135, 64, 25, 88, 96, 143, 74, 82, 164, 39, 29, 168, 22]),
    ("scripts/VirtualListHarness.js", ImporterKind::Script, [40, 218, 99, 172, 157, 178, 84, 118, 153, 170, 5, 13, 90, 159, 5, 66]),
    ("repros/events-720p.ron", ImporterKind::Raw, [249, 66, 190, 51, 192, 241, 90, 32, 129, 104, 168, 197, 109, 159, 20, 84]),
    ("repros/events-768p.ron", ImporterKind::Raw, [48, 12, 24, 203, 15, 144, 85, 24, 131, 12, 142, 49, 9, 252, 223, 190]),
];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == "--verify-canvas-virtual-list")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-canvas-virtual-list requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("--verify-canvas-virtual-list requires an output directory")?;
        std::thread::scope(|scope| {
            let worker = std::thread::Builder::new().name("canvas-virtual-list-verification".into()).stack_size(8 * 1024 * 1024);
            worker.spawn_scoped(scope, || verify(Path::new(output)).map_err(|error| error.to_string()))?
                .join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)).map_err(Into::into)
        })
    })())
}

fn verify(output: &Path) -> Result {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let project = output.join("project");
    let mut gates = Vec::new();
    let staged = stage(&project);
    let fixture_error = staged.as_ref().err().map(ToString::to_string);
    gate(&mut gates, "VL-01", staged.map(|_| ()));
    for (tag, size) in [("720p", [1280, 720]), ("768p", [1024, 768])] {
        let label = format!("VL-05/{tag}");
        let result = match &fixture_error {
            Some(error) => Err(format!("fixture unavailable: {error}").into()),
            None => run_replay(&project, &output, tag, size),
        };
        gate(&mut gates, &label, result);
    }
    let runtime = match &fixture_error {
        Some(error) => Err(format!("fixture unavailable: {error}").into()),
        None => runtime_session(&project),
    };
    match runtime {
        Ok((mut editor, baseline)) => {
            gate(&mut gates, "VL-03", archive(&mut editor, &baseline, &output, &project));
            gate(&mut gates, "VL-06", stop(&mut editor, &baseline));
            gate(&mut gates, "VL-04", runtime_session(&project).and_then(|(mut editor, _)| sweep(&mut editor)));
        }
        Err(error) => for id in ["VL-03", "VL-04", "VL-06"] { gate(&mut gates, id, Err(error.to_string().into())); },
    }
    let mask = crate::headless_canvas::verify_mask_scroll_input(&output.join("legacy-mask-scroll"));
    let fit = crate::headless_canvas::verify_content_fit(&output.join("legacy-content-fit"));
    gate(&mut gates, "VL-07", mask.and(fit));
    for (id, check) in authoring::CASES {
        let result = match &fixture_error {
            Some(error) => Err(format!("fixture unavailable: {error}").into()),
            None => check(&project),
        };
        gate(&mut gates, id, result);
    }
    fs::write(output.join("virtual-list-gates.json"), serde_json::to_vec_pretty(&gates)?)?;
    require(gates.iter().all(|gate| gate["status"] == "pass"), "failed gates listed in virtual-list-gates.json")
}

fn gate(gates: &mut Vec<Value>, id: &str, result: Result) {
    match result {
        Ok(()) => {
            println!("{id} PASS");
            gates.push(json!({"id": id, "status": "pass"}));
        }
        Err(error) => {
            eprintln!("{id} FAIL: {error}");
            gates.push(json!({"id": id, "status": "fail", "error": error.to_string()}));
        }
    }
}

fn require(condition: bool, error: impl Into<String>) -> Result {
    if condition { Ok(()) } else { Err(error.into().into()) }
}

fn compare_fixture(staged: &Path) -> Result {
    let source = Path::new(PACK);
    let mut files = vec![PathBuf::from("meproject.ron")];
    for (path, importer, guid) in SIDECARS {
        let path = Path::new(path);
        let sidecar = AssetMeta::sidecar_path(path);
        require(source.join(path).is_file(), format!("missing fixture asset {}", source.join(path).display()))?;
        let meta: AssetMeta = ron::from_str(&fs::read_to_string(source.join(&sidecar))?)?;
        require(meta.schema_version == 2 && meta.importer == importer && meta.guid == me_base::AssetGuid(guid), format!("wrong meta identity: {}", sidecar.display()))?;
        files.push(sidecar);
    }
    for path in files {
        require(fs::read(source.join(&path))? == fs::read(staged.join(&path))?, format!("fixture bytes changed: {}", path.display()))?;
    }
    Ok(())
}

fn stage(project: &Path) -> Result {
    let manifest = fs::read(Path::new(PACK).join("meproject.ron")).map_err(|err| format!("{PACK}/meproject.ron: {err}"))?;
    let manifest = me_project::ProjectManifest::from_ron_bytes(&manifest)?;
    require(manifest.startup_scene == SCENE, "unexpected virtual-list startup scene")?;
    crate::headless_canvas::copy_fixture(Path::new(PACK), &project.join(PACK))?;
    fs::copy(project.join(PACK).join("meproject.ron"), project.join("meproject.ron"))?;
    compare_fixture(&project.join(PACK))?;
    let mut editor = Replay::new(project, [1280, 720]);
    editor.state.open_scene_document(Path::new(SCENE), &mut editor.app)?;
    replay::named(&mut editor.app.world, "Scroll_Root")?;
    Ok(())
}

fn open(project: &Path, size: [u32; 2]) -> Result<Replay> {
    let mut editor = Replay::new(project, size);
    editor.state.open_scene_document(Path::new(SCENE), &mut editor.app)?;
    editor.app.world.init_resource::<Probe>();
    editor.play();
    Ok(editor)
}

fn run_replay(project: &Path, output: &Path, tag: &str, size: [u32; 2]) -> Result {
    let path = project.join(PACK).join(format!("repros/events-{tag}.ron"));
    let frames = replay::load(&path)?;
    require(frames.len() == 34, "expected F00–F33")?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let texture_limit = gpu.device.limits().max_texture_dimension_2d;
    let mut compositor = EditorCompositor::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut editor = open(project, size)?;
    editor.app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit, dpi_scale: 1.0 });
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    editor.state.sync_game_slot(&mut editor.app, editor.slot);
    println!("VirtualList replay {}", json!({"host": "editor", "resolution": format!("{}x{}", size[0], size[1])}));
    for (i, frame) in frames.iter().enumerate() {
        for event in frame.events(&path)? { editor.event(event)?; }
        editor.tick()?;
        editor.state.sync_game_slot(&mut editor.app, editor.slot);
        require(frame.checks.len() == 1 && frame.checks[0].id == format!("F{i:02}"), format!("invalid checkpoint sequence at {i}"))?;
        let check = &frame.checks[0];
        check.virtual_list.as_ref().ok_or("missing virtual-list assertion")?.verify(&mut editor.app.world, &check.id)?;
        if !check.pixels.is_empty() {
            let image = compositor.capture_game(&mut editor.app, &mut editor.state, editor.slot)?;
            let actual_size = [image.width(), image.height()];
            require(actual_size == size, format!("offscreen target {actual_size:?}, expected {size:?}"))?;
            image.save(output.join(format!("{tag}-{}.png", check.id)))?;
            for &(x, y, [r, g, b]) in &check.pixels {
                let actual = image.get_pixel_checked(x, y).ok_or("pixel outside Game target")?.0;
                require(actual == [r, g, b, 255], format!("{} target pixel {x},{y}: {actual:?}", check.id))?;
                println!("VirtualList pixel {}", json!({"frame": check.id, "pixel": (x, y, actual)}));
            }
        }
        println!("{tag} Canvas checkpoint {} PASS", check.id);
    }
    editor.stop(false)
}

fn runtime_session(project: &Path) -> Result<(Replay, SceneAsset)> {
    let mut editor = open(project, [1280, 720])?;
    let baseline = load_scene_ron(&project.join(SCENE))?;
    editor.tick()?;
    editor.click([700.0, 200.0]);
    editor.tick()?;
    editor.state.sync_game_slot(&mut editor.app, editor.slot);
    let root = replay::named(&mut editor.app.world, "Scroll_Root")?;
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    let status = runtime.virtual_list_state(root).ok_or("missing virtual-list runtime state")?;
    require(status.content_height == 599990.0 && status.active_count == 6,
        format!("10,000-row list failed to instantiate: height={}, active={}", status.content_height, status.active_count))?;
    require(editor.app.world.resource::<me_scene::TransactionLog>().undo_len() == 0, "runtime rows wrote to the transaction log")?;
    Ok((editor, baseline))
}

fn archive(editor: &mut Replay, baseline: &SceneAsset, output: &Path, project: &Path) -> Result {
    let actual = capture_scene_document(&mut editor.app.world, &baseline.name);
    let ron = output.join("round-trip.mscene.ron");
    let binary = output.join("round-trip.mscene.bin");
    save_scene_ron(&ron, &actual)?;
    save_scene_bin(&binary, &actual)?;
    let ids = |scene: &SceneAsset| scene.entities.iter().map(|record| record.stable_id).collect::<std::collections::BTreeSet<_>>();
    for (format, reopened) in [("RON", load_scene_ron(&ron)?), ("BIN", load_scene_bin(&binary)?)] {
        require(ids(&reopened) == ids(baseline) && reopened.entities.len() == baseline.entities.len(), format!("{format} archive serialized virtual row instances"))?;
    }
    compare_fixture(&project.join(PACK))
}

fn stop(editor: &mut Replay, baseline: &SceneAsset) -> Result {
    let history = editor.state.play_restore.edit_transactions.as_ref().ok_or("missing archived Editor transaction log")?;
    let depth = (history.undo_len(), history.redo_len());
    editor.click([880.0, 200.0]);
    editor.tick()?;
    editor.state.sync_game_slot(&mut editor.app, editor.slot);
    let owner = replay::named(&mut editor.app.world, "Scroll_Root")?;
    let runtime = editor.app.world.resource::<CanvasRuntime>();
    let status = runtime.virtual_list_state(owner).ok_or("missing virtual-list runtime state")?;
    require(status.scroll_offset_y == 299845.0, "Stop probe did not reach mid-scroll")?;
    editor.stop(false)?;
    let actual = capture_scene_document(&mut editor.app.world, &baseline.name);
    let world = &mut editor.app.world;
    require(world.query::<&VirtualListRowInstance>().iter(world).next().is_none() && actual.entities.len() == baseline.entities.len(), "Stop retained pooled rows")?;
    let restored = world.get_resource::<me_scene::TransactionLog>().ok_or("Stop lost the Editor transaction log")?;
    require((restored.undo_len(), restored.redo_len()) == depth, "Stop changed the Editor transaction history")
}

const SWEEP_BOTTOM: usize = 599_690;
const SWEEP_STEP: usize = 7;

fn sweep_offsets() -> impl Iterator<Item = usize> {
    (0..SWEEP_BOTTOM).step_by(SWEEP_STEP).chain(std::iter::once(SWEEP_BOTTOM))
}

#[cfg(test)]
#[test]
fn virtual_list_sweep_visits_every_offset_and_includes_bottom_once() {
    let mut offsets = sweep_offsets();
    for step in 0..85_671 { assert_eq!(offsets.next(), Some(step * 7)); }
    assert_eq!(offsets.next(), None);
}

fn sweep(editor: &mut Replay) -> Result {
    let owner = replay::named(&mut editor.app.world, "Scroll_Root")?;
    let view = editor.app.world.resource::<CanvasRuntime>().frame().view().ok_or("missing sweep Game view")?;
    let bottom = SWEEP_BOTTOM;
    let steps = bottom.div_ceil(SWEEP_STEP) + 1;
    let mut peak = (0, 0);
    let start = std::time::Instant::now();
    let mut report = start;
    println!("VL-04 starting {steps} Game layouts, step={SWEEP_STEP}, bottom={bottom}");
    for (index, target) in sweep_offsets().enumerate() {
        editor.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| {
            runtime.request_virtual_list_scroll(owner, CanvasVirtualListScroll::Offset(target as f32));
            crate::game_input::layout_game_canvas(world, &mut runtime, view);
        });
        let runtime = editor.app.world.resource::<CanvasRuntime>();
        let status = runtime.virtual_list_state(owner).ok_or("missing sweep virtual-list runtime state")?;
        let (active, total) = (status.active_count, status.total_row_instances);
        let free = status.pooled_inactive_count;
        if status.scroll_offset_y != target as f32 || active > 8 || total > 12 || free > 4 {
            return Err(format!("sweep {target}: offset={}, active={active}, free={free}, total={total}", status.scroll_offset_y).into());
        }
        peak = (peak.0.max(active), peak.1.max(total));
        if report.elapsed().as_secs() >= 5 || index + 1 == steps {
            report = std::time::Instant::now();
            println!("VL-04 progress {}/{steps}, offset={target}, elapsed={:.2}s, peak_active={}, peak_total={}",
                index + 1, start.elapsed().as_secs_f64(), peak.0, peak.1);
        }
    }
    require(peak.0 == 8, format!("sweep missed 8 active instances: {peak:?}"))?;
    println!("VL-04 sweep: offset={bottom}, peak_active={}, peak_total={}", peak.0, peak.1);
    Ok(())
}
