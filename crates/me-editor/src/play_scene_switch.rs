use me_ecs::World;
use me_scene::scene_switch::{self, SceneChangeKind};
use me_ui_bridge::CanvasRuntime;

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) mod verify_additive;

pub(crate) fn begin(state: &mut crate::state::EditorState, world: &mut World, project: &me_project::Project, scripts: &me_script::ScriptSessionOptions) {
    match project.scene_list() {
        Ok(list) => {
            let mut runtime_scripts = scripts.clone();
            runtime_scripts.project_root = project.root.clone();
            let path = match state.active_scene_path.as_deref() {
                Some(path) => path.strip_prefix(&project.root).or_else(|_| path.strip_prefix(&state.project_root)).ok(),
                None => state.scene_document.legacy_scene_source.as_deref().and_then(|path| path.strip_prefix(&project.root).ok()),
            }.map(|path| path.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            me_scene::scene_switch::begin(world, list.catalog, &path, runtime_scripts, state.asset_index_revision);
        }
        Err(error) => state.log("ERR", error.to_string()),
    }
}

#[cfg(test)]
#[test]
fn play_scene_identity_distinguishes_imported_native_unsaved_and_external_scenes() {
    let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
    let root = stage.path().join("project");
    let assets = root.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::write(root.join(me_project::PROJECT_FILE), r#"(name: "Scene identity", engine_version: "2.0.0", startup_scene: "assets/Main.mscene")"#).unwrap();
    std::fs::write(assets.join("Main.mscene"), r#"{"world":{"entities":[]}}"#).unwrap();
    let project = me_project::Project::open(&root).unwrap();
    let mut state = crate::state::EditorState::for_project(project.root.clone(), project.assets.clone());
    let scripts = me_script::ScriptSessionOptions::editor(&project.root, None);
    let legacy = project.assets.join("Main.mscene");
    let standalone = project.assets.join("Exterior.mscene");
    let native = project.assets.join("Native.mscene.ron");
    let external = stage.path().canonicalize().unwrap().join("External.mscene");
    for (document, source, expected_name, expected_path, expected_index) in [
        (None, Some(legacy.clone()), "Main", "assets/Main.mscene", Some(0)),
        (None, Some(standalone), "Exterior", "assets/Exterior.mscene", None),
        (Some(native), Some(legacy), "Native", "assets/Native.mscene.ron", None),
        (None, None, "", "", None),
        (None, Some(external), "", "", None),
    ] {
        state.active_scene_path = document.clone();
        state.scene_document.legacy_scene_source = source.clone();
        let mut world = World::new();
        begin(&mut state, &mut world, &project, &scripts);
        let current = &world.resource::<me_script::SceneSwitchQueue>().current;
        assert_eq!(current.name, expected_name);
        assert_eq!(current.path, expected_path);
        assert_eq!(current.build_index, expected_index);
        assert_eq!(state.active_scene_path, document);
        assert_eq!(state.scene_document.legacy_scene_source, source);
    }
}

#[cfg(any(test, feature = "qa-harness"))]
pub(crate) fn run_if_requested(args: &[std::ffi::OsString]) -> Option<me_scene::scene_switch::verify::Result> {
    let flag = args.iter().position(|arg| arg == "--verify-project-scene-list")?;
    Some((|| {
        let output = std::path::PathBuf::from(args.get(flag + 1).filter(|arg| !arg.to_string_lossy().starts_with("--")).ok_or("expected an output directory")?);
        let render = args.iter().any(|arg| arg == "--verify-single-render-residency");
        std::thread::Builder::new().name("editor-single-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify_single(&output, render).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Editor Single verification thread panicked")?.map_err(Into::into)
    })())
}

#[cfg(any(test, feature = "qa-harness"))]
fn verify_single(output: &std::path::Path, render: bool) -> me_scene::scene_switch::verify::Result {
    (|| {
        use me_scene::scene_switch::verify::{OUTPOST, check, check_legacy, prepare, run};
        if render {
            let steps = me_scene::scene_switch::verify::render::SwitchSteps::from_env()?;
            let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default())?;
            verify_render(&output.join("render/base"), &gpu, false, steps)?;
            return verify_render(&output.join("render/shared"), &gpu, true, steps);
        }
        let project = me_project::Project::open(&prepare(output)?)?;
        let scene = project.scene(None, me_project::Role::Editor, true)?;
        check(scene.relative.to_string_lossy().replace('\\', "/") == OUTPOST, "Editor startup did not use index 0")?;
        let mut app = crate::build_editor_app(true);
        let mut state = crate::state::EditorState::for_project(project.root.clone(), project.assets.clone());
        state.open_scene_document(&scene.absolute, &mut app)?;
        state.spawn_gameobject("empty", None, &mut app);
        let name = state.selected.and_then(|entity| app.world.get::<me_scene::SceneName>(entity))
            .ok_or("unsaved object was not selected")?.0.clone();
        let history = app.world.resource::<me_scene::TransactionLog>().undo_len();
        state.enter_play_mode(&mut app);
        check(state.is_playing, "Editor did not enter Play")?;
        let edit_path = state.active_scene_path.clone();
        run(&mut app, &project, output, me_app::App::tick_fixed_once, me_ui_bridge::canvas_replay::verify_scene_list_click)?;
        state.exit_play_mode(&mut app);
        check(!state.is_playing && state.scene_dirty, "Stop lost the unsaved edit state")?;
        check(state.active_scene_path == edit_path, "Stop changed the active edit document")?;
        check(app.world.resource::<me_scene::TransactionLog>().undo_len() == history, "Stop changed Undo history")?;
        check(state.selected.and_then(|entity| app.world.get::<me_scene::SceneName>(entity)).is_some_and(|entry| entry.0 == name), "Stop lost the selected edit object")?;
        check(!app.world.query::<&me_scene::SceneName>().iter(&app.world).any(|entry| entry.0 == "Sanctum"), "Stop retained runtime content")?;
        std::fs::write(output.join("editor-stop.json"), serde_json::to_vec_pretty(&serde_json::json!({
            "edit_document": edit_path, "dirty": state.scene_dirty, "undo_depth": history, "selected": name, "sanctum_remaining": false
        }))?)?;
        check_legacy(output, &project, me_project::Role::Editor, |legacy, path| {
            let mut app = crate::build_editor_app(true);
            let mut state = crate::state::EditorState::for_project(legacy.root.clone(), legacy.assets.clone());
            state.open_scene_document(path, &mut app)?;
            state.enter_play_mode(&mut app);
            check(state.is_playing, "legacy Editor did not enter Play")?;
            state.exit_play_mode(&mut app);
            Ok(())
        })?;
        verify_startup_variants(output)?;
        println!("Editor scene list / Single / Stop checks passed");
        Ok(())
    })()
}

#[cfg(any(test, feature = "qa-harness"))]
fn verify_startup_variants(output: &std::path::Path) -> me_scene::scene_switch::verify::Result {
    use me_project::{PROJECT_FILE, Project, Role, atomic_ron};
    use me_scene::scene_switch::verify::{OUTPOST, check, prepare};
    const SANCTUM: &str = "assets/scenes/Sanctum.mscene.ron";
    let legacy_root = prepare(&output.join("legacy-catalog"))?;
    let mut legacy = Project::open(&legacy_root)?.manifest;
    legacy.sync_scene_startup();
    legacy.scenes = None;
    atomic_ron(&legacy_root.join(PROJECT_FILE), &legacy, true)?;
    let legacy = Project::open(&legacy_root)?;
    let catalog = legacy.scene_list()?.catalog;
    check(legacy.manifest.scenes.is_none() && catalog.enabled().len() == 1 && catalog.startup()?.path == OUTPOST,
        "legacy manifest did not derive a single Outpost entry")?;

    let root = prepare(&output.join("reordered"))?;
    let path = root.join(PROJECT_FILE);
    let mut manifest = Project::open(&root)?.manifest;
    manifest.sync_scene_startup();
    check(manifest.startup_scene == OUTPOST, "initial startup did not synchronize to Outpost")?;
    atomic_ron(&path, &manifest, true)?;
    let mut manifest = Project::open(&root)?.manifest;
    let entries = manifest.scenes.as_mut().ok_or("missing scene list")?;
    let index = entries.iter().position(|entry| entry.path == SANCTUM).ok_or("missing Sanctum scene")?;
    let sanctum = entries.remove(index);
    entries.insert(0, sanctum);
    manifest.sync_scene_startup();
    atomic_ron(&path, &manifest, true)?;
    let saved = Project::open(&root)?;
    let list = saved.scene_list()?;
    let scene = saved.scene(None, Role::Editor, true)?;
    check(saved.manifest.startup_scene == SANCTUM && list.catalog.startup()?.path == SANCTUM
        && scene.relative.to_string_lossy().replace('\\', "/") == SANCTUM, "saved reorder did not synchronize Sanctum startup")
}

#[cfg(any(test, feature = "qa-harness"))]
fn verify_render(output: &std::path::Path, gpu: &std::sync::Arc<me_gpu::GpuDevice>, include_shared: bool,
    steps: me_scene::scene_switch::verify::render::SwitchSteps) -> me_scene::scene_switch::verify::Result {
    use me_scene::scene_switch::verify::{check, render::{self, Frame, GpuMemory}};
    let project = render::prepare_fixture(output, gpu.device.limits().max_texture_dimension_2d, include_shared)?;
    let scene = project.scene(None, me_project::Role::Editor, true)?;
    let catalog = project.scene_list()?.catalog;
    let failure = include_shared.then(|| catalog.resolve(&me_project::SceneAddress::PathOrName("UploadFailure".into())).map(|target| target.guid)).transpose()?;
    let mut app = crate::build_editor_app(true);
    let mut state = crate::state::EditorState::for_project(project.root.clone(), project.assets.clone());
    state.open_scene_document(&scene.absolute, &mut app)?;
    state.enter_play_mode(&mut app);
    check(state.is_playing, "Editor did not enter Play")?;
    app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    let compositor = crate::compositor::EditorCompositor::new(gpu.clone(), me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    let [width, height] = render::SIZE;
    let slot = me_ui::UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
    let mut host = (compositor, state);
    app.tick_fixed_once();
    let result = render::run_gpu(&mut app, &mut host, output, failure, steps, |(compositor, state), app| {
        let switched = compositor.canvas.advance_scene(app, state, &mut compositor.scene_renderer);
        app.tick_fixed_once();
        Ok(switched)
    }, |(compositor, state), app| {
        let image = compositor.capture_game(app, state, slot)?;
        check(image.dimensions() == (width, height), "Editor capture size does not match the Single fixture")?;
        let memory = gpu.device.generate_allocator_report().map(|report| GpuMemory {
            allocated_bytes: report.total_allocated_bytes, reserved_bytes: report.total_reserved_bytes,
        });
        Ok(Frame { image, resident_slots: compositor.scene_renderer.resident_sprite_slots(), memory })
    }, me_ui_bridge::canvas_replay::verify_scene_list_click);
    host.1.exit_play_mode(&mut app);
    result?;
    println!("Editor Single render residency checks passed");
    Ok(())
}

pub(crate) fn frame_boundary(world: &mut World) {
    me_script::ScriptSceneGizmos::begin_frame(world);
    if !world.contains_resource::<me_scene::scene_switch::RenderDrivenSceneSwitch>() { advance_with(world, |_, _| Ok(())); }
}

pub(crate) fn advance_with(world: &mut World, preflight: impl FnOnce(&mut World, &std::path::Path) -> Result<(), String>) -> Option<SceneChangeKind> {
    use crate::state::audio::production::{prepare_scene_clips, scene_clip_refs};
    let clips = std::cell::Cell::new(Vec::new());
    scene_switch::apply_pending_with_loaders(world, me_scene_importer::load_scene_bin, me_scene_importer::load_scene_ron, |scratch, project, _, _| {
        preflight(scratch, project)?;
        clips.set(scene_clip_refs(scratch));
        Ok(())
    }, |world, kind, project, replacement| {
        if let Some(scene) = replacement {
            world.resource_mut::<CanvasRuntime>().reset_interaction();
            me_audio::stop_all_scene_voices(world);
            if let Some(mut audio) = world.get_non_send_mut::<me_audio::AudioEngine>()
                && let Err(error) = audio.reset_mixer_for_scene(scene.audio_startup_snapshot) {
                tracing::error!(%error, "could not reset Editor scene mixer");
            }
        }
        // The previous scripts have finished. Publish the new audio before onAwake.
        for error in prepare_scene_clips(world, project, &clips.take(), kind != SceneChangeKind::AdditiveUnload) {
            tracing::warn!(%error, "could not mount Editor scene audio");
        }
        world.remove_resource::<crate::game_input::GameParticleDrawFrame3D>();
    }, |world, _, kind| {
        if kind != SceneChangeKind::Single { return; }
        world.resource_scope(|world, mut canvas: me_ecs::Mut<CanvasRuntime>| canvas.begin_play(world));
        for mut timeline in world.query::<&mut me_anim::TimelinePlayer>().iter_mut(world) { timeline.playing = true; }
    })
}
