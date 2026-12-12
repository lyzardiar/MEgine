//! Shared fixed-step report contract for the Editor and Player sub-emitter probes.

mod actions;
pub mod trails;

pub use actions::{ActionReceipt, ReplayActions};
use crate::particle_collision_evidence;
use me_ecs::World;
use me_vfx::{MAX_PARTICLES_PER_SESSION_2D, MAX_SUB_EMITTER_BIRTHS_PER_STEP_2D, ParticleRuntime2D,
    ParticleSubEmitterBirth2D, ParticleSubEmitterDrop2D as DropReason, ParticleSubEmitterRejection2D as Rejection,
    ParticleSubEmitterRequest2D, ParticleSubEmitterTrigger2D as Trigger, ParticleSubEmitterWarning2D};
use serde::Serialize;
use std::{collections::BTreeMap, fs, path::{Component, Path, PathBuf}};

pub const STEP_BUDGET: &str = "--particle-2d-subemitter-step-budget";
pub const SESSION_CAPACITY: &str = "--particle-2d-session-capacity";
pub const COLLISION_QUERY_BUDGET: &str = "--particle-2d-collision-query-budget";
pub const ACTIONS: &str = "--particle-2d-subemitter-actions";
pub const TRAIL_EVIDENCE: &str = "--particle-2d-trail-evidence";
pub const TRAIL_BUDGET: &str = "--particle-2d-trail-point-budget";

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Budgets {
    subemitter_step: Option<u32>,
    session_capacity: Option<u32>,
    collision_queries: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trail_points: Option<u32>,
}

impl Budgets {
    pub fn set(&mut self, flag: &str, value: u32) -> Result<(), String> {
        let slot = match flag {
            STEP_BUDGET if value > MAX_SUB_EMITTER_BIRTHS_PER_STEP_2D => return Err(format!("{flag} exceeds {MAX_SUB_EMITTER_BIRTHS_PER_STEP_2D}")),
            SESSION_CAPACITY if value as usize > MAX_PARTICLES_PER_SESSION_2D => return Err(format!("{flag} exceeds {MAX_PARTICLES_PER_SESSION_2D}")),
            STEP_BUDGET => &mut self.subemitter_step,
            SESSION_CAPACITY => &mut self.session_capacity,
            COLLISION_QUERY_BUDGET => &mut self.collision_queries,
            TRAIL_BUDGET if value as usize <= me_vfx::MAX_PARTICLE_TRAIL_POINTS_PER_SESSION_2D => &mut self.trail_points,
            TRAIL_BUDGET => return Err(format!("{flag} exceeds the production trail point capacity")),
            _ => return Err(format!("unknown particle budget {flag}")),
        };
        if slot.is_some() { return Err(format!("duplicate {flag}")); }
        *slot = Some(value);
        Ok(())
    }

    pub fn is_default(self) -> bool { self.subemitter_step.is_none() && self.session_capacity.is_none() && self.collision_queries.is_none() && self.trail_points.is_none() }
}

#[derive(Serialize)]
pub struct Report {
    fixed_dt: f64,
    budgets: Budgets,
    frames: Vec<Frame>,
}

#[derive(Serialize)]
struct Frame {
    #[serde(flatten)]
    collision: particle_collision_evidence::Frame,
    subemitters: Step,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    actions: Vec<ActionReceipt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trails: Option<trails::Frame>,
}

#[derive(Serialize)]
struct Step {
    requested: u64,
    born: u32,
    rejected: u64,
    dropped: u64,
    alive: usize,
    rejections: BTreeMap<&'static str, u64>,
    drops: BTreeMap<&'static str, u64>,
    requests: Vec<Request>,
    births: Vec<Birth>,
    warnings: Vec<Warning>,
}

#[derive(Serialize)]
struct Request {
    step: u64,
    parent_id: u64,
    parent_ordinal: u64,
    trigger: &'static str,
    target_id: u64,
    count: u32,
    first_target_ordinal: Option<u64>,
    born: u32,
    dropped: Option<&'static str>,
    rejected: Option<&'static str>,
}

#[derive(Serialize)]
struct Birth {
    step: u64,
    parent_id: u64,
    parent_ordinal: u64,
    trigger: &'static str,
    target_id: u64,
    target_ordinal: u64,
    actual_seed: u32,
    world_xyz: [f32; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    local_xyz: Option<[f32; 3]>,
    age_ticks: u64,
}

#[derive(Serialize)]
struct Warning {
    parent_id: u64,
    slot: &'static str,
    target_id: u64,
    reason: &'static str,
}

const DROPS: [DropReason; 3] = [DropReason::TargetCapacity, DropReason::SessionCapacity, DropReason::StepBudget];
const REJECTIONS: [Rejection; 5] = [Rejection::SubEmitterSelfReference, Rejection::SubEmitterTargetMissing,
    Rejection::SubEmitterTargetIneligible, Rejection::SubEmitterTargetInactive, Rejection::SubEmitterInvalidTransform];

impl Report {
    pub fn begin(world: &mut World, budgets: Budgets) -> Result<Self, String> {
        let mut runtime = world.get_resource_mut::<ParticleRuntime2D>().ok_or("missing ParticleRuntime2D")?;
        let sim = runtime.simulation_mut();
        if sim.sub_emitter_step().step != 0 { return Err("particle sub-emitter capture must begin at F0".into()); }
        if let Some(limit) = budgets.subemitter_step { sim.set_max_sub_emitter_births_per_step(limit); }
        if let Some(limit) = budgets.session_capacity { sim.set_max_particles_per_session(limit as usize); }
        if let Some(limit) = budgets.collision_queries { sim.set_max_collision_queries_per_step(limit); }
        if let Some(limit) = budgets.trail_points { sim.set_max_trail_points_per_session(limit as usize); }
        sim.capture_sub_emitter_trace(true);
        sim.capture_collision_trace(true);
        Ok(Self { fixed_dt: sim.fixed_dt(), budgets, frames: Vec::new() })
    }

    pub fn sample(&mut self, world: &World, frame: u64) -> Result<(), String> {
        let sim = world.get_resource::<ParticleRuntime2D>().ok_or("missing ParticleRuntime2D")?.simulation();
        let stats = sim.sub_emitter_step();
        if stats.step != frame || frame != self.frames.len() as u64 {
            return Err(format!("non-contiguous sub-emitter capture F{frame}: runtime F{}, next expected F{}", stats.step, self.frames.len()));
        }
        let drops: BTreeMap<_, _> = DROPS.into_iter().map(|reason| (drop_name(reason), stats.dropped(reason))).collect();
        let rejections: BTreeMap<_, _> = REJECTIONS.into_iter().map(|reason| (rejection_name(reason), stats.rejected(reason))).collect();
        let dropped = drops.values().sum();
        let rejected = rejections.values().sum();
        let requests = sim.sub_emitter_requests().iter().copied().map(|row| request(row, frame)).collect::<Result<Vec<_>, _>>()?;
        let births = sim.sub_emitter_births().iter().copied().map(|row| birth(row, frame)).collect::<Result<Vec<_>, _>>()?;
        let warnings = sim.sub_emitter_warnings().iter().copied().map(|row| warning(row, frame)).collect::<Result<Vec<_>, _>>()?;
        if stats.born as usize != births.len() || stats.requested != u64::from(stats.born) + dropped
            || requests.iter().filter(|row| row.rejected.is_some()).count() as u64 != rejected
            || requests.iter().filter(|row| row.rejected.is_none()).map(|row| u64::from(row.count)).sum::<u64>() != stats.requested
        {
            return Err(format!("sub-emitter counts and trace disagree at F{frame}"));
        }
        let collision = particle_collision_evidence::sample(world, frame).ok_or("missing ParticleRuntime2D")?;
        self.frames.push(Frame { collision, actions: Vec::new(), trails: None, subemitters: Step {
            requested: stats.requested, born: stats.born, dropped, rejected, alive: stats.alive, drops, rejections, requests, births, warnings,
        } });
        Ok(())
    }

    /// Sample first, then apply and record any actions at this fixed-step boundary.
    pub fn sample_with_actions(&mut self, world: &mut World, frame: u64, actions: Option<&mut ReplayActions>) -> Result<(), String> {
        self.sample_with_trails(world, frame, actions, None)
    }

    pub fn sample_with_trails(&mut self, world: &mut World, frame: u64, actions: Option<&mut ReplayActions>, trails: Option<trails::Frame>) -> Result<(), String> {
        self.sample(world, frame)?;
        let sample = self.frames.last_mut().unwrap();
        sample.trails = trails;
        if let Some(actions) = actions {
            sample.actions = actions.after_sample(world, frame)?;
        }
        Ok(())
    }
}

fn trigger_name(trigger: Trigger) -> &'static str { match trigger { Trigger::Collision => "Collision", Trigger::LifetimeEnd => "LifetimeEnd" } }

fn rejection_name(reason: Rejection) -> &'static str {
    match reason {
        Rejection::SubEmitterSelfReference => "SubEmitterSelfReference",
        Rejection::SubEmitterTargetMissing => "SubEmitterTargetMissing",
        Rejection::SubEmitterTargetIneligible => "SubEmitterTargetIneligible",
        Rejection::SubEmitterTargetInactive => "SubEmitterTargetInactive",
        Rejection::SubEmitterInvalidTransform => "SubEmitterInvalidTransform",
    }
}

fn drop_name(reason: DropReason) -> &'static str {
    match reason {
        DropReason::TargetCapacity => "TargetCapacity",
        DropReason::SessionCapacity => "SessionCapacity",
        DropReason::StepBudget => "StepBudget",
    }
}

fn request(row: ParticleSubEmitterRequest2D, frame: u64) -> Result<Request, String> {
    if row.step != frame { return Err(format!("sub-emitter request for F{} in F{frame}", row.step)); }
    let parent_id = row.parent_id.ok_or_else(|| format!("sub-emitter request at F{frame} has no parent scene record ID"))?;
    Ok(Request { step: row.step, parent_id, parent_ordinal: row.parent_ordinal, trigger: trigger_name(row.trigger), target_id: row.target_id,
        count: row.count, first_target_ordinal: row.first_target_ordinal, born: row.born,
        dropped: row.dropped.map(drop_name), rejected: row.rejected.map(rejection_name) })
}

fn birth(row: ParticleSubEmitterBirth2D, frame: u64) -> Result<Birth, String> {
    if row.step != frame || !row.world_xyz.is_finite() || row.age_ticks != 0 { return Err(format!("invalid sub-emitter birth at F{frame}: {row:?}")); }
    let parent_id = row.parent_id.ok_or_else(|| format!("sub-emitter birth at F{frame} has no parent scene record ID"))?;
    Ok(Birth { step: row.step, parent_id, parent_ordinal: row.parent_ordinal, trigger: trigger_name(row.trigger), target_id: row.target_id,
        target_ordinal: row.target_ordinal, actual_seed: row.actual_seed, world_xyz: row.world_xyz.to_array(),
        local_xyz: row.local_xyz.map(|position| position.to_array()), age_ticks: row.age_ticks })
}

fn warning(row: ParticleSubEmitterWarning2D, frame: u64) -> Result<Warning, String> {
    let parent_id = row.parent_id.ok_or_else(|| format!("F{frame} warning has no parent scene record ID"))?;
    Ok(Warning { parent_id, slot: trigger_name(row.slot), target_id: row.target_id, reason: rejection_name(row.reason) })
}

pub fn prepare_output(path: &Path, extension: &str) -> Result<PathBuf, String> {
    let artifacts = std::env::current_dir().map_err(|err| err.to_string())?.join("tmp/docs-artifacts");
    let output = std::path::absolute(path).map_err(|err| err.to_string())?;
    if !output.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        || !output.starts_with(&artifacts) || output.components().any(|part| part == Component::ParentDir)
    {
        return Err(format!("expected a .{extension} output under tmp/docs-artifacts: {}", path.display()));
    }
    let parent = output.parent().ok_or("missing evidence parent")?;
    let resolve = |error: std::io::Error| format!("prepare evidence {}: {error}", path.display());
    fs::create_dir_all(&artifacts).map_err(resolve)?;
    let artifacts = artifacts.canonicalize().map_err(resolve)?;
    let ancestor = parent.ancestors().find(|ancestor| ancestor.exists()).ok_or("missing evidence ancestor")?;
    if !ancestor.canonicalize().map_err(resolve)?.starts_with(&artifacts) {
        return Err(format!("output parent resolves outside tmp/docs-artifacts: {}", path.display()));
    }
    fs::create_dir_all(parent).map_err(resolve)?;
    let parent = parent.canonicalize().map_err(resolve)?;
    if !parent.starts_with(&artifacts) || fs::symlink_metadata(&output).is_ok_and(|meta| !meta.is_file()) {
        return Err(format!("invalid evidence output: {}", path.display()));
    }
    Ok(parent.join(output.file_name().ok_or("missing evidence filename")?))
}
