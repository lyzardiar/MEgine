//! Fixed-step truth and reports shared by the Editor Game and production Cook Player.
mod cases;

use cases::{Case, Truth};
use me_app::{App, PhysicsFixedUpdate, Stage, Time};
use me_ecs::{Entity, IntoScheduleConfigs, LocalTransform, Resource, SceneRecordId, World, bevy_ecs};
use me_physics::{ConstantForce2D, PhysicsWorld2D, sample_physics_2d};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{ffi::OsString, path::{Path, PathBuf}};

const FLAG: &str = "--verify-constant-force-2d";
const PROJECT_FLAG: &str = "--constant-force-project";
const DT: f32 = 1.0 / 64.0;

pub trait Host {
    fn reset(&mut self) -> Result<&mut App, String>;
    fn app(&mut self) -> &mut App;
    fn paused_frame(&mut self, dt: f32) -> Result<(), String>;
    fn step_once(&mut self) -> Result<(), String>;
}

pub struct Options {
    pub project: PathBuf,
    output: PathBuf,
    legacy: bool,
    candidate: Option<String>,
    case: Option<String>,
}

pub fn arguments(args: &[OsString]) -> Option<Result<Options, String>> {
    args.iter().any(|arg| arg == FLAG || arg == PROJECT_FLAG).then(|| {
        let (mut output, mut project, mut candidate, mut case) = (None, None, None, None);
        let (mut headless, mut legacy) = (false, false);
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let target = match arg.to_str() {
                Some("--nographics") if !headless => { headless = true; continue; }
                Some("--constant-force-legacy") if !legacy => { legacy = true; continue; }
                Some(FLAG) if output.is_none() => &mut output,
                Some(PROJECT_FLAG) if project.is_none() => &mut project,
                Some("--constant-force-candidate") if candidate.is_none() => &mut candidate,
                Some("--constant-force-case") if case.is_none() => &mut case,
                _ => return Err(format!("unexpected constant force argument {arg:?}")),
            };
            *target = Some(args.next().filter(|arg| !arg.is_empty() && !arg.to_string_lossy().starts_with("--"))
                .ok_or_else(|| format!("missing value for {arg:?}"))?.clone());
        }
        if !headless { return Err(format!("{FLAG} requires --nographics")); }
        let text = |value: Option<OsString>| value.map(|value| value.into_string().map_err(|_| "invalid UTF-8 option value".to_owned())).transpose();
        Ok(Options { project: project.ok_or("missing constant force project path")?.into(), output: output.ok_or("missing constant force report path")?.into(), legacy, candidate: text(candidate)?, case: text(case)? })
    })
}

#[derive(Serialize)]
pub struct SceneInput {
    host: &'static str,
    startup_scene: String,
    archive_version: u32,
    scene_sha256: String,
}

impl SceneInput {
    pub fn read(host: &'static str, relative: &Path, path: &Path) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct RonHeader { schema_version: u32 }
        let bytes = std::fs::read(path).map_err(|error| format!("read {}: {error}", path.display()))?;
        let startup_scene = relative.to_string_lossy().replace('\\', "/");
        let archive_version = if let Some(magic) = bytes.get(..8).and_then(|bytes| std::str::from_utf8(bytes).ok()).and_then(|magic| magic.strip_prefix("MSCENE").or_else(|| magic.strip_prefix("MSCEN"))) {
            magic.parse::<u32>().map_err(|error| format!("invalid binary archive version: {error}"))?
        } else if host == "editor" {
            ron::de::from_bytes::<RonHeader>(&bytes).map_err(|error| format!("read scene schema: {error}"))?.schema_version
        } else { return Err("Player startup scene is missing binary archive magic".into()); };
        Ok(Self { host, startup_scene, archive_version, scene_sha256: format!("{:x}", Sha256::digest(&bytes)) })
    }
}

#[derive(Serialize)]
struct Report<'a> {
    schema: u32,
    fixed_dt: f32,
    candidate: Option<&'a str>,
    #[serde(flatten)]
    input: SceneInput,
    cases: Vec<Trace>,
}

#[derive(Serialize)]
struct Trace { id: &'static str, variant: &'static str, frames: Vec<Frame> }

#[derive(Debug, Serialize, PartialEq)]
struct Frame {
    step: u64,
    stable_id: u64,
    fixed_dt: f32,
    center: [f32; 2],
    velocity: [f32; 2],
    angle: f32,
    angular_velocity: f32,
    mass: Option<f32>,
    inertia: Option<f32>,
    sleeping: Option<bool>,
    frozen: bool,
    force: Option<ConstantForce2D>,
}

pub fn run(host: &mut impl Host, options: &Options, input: SceneInput) -> Result<(), String> {
    if options.legacy && input.host == "editor" && input.archive_version != 69 {
        return Err(format!("CF2-09 requires the source v69 archive, got v{}", input.archive_version));
    }
    if input.host == "player" && input.archive_version != crate::SCENE_SCHEMA_VERSION {
        return Err(format!("expected a current Cook archive, got v{}", input.archive_version));
    }
    let suite = if options.legacy { &[Case::Legacy][..] } else { Case::SUITE };
    let mut cases = Vec::with_capacity(suite.len());
    for &case in suite.iter().filter(|case| options.case.as_deref().is_none_or(|id| case.id() == id)) {
        cases.push(record(host, case).map_err(|error| format!("{} {}: {error}", case.id(), case.variant()))?);
    }
    if cases.is_empty() { return Err("no constant force case matches the selected suite".into()); }
    if let (Some(single), Some(batch)) = (cases.iter().find(|trace| trace.variant == "world"), cases.iter().find(|trace| trace.variant == "world_batched")) {
        if !batch.frames.starts_with(&single.frames) { return Err("CF2-01 batched replay differs from the same four individual steps".into()); }
    }
    verify_recovery(&cases)?;
    let count = cases.iter().map(|trace| trace.frames.len()).sum::<usize>();
    let report = Report { schema: 1, fixed_dt: DT, candidate: options.candidate.as_deref(), input, cases };
    let bytes = serde_json::to_vec_pretty(&report).map_err(|error| error.to_string())?;
    if let Some(parent) = options.output.parent().filter(|path| !path.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| format!("create {}: {error}", parent.display()))?;
    }
    std::fs::write(&options.output, bytes).map_err(|error| format!("write {}: {error}", options.output.display()))?;
    println!("ConstantForce2D: {} variants, {count} samples, {}", report.cases.len(), options.output.display());
    Ok(())
}

fn verify_recovery(traces: &[Trace]) -> Result<(), String> {
    let find = |case: Case| traces.iter().find(|trace| trace.variant == case.variant());
    for &case in Case::SUITE {
        let (Some(trace), Some(control)) = (find(case), case.recovery_control().and_then(find)) else { continue; };
        let (before, restored) = (&trace.frames[2], &trace.frames[3]);
        let (initial, expected) = (&control.frames[0], &control.frames[1]);
        let near = |actual: f32, expected: f32| (actual - expected).abs() <= 2e-5;
        let movement_matches = (0..2).all(|axis| {
            near(restored.center[axis] - before.center[axis], expected.center[axis] - initial.center[axis])
                && near(restored.velocity[axis], expected.velocity[axis])
        });
        if !movement_matches || !near(restored.angle - before.angle, expected.angle - initial.angle) || !near(restored.angular_velocity, expected.angular_velocity) {
            return Err(format!("CF2-06 {} first eligible step differs from its control", case.variant()));
        }
    }
    Ok(())
}

#[derive(Resource)]
struct Recorder { case: Case, actor: Entity, frames: Vec<Frame>, error: Option<String> }

#[derive(Resource)]
struct Installed;

fn record(host: &mut impl Host, case: Case) -> Result<Trace, String> {
    let app = host.reset()?;
    if !app.world.contains_resource::<Installed>() {
        app.add_systems(Stage::FixedUpdate, before_step.after(me_script::ScriptFixedUpdate).before(PhysicsFixedUpdate));
        app.add_systems(Stage::FixedUpdate, after_step.after(PhysicsFixedUpdate).before(me_script::ScriptPhysicsEvents));
        app.world.insert_resource(Installed);
    }
    let world = &mut app.world;
    if case == Case::Legacy {
        if world.query::<&ConstantForce2D>().iter(world).next().is_some() { return Err("legacy scene gained Constant Force 2D".into()); }
        let legacy_image = world.query::<(&SceneRecordId, &crate::UiRawImage)>().iter(world)
            .any(|(id, image)| id.0 == 6902 && !image.raycast_target);
        if !legacy_image { return Err("legacy scene lost the Raw Image witness or its raycast target setting".into()); }
    }
    let actor = {
        let stable_id = case.stable_id();
        let mut records = world.query::<(Entity, &SceneRecordId)>();
        let mut actors = records.iter(world).filter(|(_, record)| record.0 == stable_id).map(|(entity, _)| entity);
        let actor = actors.next().ok_or_else(|| format!("missing stable ID {stable_id}"))?;
        if actors.next().is_some() { return Err(format!("duplicate stable ID {stable_id}")); }
        actor
    };
    let mut time = world.resource_mut::<Time>();
    time.fixed_dt = DT;
    time.max_fixed_substeps = 8;
    let initial = sample(world, actor, 0)?;
    let mut truth = Truth::new(case);
    truth.check(&initial).map_err(|error| format!("F0: {error}"))?;
    world.insert_resource(Recorder { case, actor, frames: vec![initial], error: None });

    let input: Result<(), String> = (|| {
        if case == Case::WorldBatched {
            host.app().tick(0.0);
            host.app().tick(2.0 * DT);
            let before = sample(&host.app().world, actor, 2)?;
            host.paused_frame(2.0 * DT)?;
            if sample(&host.app().world, actor, 2)? != before { return Err("paused frame changed fixed-step state".into()); }
            host.app().tick(0.0);
            host.app().tick(2.0 * DT);
            host.step_once()?;
        } else {
            for _ in 0..case.steps() { host.app().tick(DT); }
        }
        Ok(())
    })();
    let recorder = host.app().world.remove_resource::<Recorder>().ok_or("missing fixed-step recorder")?;
    input?;
    if let Some(error) = recorder.error { return Err(error); }
    if recorder.frames.len() != case.steps() + 1 { return Err(format!("expected {} fixed steps, observed {}", case.steps(), recorder.frames.len() - 1)); }
    for frame in recorder.frames.iter().skip(1) { truth.check(frame).map_err(|error| format!("F{}: {error}", frame.step))?; }
    Ok(Trace { id: case.id(), variant: case.variant(), frames: recorder.frames })
}

fn before_step(world: &mut World) {
    let Some(recorder) = world.get_resource::<Recorder>() else { return; };
    if recorder.error.is_some() { return; }
    let (case, actor, step) = (recorder.case, recorder.actor, recorder.frames.len());
    if let Err(error) = case.replay(world, actor, step) { world.resource_mut::<Recorder>().error = Some(format!("F{step}: {error}")); }
}

fn after_step(world: &mut World) {
    let Some(recorder) = world.get_resource::<Recorder>() else { return; };
    if recorder.error.is_some() { return; }
    let step = recorder.frames.len() as u64;
    let result = sample(world, recorder.actor, step);
    let mut recorder = world.resource_mut::<Recorder>();
    match result {
        Ok(frame) => recorder.frames.push(frame),
        Err(error) => recorder.error = Some(format!("F{step}: {error}")),
    }
}

fn sample(world: &World, actor: Entity, step: u64) -> Result<Frame, String> {
    let sample = sample_physics_2d(world, &[], &[], &[actor]);
    if sample.fixed_step != step { return Err(format!("expected step {step}, sampled {}", sample.fixed_step)); }
    let stable_id = world.get::<SceneRecordId>(actor).ok_or("missing stable ID")?.0;
    let (center, velocity, angle, angular_velocity, mass, inertia) = if let Some(body) = sample.bodies[0] {
        (body.center_of_mass.to_array(), body.linear_velocity.to_array(), body.angle, body.angular_velocity, Some(body.mass), Some(body.angular_inertia))
    } else {
        let [x, y, _] = world.get::<LocalTransform>(actor).ok_or("missing transform")?.translation;
        ([x, y], [0.0; 2], 0.0, 0.0, None, None)
    };
    let physics = world.resource::<PhysicsWorld2D>();
    let force = world.get::<ConstantForce2D>(actor).copied();
    let force = if step == 0 { force } else { force.map(ConstantForce2D::normalized) };
    Ok(Frame { step, stable_id, fixed_dt: sample.fixed_dt, center, velocity, angle, angular_velocity, mass, inertia,
        sleeping: physics.body_is_sleeping(actor), frozen: physics.body_is_frozen(actor), force })
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_physics::{PhysicsPlugin, sync_bodies_and_colliders_2d};

    struct SceneHost { app: App, scene: crate::SceneAsset }

    impl Host for SceneHost {
        fn reset(&mut self) -> Result<&mut App, String> {
            crate::restore_scene_snapshot(&mut self.app.world, &self.scene);
            sync_bodies_and_colliders_2d(&mut self.app.world);
            Ok(&mut self.app)
        }
        fn app(&mut self) -> &mut App { &mut self.app }
        fn paused_frame(&mut self, _: f32) -> Result<(), String> { self.app.tick_edit_only(); Ok(()) }
        fn step_once(&mut self) -> Result<(), String> { self.app.tick_fixed_once(); Ok(()) }
    }

    #[test]
    fn constant_force_2d_probe_resamples_spin_from_loaded_authoring() {
        let source = format!(r#"(
            schema_version: {}, name: "CF2-03", physics_2d: (gravity: (0.0, 0.0)), entities: [(
                stable_id: 106, name: "Spinning", tag: "", parent_id: None, sibling_index: 0,
                translation: (0.0, 8.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
                rigid_body_2d: Some((gravity_scale: 0.0, angular_damping: 0.0, can_sleep: false)),
                collider_2d: Some((shape: Cuboid(half_extents: (1.0, 1.0)), density: 1.5)),
                constant_force_2d: Some((enabled: true, world_force: (0.0, 0.0), local_force: (384.0, 0.0), torque: -256.0)),
            )],
        )"#, crate::SCENE_SCHEMA_VERSION);
        let mut app = App::new();
        app.add_plugin(PhysicsPlugin);
        let mut host = SceneHost { app, scene: ron::from_str(&source).unwrap() };
        let trace = record(&mut host, Case::Spinning).unwrap();
        assert_eq!(trace.frames.len(), 5);
        assert_eq!(trace.frames[1].velocity, [1.0, 0.0]);
        assert!(trace.frames[2].velocity[1] < 0.0);
        assert!((trace.frames[4].velocity[1] - (-0.156_094_94)).abs() < 2e-5);
    }
}
