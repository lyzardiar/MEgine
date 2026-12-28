//! Editor Game adapter for the shared offscreen Trail Renderer 2D suite.

mod authoring;
mod lifecycle;

use crate::{compositor::EditorCompositor, game_input::GameViewportMetrics, state::EditorState};
use me_app::App;
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::{FrozenFrameSession, frame_debugger::PreviewOptions};
use me_scene::{SceneAsset, trail_evidence::{self, EvidenceCase, SIZE, STEP_SECONDS, TrailEvidenceHost}};
use me_scene_importer::trail_legacy_evidence;
use me_ui::UiRect;
use std::{collections::HashMap, ffi::OsString, path::{Path, PathBuf}, sync::Arc};

const FLAG: &str = "--verify-trail-renderer-2d";
const SLOT: UiRect = UiRect { x: 0.0, y: 0.0, width: SIZE[0] as f32, height: SIZE[1] as f32 };
type Result<T = ()> = std::result::Result<T, String>;

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let index = args.iter().position(|arg| arg == FLAG)?;
    Some((|| {
        let out = args.get(index + 1).filter(|path| !path.is_empty() && !path.to_string_lossy().starts_with("--"))
            .map(PathBuf::from).ok_or_else(|| format!("{FLAG} requires an output directory"))?;
        let root = std::env::current_dir().map_err(display)?;
        let baseline = trail_legacy_evidence::baseline_arg(args)?;
        std::thread::Builder::new().name("editor-trail-evidence".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || run(&root, &out, baseline.as_deref())).map_err(display)?.join().map_err(|_| "Editor trail evidence thread panicked")?
    })())
}

fn display(error: impl std::fmt::Display) -> String { error.to_string() }

fn run(root: &Path, out: &Path, baseline: Option<&Path>) -> Result {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() }).map_err(display)?;
    let mut host = Host { project: root.join(trail_evidence::PROJECT), gpu: gpu.clone(), session: None };
    let mut cases = trail_evidence::run(&mut host, out)?;
    let mut editor = EvidenceCase::default();
    if let Err(error) = lifecycle::run(&mut host, out, &cases["TR-01"], &mut editor) {
        editor.checks.insert("play_lifecycle".into(), serde_json::json!({ "passed": false, "error": error }));
    }
    match authoring::run(out) {
        Ok(case) => editor.checks.extend(case.checks),
        Err(error) => { editor.checks.insert("authoring".into(), serde_json::json!({ "passed": false, "error": error })); }
    }
    cases.insert("TR-08".into(), editor);
    drop(host);
    if let Some(baseline) = baseline {
        trail_legacy_evidence::write_report(root, out, baseline, trail_legacy_evidence::Host::Editor, &cases, |archive, scene, dir| {
            crate::headless_frame_debugger::capture_trail_legacy(gpu.clone(), root.join(archive.project), archive, scene, dir)
        })?;
    } else {
        trail_evidence::write_report(out, &cases)?;
    }
    trail_evidence::ensure_passed(&cases)?;
    println!("me-editor Trail Renderer 2D -> {} ({} cases)", out.display(), cases.len());
    Ok(())
}

struct Host {
    project: PathBuf,
    gpu: Arc<GpuDevice>,
    session: Option<Session>,
}

struct Session {
    app: App,
    state: EditorState,
    compositor: EditorCompositor,
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.state.is_playing { self.state.exit_play_mode(&mut self.app); }
    }
}

impl Host {
    fn session(&mut self) -> &mut Session { self.session.as_mut().expect("loaded Editor fixture") }

    fn load_edit(&mut self, scene: &SceneAsset) -> Result<HashMap<u64, Entity>> {
        self.session = None;
        let mut app = crate::build_editor_app(true);
        let ids = me_scene::format::try_restore_scene_snapshot(&mut app.world, scene).map_err(display)?;
        app.insert_resource(GameViewportMetrics { texture_limit: self.gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
        app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
        let mut state = EditorState::for_project(self.project.clone(), self.project.join("assets"));
        state.game_maximize_on_play = false;
        state.game_show_gizmos = false;
        let compositor = EditorCompositor::new(self.gpu.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
        self.session = Some(Session { app, state, compositor });
        self.refresh()?;
        Ok(ids)
    }

    fn play(&mut self) -> Result {
        let Session { state, app, .. } = self.session();
        state.enter_play_mode(app);
        if !state.game_live() { return Err("Editor could not enter live Play".into()); }
        self.refresh()
    }
}

impl TrailEvidenceHost for Host {
    fn load(&mut self, scene: &SceneAsset) -> Result<HashMap<u64, Entity>> {
        let ids = self.load_edit(scene)?;
        self.play()?;
        Ok(ids)
    }

    fn app(&mut self) -> &mut App { &mut self.session().app }

    fn advance(&mut self, substeps: u32) -> Result {
        let Session { state, app, .. } = self.session();
        if !state.game_live() { return Err("Cannot advance a paused or stopped Game".into()); }
        let dt = STEP_SECONDS * substeps as f32;
        state.flush_game_step(app, dt);
        app.tick(dt);
        state.sync_game_slot(app, SLOT);
        Ok(())
    }

    fn refresh(&mut self) -> Result {
        let Session { state, app, .. } = self.session();
        app.tick_edit_only();
        state.sync_game_slot(app, SLOT);
        Ok(())
    }

    fn capture(&mut self) -> Result<Vec<u8>> {
        let Session { app, state, compositor } = self.session();
        let image = compositor.capture_game(app, state, SLOT).map_err(display)?;
        if image.dimensions() != (SIZE[0], SIZE[1]) { return Err("Unexpected Editor Game capture size".into()); }
        Ok(image.into_raw())
    }

    fn freeze(&mut self) -> Result<FrozenFrameSession> {
        let Session { app, state, compositor } = self.session();
        compositor.freeze_game_capture(app, state, SLOT)
    }

    fn replay(&mut self, frame: &mut FrozenFrameSession, event_id: u32) -> Result<Vec<u8>> {
        let gpu = self.gpu.clone();
        let renderer = &mut self.session().compositor.scene_renderer;
        frame.replay(&gpu, renderer, None, event_id as usize, PreviewOptions::default())?;
        frame.preview().read_rgba8(&gpu).map_err(display)
    }

    fn begin_freeze_check(&mut self) -> Result {
        let state = &mut self.session().state;
        state.arm_frame_debugger();
        if !state.is_paused || !state.tools.frame_dbg.auto_paused { return Err("TR-07: Frame Debugger did not auto-pause Game".into()); }
        Ok(())
    }

    fn end_freeze_check(&mut self) -> Result {
        let state = &mut self.session().state;
        state.close_frame_debugger(None);
        if !state.game_live() { return Err("TR-07: Frame Debugger did not restore live Play".into()); }
        Ok(())
    }
}
