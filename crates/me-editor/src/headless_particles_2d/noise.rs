//! Editor Play and authored preview evidence for fixed-step particle noise.

mod inspector_frames;
mod shared;

use crate::{compositor::EditorCompositor, inspector_particle_2d as inspector, keyboard::EditorKeyInput,
    particle_preview::{self, Playback}, state::{EditorLayout, EditorState}};
use me_app::{App, Time};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_scene::TransactionLog;
use me_ui::{DockNode, DockTab, UiRect, UiStyle, UiTree, WidgetKind, paint::{PaintOutput, ViewportSlotRect}};
use me_vfx::{ParticleNoise2D, ParticleSystem2D};
use serde_json::{Value, json};
use shared::{COOKED, LEGACY, LEGACY45, PROJECT, Result, SCENE, STEP, close, entity, require};
use std::{fs, path::Path, time::{Duration, Instant}};
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

pub(super) fn run(output: &Path) -> Result {
    let output = std::path::absolute(output)?;
    let artifacts = std::env::current_dir()?.join("tmp/docs-artifacts");
    require(output.starts_with(&artifacts) && output != artifacts && !output.components().any(|part| part == std::path::Component::ParentDir),
        "particle noise evidence output must be under tmp/docs-artifacts")?;
    fs::create_dir_all(&output)?;
    let output = output.canonicalize()?;
    require(output.starts_with(artifacts.canonicalize()?), "particle noise evidence resolved outside tmp/docs-artifacts")?;
    let project = output.join("project");
    crate::headless_canvas::copy_fixture(Path::new(PROJECT), &project)?;
    for (variable, relative) in [("ME_PARTICLE_NOISE_LEGACY_WITNESS", LEGACY), ("ME_PARTICLE_NOISE_INTERPOLATION_WITNESS", LEGACY45)] {
        if let Some(witness) = std::env::var_os(variable) {
            let target = project.join(relative);
            fs::create_dir_all(target.parent().ok_or("missing legacy witness directory")?)?;
            fs::copy(witness, target)?;
        }
    }
    let source = me_scene_importer::load_scene_ron(&project.join(SCENE))?;
    me_scene::save_scene_bin(&project.join(COOKED), &source)?;
    require(fs::read(project.join(COOKED))?.starts_with(shared::current_magic().as_bytes()), "particle noise Cook archive must use the current MSCENE version")?;
    require(me_scene_importer::load_scene_bin(&project.join(COOKED))? == source, "Cook archive roundtrip changed author data")?;
    shared::verify(&project, SCENE, &output.join("editor-noise.json"), "Editor", |relative| {
        let (mut state, mut app) = open(&project, relative)?;
        state.enter_play_mode(&mut app);
        require(state.is_playing, "Editor could not open Particle Noise Play session")?;
        Ok(app)
    }, |receipt| authoring(&project, &output, receipt))
}

fn open(root: &Path, relative: &str) -> Result<(EditorState, App)> {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.to_owned(), root.join("assets"));
    state.apply_layout(EditorLayout::Default);
    state.game_maximize_on_play = false;
    state.open_scene_document(&root.join(relative), &mut app)?;
    app.world.resource_mut::<Time>().fixed_dt = STEP;
    Ok((state, app))
}

fn narrow(state: &EditorState, app: &App, emitter: me_ecs::Entity, enabled: bool) -> Result<Value> {
    let mut tree = UiTree::new();
    let root = tree.spawn("Inspector", WidgetKind::Panel, UiStyle { width:Some(200.0), ..Default::default() });
    tree.set_root(root);
    inspector::build(&mut tree, app, state, root, emitter, 200.0);
    tree.compute_layout(200.0, 1500.0);
    let mut rows = Vec::new();
    let mut bottom = 0.0;
    for field in ["strength","frequency","seed"] {
        let id = format!("Particle2DField_noise.{field}");
        let node = tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).ok_or_else(|| format!("missing Noise {field} input"))?;
        let rect = node.computed_rect;
        require(rect.x >= 0.0 && rect.x + rect.width <= 200.01 && rect.width >= 150.0 && rect.y >= bottom && rect.height >= 23.0,
            format!("Noise {field} narrow input invalid: {rect:?}"))?;
        require(matches!(node.kind, WidgetKind::Panel) != enabled, format!("Noise {field} lock state incorrect"))?;
        bottom = rect.y + rect.height;
        rows.push(json!({"id":id,"rect":[rect.x,rect.y,rect.width,rect.height],"enabled":enabled}));
    }
    Ok(json!({"width":200,"fields":rows}))
}

fn field(state: &mut EditorState, app: &mut App, name: &str, value: &str, key: KeyCode) -> Result {
    draft(state, app, name, value)?;
    require(inspector::key(key, false, false, false, state, app), format!("Noise {name} did not consume {key:?}"))
}

fn draft(state: &mut EditorState, app: &mut App, name: &str, value: &str) -> Result {
    require(inspector::handle(&format!("Particle2DField_noise.{name}"), state, app), format!("unknown Noise {name} field"))?;
    crate::keyboard::push_text(state, value);
    Ok(())
}

pub(super) fn control(state: &mut EditorState, app: &mut App, id: &str) -> Result {
    let tree = crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), app, state, 880.0, 640.0);
    let rect = crate::controls_ctx::find_named_rect(&tree, id).ok_or_else(|| format!("missing {id}"))?;
    let point = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
    require(crate::controls_ctx::hover_name(&tree, point[0], point[1]) == id, format!("{id} hit target clipped"))?;
    require(particle_preview::input::pointer(state, app, &tree, point, MouseButton::Left, ElementState::Pressed), format!("{id} did not consume pointer"))?;
    particle_preview::input::pointer(state, app, &tree, point, MouseButton::Left, ElementState::Released);
    Ok(())
}

pub(super) fn seek(state: &mut EditorState, app: &mut App, frame: u64) -> Result {
    control(state, app, "ParticlePreviewFrame")?;
    let value = frame.to_string();
    for (code, text) in [(KeyCode::Digit1,Some(value.as_str())),(KeyCode::Enter,None)] {
        require(particle_preview::input::key(state, EditorKeyInput { code:Some(code), pressed:true, repeat:false, text }, [false;3]),
            format!("preview scrub did not consume {code:?}"))?;
    }
    Ok(())
}

pub(super) fn scrub(state: &mut EditorState, app: &mut App, now: Instant, frame: u64) -> Result {
    seek(state, app, frame)?;
    for _ in 0..8 {
        particle_preview::sync(state, app, now);
        if state.particle_preview.playback() == Playback::Paused && state.particle_preview.frame() == frame { return Ok(()); }
    }
    Err(format!("preview failed to scrub to F{frame}").into())
}

fn authoring(project: &Path, output: &Path, receipt: &mut Value) -> Result {
    let author = "assets/scenes/Authoring.mscene.ron";
    fs::copy(project.join(SCENE), project.join(author))?;
    let (mut state, mut app) = open(project, author)?;
    let emitter = entity(&mut app, "Seed3")?;
    state.select_entity(Some(emitter), &app);
    inspector::handle("Particle2DFoldNoise", &mut state, &mut app);
    let before = narrow(&state, &app, emitter, true)?;
    let depth = |app: &App| app.world.resource::<TransactionLog>().undo_len();
    let noise = |app: &App, emitter| -> ParticleNoise2D { app.world.get::<ParticleSystem2D>(emitter).unwrap().noise };
    let baseline = noise(&app, emitter);
    let initial_depth = depth(&app);
    let mut viewport = PreviewCapture::new()?;
    let mut capture = inspector_frames::Capture::new(&viewport.gpu, output, &mut state);
    field(&mut state, &mut app, "seed", "4294967295", KeyCode::Enter)?;
    draft(&mut state, &mut app, "frequency", "2.5")?;
    require(noise(&app, emitter).frequency == baseline.frequency && depth(&app) == initial_depth + 1, "Noise frequency draft published before Enter")?;
    capture.frame(&mut viewport, &mut state, &mut app, "inspector-frequency-focused", Some("2.5"))?;
    require(inspector::key(KeyCode::Enter, false, false, false, &mut state, &mut app), "Noise frequency did not consume Enter")?;
    let edited = noise(&app, emitter);
    require(edited.seed == u32::MAX && edited.frequency == 2.5 && depth(&app) == initial_depth + 2, "Noise keyboard edits were not atomic")?;
    capture.frame(&mut viewport, &mut state, &mut app, "inspector-authored-values", None)?;
    field(&mut state, &mut app, "frequency", "2.5", KeyCode::Enter)?;
    field(&mut state, &mut app, "seed", "10", KeyCode::Escape)?;
    field(&mut state, &mut app, "frequency", "65", KeyCode::Enter)?;
    require(noise(&app, emitter) == edited && depth(&app) == initial_depth + 2, "same value, Esc or invalid input published")?;
    require(state.status_message.contains("noise.frequency"), "range rejection did not identify Noise Frequency")?;
    capture.frame(&mut viewport, &mut state, &mut app, "inspector-frequency-error", Some("65"))?;
    inspector::key(KeyCode::Escape, false, false, false, &mut state, &mut app);
    require(state.undo(&mut app).is_some() && noise(&app, emitter).frequency == baseline.frequency, "Noise frequency Undo failed")?;
    require(state.redo(&mut app).is_some() && noise(&app, emitter) == edited, "Noise frequency Redo failed")?;
    inspector::handle("Particle2DNoiseEnabled", &mut state, &mut app);
    let locked = narrow(&state, &app, emitter, false)?;
    require(noise(&app, emitter) == ParticleNoise2D { enabled: false, ..edited }, "disabling Noise discarded author values")?;
    capture.frame(&mut viewport, &mut state, &mut app, "inspector-disabled", None)?;
    inspector::handle("Particle2DNoiseEnabled", &mut state, &mut app);
    require(noise(&app, emitter) == edited, "Noise enable toggle discarded author values")?;
    // Keep the established seed-max/frequency-2 fixed-step truth for the saved preview replay.
    field(&mut state, &mut app, "frequency", "2", KeyCode::Enter)?;
    let edited = noise(&app, emitter);
    require(edited.frequency == 2.0, "Noise frequency 2 did not commit before saving")?;
    state.save_current_scene(&mut app);
    let saved = me_scene_importer::load_scene_ron(&project.join(author))?;
    let cooked = output.join("Authoring.mscene.bin");
    me_scene::save_scene_bin(&cooked, &saved)?;
    require(me_scene_importer::load_scene_bin(&cooked)? == saved, "edited Noise author parameters changed in the binary archive")?;
    let (reopened_state, reopened) = open(project, author)?;
    state = reopened_state;
    app = reopened;
    let emitter = entity(&mut app, "Seed3")?;
    require(noise(&app, emitter) == edited, "author settings did not reopen")?;
    *receipt = json!({"narrow":before,"locked":locked,"edited":edited,"cooked":cooked,"inspector_frames":capture.frames});
    state.select_entity(Some(emitter), &app);
    state.dock.main = DockNode::Tabs { tabs:vec![DockTab::new("scene_view", "Scene", false)], active:0 };
    state.dock.maximized = None;
    state.scene_is_2d = true;
    state.show_grid = false;
    state.show_gizmos = false;
    state.cam_distance = 10.0;
    app.tick_edit_only();
    let now = Instant::now();
    particle_preview::sync(&mut state, &mut app, now);
    require(state.particle_preview.frame() == 0, "reopened Noise preview did not start at F0")?;
    for _ in 0..3 { control(&mut state, &mut app, "ParticlePreviewStep")?; }
    let reopened_preview = state.particle_preview.motion_samples();
    let [reopened_particle] = reopened_preview.as_slice() else { return Err("reopened F3 preview requires one particle".into()); };
    let reopened_pose = shared::pose(reopened_particle);
    close(&reopened_pose, &[-0.682476, 0.045746, -3.566863, -0.002337], "reopened seed max/frequency2 preview F3")?;
    receipt["reopened_preview"] = json!({"step":state.particle_preview.frame(), "birth_seed":state.particle_preview.seed(),
        "noise_seed":edited.seed, "frequency":edited.frequency, "pose":reopened_pose});
    field(&mut state, &mut app, "seed", "3", KeyCode::Enter)?;
    field(&mut state, &mut app, "frequency", "1", KeyCode::Enter)?;
    require(noise(&app, emitter) == baseline, "could not restore seed3/frequency1")?;
    particle_preview::sync(&mut state, &mut app, now);
    control(&mut state, &mut app, "ParticlePreviewPlay")?;
    particle_preview::sync(&mut state, &mut app, now);
    particle_preview::sync(&mut state, &mut app, now + Duration::from_millis(125));
    particle_preview::sync(&mut state, &mut app, now + Duration::from_millis(375));
    control(&mut state, &mut app, "ParticlePreviewPlay")?;
    let preview = state.particle_preview.motion_samples();
    require(state.particle_preview.playback() == Playback::Paused && state.particle_preview.frame() == 3 && state.particle_preview.seed() == Some(1),
        "preview must pause at F3 with fixed birth seed")?;
    let [p] = preview.as_slice() else { return Err("preview F3 requires one particle".into()); };
    close(&shared::pose(p), &[0.627411,0.532334,3.182521,2.795778], "preview F3")?;
    particle_preview::sync(&mut state, &mut app, now + Duration::from_secs(2));
    require(state.particle_preview.motion_samples() == preview, "paused preview moved")?;
    let paused_pixels = viewport.frame(&mut state, &mut app)?;
    control(&mut state, &mut app, "ParticlePreviewStep")?;
    require(state.particle_preview.frame() == 4, "preview step did not reach F4")?;
    close(&shared::pose(&state.particle_preview.motion_samples()[0]), &[0.990644,0.881995,2.905866,2.797287], "preview F4")?;
    control(&mut state, &mut app, "ParticlePreviewRestart")?;
    require(state.particle_preview.frame() == 0 && state.particle_preview.seed() == Some(1), "Restart did not preserve birth seed at F0")?;
    for _ in 0..3 { control(&mut state, &mut app, "ParticlePreviewStep")?; }
    require(state.particle_preview.motion_samples() == preview, "Restart replay diverged")?;
    scrub(&mut state, &mut app, now, 1)?;
    scrub(&mut state, &mut app, now, 3)?;
    require(state.particle_preview.motion_samples() == preview, "Scrub F3 diverged")?;
    let history = depth(&app);
    let dirty = state.scene_dirty;
    state.enter_play_mode(&mut app);
    require(state.particle_preview.playback() == Playback::Suspended && shared::motion(&app, emitter).is_empty(), "Play did not start independently at F0")?;
    state.toggle_pause();
    require(state.is_paused, "Play did not pause before manual steps")?;
    for _ in 0..3 { state.step_play_frame(&mut app); }
    require(shared::motion(&app, emitter) == preview, "Play F3 differs from preview")?;
    state.exit_play_mode(&mut app);
    require(state.particle_preview.motion_samples() == preview && state.particle_preview.playback() == Playback::Paused &&
        state.particle_preview.frame() == 3 && state.scene_dirty == dirty && depth(&app) == history && state.selected == Some(entity(&mut app, "Seed3")?),
        "Stop did not restore paused preview and author state")?;
    let pixels = viewport.frame(&mut state, &mut app)?;
    require(pixels == paused_pixels, "Stop changed the paused F3 preview image")?;
    image::save_buffer(output.join("preview-f3.png"), &pixels, 320, 180, image::ColorType::Rgba8)?;
    let emitter = entity(&mut app, "Seed3")?;
    state.enter_play_mode(&mut app);
    require(shared::motion(&app, emitter).is_empty(), "second Play did not start at F0")?;
    for _ in 0..3 { state.step_play_frame(&mut app); }
    require(shared::motion(&app, emitter) == preview, "second Play did not reproduce F3")?;
    state.exit_play_mode(&mut app);
    receipt["preview"] = json!({"f3":shared::pose(p),"birth_seed":1,"noise_seed":baseline.seed,"png":"preview-f3.png",
        "steps":["Pause","Step","Restart","Scrub F1/F3","Play F0/F3","Stop","Play F0/F3 again"]});
    field(&mut state, &mut app, "frequency", "2", KeyCode::Enter)?;
    particle_preview::sync(&mut state, &mut app, now);
    require(state.particle_preview.frame() == 0 && state.particle_preview.motion_samples().is_empty(), "Noise edit retained a prior preview generation")?;
    receipt["reset_after_edit"] = json!(true);
    receipt["passed"] = json!(true);
    Ok(())
}

struct PreviewCapture {
    gpu: std::sync::Arc<GpuDevice>,
    target: OffscreenCaptureTarget,
    compositor: EditorCompositor,
}

impl PreviewCapture {
    fn new() -> Result<Self> {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
        let target = OffscreenCaptureTarget::new(&gpu, 320, 180);
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        Ok(Self { gpu, target, compositor })
    }

    fn frame(&mut self, state: &mut EditorState, app: &mut App) -> Result<Vec<u8>> {
        let [w,h] = [320,180];
        let mut paint = PaintOutput::default();
        paint.viewports.push(ViewportSlotRect { view_id:0, rect:UiRect { x:0.0,y:0.0,width:w as f32,height:h as f32 } });
        let (scene, _, _) = self.compositor.prepare_views(app, state, &paint);
        let (scene, width, height) = scene.ok_or("missing offscreen Noise preview")?;
        self.compositor.render_frame(&[(0,&scene,width,height)], crate::overlay_cfg(app, state), false, &paint, &self.target.view, [w,h]);
        Ok(self.target.readback_rgba8(&self.gpu)?)
    }
}
