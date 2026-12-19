//! Player adapter for the shared additive scene acceptance probe.

use crate::{PlayerStartup, args::Options, canvas::PlayerCanvas, headless_capture, presentation::Presentation};
use me_app::App;
use me_gpu::GpuDevice;
use me_project::{Project, Role, StartupReporter};
use me_scene::scene_switch::{verify::{Result as VerificationResult, render::SIZE}, verify_additive::{self, Host}};
use serde_json::Value;
use std::{ffi::OsString, path::Path, sync::Arc};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<VerificationResult> {
    if let Some(flag) = args.iter().position(|arg| arg == "--prepare-additive-package-fixture") {
        return Some((|| {
            let output = Path::new(args.get(flag + 1).filter(|arg| !arg.to_string_lossy().starts_with("--")).ok_or("expected a fixture output directory")?);
            verify_additive::prepare_package_fixture(output)?;
            Ok(())
        })());
    }
    let flag = args.iter().position(|arg| arg == "--verify-additive-scene")?;
    Some((|| {
        let output = Path::new(args.get(flag + 1).filter(|arg| !arg.to_string_lossy().starts_with("--")).ok_or("expected an output directory")?);
        // This headless probe keeps the live session and a full candidate world
        // through rollback validation. Give it the same stack as the editor probe.
        std::thread::scope(|scope| {
            std::thread::Builder::new().name("player-additive-verification".into()).stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, || run(args, output).map_err(|error| error.to_string()))?
                .join().map_err(|_| "Player additive verification thread panicked")?.map_err(Into::into)
        })
    })())
}

fn run(args: &[OsString], output: &Path) -> VerificationResult {
    let (mut host, project) = verify_additive::prepare_host("player", output, || {
        me_base::init_telemetry(false);
        let project = if let Some(flag) = args.iter().position(|arg| arg == "--project") {
            Project::open(Path::new(args.get(flag + 1).filter(|arg| !arg.to_string_lossy().starts_with("--")).ok_or("expected a verification project directory")?))?
        } else {
            verify_additive::prepare(output)?
        };
        let gpu = GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default())?;
        Ok((PlayerSession::start(&project.root, output, &gpu, SIZE)?, project))
    })?;
    verify_additive::run(&mut host, "player", &project, output)
}

struct PlayerSession {
    app: App,
    canvas: PlayerCanvas,
    presentation: Presentation,
    running: bool,
    _reporter: StartupReporter,
}

impl PlayerSession {
    fn start(project: &Path, output: &Path, gpu: &Arc<GpuDevice>, [width, height]: [u32; 2]) -> Result<Self, String> {
        let options = Options::parse([
            OsString::from("--project"), project.as_os_str().into(), "--nographics".into(),
            "--out".into(), output.as_os_str().into(),
            "--width".into(), width.to_string().into(), "--height".into(), height.to_string().into(),
        ])?.ok_or("missing Player verification options")?;
        let mut reporter = StartupReporter::new(None, Role::Player, project, None).map_err(|error| error.to_string())?;
        let PlayerStartup { mut app, project, legacy, script_entry, .. } =
            crate::prepare_player_startup(&options, &mut reporter, None, options.is_headless()).map_err(|error| error.to_string())?;
        let (canvas, presentation) = match headless_capture::begin_offscreen_session(&mut app, &project, legacy.as_deref(), script_entry, &options, gpu) {
            Ok(session) => session,
            Err(error) => { crate::end_player_session(&mut app); return Err(error); }
        };
        Ok(Self { app, canvas, presentation, running: true, _reporter: reporter })
    }

    fn end(&mut self) {
        if std::mem::take(&mut self.running) { crate::end_player_session(&mut self.app); }
    }
}

impl Host for PlayerSession {
    fn app(&mut self) -> &mut App { &mut self.app }

    fn step(&mut self, inject_preflight_failure: bool) -> VerificationResult {
        if inject_preflight_failure {
            let changed = self.presentation.advance_scene_with(&mut self.app, || Err("injected Player scene preflight failure".into()))?;
            if changed { self.canvas.refresh(&mut self.app); }
        } else {
            headless_capture::advance_offscreen_scene(&mut self.app, &self.canvas, &mut self.presentation)?;
        }
        self.canvas.tick_fixed_preparing_canvas(&mut self.app, |app| { self.presentation.sync_canvas_mask_assets(app); });
        Ok(())
    }

    fn residency(&mut self) -> VerificationResult<Value> {
        Ok(serde_json::to_value(self.presentation.scene_renderer().resident_sprite_slots())?)
    }

    fn stop(&mut self) -> VerificationResult<Option<Value>> {
        self.end();
        let world = &self.app.world;
        if world.contains_resource::<me_script::SceneSwitchQueue>() || world.get_non_send::<me_script::ScriptHost>().is_some_and(|host| host.enabled) {
            return Err("Player exit left a runtime scene queue or a live script session".into());
        }
        Ok(None)
    }
}

impl Drop for PlayerSession {
    fn drop(&mut self) { self.end(); }
}
