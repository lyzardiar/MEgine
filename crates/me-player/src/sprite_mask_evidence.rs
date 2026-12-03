//! Offscreen Sprite Mask evidence using native Player presentation.

#[path = "../../me-editor/src/headless_frame_debugger/sprite_mask_evidence/shared.rs"]
mod shared;

use crate::{canvas::PlayerCanvas, presentation::{HEADLESS_FORMAT, Presentation}};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_project::{Project, Role};
use me_render::{FrozenFrameSession, SceneRenderer, frame_debugger::PreviewOptions};
use shared::{EVIDENCE, Host, Result, display};
use std::{ffi::OsString, path::Path, sync::Arc};

pub(crate) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    let options = shared::options(args)?;
    Some((|| {
        let (output, no_timestamps, case) = options?;
        let output = crate::physics_3d_capture::evidence::output_directory_under(&output, EVIDENCE)?;
        let root = std::env::current_dir().map_err(display)?;
        std::thread::Builder::new().name("sprite-mask-player-evidence".into()).stack_size(8 * 1024 * 1024).spawn(move || {
            let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: no_timestamps, ..Default::default() }).map_err(display)?;
            let adapter = format!("{} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
            shared::run(&mut PlayerHost { gpu, session: None }, "player", &adapter, &root, &output, case)
        }).map_err(display)?.join().map_err(|_| "Player Sprite Mask evidence thread panicked")?
    })())
}

struct PlayerHost {
    gpu: Arc<GpuDevice>,
    session: Option<(App, PlayerCanvas, Presentation)>,
}

impl Drop for PlayerHost {
    fn drop(&mut self) {
        if let Some((app, ..)) = &mut self.session { crate::end_player_session(app); }
    }
}

impl Host for PlayerHost {
    fn load(&mut self, project: &Path, scene: &Path, [width, height]: [u32; 2]) -> Result {
        if let Some((mut app, ..)) = self.session.take() { crate::end_player_session(&mut app); }
        let project = Project::open(project).map_err(display)?;
        let scene = project.scene(Some(scene), Role::Player, true).map_err(display)?;
        let mut app = crate::load_app(&project.root, Some(&scene.absolute), true)?;
        let canvas = PlayerCanvas::new(&mut app, width, height, 1.0, self.gpu.device.limits().max_texture_dimension_2d)?;
        if canvas.target_size() != [width, height] { return Err("unexpected Player target size".into()); }
        crate::begin_player_session(&mut app, &project.root, Some(project.manifest.script_entry))?;
        let presentation = Presentation::new(&mut app, self.gpu.clone(), HEADLESS_FORMAT, &project.root, None)?;
        me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut app.world);
        me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
        canvas.refresh(&mut app);
        self.session = Some((app, canvas, presentation));
        Ok(())
    }

    fn frame_resources(&mut self) -> (&mut App, &mut SceneRenderer) {
        let (app, _, presentation) = self.session.as_mut().expect("loaded Player fixture");
        (app, presentation.scene_renderer())
    }

    fn refresh(&mut self) {
        let (app, canvas, _) = self.session.as_mut().expect("loaded Player fixture");
        canvas.refresh(app);
    }

    fn tick_fixed(&mut self) -> Result {
        let (app, canvas, presentation) = self.session.as_mut().expect("loaded Player fixture");
        if !canvas.tick_fixed_preparing_canvas(app, |app| { presentation.sync_canvas_mask_assets(app); }) {
            return Err("Player could not advance the Mixed fixed tick".into());
        }
        Ok(())
    }

    fn capture(&mut self) -> Result<Vec<u8>> {
        let (app, canvas, presentation) = self.session.as_mut().expect("loaded Player fixture");
        let [width, height] = canvas.target_size();
        presentation.capture(app, &self.gpu, width, height).map(|(pixels, _)| pixels)
    }

    fn freeze(&mut self) -> Result<FrozenFrameSession> {
        let (app, canvas, presentation) = self.session.as_mut().expect("loaded Player fixture");
        presentation.freeze_frame(app, &self.gpu, canvas.target_size())
    }

    fn replay_last(&mut self, frame: &mut FrozenFrameSession) -> Result<Vec<u8>> {
        let (_, _, presentation) = self.session.as_mut().expect("loaded Player fixture");
        frame.replay(&self.gpu, presentation.scene_renderer(), None, frame.last_step() as usize, PreviewOptions::default())?;
        frame.preview().read_rgba8(&self.gpu).map_err(display)
    }
}
