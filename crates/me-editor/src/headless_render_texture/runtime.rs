//! Offscreen pixel, lifetime and Frame Debugger probes for the official RT fixtures.

#[path = "runtime_pixels.rs"]
mod pixels;

use super::{Editor, Result, camera_stack_probe::{game_slot, start_game}, require, write_ron};
use me_asset::RenderTextureAssetIndex;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::{RenderTextureFrameState, RenderTextureStatus, frame_debugger::PreviewOptions};
use me_scene::TransactionLog;
use std::{fs, future::Future, path::Path, task::{Context, Poll, Waker}};

const ROOT: &str = "assets/camera-render-texture";
const FLAG: &str = "--verify-camera-render-texture-runtime";

pub(super) fn run_if_requested(args: &[String]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), format!("{FLAG} requires --nographics"))?;
        let Some([project, state, width, height, out]) = args.get(index + 1..index + 6) else {
            return Err(format!("expected {FLAG} <project> <state> <width> <height> <output directory>").into());
        };
        me_base::init_telemetry(false);
        run(Path::new(project), state, [width.parse()?, height.parse()?], Path::new(out))
    })())
}

pub(crate) fn run(project: &Path, variant: &str, size: [u32; 2], output: &Path) -> Result {
    let suite = match variant {
        "S1-A" | "S1-B" | "S1-Stop" | "Sprite-Restore" => "isolation",
        "S2-1" | "S2-2" | "S2-3" | "S2-4" | "S2-5" => "feedback",
        _ => return Err(format!("unknown render texture fixture state {variant}").into()),
    };
    let truth = pixels::Truth::load(&project.join(ROOT).join("pixel-probes.json"), size)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
    let validation = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let result = run_scoped(&mut Editor::new(gpu.clone(), std::path::absolute(project)?), suite, variant, size, &truth, output);
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    match std::pin::pin!(validation.pop()).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(None) => result,
        Poll::Ready(Some(error)) => Err(format!("WGPU validation failed for {variant}: {error}").into()),
        Poll::Pending => Err("WGPU validation scope did not resolve".into()),
    }
}

fn run_scoped(editor: &mut Editor, suite: &str, variant: &str, size: [u32; 2], truth: &pixels::Truth, output: &Path) -> Result {
    let (scene, name) = if suite == "isolation" { ("IsolationAndResize", "MiniMap256") } else { ("FeedbackLoopAndRecovery", "Mirror128") };
    editor.load(&format!("{ROOT}/{scene}.mscene.ron"))?;
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    let index = RenderTextureAssetIndex::scan(&editor.state.project_root)?;
    let guid = index.resolve_identifier(name)?.guid;
    let descriptor = editor.state.project_root.join(ROOT).join(format!("{name}.rendertexture.ron"));
    let author_bytes = fs::read(&descriptor)?;
    let pre_play_dirty = editor.state.scene_dirty;
    let history = |editor: &Editor| {
        let log = editor.app.world.resource::<TransactionLog>();
        [log.undo_len(), log.redo_len()]
    };
    let pre_play_history = history(editor);
    let capture = |editor: &mut Editor, slot| editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot);
    let state = |editor: &Editor| editor.app.world.resource::<RenderTextureFrameState>().clone();
    fs::create_dir_all(output)?;
    if variant == "Sprite-Restore" { return verify_sprite_restore(editor, size, truth, output); }

    let mut initial_slot = None;
    if suite == "isolation" {
        let (slot, _) = game_slot(editor, size);
        let before = capture(editor, slot)?;
        truth.check(suite, "S1-A", &before)?;
        initial_slot = state(editor).asset(guid).and_then(|asset| asset.slot);
        require(initial_slot.is_some(), "author texture has no GPU slot")?;
    }

    let (slot, _) = start_game(editor, size)?;
    let frames = if variant == "S2-1" { 5 } else if variant == "S2-3" { 2 } else { 1 };
    let mut warnings = 0;
    let mut previous_serial = None;
    let display_variant = if variant == "S1-Stop" { "S1-B" } else { variant };
    for frame in 0..frames {
        editor.app.tick(1.0 / 60.0);
        let img = capture(editor, slot)?;
        truth.check(suite, display_variant, &img)?;
        let snapshot = state(editor);
        warnings += snapshot.warnings_emitted.iter().filter(|message| message.starts_with("RenderTextureFeedbackLoop:")).count();
        if let Some(previous) = previous_serial {
            require(snapshot.production_serial == previous + u64::from(variant != "S2-3"), "unexpected auxiliary production count")?;
        }
        previous_serial = Some(snapshot.production_serial);
        if frame == frames - 1 { img.save(output.join("game.png"))?; }
    }
    require(warnings == usize::from(variant == "S2-1"), format!("{variant} emitted {warnings} feedback warnings"))?;
    let live = state(editor);
    if let Some(initial) = initial_slot {
        let asset = live.asset(guid).ok_or("missing Play texture state")?;
        let expected_size = if variant == "S1-A" { [256, 256] } else { [512, 256] };
        require(asset.slot == Some(initial) && asset.effective_size == Some(expected_size), "Resize did not update the effective size in place")?;
    }
    if variant == "S2-3" {
        require(live.asset(guid).is_some_and(|asset| asset.status == RenderTextureStatus::IdleCleared), "inactive producer did not publish an idle texture")?;
    }
    if variant == "S2-5" {
        require(live.warnings_emitted.iter().filter(|message| message.starts_with("MissingRenderTexture:")).count() == 1, "missing target diagnostic count differs from one")?;
        require(me_ui_bridge::render_texture::validate_player(&mut editor.app.world, &index).is_err(), "Player preflight accepted the missing target")?;
    }
    if matches!(variant, "S1-B" | "S1-Stop" | "S2-1") {
        verify_frozen(editor, slot, name, guid, variant == "S2-1", output)?;
        require(state(editor).production_serial == live.production_serial, "same-frame debugger capture repeated production")?;
    }
    if variant == "S2-1" { verify_feedback_transitions(editor, slot, truth)?; }
    if let Some(initial) = initial_slot {
        let active_size = live.asset(guid).and_then(|asset| asset.effective_size);
        editor.gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        editor.compositor.scene_renderer.suspend_render_textures();
        require(editor.compositor.scene_renderer.render_texture_view(guid).is_none(), "Android suspend retained GPU targets")?;
        editor.app.tick(1.0 / 60.0);
        let resumed = capture(editor, slot)?;
        truth.check(suite, display_variant, &resumed)?;
        let resumed_state = state(editor);
        let resumed_asset = resumed_state.asset(guid).ok_or("missing texture after Android resume")?;
        require(resumed_asset.slot == Some(initial) && resumed_asset.effective_size == active_size,
            "Android resume did not restore the reserved slot and runtime dimensions")?;
        editor.state.exit_play_mode(&mut editor.app);
        let restored = capture(editor, slot)?;
        truth.check(suite, "S1-Stop", &restored)?;
        let restored_state = state(editor);
        let asset = restored_state.asset(guid).ok_or("missing author texture after Stop")?;
        require(asset.slot == Some(initial) && asset.effective_size == Some([256, 256]), "Stop did not restore author dimensions in place")?;
        require(pre_play_dirty == editor.state.scene_dirty && pre_play_history == history(editor) && author_bytes == fs::read(descriptor)?,
            "Play/Stop modified dirty state, history, or descriptor bytes")?;
        if variant == "S1-Stop" { restored.save(output.join("game.png"))?; }
        verify_competition(editor, slot, guid, index.resolve_identifier("Mirror128")?.guid)?;
    }
    println!("Render texture {variant} {}x{}: {frames} frame(s), {warnings} feedback warning(s), pixel and lifecycle assertions passed", size[0], size[1]);
    Ok(())
}

fn verify_competition(editor: &mut Editor, slot: me_ui::UiRect, guid: me_base::AssetGuid, other: me_base::AssetGuid) -> Result {
    use me_ecs::{HierarchyOrder, WorldTransform};
    use me_render::{Camera3D, CameraTargetTexture};

    let world = &mut editor.app.world;
    let winner = world.resource::<RenderTextureFrameState>().asset(guid).and_then(|asset| asset.producer).ok_or("missing fixture auxiliary camera")?;
    let camera = *world.get::<Camera3D>(winner).ok_or("missing fixture auxiliary camera component")?;
    let pose = *world.get::<WorldTransform>(winner).ok_or("missing fixture auxiliary transform")?;
    world.entity_mut(winner).insert(HierarchyOrder(0));
    let candidate = |guid| (camera, pose, CameraTargetTexture { target_guid: Some(guid), target_path: String::new() });
    let duplicate = world.spawn((candidate(guid), HierarchyOrder(u32::MAX - 1))).id();
    let limited = world.spawn((candidate(other), HierarchyOrder(u32::MAX))).id();
    for attempt in 0..2 {
        editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
        let frame = editor.app.world.resource::<RenderTextureFrameState>();
        let duplicate_state = frame.camera(duplicate);
        let limited_state = frame.camera(limited);
        require(duplicate_state.is_some_and(|state| state.auxiliary_limit_exceeded && state.producer == Some(winner))
            && limited_state.is_some_and(|state| state.auxiliary_limit_exceeded && state.status == RenderTextureStatus::IdleCleared),
            format!("auxiliary camera competition expected {winner:?}; duplicate {duplicate:?}: {duplicate_state:?}; limited {limited:?}: {limited_state:?}"))?;
        for code in ["DuplicateRenderTextureProducer:", "AuxiliaryCameraLimitExceeded:"] {
            let count = frame.warnings_emitted.iter().filter(|warning| warning.starts_with(code)).count();
            require(count == usize::from(attempt == 0), format!("{code} emitted {count} times on frame {}", attempt + 1))?;
        }
    }
    Ok(())
}

fn verify_sprite_restore(editor: &mut Editor, size: [u32; 2], truth: &pixels::Truth, output: &Path) -> Result {
    use me_ecs::{Entity, SceneRecordId};
    use me_scene::UiImage;

    let (slot, _) = game_slot(editor, size);
    let world = &mut editor.app.world;
    let entity = world.query::<(Entity, &SceneRecordId)>().iter(world).find_map(|(entity, record)| (record.0 == 24).then_some(entity))
        .ok_or("missing fixture OriginalSprite")?;
    let original = world.get::<UiImage>(entity).cloned().ok_or("missing fixture OriginalSprite image")?;
    let mut previous = None;
    for (stage, bind) in [("original", false), ("bound", true), ("clear", false)] {
        let image = &mut *editor.app.world.get_mut::<UiImage>(entity).ok_or("missing fixture OriginalSprite image")?;
        let path = if bind { format!("{ROOT}/MiniMap256.rendertexture.ron") } else { String::new() };
        image.set_render_texture(me_asset::RenderTextureRef { guid: None, path });
        require((image.sprite_guid, &image.sprite_path, image.sprite_slice_id, image.draw_mode)
            == (original.sprite_guid, &original.sprite_path, original.sprite_slice_id, original.draw_mode), "Render Texture binding changed Sprite fields")?;
        let frame = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
        let rect = truth.sprite_restore(stage, &frame)?;
        if stage == "original" { previous = Some(rect); }
        else if stage == "clear" {
            require(previous == Some(rect), "clearing the RT changed pixels in the restored Sprite rectangle")?;
            frame.save(output.join("game.png"))?;
        }
    }
    println!("Sprite-Restore {}x{}: 3 frames, preserved fields and byte-identical restored Sprite", size[0], size[1]);
    Ok(())
}

fn verify_feedback_transitions(editor: &mut Editor, slot: me_ui::UiRect, truth: &pixels::Truth) -> Result {
    use me_ecs::{Entity, SceneRecordId};
    use me_render::Camera3D;
    use me_scene::UiImage;

    let world = &mut editor.app.world;
    let mut entities = world.query::<(Entity, &SceneRecordId)>();
    let mut entity = |id| entities.iter(world).find_map(|(entity, record)| (record.0 == id).then_some(entity));
    let camera = entity(2).ok_or("fixture lost AuxCam")?;
    let image = entity(11).ok_or("fixture lost UiImage_Self")?;
    let reference = world.get::<UiImage>(image).ok_or("fixture lost UiImage component")?.render_texture();
    for (variant, active, link) in [("S2-2", true, false), ("S2-3", false, false), ("S2-4", true, false), ("S2-1", true, true)] {
        editor.app.world.get_mut::<Camera3D>(camera).ok_or("fixture lost Camera3D")?.active = active;
        editor.app.world.get_mut::<UiImage>(image).ok_or("fixture lost UiImage")?
            .set_render_texture(if link { reference.clone() } else { Default::default() });
        editor.app.tick(1.0 / 60.0);
        let img = editor.compositor.capture_game(&mut editor.app, &mut editor.state, slot)?;
        truth.check("feedback", variant, &img)?;
        let frame = editor.app.world.resource::<RenderTextureFrameState>();
        let warnings = frame.warnings_emitted.iter().filter(|warning| warning.starts_with("RenderTextureFeedbackLoop:")).count();
        require(warnings == usize::from(link), format!("{variant} live transition emitted {warnings} feedback warnings"))?;
    }
    Ok(())
}

fn verify_frozen(editor: &mut Editor, slot: me_ui::UiRect, name: &str, guid: me_base::AssetGuid, depth: bool, output: &Path) -> Result {
    let mut frozen = editor.compositor.freeze_game_capture(&mut editor.app, &mut editor.state, slot)?;
    let report = frozen.report();
    let asset = editor.app.world.resource::<RenderTextureFrameState>().asset(guid).cloned().ok_or("missing frozen texture")?;
    let size = asset.effective_size.ok_or("missing frozen texture dimensions")?;
    let edge = format!("RT:{name} [slot #{}]", asset.slot.ok_or("missing frozen texture slot")?);
    let prefix = format!("AuxCameraPass:{name}");
    let producer = report.passes.iter().find(|pass| pass.pass_label.starts_with(&prefix) && pass.writes.contains(&edge))
        .ok_or("Frame Debugger missing auxiliary write pass")?;
    let reader = report.passes.iter().find(|pass| pass.reads.contains(&edge)).ok_or("Frame Debugger missing main Canvas read")?;
    require(producer.pass_index < reader.pass_index && producer.color_target.as_ref().is_some_and(|target| target.size == size),
        "Frame Debugger attachment size or ordering mismatch")?;
    require(!depth || report.passes.iter().any(|pass| pass.pass_label.starts_with(&prefix) && pass.depth_target.as_ref().is_some_and(|target| target.size == size)),
        "Frame Debugger missing auxiliary depth attachment")?;
    let step = producer.event_range.0 as usize;
    write_ron(&output.join("report.ron"), report)?;
    let view = frozen.replay(&editor.gpu, &mut editor.compositor.scene_renderer, None, step, PreviewOptions::default())?;
    let preview = frozen.preview().read_rgba8(&editor.gpu)?;
    require([view.texture().width(), view.texture().height()] == size && preview.len() == (size[0] * size[1] * 4) as usize,
        "auxiliary replay readback has the wrong dimensions")
}
