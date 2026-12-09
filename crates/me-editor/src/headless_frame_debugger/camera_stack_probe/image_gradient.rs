//! Replay the common Image gradient fixture through the regular Editor viewports.

use super::{Editor, Result, game_slot, replay_inputs, require, start_game, write_ron};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_scene::{CanvasComponentEdit, PrefabInstanceNode, SceneName, SceneOp, TransactionBatch, TransactionLog, UiImage};
use me_ui_bridge::canvas_stack_probe::{CameraStackProbe, snapshot};
use me_ui_bridge::canvas_text_overflow_report::TextOverflowEventTrace;
use serde_json::json;
use std::{fs, path::Path};

const FLAG: &str = "--capture-canvas-image-gradient";

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    use crate::inspector_image_fill::gradient::probe;
    if let Some(index) = args.iter().position(|arg| arg == probe::FLAG) {
        return Some((|| {
            require(args.iter().any(|arg| arg == "--nographics"), format!("{} requires --nographics", probe::FLAG))?;
            let output = args.get(index + 1).filter(|value| !value.is_empty() && !value.starts_with("--"))
                .ok_or("expected Image gradient authoring output directory")?;
            me_base::init_telemetry(false);
            probe::verify(Path::new(output), args.iter().any(|arg| arg == "--capture"))
        })());
    }
    let index = args.iter().position(|arg| matches!(arg.as_str(), FLAG | "--capture-canvas-raw-image"))?;
    let flag = &args[index];
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{flag} requires --nographics"))?;
        let Some([mode, project, scene, width, height, replay, output]) = args.get(index + 1..) else {
            return Err(format!("usage: me-editor --nographics {flag} game|scene PROJECT SCENE WIDTH HEIGHT REPLAY OUTPUT").into());
        };
        let size: [u32; 2] = [width.parse()?, height.parse()?];
        require(!size.contains(&0) && matches!(mode.as_str(), "game" | "scene"), "invalid Capture mode or size")?;
        let (mode, project, scene, replay, output) = (mode.clone(), std::path::absolute(project)?, scene.clone(), replay.clone(), output.clone());
        me_base::init_telemetry(false);
        std::thread::Builder::new().name("canvas-image-gradient-capture".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || capture(&mode, &project, &scene, size, Path::new(&replay), Path::new(&output)).map_err(|err| err.to_string()))?
            .join().map_err(|_| "Image gradient capture worker panicked")??;
        Ok(())
    })())
}

fn capture(mode: &str, project: &Path, scene: &str, size: [u32; 2], replay: &Path, output: &Path) -> Result {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() })?;
    let mut editor = Editor::new(gpu.clone(), project.to_owned());
    editor.load(scene)?;
    fs::create_dir_all(output)?;
    let mut events = Vec::new();
    if mode == "scene" {
        editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        editor.state.select_entity(None, &editor.app);
        editor.state.show_grid = false;
        editor.state.show_gizmos = false;
        editor.state.scene_mask_clip = true;
        editor.state.scene_is_2d = true;
        editor.state.cam_target = me_base::Vec3::ZERO;
        game_slot(&mut editor, size);
        let reference = editor.state.canvas_reference(&mut editor.app.world);
        editor.state.cam_distance = reference.window_slot.height * (0.005 / 0.45);
        crate::headless_canvas_graphic_effects::capture_view(&mut editor.compositor, &mut editor.app, &mut editor.state, size, 0, &output.join("frame.png"))?;
    } else {
        let stem = Path::new(scene).file_stem().and_then(|stem| stem.to_str());
        if matches!(stem, Some("prefab.mscene" | "prefab-variant.mscene" | "legacy-ron.mscene" | "Legacy65.mscene")) {
            archive(project, scene, output)?;
        }
        let probe: CameraStackProbe = ron::from_str(&fs::read_to_string(replay)?)?;
        let (mut slot, mut tree) = start_game(&mut editor, size)?;
        editor.app.world.init_resource::<TextOverflowEventTrace>();
        for (index, frame) in probe.frames.into_iter().enumerate() {
            let input = frame.events(replay)?;
            for edit in frame.before { edit.apply(&mut editor.app.world)?; }
            editor.compositor.canvas.sync_mask_assets(&mut editor.app, &mut editor.state, &mut editor.compositor.scene_renderer);
            editor.state.sync_game_slot(&mut editor.app, slot);
            let routed = replay_inputs(&mut editor, &mut slot, &mut tree, input)?;
            let pointer = TextOverflowEventTrace::take(&mut editor.app.world);
            events.push(json!({"state": snapshot(&mut editor.app.world, size, index + 1), "pointer": pointer, "clicks": routed.clicks}));
            editor.app.tick_fixed_once();
        }
        let image = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
        require([image.width(), image.height()] == size, "Game capture target dimensions differ")?;
        image.save(output.join("frame.png"))?;
        let capture = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, slot)?;
        write_ron(&output.join("template.ron"), capture.report())?;
    }
    let adapter = gpu.adapter.get_info();
    let report = json!({"schema_version": 1, "mode": mode, "size": size, "frame": events.len(),
        "backend": format!("{:?}", adapter.backend), "adapter": adapter.name, "events": events});
    fs::write(output.join("host.json"), serde_json::to_vec_pretty(&report)?)?;
    if mode == "game" && scene.ends_with("/prefab.mscene.ron") {
        let mut events = Vec::new();
        let result = prefab_transactions(gpu, project, scene, output, &mut events);
        let report = json!({"events": events, "pass": result.is_ok(), "error": result.as_ref().err().map(ToString::to_string)});
        fs::write(output.join("prefab-transactions.json"), serde_json::to_vec_pretty(&report)?)?;
        result?;
    }
    Ok(())
}

fn prefab_transactions(gpu: std::sync::Arc<GpuDevice>, project: &Path, scene: &str, output: &Path, events: &mut Vec<serde_json::Value>) -> Result {
    const PREFAB: &str = "assets/Gradient.prefab.ron";
    const KEY: &str = "ui_image.linear_gradient";
    let sandbox = output.join("prefab-source-workspace");
    for relative in [scene, PREFAB, "assets/Gradient.prefab.ron.meta"] {
        let target = sandbox.join(relative);
        fs::create_dir_all(target.parent().ok_or("fixture file has no parent")?)?;
        fs::copy(project.join(relative), target)?;
    }
    let path = sandbox.join(PREFAB);
    let mut editor = Editor::new(gpu, sandbox);
    editor.load(scene)?;
    let world = &mut editor.app.world;
    let mut names = world.query::<(me_ecs::Entity, &SceneName)>();
    let mut owner = |name: &str| names.iter(world).find_map(|(entity, found)| (found.0 == name).then_some(entity)).ok_or("missing Prefab replay Image");
    let (covered, inherited) = (owner("Covered")?, owner("Inherited")?);
    let read = |editor: &Editor, entity| -> Result<(UiImage, PrefabInstanceNode)> {
        Ok((editor.app.world.get::<UiImage>(entity).ok_or("missing materialized Image")?.clone(),
            editor.app.world.get::<PrefabInstanceNode>(entity).ok_or("missing Prefab link")?.clone()))
    };
    let mut record = |editor: &Editor, step| -> Result {
        let instances = [covered, inherited].into_iter().map(|entity| {
            let (image, node) = read(editor, entity)?;
            Ok(json!({"gradient": image.linear_gradient, "tint": image.color, "keys": node.overridden_fields,
                "source": node.source, "source_state": format!("{:?}", node.source_state)}))
        }).collect::<Result<Vec<_>>>()?;
        let history = editor.app.world.resource::<TransactionLog>();
        events.push(json!({"step": step, "undo": history.undo_len(), "redo": history.redo_len(), "covered": instances[0], "inherited": instances[1]}));
        Ok(())
    };
    let commit = |editor: &mut Editor, step: &str, op| -> Result {
        let depth = editor.app.world.resource::<TransactionLog>().undo_len();
        require(editor.state.commit_tx(&mut editor.app, TransactionBatch { label: step.into(), ops: vec![op] }).is_some(), step)?;
        require(editor.app.world.resource::<TransactionLog>().undo_len() == depth + 1, format!("{step} must add one undo record"))
    };
    let edit = |image| SceneOp::SetCanvasComponent { entity_bits: covered.to_bits(), component: Box::new(CanvasComponentEdit::Image(Some(image))) };
    let (overridden, _) = read(&editor, covered)?;
    let (original, _) = read(&editor, inherited)?;
    record(&editor, "initial")?;

    let mut source = me_scene::load_scene_ron(&path)?;
    let source_image = source.entities.iter_mut().find_map(|entity| entity.ui_image.as_mut()).ok_or("missing source Image")?;
    let mut changed = source_image.linear_gradient.ok_or("missing source gradient")?;
    changed.start_color[3] = 0.375;
    source_image.linear_gradient = Some(changed);
    me_scene::save_scene_ron(&path, &source)?;
    editor.state.try_reload_prefab_sources(&mut editor.app, None)?;
    record(&editor, "source_change")?;
    let (inherited_image, _) = read(&editor, inherited)?;
    require(original.linear_gradient != Some(changed) && inherited_image.linear_gradient == Some(changed)
        && read(&editor, covered)?.0.linear_gradient == overridden.linear_gradient, "source change reached the wrong Prefab instances")?;

    commit(&mut editor, "Revert gradient", SceneOp::RevertPrefabField { entity_bits: covered.to_bits(), field_key: KEY.into() })?;
    record(&editor, "revert")?;
    let (reverted, link) = read(&editor, covered)?;
    require(reverted.linear_gradient == Some(changed) && reverted.color == overridden.color
        && !link.overridden_fields.contains(KEY) && link.overridden_fields.contains("ui_image.color"), "gradient revert changed Tint or failed to follow source")?;

    let mut disabled = reverted.clone();
    disabled.linear_gradient = None;
    commit(&mut editor, "Disable gradient", edit(disabled))?;
    record(&editor, "disable")?;
    let (disabled, link) = read(&editor, covered)?;
    require(disabled.linear_gradient.is_none() && link.overridden_fields.contains(KEY), "disabling gradient did not create a None override")?;

    commit(&mut editor, "Write source gradient", edit(reverted.clone()))?;
    record(&editor, "explicit_source_value")?;
    let (matched, link) = read(&editor, covered)?;
    require(matched.linear_gradient == Some(changed) && !link.overridden_fields.contains(KEY)
        && link.overridden_fields.contains("ui_image.color"), "writing source gradient did not clear only the gradient override")?;
    require(editor.state.undo(&mut editor.app).is_some(), "missing explicit source value Undo")?;
    record(&editor, "undo_explicit_source_value")?;
    let (undone, link) = read(&editor, covered)?;
    require(undone.linear_gradient.is_none() && link.overridden_fields.contains(KEY), "Undo did not restore the None override")?;
    require(editor.state.redo(&mut editor.app).is_some(), "missing explicit source value Redo")?;
    record(&editor, "redo_explicit_source_value")?;
    let (redone, link) = read(&editor, covered)?;
    require(redone.linear_gradient == Some(changed) && !link.overridden_fields.contains(KEY), "Redo did not restore source following")?;

    fs::remove_file(path)?;
    editor.state.try_reload_prefab_sources(&mut editor.app, None)?;
    record(&editor, "missing_source")?;
    let (retained, missing) = read(&editor, covered)?;
    require(retained == redone && read(&editor, inherited)?.0 == inherited_image
        && missing.source == link.source && missing.source_state.resolved_source().is_none(), "source removal changed the materialized images or lost the link")
}

fn archive(project: &Path, scene: &str, output: &Path) -> Result {
    let path = project.join(scene);
    let authored = if scene.ends_with(".bin") { me_scene::load_scene_bin(&path)? } else { me_scene::load_scene_ron(&path)? };
    let ron = output.join("saved.mscene.ron");
    let bin = output.join("saved.mscene.bin");
    me_scene::save_scene_ron(&ron, &authored)?;
    me_scene::save_scene_bin(&bin, &authored)?;
    let ron_reopened = me_scene::load_scene_ron(&ron)?;
    let bin_reopened = me_scene::load_scene_bin(&bin)?;
    let records = |scene: &me_scene::SceneAsset| scene.entities.iter().filter_map(|entity| {
        entity.ui_image.as_ref().map(|image| json!({"id": entity.stable_id, "name": entity.name, "image": image, "prefab": entity.prefab_link}))
    }).collect::<Vec<_>>();
    let (source, ron, bin) = (records(&authored), records(&ron_reopened), records(&bin_reopened));
    let old_gradient_omitted = (!scene.to_ascii_lowercase().contains("legacy"))
        || !fs::read_to_string(output.join("saved.mscene.ron"))?.contains("linear_gradient");
    let report = json!({"source": source, "ron": ron, "bin": bin, "match": source == ron && source == bin, "old_gradient_omitted": old_gradient_omitted});
    fs::write(output.join("archive.json"), serde_json::to_vec_pretty(&report)?)?;
    require(source == ron && source == bin && old_gradient_omitted, "Image records changed during RON/BIN round trip")
}
