use crate::{compositor::EditorCompositor, state::EditorState};
use me_app::App;
use me_scene::scene_switch::{verify::{Result, check, render::SIZE}, verify_additive::{self, Host}};
use serde_json::{Value, json};
use std::{ffi::OsString, path::Path};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let flag = args.iter().position(|arg| arg == "--verify-additive-scene")?;
    Some((|| run(Path::new(args.get(flag + 1).ok_or("expected an output directory")?)))())
}

fn run(output: &Path) -> Result {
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
    state.enter_play_mode(&mut app);
    check(state.is_playing, "Editor did not enter Play")?;
    app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    let gpu = me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default())?;
    let compositor = EditorCompositor::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut host = EditorHost { app, state, compositor, edit_before };
    let result = verify_additive::run(&mut host, "editor", &project, output);
    if host.state.is_playing { host.state.exit_play_mode(&mut host.app); }
    result?;
    println!("Editor additive scene checks passed");
    Ok(())
}

struct EditorHost {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
    edit_before: Value,
}

impl EditorHost {
    fn capture(&mut self) -> Result<image::RgbaImage> {
        let [width, height] = SIZE;
        let slot = me_ui::UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
        let image = self.compositor.capture_game(&mut self.app, &mut self.state, slot)?;
        check(image.dimensions() == (width, height), "Editor additive capture size mismatch")?;
        Ok(image)
    }
}

impl Host for EditorHost {
    fn app(&mut self) -> &mut App { &mut self.app }

    fn step(&mut self, inject_preflight_failure: bool) -> Result {
        let before = if inject_preflight_failure { Some((self.capture()?, self.compositor.scene_renderer.resident_sprite_slots())) } else { None };
        let mut injected = false;
        let changed = self.compositor.canvas.advance_scene_with(&mut self.app, &mut self.state, &mut self.compositor.scene_renderer, || {
            if !inject_preflight_failure { return Ok(()); }
            injected = true;
            Err("injected Editor additive staged texture failure".into())
        });
        if let Some((image, slots)) = before {
            check(injected && !changed, "Editor did not reject the staged scene transaction")?;
            check(slots == self.compositor.scene_renderer.resident_sprite_slots(), "failed preflight changed live GPU texture handles")?;
            check(image == self.capture()?, "failed preflight changed the live composite frame")?;
        }
        self.app.tick_fixed_once();
        Ok(())
    }

    fn residency(&mut self) -> Result<Value> {
        self.capture()?;
        Ok(json!(self.compositor.scene_renderer.resident_sprite_slots()))
    }

    fn stop(&mut self) -> Result<Option<Value>> {
        let runtime_entities: Vec<_> = self.app.world.query_filtered::<me_ecs::Entity, me_ecs::With<me_ecs::LocalTransform>>().iter(&self.app.world).collect();
        let runtime_slots = self.compositor.scene_renderer.resident_sprite_slots();
        self.state.exit_play_mode(&mut self.app);
        check(!self.state.is_playing && !self.app.world.contains_resource::<me_script::SceneSwitchQueue>(), "Stop retained the Play scene session")?;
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
