use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use me_ecs::{Entity, ParentEntity, Resource, SceneActive, World};

use crate::{ParticleRuntime2D, ParticleStats2D, ParticleSystem2D};

pub const MAX_PARTICLE_SCRIPT_EMIT_REQUESTS_2D: usize = 4096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParticleScriptEmitResult2D {
    NoOp,
    Unavailable,
    TargetMissing,
    UnsupportedBackend,
    Inactive,
    QueueFull,
    Queued,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParticleScriptEmitTarget2D {
    entity: Entity,
    play_generation: u64,
    emitter_generation: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParticleBirthSource2D { Burst, Continuous, Script }

/// An actual ordinary-emitter birth in the last completed fixed step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleStepBirth2D {
    pub key: u64,
    pub play_generation: Option<u64>,
    pub emitter_generation: u64,
    pub global_step: u64,
    pub local_step: u64,
    pub source: ParticleBirthSource2D,
    pub ordinal: u64,
    pub actual_seed: u32,
    pub age_ticks: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleStepEmitter2D {
    pub key: u64,
    pub play_generation: Option<u64>,
    pub emitter_generation: u64,
    pub global_step: u64,
    pub local_step: u64,
    pub actual_seed: Option<u32>,
    pub stats: ParticleStats2D,
}

#[derive(Resource)]
pub(crate) struct ScriptEmitQueue {
    play_generation: u64,
    generations: HashMap<u64, u64>,
    pending: HashMap<u64, Vec<u32>>,
    len: usize,
}

impl ScriptEmitQueue {
    pub(crate) fn new() -> Self {
        static NEXT_PLAY_GENERATION: AtomicU64 = AtomicU64::new(1);
        Self { play_generation: NEXT_PLAY_GENERATION.fetch_add(1, Ordering::Relaxed), generations: HashMap::new(), pending: HashMap::new(), len: 0 }
    }

    pub(crate) fn play_generation(&self) -> u64 { self.play_generation }
    pub(crate) fn generation(&self, key: u64) -> u64 { self.generations.get(&key).copied().unwrap_or(0) }

    fn target(&self, entity: Entity) -> ParticleScriptEmitTarget2D {
        ParticleScriptEmitTarget2D { entity, play_generation: self.play_generation, emitter_generation: self.generation(entity.to_bits()) }
    }

    fn has_room(&self, staged_count: usize) -> bool { staged_count < MAX_PARTICLE_SCRIPT_EMIT_REQUESTS_2D - self.len }

    fn push(&mut self, key: u64, count: u32) {
        self.pending.entry(key).or_default().push(count);
        self.len += 1;
    }

    // Each bucket belongs to this Play session and the key's current emitter generation.
    pub(crate) fn invalidate(&mut self, key: u64) {
        let generation = self.generations.entry(key).or_default();
        *generation = generation.wrapping_add(1);
        if let Some(requests) = self.pending.remove(&key) { self.len -= requests.len(); }
    }

    pub(crate) fn take_pending(&mut self) -> HashMap<u64, Vec<u32>> {
        self.len = 0;
        std::mem::take(&mut self.pending)
    }
}

/// Open the Play queue before startup callbacks run. F0 initialization adopts it.
pub fn begin_particle_script_emit_session_2d(world: &mut World) {
    world.remove_resource::<ParticleRuntime2D>();
    world.insert_resource(ScriptEmitQueue::new());
}

fn queue(world: &World) -> Option<&ScriptEmitQueue> {
    world.get_resource::<ScriptEmitQueue>().or_else(|| world.get_resource::<ParticleRuntime2D>()?.simulation().script_emit.as_ref())
}

/// Check a positive request in a writable script callback. The host validates the count and routes GPU targets.
pub fn check_particle_script_emit_2d(world: &World, entity: Entity, staged_count: usize) -> Result<ParticleScriptEmitTarget2D, ParticleScriptEmitResult2D> {
    use ParticleScriptEmitResult2D::*;

    let queue = queue(world).ok_or(Unavailable)?;
    let config = world.get::<ParticleSystem2D>(entity).ok_or(TargetMissing)?;
    if !config.enabled || config.trigger_only || !hierarchy_active(world, entity) { return Err(Inactive); }
    if !queue.has_room(staged_count) { return Err(QueueFull); }
    Ok(queue.target(entity))
}

/// Commit in callback operation order. A stale token consumes neither queue space nor ordinals.
pub fn commit_particle_script_emit_2d(world: &mut World, entity: Entity, target: ParticleScriptEmitTarget2D, count: u32) -> bool {
    if count == 0 || check_particle_script_emit_2d(world, entity, 0) != Ok(target) { return false; }
    let key = entity.to_bits();
    if let Some(mut queue) = world.get_resource_mut::<ScriptEmitQueue>() {
        queue.push(key, count);
    } else {
        let mut runtime = world.resource_mut::<ParticleRuntime2D>();
        runtime.simulation_mut().script_emit.as_mut().unwrap().push(key, count);
    }
    true
}

/// Call when a committed lifecycle change invalidates this target, including during a zero-step frame.
/// For a hierarchy change, call for each affected emitter.
pub fn invalidate_particle_script_emit_target_2d(world: &mut World, entity: Entity) {
    let key = entity.to_bits();
    if let Some(mut queue) = world.get_resource_mut::<ScriptEmitQueue>() { queue.invalidate(key); }
    if let Some(mut runtime) = world.get_resource_mut::<ParticleRuntime2D>() { runtime.simulation_mut().invalidate_script_emit_target(key); }
}

/// Retire the old CPU membership after component removal commits, even if it was reattached.
pub fn detach_particle_runtime_target_2d(world: &mut World, entity: Entity) {
    let key = entity.to_bits();
    if let Some(mut queue) = world.get_resource_mut::<ScriptEmitQueue>() { queue.invalidate(key); }
    if let Some(mut runtime) = world.get_resource_mut::<ParticleRuntime2D>() { runtime.simulation_mut().detach_emitter(key); }
}

pub(crate) fn hierarchy_active(world: &World, mut entity: Entity) -> bool {
    // Match SceneHierarchy: a missing parent ends the chain and a cycle is inactive.
    for _ in 0..world.entities().len() {
        if world.get::<SceneActive>(entity).is_some_and(|active| !active.0) { return false; }
        let Some(parent) = world.get::<ParentEntity>(entity) else { return true };
        if !world.entities().contains(parent.0) { return true; }
        entity = parent.0;
    }
    false
}
