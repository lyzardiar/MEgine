use me_ecs::World;
use me_scene::scene_switch::SceneChangeKind;
use me_ui_bridge::CanvasRuntime;

pub(crate) mod additive_verification;
pub(crate) mod async_verification;

pub(crate) fn run_if_requested(args: &[std::ffi::OsString]) -> Option<me_scene::scene_switch::verify::Result> {
    if let Some(flag) = args.iter().position(|arg| arg == "--verify-async-load") {
        return Some((|| {
            let output = args.get(flag + 1).ok_or("expected an output directory")?;
            async_verification::run(std::path::Path::new(output))
        })());
    }
    let flag = args.iter().position(|arg| arg == "--verify-project-scene-list")?;
    Some((|| {
        use me_scene::scene_switch::verify::{OUTPOST, check, check_legacy, prepare, run};
        let output = args.get(flag + 1).ok_or("expected an output directory")?;
        let output = std::path::Path::new(output);
        if args.iter().any(|arg| arg == "--verify-single-render-residency") {
            let steps = me_scene::scene_switch::verify::render::SwitchSteps::from_env()?;
            let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default())?;
            verify_render(&output.join("render/base"), &gpu, false, steps)?;
            return verify_render(&output.join("render/shared"), &gpu, true, steps);
        }
        let project = me_project::Project::open(&prepare(output)?)?;
        let scene = project.scene(None, me_project::Role::Player, true)?;
        check(scene.relative.to_string_lossy().replace('\\', "/") == OUTPOST, "Player startup did not use index 0")?;
        let mut app = crate::load_app(&project.root, Some(&scene.absolute), true)?;
        let script_entry = Some(project.manifest.script_entry.clone());
        let scripts = me_script::ScriptSessionOptions::player(&project.root, script_entry.clone()).with_adapter(me_scene::SceneScriptHost);
        me_scene::scene_switch::begin(&mut app.world, project.scene_list()?.catalog, OUTPOST, scripts, 0);
        crate::begin_player_session(&mut app, &project.root, script_entry)?;
        let result = run(&mut app, &project, output, me_app::App::tick_fixed_once, me_ui_bridge::canvas_replay::verify_scene_list_click);
        crate::end_player_session(&mut app);
        result?;
        check_legacy(output, &project, me_project::Role::Player, |legacy, path| {
            let mut app = crate::load_app(&legacy.root, Some(path), true)?;
            crate::begin_player_session(&mut app, &legacy.root, Some(legacy.manifest.script_entry.clone()))?;
            app.tick_fixed_once();
            crate::end_player_session(&mut app);
            Ok(())
        })?;
        println!("Player scene list / Single checks passed");
        Ok(())
    })())
}

fn verify_render(output: &std::path::Path, gpu: &std::sync::Arc<me_gpu::GpuDevice>, include_shared: bool,
    steps: me_scene::scene_switch::verify::render::SwitchSteps) -> me_scene::scene_switch::verify::Result {
    use me_scene::scene_switch::verify::{OUTPOST, render::{self, Frame, GpuMemory}};
    let limit = gpu.device.limits().max_texture_dimension_2d;
    let project = render::prepare_fixture(output, limit, include_shared)?;
    let scene = project.scene(None, me_project::Role::Player, true)?;
    let mut app = crate::load_app(&project.root, Some(&scene.absolute), true)?;
    let script_entry = Some(project.manifest.script_entry.clone());
    let scripts = me_script::ScriptSessionOptions::player(&project.root, script_entry.clone()).with_adapter(me_scene::SceneScriptHost);
    let catalog = project.scene_list()?.catalog;
    let failure = include_shared.then(|| catalog.resolve(&me_project::SceneAddress::PathOrName("UploadFailure".into())).map(|target| target.guid)).transpose()?;
    me_scene::scene_switch::begin(&mut app.world, catalog, OUTPOST, scripts, 0);
    let [width, height] = render::SIZE;
    let canvas = crate::canvas::PlayerCanvas::new(&mut app, width, height, 1.0, limit)?;
    crate::begin_player_session(&mut app, &project.root, script_entry)?;
    let mut presentation = crate::presentation::Presentation::new(&mut app, gpu.clone(), crate::presentation::HEADLESS_FORMAT, &project.root, None)?;
    app.tick_fixed_once();
    let result = render::run_gpu(&mut app, &mut presentation, output, failure, steps, |presentation, app| {
        let switched = presentation.advance_scene(app)?;
        app.tick_fixed_once();
        Ok(switched)
    }, |presentation, app| {
        canvas.refresh(app);
        let (rgba, _) = presentation.capture(app, gpu, width, height)?;
        let image = image::RgbaImage::from_raw(width, height, rgba).ok_or("invalid Player readback length")?;
        let memory = gpu.device.generate_allocator_report().map(|report| GpuMemory {
            allocated_bytes: report.total_allocated_bytes, reserved_bytes: report.total_reserved_bytes,
        });
        Ok(Frame { image, resident_slots: presentation.scene_renderer().resident_sprite_slots(), memory })
    }, me_ui_bridge::canvas_replay::verify_scene_list_click);
    crate::end_player_session(&mut app);
    result?;
    println!("Player Single render residency checks passed");
    Ok(())
}

pub(crate) fn frame_boundary(world: &mut World) {
    if !world.contains_resource::<me_scene::scene_switch::RenderDrivenSceneSwitch>() { advance_with(world, |_, _| Ok(())); }
}

pub(crate) fn advance_with(world: &mut World, preflight: impl FnOnce(&mut World, &std::path::Path) -> Result<(), String>) -> Option<SceneChangeKind> {
    let prepared_audio = std::cell::Cell::new(None);
    let audio_replacement = std::cell::Cell::new(None);
    let mut preflight = Some(preflight);
    let sync = me_scene::scene_switch::apply_pending_with_loaders(world, me_scene_importer::load_scene_bin, me_scene_importer::load_scene_ron, |world, project, scene, kind| {
        crate::tilemap_capture::preflight(project, scene, world)?;
        crate::presentation::prepare_shared_sprite_parts(world, project)?;
        me_render::sprite_skin::SpriteRigAssets2D::prepare_player(world, project, me_scene::scene_record_id)
            .map_err(|errors| format!("SpriteSkin2D preflight failed: {errors:?}"))?;
        if let Some(check) = preflight.take() { check(world, project)?; }
        if kind == SceneChangeKind::Single { prepared_audio.set(Some(crate::audio_session::prepare_scene(world, project))); }
        Ok(())
    }, |world, _, project, replacement| {
        if let Some(scene) = replacement {
            world.resource_mut::<CanvasRuntime>().reset_interaction();
            if let Err(error) = crate::audio_session::stop_for_scene_replacement(world, project, scene.audio_startup_snapshot) { tracing::error!(%error, "could not reset Player scene mixer"); }
            let prepared = prepared_audio.take().expect("Single scene audio was prepared");
            audio_replacement.set(Some(crate::audio_session::replace_clips(world, project, prepared)));
        }
    }, |world, project, kind| {
        if kind == SceneChangeKind::Single {
            world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.begin_play(world));
            let replacement = audio_replacement.take().expect("Single scene audio was published");
            crate::audio_session::scene_ready(world, project, replacement);
        } else {
            crate::audio_session::sync_world(world, project, None);
        }
    });
    if sync.is_some() { return sync; }
    let audio_replacement = std::cell::Cell::new(None);
    me_scene::scene_switch::advance_async_with_loaders(world, me_scene_importer::load_scene_bin, me_scene_importer::load_scene_ron, |world, project, scene, _kind| {
        crate::tilemap_capture::preflight(project, scene, world)?;
        crate::presentation::prepare_shared_sprite_parts(world, project)?;
        me_render::sprite_skin::SpriteRigAssets2D::prepare_player(world, project, me_scene::scene_record_id)
            .map_err(|errors| format!("SpriteSkin2D preflight failed: {errors:?}"))?;
        if let Some(check) = preflight.take() { check(world, project)?; }
        Ok(())
    }, |world, _, project, replacement| {
        if let Some(scene) = replacement {
            world.resource_mut::<CanvasRuntime>().reset_interaction();
            if let Err(error) = crate::audio_session::stop_for_scene_replacement(world, project, scene.audio_startup_snapshot) { tracing::error!(%error, "could not reset Player scene mixer"); }
            let prepared = crate::audio_session::prepare_scene(world, project);
            audio_replacement.set(Some(crate::audio_session::replace_clips(world, project, prepared)));
        }
    }, |world, project, kind| {
        if kind == SceneChangeKind::Single {
            world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.begin_play(world));
            let replacement = audio_replacement.take().expect("Single scene audio was published");
            crate::audio_session::scene_ready(world, project, replacement);
        } else {
            crate::audio_session::sync_world(world, project, None);
        }
    })
}
