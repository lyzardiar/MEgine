//! Native offscreen adapter for the shared Rigidbody2D replay.

use crate::{args::Options, canvas::PlayerCanvas, headless_capture::begin_offscreen_session, presentation::Presentation};
use me_app::{App, Time};
use me_ecs::SceneRecordId;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_physics::{RigidBody2D, RigidBodyInterpolation2D, sample_physics_2d};
use me_render::ExtractedScene;
use me_scene::rigidbody_2d_interpolation_probe::{self as probe, MAX_FIXED_STEPS, Mode, ProbeHost, STEP_SECONDS as STEP};
use serde_json::{Value, json};
use std::{fs, path::Path, sync::Arc};

const ACTOR_ID: u64 = 2;
const INDEPENDENT_CHILD_ID: u64 = 7;

pub(crate) fn run(app: &mut App, project: &Path, scene: Option<&Path>, script_entry: Option<String>, options: &Options, output: &Path) -> Result<(), String> {
    let scene = scene.ok_or("Rigidbody2D report requires a cooked startup scene")?;
    fs::create_dir_all(output).map_err(|error| format!("create {}: {error}", output.display()))?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: options.no_gpu_timestamps, ..Default::default() })
        .map_err(|error| format!("initialize headless GPU: {error}"))?;
    let mut host = PlayerHost { app, project, scene, script_entry, options, output, gpu, session: None,
        mode: Mode::None, captured: [false; 2] };
    let replay = probe::run(&mut host, output);
    let mut rows = Vec::new();
    let reload = verify_reload(&mut host, &mut rows);
    let report = json!({"case": "RI-07", "host": "player", "frames": rows, "passed": reload.is_ok(), "error": reload.as_ref().err()});
    fs::write(output.join("player-ri07.json"), serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;
    let errors: Vec<_> = [replay, reload, host.retire_presentation().map(|_| ())].into_iter().filter_map(Result::err).collect();
    if errors.is_empty() { Ok(()) } else { Err(errors.join(" | ")) }
}

struct PlayerHost<'a> {
    app: &'a mut App,
    project: &'a Path,
    scene: &'a Path,
    script_entry: Option<String>,
    options: &'a Options,
    output: &'a Path,
    gpu: Arc<GpuDevice>,
    session: Option<(PlayerCanvas, Presentation)>,
    mode: Mode,
    captured: [bool; 2],
}

impl PlayerHost<'_> {
    fn retire_presentation(&mut self) -> Result<bool, String> {
        if self.session.is_none() { return Ok(false); }
        // Some samples only prepare a frame. Submit their queued uploads before dropping its resources.
        self.gpu.queue.submit([]);
        self.gpu.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|error| format!("retire Rigidbody2D offscreen session: {error}"))?;
        self.session = None;
        Ok(true)
    }
}

impl ProbeHost for PlayerHost<'_> {
    fn reset(&mut self, mode: Mode) -> Result<(), String> {
        if self.retire_presentation()? { crate::end_player_session(self.app); }
        *self.app = crate::load_app(self.project, Some(self.scene), true)?;
        let mut time = self.app.world.resource_mut::<Time>();
        time.fixed_dt = STEP;
        time.max_fixed_substeps = MAX_FIXED_STEPS;
        let setting = match mode { Mode::None => RigidBodyInterpolation2D::None, Mode::Interpolate => RigidBodyInterpolation2D::Interpolate };
        for (id, mut body) in self.app.world.query::<(&SceneRecordId, &mut RigidBody2D)>().iter_mut(&mut self.app.world) {
            if matches!(id.0, ACTOR_ID | INDEPENDENT_CHILD_ID) { body.interpolation = setting; }
        }
        let (canvas, presentation) = begin_offscreen_session(self.app, self.project, None, self.script_entry.clone(), self.options, &self.gpu)?;
        canvas.refresh(self.app);
        self.session = Some((canvas, presentation));
        self.mode = mode;
        Ok(())
    }

    fn app(&mut self) -> &mut App { self.app }

    fn present(&mut self) -> Result<ExtractedScene, String> {
        let (canvas, presentation) = self.session.as_mut().ok_or("Player interpolation session has not started")?;
        canvas.sync_layout(self.app);
        let i = usize::from(self.mode == Mode::Interpolate);
        if !self.captured[i] && self.app.world.resource::<Time>().elapsed_seconds == f64::from(1.5 * STEP) {
            let path = self.output.join(format!("player-game-{:?}-1.5H.png", self.mode));
            let [width, height] = canvas.target_size();
            let (rgba, _) = presentation.capture(self.app, &self.gpu, width, height)?;
            crate::write_png(&path, &rgba, width, height)?;
            self.captured[i] = true;
        } else {
            presentation.prepare_frame(self.app, &self.gpu)?;
        }
        Ok(presentation.prepared_extracted_scene(self.app))
    }
}

fn verify_reload(host: &mut PlayerHost<'_>, rows: &mut Vec<Value>) -> Result<(), String> {
    for mode in [Mode::None, Mode::Interpolate] {
        for checkpoint in ["start", "reload"] {
            host.reset(mode)?;
            probe::configure_fixture_solver(&mut host.app.world)?;
            reload_sample(host, rows, checkpoint, 0, [0.0, 0.0, 170.0], [3.0, -2.0])?;
            host.app.tick(1.5 * STEP);
            let (draw, camera) = match mode {
                Mode::None => ([2.0, 1.0, -170.0], [5.0, -1.0]),
                Mode::Interpolate => ([1.0, 0.5, -180.0], [4.0, -1.5]),
            };
            reload_sample(host, rows, checkpoint, 1, draw, camera)?;
        }
    }
    Ok(())
}

fn reload_sample(host: &mut PlayerHost<'_>, rows: &mut Vec<Value>, checkpoint: &str, n: u32, expected: [f32; 3], camera: [f32; 2]) -> Result<(), String> {
    let scene = host.present()?;
    let world = &host.app.world;
    let draw = scene.sprites.iter().find(|draw| me_scene::scene_record_id(world, draw.entity) == Some(ACTOR_ID))
        .ok_or("RI-07 Player missing Actor render item")?;
    let actual = [draw.model.w_axis.x, draw.model.w_axis.y, draw.model.x_axis.y.atan2(draw.model.x_axis.x).to_degrees()];
    let committed = sample_physics_2d(world, &[], &[], &[draw.entity]);
    let body = committed.bodies[0].ok_or("RI-07 Player missing Actor Rapier pose")?;
    let authority = [body.position.x, body.position.y, body.angle.to_degrees()];
    let shown_camera = [scene.camera.position.x, scene.camera.position.y];
    let time = world.resource::<Time>();
    let alpha = world.get_resource::<me_ecs::transform::RuntimeDisplayTransforms>().ok_or("RI-07 Player missing runtime display resource")?.alpha();
    rows.push(json!({"checkpoint": checkpoint, "mode": format!("{:?}", host.mode), "frame": time.frame_count,
        "fixed_step": committed.fixed_step, "fixed_steps_this_frame": time.fixed_steps_this_frame, "elapsed": time.elapsed_seconds, "alpha": alpha,
        "draw": actual, "rapier": authority, "camera": shown_camera}));
    let [x, y, angle] = if n == 0 { [0.0, 0.0, 170.0] } else { [2.0, 1.0, -170.0] };
    let pose_close = |[x, y, angle]: [f32; 3], [tx, ty, target]: [f32; 3]| {
        (x - tx).abs() <= 1e-4 && (y - ty).abs() <= 1e-4 && ((angle - target + 180.0).rem_euclid(360.0) - 180.0).abs() <= 0.01
    };
    if time.frame_count != u64::from(n) || committed.fixed_step != u64::from(n) || time.fixed_steps_this_frame != n || (alpha - 0.5 * n as f32).abs() > 1e-6
        || !pose_close(actual, expected) || !pose_close(authority, [x, y, angle])
        || !shown_camera.into_iter().zip(camera).all(|(actual, expected)| (actual - expected).abs() <= 1e-4)
    {
        return Err(format!("RI-07 Player {checkpoint} {:?} frame {n} mismatch; see player-ri07.json", host.mode));
    }
    Ok(())
}
