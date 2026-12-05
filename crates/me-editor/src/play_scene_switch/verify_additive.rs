use crate::{compositor::EditorCompositor, state::EditorState};
use me_app::App;
use me_scene::scene_switch::{verify::{Result, check, render::SIZE}, verify_additive::{self, Host}};
use me_script::{SceneSwitchQueue, SceneSwitchTarget};
use serde_json::{Value, json};
use std::{ffi::OsString, path::{Path, PathBuf}};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let flag = args.iter().position(|arg| arg == "--verify-additive-scene")?;
    Some((|| {
        let output = PathBuf::from(args.get(flag + 1).filter(|arg| !arg.to_string_lossy().starts_with("--")).ok_or("expected an output directory")?);
        std::thread::Builder::new().name("editor-additive-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || run(&output).map_err(|error| error.to_string()))?.join().map_err(|_| "Editor additive verification thread panicked")?.map_err(Into::into)
    })())
}

fn run(output: &Path) -> Result {
    let (mut host, project) = verify_additive::prepare_host("editor", output, || start(output))?;
    let result = verify_additive::run(&mut host, "editor", &project, output);
    if host.state.is_playing { host.state.exit_play_mode(&mut host.app); }
    std::fs::write(output.join("editor-additive-rollback.json"), serde_json::to_vec_pretty(&host.rollback)?)?;
    result?;
    println!("Editor additive scene checks passed");
    Ok(())
}

fn start(output: &Path) -> Result<(EditorHost, me_project::Project)> {
    let project = verify_additive::prepare(output)?;
    let scene = project.scene(None, me_project::Role::Editor, true)?;
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(project.root.clone(), project.assets.clone());
    state.open_scene_document(&scene.absolute, &mut app)?;
    state.spawn_gameobject("empty", None, &mut app);
    let selected = state.selected.ok_or("unsaved object was not selected")?;
    state.spawn_gameobject("empty", None, &mut app);
    check(state.undo(&mut app).is_some(), "failed to seed edit Redo history")?;
    state.select_entity(Some(selected), &app);
    let edit_before = edit_state(&mut app, &state)?;
    check(state.scene_dirty, "expected an unsaved edit before Play")?;
    let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default())?;
    app.world.insert_resource(crate::script_ui::AdditiveProbeReadsScriptLogs);
    state.enter_play_mode(&mut app);
    check(state.is_playing, "Editor did not enter Play")?;
    app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    let compositor = EditorCompositor::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    Ok((EditorHost { app, state, compositor, edit_before, rollback: None }, project))
}

struct EditorHost {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
    edit_before: Value,
    rollback: Option<Value>,
}

impl EditorHost {
    fn capture(&mut self) -> Result<image::RgbaImage> {
        let [width, height] = SIZE;
        let slot = me_ui::UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
        let image = self.compositor.capture_game(&mut self.app, &mut self.state, slot)?;
        check(image.dimensions() == (width, height), "Editor additive capture size mismatch")?;
        Ok(image)
    }

    fn reject_staged_change(&mut self) -> Result<Vec<(u16, u64)>> {
        let image = self.capture()?;
        let slots = self.compositor.scene_renderer.resident_sprite_slots();
        let mut injected = false;
        let changed = self.compositor.canvas.advance_scene_with(&mut self.app, &mut self.state, &mut self.compositor.scene_renderer, || {
            injected = true;
            Err("injected Editor additive staged texture failure".into())
        });
        check(injected && !changed, "Editor did not reject the staged scene transaction")?;
        check(image == self.capture()?, "failed preflight changed the live composite frame")?;
        check(slots == self.compositor.scene_renderer.resident_sprite_slots(), "failed preflight changed live GPU texture handles")?;
        Ok(slots)
    }
}

impl Host for EditorHost {
    fn app(&mut self) -> &mut App { &mut self.app }

    fn step(&mut self, inject_preflight_failure: bool) -> Result {
        if inject_preflight_failure {
            self.reject_staged_change()?;
        } else {
            self.compositor.canvas.advance_scene(&mut self.app, &mut self.state, &mut self.compositor.scene_renderer);
        }
        self.app.tick_fixed_once();
        Ok(())
    }

    fn residency(&mut self) -> Result<Value> {
        self.capture()?;
        Ok(json!(self.compositor.scene_renderer.resident_sprite_slots()))
    }

    fn stop(&mut self) -> Result<Option<Value>> {
        let mut queue = self.app.world.resource_mut::<SceneSwitchQueue>();
        let main_path = queue.current.path.clone();
        let additive_path = queue.additive.as_ref().ok_or("missing additive scene before Stop")?.path.clone();
        check(queue.request(SceneSwitchTarget::UnloadAdditive), "Editor did not accept the rollback probe request")?;
        let runtime_slots = self.reject_staged_change()?;
        let queue = self.app.world.resource::<SceneSwitchQueue>();
        check(queue.current.path == main_path && queue.additive.as_ref().is_some_and(|scene| scene.path == additive_path), "failed unload changed the active scenes")?;
        let diagnostic = queue.last_error.as_ref().ok_or("missing staged unload diagnostic")?;
        check(diagnostic.code == "SceneCorruptOrUnsupported", "staged unload returned an unexpected diagnostic")?;
        self.rollback = Some(json!({ "case": "A4", "main": main_path, "additive": additive_path,
            "diagnostic": diagnostic.code, "identicalFrame": true, "preservedSlots": runtime_slots }));
        let runtime_entities: Vec<_> = self.app.world.query_filtered::<me_ecs::Entity, me_ecs::With<me_ecs::LocalTransform>>().iter(&self.app.world).collect();
        self.state.exit_play_mode(&mut self.app);
        check(!self.state.is_playing && !self.app.world.contains_resource::<SceneSwitchQueue>(), "Stop retained the Play scene session")?;
        check(runtime_entities.into_iter().all(|entity| self.app.world.get_entity(entity).is_err()), "Stop retained runtime entities")?;
        self.compositor.canvas.sync_mask_assets(&mut self.app, &mut self.state, &mut self.compositor.scene_renderer);
        check(self.compositor.scene_renderer.resident_sprite_slots().iter().all(|slot| !runtime_slots.contains(slot)), "Stop retained runtime texture handles")?;
        let edit_after = edit_state(&mut self.app, &self.state)?;
        Ok(Some(json!({ "editBefore": self.edit_before, "editAfter": edit_after })))
    }
}

fn edit_state(app: &mut App, state: &EditorState) -> Result<Value> {
    let scene = me_scene::capture_scene_document(&mut app.world, "EditWorldBackup");
    let snapshot = blake3::hash(ron::to_string(&scene)?.as_bytes()).to_hex().to_string();
    let path = state.active_scene_path.as_ref().ok_or("missing active edit document")?;
    let document = path.strip_prefix(&state.project_root)?.to_string_lossy().replace('\\', "/");
    let selected = state.selected.and_then(|entity| me_scene::scene_record_id(&app.world, entity));
    let history = app.world.resource::<me_scene::TransactionLog>();
    Ok(json!({ "document": document, "dirty": state.scene_dirty, "selected": selected,
        "undoDepth": history.undo_len(), "redoDepth": history.redo_len(),
        "undoRecords": history.undo_labels(), "redoRecords": history.redo_labels(), "snapshot": snapshot }))
}
