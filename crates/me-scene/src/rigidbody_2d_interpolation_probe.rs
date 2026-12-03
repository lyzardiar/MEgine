//! Shared headless Rigidbody2D interpolation acceptance for the Game and Player hosts.

mod cases;
mod capture;

use capture::{CaseTrace, Frame, Recorder, Report, check_same_step, read_frame, record_step};
use me_app::{App, PhysicsFixedUpdate, Plugin, Stage, Time};
use me_base::Vec2;
use me_ecs::{Entity, LocalTransform, SceneRecordId, World, bevy_ecs::schedule::{IntoScheduleConfigs, common_conditions::resource_exists}};
use me_physics::{PhysicsSettings2D, PhysicsWorld2D, RigidBody2D, sync_bodies_and_colliders_2d};
use me_render::{Camera3D, CameraFollow2D, CameraFollowViewport2D, ExtractedScene, PixelPerfectCamera2D};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FIXTURE_PROJECT: &str = "assets/rigidbody-2d-interpolation";
pub const FIXTURE_SCENE: &str = "assets/scenes/Main.mscene.ron";
pub const OUTPUT_SIZE: [u32; 2] = [320, 180];
pub const STEP_SECONDS: f32 = 1.0 / 64.0;
pub const MAX_FIXED_STEPS: u32 = 8;
pub const REPORT_FILE: &str = "trace.json";
pub const ARTIFACT_ROOT: &str = "tmp/docs-artifacts/rigidbody-2d-interpolation";

const CAMERA: u64 = 1;
const ACTOR: u64 = 2;
const GATE: u64 = 3;
const BALL: u64 = 4;
const WALL: u64 = 5;
const MARKER: u64 = 6;
const CHILD_BODY: u64 = 7;
const MIRROR: u64 = 8;
const AFFINE_MARKER: u64 = 9;
const ACTOR_SPEED: Vec2 = Vec2::new(128.0, 64.0);
const ANGULAR_SPEED: f32 = (20.0 * std::f32::consts::PI / 180.0) / STEP_SECONDS;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Mode { None, Interpolate }

impl Mode {
    pub const fn interpolation(self) -> me_physics::RigidBodyInterpolation2D {
        match self { Self::None => me_physics::RigidBodyInterpolation2D::None, Self::Interpolate => me_physics::RigidBodyInterpolation2D::Interpolate }
    }
}

pub trait ProbeHost {
    /// Reload the same fixture into a fresh production session. Set the selected mode on Actor and Independent Kinematic Child before physics startup.
    /// Use the fixture's scene gravity and keep the startup fixed-step counter at zero.
    fn reset(&mut self, mode: Mode) -> Result<(), String>;
    fn app(&mut self) -> &mut App;
    /// Return the actual scene presented for the current frame, through the host's Game/Player path, without ticking again.
    fn present(&mut self) -> Result<ExtractedScene, String>;
    /// Optional Editor evidence for named frames of the shared replay.
    fn capture_checkpoint(&mut self, _frame: CaptureCheckpoint, _scene: &ExtractedScene) {}
}

pub struct CaptureCheckpoint {
    pub label: &'static str,
    pub case: &'static str,
    pub display_frame: u64,
    pub fixed_step: u64,
    pub elapsed_in_steps: f64,
    pub alpha: f64,
    pub actor_authority: [f32; 3],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum Case { Hz128, Hz64, Hz32, Jitter, Capped, BufferedEvents, SolidContact, Teleport, KinematicTarget, KinematicReset, Sleep, DampedCamera, PixelBounds }

impl Case {
    const ALL: [Self; 13] = [Self::Hz128, Self::Hz64, Self::Hz32, Self::Jitter, Self::Capped, Self::BufferedEvents, Self::SolidContact,
        Self::Teleport, Self::KinematicTarget, Self::KinematicReset, Self::Sleep, Self::DampedCamera, Self::PixelBounds];

    const fn id(self) -> &'static str {
        match self {
            Self::Hz128 | Self::Hz64 | Self::Hz32 => "RI-01",
            Self::Jitter | Self::Capped => "RI-02",
            Self::BufferedEvents | Self::SolidContact => "RI-03",
            Self::Teleport | Self::KinematicTarget | Self::KinematicReset => "RI-04",
            Self::Sleep => "RI-05",
            Self::DampedCamera | Self::PixelBounds => "RI-06",
        }
    }
}

#[derive(Clone, Copy)]
struct Ids([Entity; AFFINE_MARKER as usize]);

impl Ids {
    fn find(world: &mut World) -> Result<Self, String> {
        let mut entities = [None; AFFINE_MARKER as usize];
        for (entity, id) in world.query::<(Entity, &SceneRecordId)>().iter(world) {
            if (1..=AFFINE_MARKER).contains(&id.0) && entities[id.0 as usize - 1].replace(entity).is_some() {
                return Err(format!("Duplicate fixture stable ID {}", id.0));
            }
        }
        let mut ids = [Entity::PLACEHOLDER; AFFINE_MARKER as usize];
        for (index, entity) in entities.into_iter().enumerate() {
            ids[index] = entity.ok_or_else(|| format!("Missing fixture stable ID {}", index + 1))?;
        }
        Ok(Self(ids))
    }

    fn entity(self, id: u64) -> Entity { self.0[id as usize - 1] }
    fn stable(self, entity: Entity) -> Result<u64, String> {
        self.0.iter().position(|&item| item == entity).map(|index| index as u64 + 1).ok_or_else(|| format!("Unidentified probe entity {entity:?}"))
    }
}

/// Keep the fixture's prescribed angular speed within the analytic pose tolerance.
/// Rapier linearizes rotation per solver iteration.
pub fn configure_fixture_solver(world: &mut World) -> Result<(), String> {
    let actor = Ids::find(world)?.entity(ACTOR);
    let mut physics = world.get_resource_mut::<PhysicsWorld2D>().ok_or("Missing PhysicsWorld2D")?;
    physics.set_body_additional_solver_iterations(actor, 60).then_some(()).ok_or_else(|| "Fixture Actor has no Rapier body".into())
}

struct Session<'a, H> {
    host: &'a mut H,
    ids: Ids,
    trace: &'a mut CaseTrace,
}

struct ProbeSystems;

impl Plugin for ProbeSystems {
    fn name(&self) -> &'static str { "me.scene.rigidbody_2d_interpolation_probe" }

    fn build(&self, app: &mut App) {
        app.add_systems(Stage::FixedUpdate, capture::set_child_world_target.after(me_script::ScriptFixedUpdate).before(PhysicsFixedUpdate).run_if(resource_exists::<Recorder>));
        app.add_systems(Stage::FixedUpdate, record_step.after(PhysicsFixedUpdate).before(me_script::ScriptPhysicsEvents).run_if(resource_exists::<Recorder>));
    }
}

impl<'a, H: ProbeHost> Session<'a, H> {
    fn start(host: &'a mut H, trace: &'a mut CaseTrace) -> Result<Self, String> {
        host.reset(trace.mode)?;
        let app = host.app();
        let world = &mut app.world;
        let ids = Ids::find(world)?;
        let time = world.resource_mut::<Time>().into_inner();
        *time = Time { fixed_dt: STEP_SECONDS, max_fixed_substeps: MAX_FIXED_STEPS, ..Time::default() };
        if world.get_resource::<PhysicsSettings2D>().map(|settings| settings.gravity) != Some([0.0; 2]) {
            return Err("Fixture must start with zero gravity".into());
        }
        for id in [ACTOR, CHILD_BODY] {
            if world.get::<RigidBody2D>(ids.entity(id)).map(|body| body.interpolation) != Some(trace.mode.interpolation()) {
                return Err(format!("Host did not set {:?} on fixture body {id}", trace.mode));
            }
        }
        let body = world.get_mut::<RigidBody2D>(ids.entity(ACTOR)).ok_or("Missing Actor Rigidbody2D")?.into_inner();
        match trace.case {
            Case::KinematicTarget | Case::KinematicReset => body.kind = me_physics::BodyKind::KinematicPosition,
            Case::Sleep => body.can_sleep = true,
            _ => {}
        }
        let follow = world.get_mut::<CameraFollow2D>(ids.entity(CAMERA)).ok_or("Missing fixture CameraFollow2D")?.into_inner();
        match trace.case {
            Case::DampedCamera => follow.damping = [STEP_SECONDS / std::f32::consts::LN_2; 2],
            Case::PixelBounds => {
                follow.bounds_enabled = true;
                follow.bounds_min = [-20.0, -20.0];
                follow.bounds_max = [10.54, 20.0];
                world.get_mut::<Camera3D>(ids.entity(CAMERA)).ok_or("Missing fixture Camera3D")?.pixel_perfect_2d = Some(PixelPerfectCamera2D::default());
            }
            _ => {}
        }
        world.insert_resource(CameraFollowViewport2D { target_size: OUTPUT_SIZE, ..Default::default() });
        sync_bodies_and_colliders_2d(world);
        configure_fixture_solver(world)?;
        world.get_resource_mut::<PhysicsWorld2D>().ok_or("Missing PhysicsWorld2D")?.set_step_event_capture(true);
        world.insert_resource(Recorder::new(ids));
        app.add_plugin(ProbeSystems);
        Ok(Self { host, ids, trace })
    }

    fn world(&mut self) -> &mut World { &mut self.host.app().world }

    fn frame(&mut self, step_units: f32) -> Result<&Frame, String> {
        let dt = STEP_SECONDS * step_units;
        self.host.app().tick(dt);
        let scene = self.host.present()?;
        let ids = self.ids;
        let frame = read_frame(self.world(), ids, &scene)?;
        self.trace.frames.push(frame);
        let frame = self.trace.frames.last().unwrap();
        if frame.dt != dt { return Err(format!("Presentation advanced or changed the frame clock, dt={} instead of {dt}", frame.dt)); }
        let label = match (self.trace.case, frame.display_frame) {
            (Case::Hz128, 0) => "F0",
            (Case::Hz128, 3) => "1.5H",
            (Case::Hz128, 5) => "2.5H",
            (Case::Teleport, 2) => "teleport-pending",
            (Case::Teleport, 3) => "teleport-committed",
            (Case::Teleport, 5) => "teleport-resumed",
            _ => return Ok(frame),
        };
        self.host.capture_checkpoint(CaptureCheckpoint {
            label, case: if self.trace.case == Case::Teleport { "Teleport" } else { "Hz128" },
            display_frame: frame.display_frame, fixed_step: frame.fixed_step, elapsed_in_steps: frame.elapsed_in_steps,
            alpha: frame.alpha, actor_authority: frame.authority.pose,
        }, &scene);
        Ok(frame)
    }

    fn motion(&mut self, id: u64, linear: Vec2, angular: f32, sleep: bool) -> Result<(), String> {
        let entity = self.ids.entity(id);
        self.world().resource_mut::<PhysicsWorld2D>().set_probe_body_motion(entity, linear, angular, sleep).then_some(())
            .ok_or_else(|| format!("Dynamic motion rejected for stable ID {id}"))
    }

    fn author_pose(&mut self, id: u64, [x, y]: [f32; 2], degrees: f32) -> Result<(), String> {
        let entity = self.ids.entity(id);
        let mut pose = self.world().get_mut::<LocalTransform>(entity).ok_or("Missing transform for probe command")?;
        pose.translation[0] = x;
        pose.translation[1] = y;
        pose.rotation = me_base::Quat::from_rotation_z(degrees.to_radians()).to_array();
        Ok(())
    }

    fn reset_pose(&mut self, pos: [f32; 2], degrees: f32) -> Result<(), String> {
        let actor = self.ids.entity(ACTOR);
        let pose = me_physics::BodyDisplayPose2D { position: Vec2::from_array(pos), angle: degrees.to_radians() };
        self.world().resource_mut::<PhysicsWorld2D>().queue_body_pose_reset(actor, pose).then_some(()).ok_or_else(|| "Explicit kinematic reset rejected".into())
    }
}

/// Run RI-01–06 and retain other sessions' evidence when a frame assertion fails.
pub fn run(host: &mut impl ProbeHost, output: &Path) -> Result<(), String> {
    std::fs::create_dir_all(output).map_err(|err| format!("{}: {err}", output.display()))?;
    let mut report = Report::new(std::any::type_name_of_val(host));
    let result = (|| {
        let mut failures = Vec::new();
        let half_turn = cases::half_turn();
        report.half_turn_degrees = Some(half_turn);
        if let Err(error) = cases::check_half_turn(half_turn) { failures.push(error); }
        for mode in [Mode::None, Mode::Interpolate] {
            for case in Case::ALL {
                let mut trace = CaseTrace { mode, case, frames: Vec::new() };
                let result = Session::start(host, &mut trace).and_then(|mut session| cases::run_case(case, mode, &mut session));
                let world = &mut host.app().world;
                world.remove_resource::<Recorder>();
                if let Some(mut physics) = world.get_resource_mut::<PhysicsWorld2D>() { physics.set_step_event_capture(false); }
                let frames = trace.frames.len();
                report.runs.push(trace);
                if let Err(error) = result {
                    failures.push(format!("{} {case:?} {mode:?} frame {}: {error}", case.id(), frames.saturating_sub(1)));
                    if frames == 0 { return Err(failures.join("\n")); }
                }
            }
        }
        if failures.is_empty() { report.check_rates() } else { Err(failures.join("\n")) }
    })();
    if let Err(error) = &result { report.failure = Some(error.clone()); }
    let path = output.join(REPORT_FILE);
    let file = std::fs::File::create(&path).map_err(|err| format!("{}: {err}", path.display()))?;
    serde_json::to_writer_pretty(file, &report).map_err(|err| format!("{}: {err}", path.display()))?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_probe_fixture_preserves_stable_ids_and_scene_settings() {
        let scene = ron::from_str::<crate::SceneAsset>(include_str!("../../../assets/rigidbody-2d-interpolation/assets/scenes/Main.mscene.ron")).unwrap();
        let ids: Vec<_> = scene.entities.iter().map(|entity| entity.stable_id).collect();
        assert_eq!(ids, (CAMERA..=AFFINE_MARKER).collect::<Vec<_>>());
        assert_eq!(scene.physics_2d.gravity, [0.0, 0.0]);
        assert_eq!(scene.entities[MARKER as usize - 1].parent_id, Some(ACTOR));
        assert_eq!(scene.entities[CHILD_BODY as usize - 1].parent_id, Some(ACTOR));
        assert_eq!(scene.entities[AFFINE_MARKER as usize - 1].parent_id, Some(MIRROR));
        let actor = scene.entities[ACTOR as usize - 1].rigid_body_2d.unwrap();
        assert_eq!(actor.linear_velocity, ACTOR_SPEED.to_array());
        assert!((actor.angular_velocity - ANGULAR_SPEED).abs() <= 1e-5 && !actor.can_sleep);
    }

    #[test]
    fn interpolation_probe_truth_rejects_wrapping_and_teleport_mismatches() {
        assert!(cases::check_half_turn(-90.0).is_ok());
        assert!(cases::check_half_turn(90.0).is_err());
        assert!(cases::same_pose([1.0, 0.5, 180.0], [1.0, 0.5, -180.0]));
        assert!(!cases::same_pose([22.0, 11.0, 150.0], [40.0, 20.0, 90.0]));
    }
}

/// Match stable fixed-step event and physical sample identities across two host reports.
pub fn compare_authority(editor: &Path, player: &Path) -> Result<(), String> {
    let read = |path: &Path| -> Result<Report, String> {
        let file = std::fs::File::open(path).map_err(|err| format!("{}: {err}", path.display()))?;
        serde_json::from_reader(file).map_err(|err| format!("{}: {err}", path.display()))
    };
    let (editor, player) = (read(editor)?, read(player)?);
    if editor.failure.is_some() || player.failure.is_some() || editor.fixture != player.fixture || editor.runs.len() != Case::ALL.len() * 2 || player.runs.len() != editor.runs.len() {
        return Err("Incomplete or mismatched cross-host fixture reports".into());
    }
    for (editor, player) in editor.runs.iter().zip(&player.runs) {
        if (editor.mode, editor.case, editor.frames.len()) != (player.mode, player.case, player.frames.len()) {
            return Err("Cross-host frame schedule differs".into());
        }
        for (a, b) in editor.frames.iter().zip(&player.frames) {
            if (a.dt, a.fixed_step, a.steps.len()) != (b.dt, b.fixed_step, b.steps.len()) { return Err("Cross-host step schedule differs".into()); }
            if !cases::same_pose(a.authority.pose, b.authority.pose) || !cases::same_pose(a.actor_display, b.actor_display)
                || !cases::same_pose(a.child_display, b.child_display) || !cases::same_values(a.camera_display, b.camera_display)
                || !cases::same_values(a.affine_display, b.affine_display) || (a.alpha - b.alpha).abs() > 1e-6
            {
                return Err(format!("{} {:?} {:?} F{}: cross-host display or physics sample differs", editor.case.id(), editor.case, editor.mode, a.display_frame));
            }
            for (a, b) in a.steps.iter().zip(&b.steps) { check_same_step(a, b)?; }
        }
    }
    Ok(())
}
