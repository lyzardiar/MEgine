//! Native Player implementation of the shared offscreen trail fixture host.
use std::{collections::HashMap, ffi::OsString, path::{Path, PathBuf}, sync::Arc};

use me_app::App;
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::FrozenFrameSession;
use me_scene::{SceneAsset, trail_evidence::{self, SIZE, STEP_SECONDS, TrailEvidenceHost}};
use me_scene_importer::trail_legacy_evidence;

use crate::{canvas::PlayerCanvas, presentation::{HEADLESS_FORMAT, Presentation}};

type Result<T = ()> = std::result::Result<T, String>;

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let i = args.iter().position(|arg| arg == "--verify-trail-renderer-2d")?;
    Some((|| {
        let out = args.get(i + 1).filter(|path| !path.to_string_lossy().starts_with("--"))
            .map(PathBuf::from).ok_or("--verify-trail-renderer-2d requires an output directory")?;
        let root = std::env::current_dir().map_err(display)?;
        let baseline = trail_legacy_evidence::baseline_arg(args)?;
        std::thread::Builder::new().name("player-trail-evidence".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || run(&root, &out, baseline.as_deref())).map_err(display)?.join().map_err(|_| "Player trail evidence thread panicked")?
    })())
}

fn display(error: impl std::fmt::Display) -> String { error.to_string() }

fn run(root: &Path, out: &Path, baseline: Option<&Path>) -> Result {
    let project = root.join(trail_evidence::PROJECT);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() }).map_err(display)?;
    let mut host = Host { project, gpu: gpu.clone(), session: None };
    let mut cases = trail_evidence::run(&mut host, out)?;
    cases.insert("TR-08".into(), trail_evidence::EvidenceCase::default());
    drop(host);
    if let Some(baseline) = baseline {
        trail_legacy_evidence::write_report(root, out, baseline, trail_legacy_evidence::Host::Player, &cases, |archive, scene, dir| {
            capture_legacy(root, archive, scene, dir, &gpu)
        })?;
    } else {
        trail_evidence::write_report(out, &cases)?;
    }
    trail_evidence::ensure_passed(&cases)?;
    println!("me-player Trail Renderer 2D -> {} ({} cases)", out.display(), cases.len());
    Ok(())
}

fn capture_legacy(root: &Path, archive: &trail_legacy_evidence::Archive, scene: &SceneAsset, out: &Path, gpu: &Arc<GpuDevice>) -> Result<HashMap<u64, u64>> {
    let project = root.join(archive.project);
    let mut app = crate::load_app(&project, Some(Path::new(archive.relative_scene)), true)?;
    trail_legacy_evidence::instantiated_ids(&mut app.world, scene)?;
    let result = (|| {
        let png = out.join("game.png");
        let options = crate::args::Options::parse([
            "--width".into(), SIZE[0].to_string().into(), "--height".into(), SIZE[1].to_string().into(),
            "--frames".into(), "0".into(), "--headless-capture".into(), png.as_os_str().to_owned(),
        ])?.ok_or("missing Player capture options")?;
        let script_entry = if project.join(me_project::PROJECT_FILE).is_file() {
            Some(me_project::Project::open(&project).map_err(display)?.manifest.script_entry)
        } else {
            me_project::conventional_script_entry(&project)
        };
        let (canvas, mut presentation) = crate::headless_capture::begin_offscreen_session(&mut app, &project, None, script_entry, &options, gpu)?;
        canvas.refresh(&mut app);
        presentation.capture_frame_debug(&mut app, gpu, SIZE, None, out)?;
        let (rgba, _) = presentation.capture(&mut app, gpu, SIZE[0], SIZE[1])?;
        crate::write_png(&png, &rgba, SIZE[0], SIZE[1])?;
        trail_legacy_evidence::instantiated_ids(&mut app.world, scene)
    })();
    crate::end_player_session(&mut app);
    result
}

struct Host {
    project: PathBuf,
    gpu: Arc<GpuDevice>,
    session: Option<(App, PlayerCanvas, Presentation)>,
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some((app, ..)) = &mut self.session { crate::end_player_session(app); }
    }
}

impl TrailEvidenceHost for Host {
    fn load(&mut self, scene: &SceneAsset) -> Result<HashMap<u64, Entity>> {
        if let Some((mut app, ..)) = self.session.take() { crate::end_player_session(&mut app); }
        let mut app = crate::new_player_app(true);
        let ids = me_scene::format::try_restore_scene_snapshot(&mut app.world, scene).map_err(display)?;
        let [width, height] = SIZE;
        let canvas = PlayerCanvas::new(&mut app, width, height, 1.0, self.gpu.device.limits().max_texture_dimension_2d)?;
        crate::begin_player_session(&mut app, &self.project, None)?;
        let presentation = Presentation::new(&mut app, self.gpu.clone(), HEADLESS_FORMAT, &self.project, None)?;
        me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
        canvas.refresh(&mut app);
        self.session = Some((app, canvas, presentation));
        Ok(ids)
    }

    fn app(&mut self) -> &mut App { &mut self.session.as_mut().expect("loaded fixture").0 }

    fn advance(&mut self, substeps: u32) -> Result {
        let (app, canvas, presentation) = self.session.as_mut().expect("loaded fixture");
        canvas.tick(app, STEP_SECONDS * substeps as f32, |app| { presentation.sync_canvas_mask_assets(app); });
        Ok(())
    }

    fn refresh(&mut self) -> Result {
        let (app, canvas, _) = self.session.as_mut().expect("loaded fixture");
        canvas.refresh(app);
        Ok(())
    }

    fn capture(&mut self) -> Result<Vec<u8>> {
        let (app, _, presentation) = self.session.as_mut().expect("loaded fixture");
        presentation.capture(app, &self.gpu, SIZE[0], SIZE[1]).map(|(rgba, _)| rgba)
    }

    fn freeze(&mut self) -> Result<FrozenFrameSession> {
        let (app, _, presentation) = self.session.as_mut().expect("loaded fixture");
        presentation.freeze_frame(app, &self.gpu, SIZE)
    }

    fn replay(&mut self, frame: &mut FrozenFrameSession, event_id: u32) -> Result<Vec<u8>> {
        let (_, _, presentation) = self.session.as_mut().expect("loaded fixture");
        presentation.replay_frame_debug(&self.gpu, frame, Some(event_id)).map(|(rgba, ..)| rgba)
    }
}

#[cfg(test)]
#[test]
fn trail_renderer_2d_player_offscreen() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("tmp/docs-artifacts/trail-renderer-2d/player");
    run(&root, &out, None).unwrap();
}
