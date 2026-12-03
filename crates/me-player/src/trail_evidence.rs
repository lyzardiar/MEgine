//! Native Player implementation of the shared offscreen trail fixture host.
use std::{collections::HashMap, ffi::OsString, path::{Path, PathBuf}, sync::Arc};

use me_app::App;
use me_ecs::Entity;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_render::FrozenFrameSession;
use me_scene::{SceneAsset, trail_evidence::{self, SIZE, STEP_SECONDS, TrailEvidenceHost}};

use crate::{canvas::PlayerCanvas, presentation::{HEADLESS_FORMAT, Presentation}};

type Result<T = ()> = std::result::Result<T, String>;

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let i = args.iter().position(|arg| arg == "--verify-trail-renderer-2d")?;
    Some((|| {
        let out = args.get(i + 1).filter(|path| !path.to_string_lossy().starts_with("--"))
            .map(PathBuf::from).ok_or("--verify-trail-renderer-2d requires an output directory")?;
        let root = std::env::current_dir().map_err(display)?;
        std::thread::Builder::new().name("player-trail-evidence".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || run(&root, &out)).map_err(display)?.join().map_err(|_| "Player trail evidence thread panicked")?
    })())
}

fn display(error: impl std::fmt::Display) -> String { error.to_string() }

fn run(root: &Path, out: &Path) -> Result {
    let project = root.join(trail_evidence::PROJECT);
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() }).map_err(display)?;
    let mut host = Host { project, gpu, session: None };
    let mut cases = trail_evidence::run(&mut host, out)?;
    let mut archive = trail_evidence::EvidenceCase::default();
    for (name, path, binary) in [
        ("legacy_ron_none", "assets/sprite-mask-2d/assets/scenes/Legacy.mscene.ron", false),
        ("legacy_binary_none", "assets/canvas-aspect-ratio-fitter-history/scenes/Legacy40.mscene.bin", true),
    ] {
        let source = root.join(path);
        let scene = if binary { me_scene::load_scene_bin(&source) } else { me_scene::load_scene_ron(&source) }.map_err(display)?;
        if scene.entities.is_empty() || scene.entities.iter().any(|row| row.trail_renderer_2d.is_some()) { return Err(format!("TR-08 {name}: invalid old archive")); }
        archive.checks.insert(name.into(), serde_json::json!({ "passed": true, "path": path, "entity_count": scene.entities.len(), "baseline_sha": "1939b8fce482201b5e0133b40009b2a0379d5306" }));
    }
    cases.insert("TR-08".into(), archive);
    trail_evidence::write_report(out, &cases)?;
    trail_evidence::ensure_passed(&cases)?;
    println!("me-player Trail Renderer 2D -> {} ({} cases)", out.display(), cases.len());
    Ok(())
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
    run(&root, &out).unwrap();
}
