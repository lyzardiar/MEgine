use super::*;

pub(super) fn focus_file(state: &mut EditorState) {
    state.external_projects.focus("Menu_File");
    state.hovered = "Menu_File".into();
}

pub(crate) fn command(name: &str, state: &mut EditorState, app: &mut App) -> bool {
    let routed = state.external_projects.routed();
    if !routed && !matches!(name, OPEN_NATIVE | OPEN_EXTERNAL | PREFERENCES) { return false; }
    if !routed {
        state.close_menus();
        state.release_game_input();
        state.flush_game_pointer(app);
    }
    input::command(name, state, app);
    true
}

pub(crate) fn open_cli(state: &mut EditorState, root: &Path, scene_path: Option<&str>, engine: Option<&Path>) -> Result<(), String> {
    let root = std::path::absolute(root).map_err(|error| error.to_string())?;
    let mut registry = Registry::memory();
    registry.set_enabled("cocos.creator", true)?;
    if let Some(engine) = engine { registry.set_creator_engine(engine)?; }
    let mut ui = State::with_registry(registry);
    ui.start_open(root);
    ui.startup_scene_path = scene_path.map(|path| path.replace('\\', "/"));
    state.external_projects = ui;
    Ok(())
}

pub(crate) fn browse_directory(window: &Window) -> Result<Option<PathBuf>, String> {
    native::browse(window, Folder::Native)
}

pub(super) fn poll_effect(state: &mut EditorState, window: Option<&Window>) -> Option<native::Replacement> {
    if crate::scene_leave::blocking(state) { return None; }
    state.external_projects.poll();
    let effect = state.external_projects.effect.take()?;
    match effect {
        Effect::Native(root) => return native::prepare(state, &root, window.is_none()),
        Effect::Browse(kind) => {
            if let Some(window) = window {
                match native::browse(window, kind) {
                    Ok(Some(path)) => state.external_projects.set_folder_path(path.to_string_lossy().into_owned()),
                    Ok(None) => {}
                    Err(error) => {
                        state.external_projects.clear_folder_error();
                        state.external_projects.error = Some(error);
                    }
                }
            }
        }
        Effect::Copy(value) => {
            if let Some(window) = window { me_platform::clipboard::write(window, &value); }
        }
        Effect::Paste => {
            if let Some(value) = window.and_then(me_platform::clipboard::read) { text(state, &value); }
        }
    }
    None
}

pub(crate) fn poll_window(runner: &mut crate::NativeEditorRunner, event_loop: &winit::event_loop::ActiveEventLoop) {
    // Creator may take minutes to import a large project. Its worker wakes
    // the event loop on completion, with no continuous drawing while idle.
    if let (Some(link),Some(window)) = (&mut runner.editor_state.external_projects.link,&runner.window) {
        link.window = Arc::downgrade(window);
    }
    let Some(mut next) = poll_effect(&mut runner.editor_state, runner.window.as_deref()) else { return; };
    crate::scene_recovery::bind_native(&mut next.state);
    next.state.gpu_label = runner.editor_state.gpu_label.clone();
    if let (Some(gpu), Some(config)) = (&runner.gpu, &runner.config) {
        let preparation = next.scene.as_deref().and_then(|path| {
            let cap = next.app.world.get_resource::<me_render::RenderPipelineAsset>().copied().unwrap_or_default().max_texture_size;
            crate::asset_import::LegacyStartupPreparation::start(&next.state.project_root, path, gpu, cap)
        });
        let mut compositor = crate::compositor::EditorCompositor::with_initial_material_plan(Arc::clone(gpu), config.format, preparation.as_ref().and_then(crate::asset_import::LegacyStartupPreparation::texture_plan));
        next.state.finish_native_startup_assets();
        next.state.set_mask_checks(&mut next.app, true);
        if let Some(path) = next.scene && let Err(error) = next.state.load_launch_scene_with_preparation(&path, false, &mut next.app, Some(&mut compositor.scene_renderer), preparation) {
            if !crate::scene_recovery::allow_launch_failure(&mut next.state, &error) {
                native::reject_open(&mut runner.editor_state.external_projects, &next.state.project_root, me_project::ProjectError::at("SceneCorruptOrUnsupported", &path, error));
                return;
            }
        }
        next.state.apply_camera_to_world(&mut next.app);
        next.state.mesh_registry_snapshot = compositor.scene_renderer.all_meshes().to_vec();
        if let Some(window) = &runner.window { compositor.set_map_wake(crate::NativeEditorRunner::background_redraw(window)); }
        runner.compositor = Some(compositor);
    }
    runner.editor_state.external_projects.close();
    next.state.external_projects.preferences = std::mem::take(&mut runner.editor_state.external_projects.preferences);
    next.state.external_projects.preferences.end();
    next.state.set_scene_recovery_interval(next.state.external_projects.preferences.interval());
    if let (Some(window), Some(gpu)) = (&runner.window, &runner.gpu) {
        next.state.font_watcher.enable_background(crate::NativeEditorRunner::background_redraw(window));
        next.app.world.insert_resource(crate::game_input::GameViewportMetrics {
            texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: next.state.ui_scale_factor,
        });
        next.state.sync_game_layout(&mut next.app);
        next.state.game_window_focus(&mut next.app, window.has_focus());
    }
    crate::scene_recovery::clear(&mut runner.editor_state);
    next.state.code.diagnostics_redraw = runner.editor_state.code.diagnostics_redraw.take();
    runner.editor_state = next.state;
    runner.app = next.app;
    runner.startup_reporter = next.reporter;
    runner.last_tree = None;
    runner.controls = crate::controls::EditorInputController::default();
    runner.editor_touch = None;
    runner.cursor_phys = (0.0, 0.0);
    runner.docks = Default::default();
    runner.reconcile_docks(event_loop);
}

pub(crate) fn render_window(runner: &mut crate::NativeEditorRunner) -> bool {
    if !runner.editor_state.external_projects.active() {
        if let Some(compositor) = &mut runner.compositor { compositor.set_external_frame(None); }
        return false;
    }
    if let (Some(window), Some(gpu), Some(surface), Some(config), Some(compositor)) =
        (&runner.window, &runner.gpu, &mut runner.surface, &runner.config, &mut runner.compositor)
    {
        let size = window.inner_size();
        if size.width != 0 && size.height != 0 && !window.is_minimized().unwrap_or(false)
            && let Some(tree) = workspace(&mut runner.app, &runner.editor_state, config.width as f32, config.height as f32)
        {
            let paint = compositor.collect_ui_paint(&tree);
            compositor.prepare_color_wheel(&runner.app, &runner.editor_state, &paint);
            compositor.set_external_frame(runner.editor_state.external_projects.frame().map(|(_, pixels)| pixels));
            let presented = if let (Some(frame), _) = crate::native_dock::acquire_frame(gpu, window, surface, config, &mut runner.primary_acquire_retry, None) {
                let target = frame.texture.create_view(&Default::default());
                compositor.render_frame(&[], Default::default(), false, &paint, &target, [config.width, config.height]);
                gpu.queue.present(frame);
                true
            } else { false };
            runner.last_tree = Some(tree);
            if (runner.editor_state.external_projects.pending_redraw(presented) || runner.editor_state.player_build.running()) && runner.primary_acquire_retry.can_acquire(std::time::Instant::now()) {
                window.request_redraw();
            }
        }
    }
    runner.last_frame_instant = std::time::Instant::now();
    runner.editor_state.play_clock = None;
    runner.sync_game_text_window();
    true
}

pub(crate) fn schedule_native(state: &mut EditorState, root: PathBuf) {
    state.external_projects.effect = Some(Effect::Native(root));
}

pub(super) fn native_preflight(path: &Path, state: &mut EditorState, app: &mut App) {
    let project = me_project::Project::open(path).and_then(|project| {
        if let Err(error) = project.scene(None, me_project::Role::Editor, false)
            && !crate::scene_recovery::allows_missing_startup(&project.root, &error)
        { return Err(error); }
        Ok(project)
    });
    match project {
        Ok(project) if me_project::same_directory(&project.root, &state.project_root) => {
            state.external_projects.close();
            focus_file(state);
        }
        Ok(project) => crate::scene_leave::request(crate::scene_leave::Action::Project(project.root), state, app, None),
        Err(error) => native::reject_open(&mut state.external_projects, path, error),
    }
}
