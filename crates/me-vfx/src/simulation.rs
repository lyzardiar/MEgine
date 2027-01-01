use std::collections::{HashMap, VecDeque, hash_map::RandomState};
use std::hash::{BuildHasher, Hasher};

use me_base::{Mat4, Vec2, Vec3};

use crate::emission::{EmissionSchedule, quantize_ticks};
use crate::collision::{CollisionStep, Motion, MotionResult, QueryBudget, DEFAULT_MAX_COLLISION_QUERIES_PER_STEP_2D, NoopParticleCollisionQuery2D,
    ParticleCollisionQuery2D, ParticleCollisionStats2D, ParticleCollisionTrace2D, ParticleMotionSample2D};
use crate::script_emit::{ParticleBirthSource2D, ParticleStepBirth2D, ParticleStepEmitter2D, ScriptEmitQueue};

use crate::{MAX_SUB_EMITTER_BIRTHS_PER_STEP_2D, ParticleRingBuffer2D, ParticleSeed, ParticleSortMode, ParticleSubEmitterBirth2D, ParticleSubEmitterRequest2D,
    ParticleSubEmitterStep2D, ParticleSystem2D, ParticleValidationError};
mod particle;
mod gpu_mirror;
use gpu_mirror::GpuMirrorRegistry2D;
pub use gpu_mirror::{MAX_GPU_MIRROR_PARTICLES, ParticleGpuMirrorJournal2D, ParticleGpuMirrorStep2D, gpu_mirror_block_reason};
mod ring_buffer;
mod sub_emitters;
mod trails;
use particle::{AgeProgress, Particle, Plane2D};
pub use ring_buffer::*;
use sub_emitters::{SubEmitterRuntime, TriggerCapture};
use trails::TrailRuntime;
pub use trails::{EmitterTrails2D, MAX_PARTICLE_TRAIL_POINTS_PER_SESSION_2D, ParticleTrail2D, ParticleTrailPoint2D,
    ParticleTrailPoints2D, ParticleTrailStats2D};

pub const MAX_PARTICLES_PER_SESSION_2D: usize = 262_144;
pub const MAX_PENDING_PARTICLE_EMITS_2D: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleEmitResult2D { NoOp, TargetMissing, Inactive, QueueFull, Queued }

/// Optional seed source for the next host replay initialization. Removed before F0 sync.
#[doc(hidden)]
#[derive(me_ecs::Resource)]
pub struct ParticleReplaySeedSource2D(pub Box<dyn FnMut() -> u32 + Send + Sync>);

#[derive(Clone, Copy, Debug)]
pub struct EmitterInput2D<'a> {
    pub key: u64,
    pub hierarchy_order: u32,
    pub hierarchy_active: bool,
    pub config: &'a ParticleSystem2D,
    pub world_transform: Mat4,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ParticleStats2D {
    pub requested: u64,
    pub spawned: u64,
    pub expired: u64,
    pub dropped_capacity: u64,
    pub replaced: u64,
    pub evicted_resize: u64,
    pub alive: usize,
    pub collision: ParticleCollisionStats2D,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleQuad2D {
    pub ordinal: u64,
    pub center: Vec3,
    /// The two full-length world edges. Offset by half an edge to find a corner.
    pub edge_x: Vec3,
    pub edge_y: Vec3,
    /// Straight-alpha linear RGBA.
    pub color: [f32; 4],
    /// Index into the emitter's active flipbook, including explicit empty frame slots.
    pub frame_index: Option<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParticleDiagnostic2D {
    InvalidParameters(ParticleValidationError),
    InvalidTransform,
    NonFiniteState,
    CollisionBudgetExhausted,
}

impl std::fmt::Display for ParticleDiagnostic2D {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidParameters(error) => error.fmt(f),
            Self::InvalidTransform => f.write_str("expected a finite, nondegenerate world XY plane"),
            Self::NonFiniteState => f.write_str("reclaimed a particle with non-finite state"),
            Self::CollisionBudgetExhausted => f.write_str("particle 2D collision query budget exhausted; degraded remaining sweeps"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InvalidParticleFixedStep2D(pub f64);

impl std::fmt::Display for InvalidParticleFixedStep2D {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "particle fixed step must be in [0.0001, 0.25] seconds, got {}", self.0)
    }
}

impl std::error::Error for InvalidParticleFixedStep2D {}

pub struct EmitterSnapshot2D<'a> {
    pub key: u64,
    pub hierarchy_order: u32,
    pub world_z: f32,
    pub config: &'a ParticleSystem2D,
    pub frame: u64,
    pub actual_seed: Option<u32>,
    pub prewarm_steps: u64,
    pub prewarm_clipped_from: Option<u64>,
    pub stats: ParticleStats2D,
    pub diagnostic: Option<&'a ParticleDiagnostic2D>,
    pub session_generation: Option<u64>,
}

pub struct ParticleSimulation2D {
    fixed_dt: f64,
    seed_source: Box<dyn FnMut() -> u32 + Send + Sync>,
    sub_emitter_seed_source: Box<dyn FnMut() -> u32 + Send + Sync>,
    emitters: HashMap<u64, Emitter>,
    order: Vec<u64>,
    emit_candidates: Vec<u64>,
    sync_generation: u64,
    session_generation: u64,
    capacity: usize,
    query_budget: QueryBudget,
    capture_collision_trace: bool,
    capture_ring_buffer_trace: bool,
    sub_emitters: SubEmitterRuntime,
    pub(crate) script_emit: Option<ScriptEmitQueue>,
    capture_step_births: bool,
    step_births: Vec<ParticleStepBirth2D>,
    trails: TrailRuntime,
    trail_emitters: Vec<u64>,
    gpu_mirrors: GpuMirrorRegistry2D,
}

fn random_seed() -> u32 { RandomState::new().build_hasher().finish() as u32 }

impl ParticleSimulation2D {
    pub fn new(fixed_dt: f64) -> Result<Self, InvalidParticleFixedStep2D> {
        Self::with_seed_source(fixed_dt, random_seed)
    }

    pub fn with_seed_source(fixed_dt: f64, seed_source: impl FnMut() -> u32 + Send + Sync + 'static) -> Result<Self, InvalidParticleFixedStep2D> {
        Self::with_seed_sources(fixed_dt, seed_source, random_seed)
    }

    /// Independent sources keep RandomOnPlay targets from advancing the ordinary emitter stream.
    pub fn with_seed_sources(fixed_dt: f64, seed_source: impl FnMut() -> u32 + Send + Sync + 'static,
        sub_emitter_seed_source: impl FnMut() -> u32 + Send + Sync + 'static) -> Result<Self, InvalidParticleFixedStep2D> {
        if !(0.0001..=0.25).contains(&fixed_dt) { return Err(InvalidParticleFixedStep2D(fixed_dt)); }
        Ok(Self {
            fixed_dt,
            seed_source: Box::new(seed_source),
            sub_emitter_seed_source: Box::new(sub_emitter_seed_source),
            emitters: HashMap::new(),
            order: Vec::new(),
            emit_candidates: Vec::new(),
            sync_generation: 0,
            session_generation: 0,
            capacity: MAX_PARTICLES_PER_SESSION_2D,
            query_budget: QueryBudget { used: 0, limit: DEFAULT_MAX_COLLISION_QUERIES_PER_STEP_2D },
            capture_collision_trace: false,
            capture_ring_buffer_trace: false,
            sub_emitters: SubEmitterRuntime::default(),
            script_emit: None,
            capture_step_births: false,
            step_births: Vec::new(),
            trails: TrailRuntime::default(),
            trail_emitters: Vec::new(),
            gpu_mirrors: GpuMirrorRegistry2D::default(),
        })
    }

    pub(crate) fn set_replay_seed_source(&mut self, source: ParticleReplaySeedSource2D) { self.seed_source = source.0; }

    pub fn fixed_dt(&self) -> f64 { self.fixed_dt }

    /// Clear all emitter identities and session state, retaining fixed-step and seed configuration.
    pub fn clear(&mut self) {
        self.script_emit = self.script_emit.as_ref().map(|_| ScriptEmitQueue::new());
        self.step_births.clear();
        self.emitters.clear();
        self.order.clear();
        self.emit_candidates.clear();
        self.trails.clear();
        self.trail_emitters.clear();
        self.gpu_mirrors.clear();
        self.query_budget.used = 0;
        self.sub_emitters.stats.step = 0;
        self.sub_emitters.clear_reports();
        self.sub_emitters.sync_records(false, []);
    }

    /// Synchronize inputs at initialization or just before a fixed step. Use unique session keys.
    /// The current transforms and F0 session records are available immediately.
    pub fn sync_inputs<'a>(&mut self, inputs: impl IntoIterator<Item = EmitterInput2D<'a>>) {
        self.sync_inputs_with_record_ids(inputs, []);
    }

    /// Project stable scene record IDs onto current session keys. Include non-emitter records to distinguish
    /// missing targets from ineligible ones. Input and record iteration order never controls birth order.
    pub fn sync_inputs_with_record_ids<'a>(&mut self, inputs: impl IntoIterator<Item = EmitterInput2D<'a>>, record_ids: impl IntoIterator<Item = (u64, u64)>) {
        self.sync_generation = self.sync_generation.wrapping_add(1);
        let generation = self.sync_generation;
        self.order.clear();
        let mut reset = false;
        let mut has_sources = false;
        for input in inputs {
            let emitter = self.emitters.entry(input.key).or_insert_with(|| Emitter::new(input.config, self.fixed_dt, self.capture_ring_buffer_trace));
            if emitter.generation != generation { self.order.push(input.key); }
            let emitter_reset = emitter.sync(input, generation, self.fixed_dt, self.script_emit.as_mut());
            if emitter_reset { self.gpu_mirrors.reject_incompatible(input.key); }
            reset |= emitter_reset;
            has_sources |= !input.config.trigger_only && !input.config.sub_emitters.is_empty();
        }
        reset |= self.emitters.len() != self.order.len();
        let mut alive = 0;
        self.emitters.retain(|key, emitter| {
            if emitter.generation != generation {
                if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(*key); }
                self.gpu_mirrors.reject_removed(*key);
                return false;
            }
            alive += emitter.alive_count();
            true
        });
        self.order.sort_unstable_by_key(|key| (self.emitters[key].hierarchy_order, *key));
        self.sub_emitters.sync_records(has_sources, record_ids);
        if reset { self.trails.reclaim(&self.emitters); }
        self.trail_emitters.clear();
        for key in &self.order {
            let emitter = self.emitters.get_mut(key).unwrap();
            if emitter.eligible() && emitter.config.trails.is_some() { self.trail_emitters.push(*key); }
            if emitter.awake {
                emitter.awake = false;
                emitter.start(&mut *self.seed_source, &mut *self.sub_emitter_seed_source, &mut self.session_generation);
                alive += emitter.prewarm(self.fixed_dt, self.capacity.saturating_sub(alive), *key, &mut self.trails);
                reset = true;
            }
        }
        if reset { self.reset_sub_emitter_reports(); }
    }

    fn alive_count(&self) -> usize { self.emitters.values().map(Emitter::alive_count).sum() }

    pub fn play(&mut self, key: u64) -> bool {
        let alive = self.alive_count();
        let Some(emitter) = self.emitters.get_mut(&key) else { return false };
        if !emitter.eligible() || emitter.automatic_running() { return false; }
        let available = self.capacity.saturating_sub(alive - emitter.alive_count());
        emitter.cancel_emits();
        emitter.start(&mut *self.seed_source, &mut *self.sub_emitter_seed_source, &mut self.session_generation);
        if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(key); }
        self.trails.remove_emitter(key);
        emitter.prewarm(self.fixed_dt, available, key, &mut self.trails);
        self.reset_sub_emitter_reports();
        true
    }

    pub fn restart(&mut self, key: u64) -> bool {
        let alive = self.alive_count();
        let Some(emitter) = self.emitters.get_mut(&key) else { return false };
        if !emitter.eligible() { return false; }
        let available = self.capacity.saturating_sub(alive - emitter.alive_count());
        emitter.cancel_emits();
        if let Some(session) = &emitter.session {
            let seed = session.seed;
            emitter.open_session(seed, &mut self.session_generation);
        } else {
            emitter.start(&mut *self.seed_source, &mut *self.sub_emitter_seed_source, &mut self.session_generation);
        }
        if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(key); }
        self.trails.remove_emitter(key);
        emitter.prewarm(self.fixed_dt, available, key, &mut self.trails);
        self.gpu_mirrors.reject_restarted(key);
        self.reset_sub_emitter_reports();
        true
    }

    pub fn stop(&mut self, key: u64) -> bool {
        if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(key); }
        let Some(emitter) = self.emitters.get_mut(&key) else { return false };
        emitter.dynamic_diagnostic = None;
        let removed = emitter.session.take().is_some() | emitter.cancel_emits();
        self.trails.remove_emitter(key);
        if removed {
            self.gpu_mirrors.reject_restarted(key);
            self.reset_sub_emitter_reports();
        }
        removed
    }

    pub(crate) fn invalidate_script_emit_target(&mut self, key: u64) {
        if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(key); }
        if let Some(emitter) = self.emitters.get_mut(&key) {
            emitter.active = false;
            emitter.awake = false;
            emitter.dynamic_diagnostic = None;
            self.trails.remove_emitter(key);
            self.trail_emitters.retain(|&current| current != key);
            if emitter.session.take().is_some() | emitter.cancel_emits() {
                self.gpu_mirrors.reject_restarted(key);
                self.reset_sub_emitter_reports();
            }
        }
    }

    pub fn capture_step_births(&mut self, capture: bool) {
        self.capture_step_births = capture;
        if !capture { self.step_births.clear(); }
    }

    pub(crate) fn detach_emitter(&mut self, key: u64) {
        if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(key); }
        if self.emitters.remove(&key).is_some() {
            self.order.retain(|&current| current != key);
            self.trails.remove_emitter(key);
            self.trail_emitters.retain(|&current| current != key);
            self.gpu_mirrors.reject_removed(key);
            self.reset_sub_emitter_reports();
        }
    }

    pub fn step_births(&self) -> &[ParticleStepBirth2D] { &self.step_births }

    pub fn step_emitter(&self, key: u64) -> Option<ParticleStepEmitter2D> {
        let emitter = self.emitter(key)?;
        Some(ParticleStepEmitter2D {
            key,
            play_generation: self.script_emit.as_ref().map(ScriptEmitQueue::play_generation),
            emitter_generation: self.script_emit.as_ref().map_or(0, |queue| queue.generation(key)),
            global_step: self.sub_emitters.stats.step,
            local_step: emitter.frame,
            actual_seed: emitter.actual_seed,
            stats: emitter.stats,
        })
    }

    /// Clear the emitter's particles and queued births while preserving its session and clock.
    pub fn clear_emitter(&mut self, key: u64) -> bool {
        if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(key); }
        let Some(emitter) = self.emitters.get_mut(&key) else { return false };
        let cancelled = emitter.cancel_emits();
        let Some(session) = &mut emitter.session else { return cancelled };
        session.particles.clear();
        self.trails.remove_emitter(key);
        session.stats.alive = 0;
        session.trace.clear();
        if let Some(trace) = &mut session.ring_buffer_trace { trace.begin_step(); }
        self.gpu_mirrors.reject_cleared(key);
        self.reset_sub_emitter_reports();
        true
    }

    /// Commit an ordinary emitter birth request for the next fixed step.
    pub fn queue_emit(&mut self, key: u64, count: u32) -> ParticleEmitResult2D {
        if count == 0 { return ParticleEmitResult2D::NoOp; }
        let Some(emitter) = self.emitters.get(&key) else { return ParticleEmitResult2D::TargetMissing };
        if !emitter.eligible() || emitter.config.trigger_only { return ParticleEmitResult2D::Inactive; }
        if self.emitters.values().map(|emitter| emitter.pending_emit_batches).sum::<usize>() >= MAX_PENDING_PARTICLE_EMITS_2D {
            return ParticleEmitResult2D::QueueFull;
        }
        let emitter = self.emitters.get_mut(&key).unwrap();
        emitter.pending_emit_batches += 1;
        emitter.pending_emit_count += u64::from(count);
        ParticleEmitResult2D::Queued
    }

    /// Advance every emitter once. Reclaim particles globally before distributing any birth capacity.
    pub fn step(&mut self) { self.step_with_collision(&NoopParticleCollisionQuery2D); }

    pub fn set_max_collision_queries_per_step(&mut self, count: u32) { self.query_budget.limit = count; }
    pub fn max_collision_queries_per_step(&self) -> u32 { self.query_budget.limit }
    pub fn step_collision_queries_used(&self) -> u32 { self.query_budget.used }
    pub fn capture_collision_trace(&mut self, capture: bool) { self.capture_collision_trace = capture; }

    pub fn capture_ring_buffer_trace(&mut self, capture: bool) {
        self.capture_ring_buffer_trace = capture;
        for emitter in self.emitters.values_mut() {
            emitter.capture_ring_buffer_trace = capture;
            if let Some(session) = &mut emitter.session { session.set_ring_buffer_trace(capture); }
            if capture { emitter.finish_ring_buffer_trace(self.fixed_dt); }
        }
    }

    pub fn ring_buffer_trace(&self, key: u64) -> Option<&ParticleRingBufferStep2D> {
        self.emitters.get(&key)?.session.as_ref()?.ring_buffer_trace.as_deref()
    }

    pub fn set_max_particles_per_session(&mut self, count: usize) { self.capacity = count.min(MAX_PARTICLES_PER_SESSION_2D); }
    pub fn set_max_sub_emitter_births_per_step(&mut self, count: u32) { self.sub_emitters.max_births = count.min(MAX_SUB_EMITTER_BIRTHS_PER_STEP_2D); }
    pub fn max_sub_emitter_births_per_step(&self) -> u32 { self.sub_emitters.max_births }
    pub fn sub_emitter_step(&self) -> ParticleSubEmitterStep2D { self.sub_emitters.stats }
    pub fn sub_emitter_requests(&self) -> &[ParticleSubEmitterRequest2D] { &self.sub_emitters.requests }
    pub fn sub_emitter_births(&self) -> &[ParticleSubEmitterBirth2D] { &self.sub_emitters.births }
    pub fn sub_emitter_warnings(&self) -> &[crate::ParticleSubEmitterWarning2D] { &self.sub_emitters.warnings }

    pub fn capture_sub_emitter_trace(&mut self, capture: bool) {
        self.sub_emitters.capture = capture;
        if !capture { self.sub_emitters.requests.clear(); self.sub_emitters.births.clear(); self.sub_emitters.warnings.clear(); }
    }

    fn reset_sub_emitter_reports(&mut self) {
        let had_children = self.sub_emitters.stats.alive != 0;
        self.sub_emitters.clear_reports();
        if had_children {
            self.sub_emitters.stats.alive = self.emitters.values().filter(|emitter| emitter.config.trigger_only)
                .filter_map(|emitter| emitter.session.as_ref()).map(|session| session.particles.len()).sum();
        }
    }

    pub fn collision_trace(&self, key: u64) -> &[ParticleCollisionTrace2D] {
        self.emitters.get(&key).and_then(|emitter| emitter.session.as_ref()).map_or(&[], |session| &session.trace)
    }

    pub fn remap_collision_entities(&mut self, resolve: impl Fn(me_ecs::Entity) -> me_ecs::Entity) {
        for session in self.emitters.values_mut().filter_map(|emitter| emitter.session.as_mut()) {
            for hit in session.stats.collision.last_hit.iter_mut().chain(session.trace.iter_mut().filter_map(|row| row.contact.as_mut())) {
                hit.hit_entity = resolve(hit.hit_entity);
            }
        }
    }

    pub fn motion_samples(&self, key: u64) -> Vec<ParticleMotionSample2D> {
        let Some(emitter) = self.emitters.get(&key) else { return Vec::new(); };
        let (Some(session), Some(plane)) = (&emitter.session, emitter.plane) else { return Vec::new(); };
        session.particles.iter().map(|particle| particle.motion_sample(&emitter.config, plane)).collect()
    }

    pub fn step_with_collision(&mut self, query: &dyn ParticleCollisionQuery2D) {
        let mut pending = self.script_emit.as_mut().map(ScriptEmitQueue::take_pending).unwrap_or_default();
        let mut mirror_steps = self.gpu_mirrors.begin_step(&self.emitters, &pending);
        self.step_births.clear();
        self.query_budget.used = 0;
        self.sub_emitters.stats.step = self.sub_emitters.stats.step.wrapping_add(1);
        self.sub_emitters.clear_reports();
        let mut alive = 0;
        let mut child_alive = 0;
        let mut active_colliders = None;
        let has_pending = !pending.is_empty();
        let global_step = self.sub_emitters.stats.step;
        self.emit_candidates.clear();
        let is_single = self.order.len() == 1;
        for key in &self.order {
            let emitter = self.emitters.get_mut(key).unwrap();
            if let Some(trace) = emitter.session.as_mut().and_then(|session| session.ring_buffer_trace.as_mut()) { trace.begin_step(); }
            let collision = emitter.config.collision;
            let mut events = self.sub_emitters.source(*key, emitter);
            let survivors = if emitter.running() && collision.enabled && collision.collides_with != 0 && *active_colliders.get_or_insert_with(|| query.has_active_colliders()) {
                emitter.advance_collisions(self.fixed_dt as f32, query, &mut self.query_budget, self.capture_collision_trace, events.as_mut())
            } else {
                emitter.advance_particles(self.fixed_dt as f32, events.as_mut())
            };
            drop(events);
            let survivors = survivors - emitter.shrink_to_capacity();
            alive += survivors;
            if emitter.config.trigger_only { child_alive += survivors; }
            let needs_emit = emitter.running() || emitter.pending_emit_count > 0 || (has_pending && pending.contains_key(key));
            if is_single {
                if needs_emit {
                    alive += emit_emitter(*key, emitter, self.fixed_dt, self.capacity.saturating_sub(alive),
                        &mut pending, has_pending, &mut *self.seed_source, &mut *self.sub_emitter_seed_source,
                        &mut self.session_generation, self.script_emit.as_ref(), global_step,
                        self.capture_step_births.then_some(&mut self.step_births));
                }
            } else if needs_emit {
                self.emit_candidates.push(*key);
            }
        }
        let mut cpu_demand_before = 0u32;
        for key in &self.emit_candidates {
            let emitter = self.emitters.get_mut(key).unwrap();
            let emitted = emit_emitter(*key, emitter, self.fixed_dt, self.capacity.saturating_sub(alive),
                &mut pending, has_pending, &mut *self.seed_source, &mut *self.sub_emitter_seed_source,
                &mut self.session_generation, self.script_emit.as_ref(), global_step,
                self.capture_step_births.then_some(&mut self.step_births));
            if !mirror_steps.is_empty() { GpuMirrorRegistry2D::note_emitted(&mut mirror_steps, *key, emitted, &mut cpu_demand_before); }
            alive += emitted;
        }
        self.sub_emitters.consume(&mut self.emitters, self.capacity.saturating_sub(alive), self.fixed_dt, child_alive);
        self.gpu_mirrors.finish_step(&self.emitters, mirror_steps);
        if !self.trail_emitters.is_empty() {
            self.trails.reclaim(&self.emitters);
            for &key in &self.trail_emitters {
                let emitter = &self.emitters[&key];
                self.trails.sample(key, emitter, emitter.config.trails.as_ref().unwrap());
            }
        }
        if self.capture_ring_buffer_trace {
            for emitter in self.emitters.values_mut() { emitter.finish_ring_buffer_trace(self.fixed_dt); }
        }
    }

    pub fn emitter(&self, key: u64) -> Option<EmitterSnapshot2D<'_>> {
        let emitter = self.emitters.get(&key)?;
        Some(emitter.snapshot(key))
    }

    pub fn emitters(&self) -> impl Iterator<Item = EmitterSnapshot2D<'_>> {
        self.order.iter().map(|key| self.emitters[key].snapshot(*key))
    }

    pub fn frame(&self, key: u64) -> Option<u64> { self.emitter(key).map(|emitter| emitter.frame) }
    pub fn actual_seed(&self, key: u64) -> Option<u32> { self.emitter(key)?.actual_seed }
    pub fn stats(&self, key: u64) -> Option<ParticleStats2D> { self.emitter(key).map(|emitter| emitter.stats) }
    pub fn is_playing(&self, key: u64) -> bool { self.emitters.get(&key).is_some_and(Emitter::running) }
    pub fn emission_ended(&self, key: u64) -> bool { self.emitters.get(&key).is_some_and(Emitter::emission_ended) }

    /// Read the current emitter histories and the transform needed to draw their ribbons.
    pub fn trails(&self, key: u64) -> Option<EmitterTrails2D<'_>> {
        self.trails.snapshot(key, self.emitters.get(&key)?)
    }

    /// Session-wide counts. The enabled flag covers eligible emitters with authored trails.
    pub fn trail_stats(&self) -> ParticleTrailStats2D { self.trails.stats(!self.trail_emitters.is_empty()) }

    /// Set a smaller budget for subsequent point admissions. Existing histories can still roll.
    pub fn set_max_trail_points_per_session(&mut self, count: usize) { self.trails.set_limit(count); }

    /// Bounds of the surviving spawn ordinals, including particles with no visible quad.
    pub fn alive_ordinals(&self, key: u64) -> Option<[u64; 2]> {
        let particles = &self.emitters.get(&key)?.session.as_ref()?.particles;
        Some([particles.front()?.ordinal, particles.back()?.ordinal])
    }

    /// Extract visible quads for an emitter in the configured painter order.
    pub fn quads(&self, key: u64) -> Vec<ParticleQuad2D> {
        let Some(emitter) = self.emitters.get(&key) else { return Vec::new() };
        let (Some(session), Some(plane)) = (&emitter.session, emitter.plane) else { return Vec::new() };
        let mut quads = Vec::with_capacity(session.particles.len());
        for particle in &session.particles {
            if let Some(quad) = particle.quad(&emitter.config, plane, self.fixed_dt) { quads.push(quad); }
        }
        if matches!(emitter.config.sort_mode, ParticleSortMode::YoungestFirst) { quads.reverse(); }
        quads
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_emitter(
    key: u64,
    emitter: &mut Emitter,
    fixed_dt: f64,
    available: usize,
    pending: &mut HashMap<u64, Vec<u32>>,
    has_pending: bool,
    seed_source: &mut dyn FnMut() -> u32,
    sub_emitter_seed_source: &mut dyn FnMut() -> u32,
    session_generation: &mut u64,
    script_emit: Option<&ScriptEmitQueue>,
    global_step: u64,
    step_births: Option<&mut Vec<ParticleStepBirth2D>>,
) -> usize {
    let requests = if has_pending && emitter.eligible() && !emitter.config.trigger_only {
        pending.remove(&key).unwrap_or_default()
    } else { Vec::new() };
    if (!requests.is_empty() || emitter.pending_emit_count > 0) && !emitter.running() {
        emitter.start(seed_source, sub_emitter_seed_source, session_generation);
        emitter.session.as_mut().unwrap().manual = true;
    }
    let mut record = step_births.map(|births| {
        let play_generation = script_emit.map(ScriptEmitQueue::play_generation);
        let emitter_generation = script_emit.map_or(0, |queue| queue.generation(key));
        move |source, ordinal, actual_seed, local_step, age_ticks| {
            births.push(ParticleStepBirth2D { key, play_generation, emitter_generation, global_step, local_step, source, ordinal, actual_seed, age_ticks });
        }
    });
    emitter.emit(fixed_dt, available, true, &requests, record.as_mut().map(|record| record as &mut BirthRecorder<'_>))
}

struct Emitter {
    generation: u64,
    hierarchy_order: u32,
    config: ParticleSystem2D,
    schedule: Result<EmissionSchedule, ParticleDiagnostic2D>,
    plane: Option<Plane2D>,
    active: bool,
    awake: bool,
    session: Option<Session>,
    dynamic_diagnostic: Option<ParticleDiagnostic2D>,
    pending_emit_batches: usize,
    pending_emit_count: u64,
    capture_ring_buffer_trace: bool,
}

impl Emitter {
    fn new(config: &ParticleSystem2D, fixed_dt: f64, capture_ring_buffer_trace: bool) -> Self {
        Self {
            generation: 0,
            hierarchy_order: 0,
            config: config.clone(),
            schedule: Self::schedule(config, fixed_dt),
            plane: None,
            active: false,
            awake: false,
            session: None,
            dynamic_diagnostic: None,
            pending_emit_batches: 0,
            pending_emit_count: 0,
            capture_ring_buffer_trace,
        }
    }

    fn schedule(config: &ParticleSystem2D, fixed_dt: f64) -> Result<EmissionSchedule, ParticleDiagnostic2D> {
        config.validate().map_err(ParticleDiagnostic2D::InvalidParameters)?;
        Ok(EmissionSchedule::new(config.duration, &config.bursts, config.rate_per_second, fixed_dt))
    }

    fn eligible(&self) -> bool { self.active && self.schedule.is_ok() && self.plane.is_some() }
    fn running(&self) -> bool { self.session.as_ref().is_some_and(|session| session.running) }
    fn automatic_running(&self) -> bool { self.session.as_ref().is_some_and(|session| session.running && !session.manual) }

    fn cancel_emits(&mut self) -> bool {
        self.pending_emit_batches = 0;
        std::mem::take(&mut self.pending_emit_count) > 0
    }

    fn sync(&mut self, input: EmitterInput2D<'_>, generation: u64, fixed_dt: f64, queue: Option<&mut ScriptEmitQueue>) -> bool {
        let was_eligible = self.eligible();
        let was_running = self.automatic_running();
        let allow_resize = self.schedule.is_ok() && self.config.ring_buffer != ParticleRingBuffer2D::Disabled
            && (1..=16_384).contains(&input.config.max_particles);
        let config_changed = if allow_resize && self.config.max_particles != input.config.max_particles {
            if self.config.eq_ignoring_max_particles(input.config) {
                self.config.max_particles = input.config.max_particles;
                false
            } else { true }
        } else { &self.config != input.config };
        self.generation = generation;
        self.hierarchy_order = input.hierarchy_order;
        self.active = input.hierarchy_active && input.config.enabled;
        self.plane = Plane2D::from_matrix(input.world_transform);
        if config_changed {
            self.config.clone_from(input.config);
            self.schedule = Self::schedule(input.config, fixed_dt);
        }
        let eligible = self.eligible();
        if let Some(queue) = queue && (config_changed && self.session.is_some() || was_eligible && !eligible) {
            queue.invalidate(input.key);
        }
        let reset = config_changed || (self.session.is_some() || self.pending_emit_batches != 0) && !eligible;
        if reset {
            self.session = None;
            self.dynamic_diagnostic = None;
            self.cancel_emits();
        }
        self.awake = eligible && ((!was_eligible || config_changed) && self.config.play_on_awake || config_changed && was_running);
        reset
    }

    fn start(&mut self, seed_source: &mut dyn FnMut() -> u32, sub_emitter_seed_source: &mut dyn FnMut() -> u32, generation: &mut u64) {
        let seed = match self.config.seed {
            ParticleSeed::Fixed(seed) => seed,
            ParticleSeed::RandomOnPlay if self.config.trigger_only => sub_emitter_seed_source(),
            ParticleSeed::RandomOnPlay => seed_source(),
        };
        self.open_session(seed, generation);
    }

    fn open_session(&mut self, seed: u32, generation: &mut u64) {
        *generation = generation.wrapping_add(1);
        let mut session = Session::new(seed, *generation);
        session.set_ring_buffer_trace(self.capture_ring_buffer_trace);
        self.session = Some(session);
        self.dynamic_diagnostic = None;
    }

    fn alive_count(&self) -> usize { self.session.as_ref().map_or(0, |session| session.particles.len()) }

    fn prewarm(&mut self, fixed_dt: f64, capacity: usize, key: u64, trails: &mut TrailRuntime) -> usize {
        if !self.config.prewarm || !self.config.looping || self.config.trigger_only { return 0; }
        let duration = self.schedule.as_ref().unwrap().duration;
        let steps = duration.min(600);
        let session = self.session.as_mut().unwrap();
        session.prewarm_steps = steps;
        session.prewarm_clipped_from = (steps < duration).then_some(duration);
        for _ in 0..steps {
            let survivors = self.advance_particles(fixed_dt as f32, None);
            self.emit(fixed_dt, capacity.saturating_sub(survivors), false, &[], None);
            trails.sample_prewarm(key, self);
        }
        self.alive_count()
    }

    fn snapshot(&self, key: u64) -> EmitterSnapshot2D<'_> {
        EmitterSnapshot2D {
            key,
            hierarchy_order: self.hierarchy_order,
            world_z: self.plane.map_or(0.0, |plane| plane.origin.z),
            config: &self.config,
            frame: self.session.as_ref().map_or(0, |session| session.frame),
            actual_seed: self.session.as_ref().map(|session| session.seed),
            prewarm_steps: self.session.as_ref().map_or(0, |session| session.prewarm_steps),
            prewarm_clipped_from: self.session.as_ref().and_then(|session| session.prewarm_clipped_from),
            session_generation: self.session.as_ref().map(|session| session.generation),
            stats: self.session.as_ref().map_or_else(ParticleStats2D::default, |session| session.stats),
            diagnostic: self.schedule.as_ref().err().or_else(|| {
                if self.active && self.plane.is_none() { Some(&ParticleDiagnostic2D::InvalidTransform) } else { self.dynamic_diagnostic.as_ref() }
            }),
        }
    }

    fn emission_ended(&self) -> bool {
        self.session.as_ref().zip(self.schedule.as_ref().ok()).is_some_and(|(session, schedule)| {
            !session.manual && !self.config.trigger_only && !self.config.looping && session.frame >= schedule.duration
        })
    }

    fn shrink_to_capacity(&mut self) -> usize {
        let Some(session) = &mut self.session else { return 0 };
        let count = session.particles.len().saturating_sub(self.config.max_particles as usize);
        for _ in 0..count {
            let particle = session.particles.pop_front().unwrap();
            if let Some(trace) = &mut session.ring_buffer_trace { trace.evict(particle.ordinal); }
        }
        session.stats.evicted_resize += count as u64;
        session.stats.alive = session.particles.len();
        count
    }

    fn finish_ring_buffer_trace(&mut self, dt: f64) {
        let (Some(session), Some(plane)) = (&mut self.session, self.plane) else { return };
        if let Some(trace) = &mut session.ring_buffer_trace {
            trace.frame = session.frame;
            trace.sample(&session.particles, &self.config, plane, dt);
        }
    }

    fn advance_particles(&mut self, fixed_dt: f32, events: Option<&mut TriggerCapture<'_>>) -> usize {
        let noise = self.config.noise;
        if noise.active() {
            self.advance_particles_with(fixed_dt, events, |particle| particle.perturb(noise, fixed_dt))
        } else {
            self.advance_particles_with(fixed_dt, events, |_| {})
        }
    }

    fn advance_particles_with(&mut self, fixed_dt: f32, mut events: Option<&mut TriggerCapture<'_>>, perturb: impl Fn(&mut Particle)) -> usize {
        let (Some(session), Some(plane)) = (&mut self.session, self.plane) else { return 0 };
        clear_step_collision(session, &mut self.dynamic_diagnostic);
        let limit_velocity = self.config.limit_velocity;
        session.particles.retain_mut(|particle| {
            match particle.advance_age(self.config.ring_buffer) {
                AgeProgress::Expired => {
                    if let Some(events) = &mut events && particle.is_finite(&self.config, plane) { events.lifetime_end(particle.ordinal, particle.center(plane)); }
                    session.stats.expired += 1;
                    return false;
                }
                AgeProgress::Advance => {
                    particle.velocity += particle.acceleration * fixed_dt;
                    perturb(particle);
                    limit_velocity.apply(&mut particle.velocity);
                    particle.position += particle.velocity * fixed_dt;
                }
                AgeProgress::Frozen => {}
            }
            if particle.is_finite(&self.config, plane) { return true; }
            self.dynamic_diagnostic = Some(ParticleDiagnostic2D::NonFiniteState);
            false
        });
        session.stats.alive = session.particles.len();
        session.stats.alive
    }

    fn advance_collisions(&mut self, dt: f32, query: &dyn ParticleCollisionQuery2D, budget: &mut QueryBudget, capture: bool, events: Option<&mut TriggerCapture<'_>>) -> usize {
        let noise = self.config.noise;
        if noise.active() {
            self.advance_collisions_with(dt, query, budget, capture, events, |particle| particle.perturb(noise, dt))
        } else {
            self.advance_collisions_with(dt, query, budget, capture, events, |_| {})
        }
    }

    fn advance_collisions_with(&mut self, dt: f32, query: &dyn ParticleCollisionQuery2D, budget: &mut QueryBudget, capture: bool,
        mut events: Option<&mut TriggerCapture<'_>>, perturb: impl Fn(&mut Particle)) -> usize {
        let (Some(session), Some(plane)) = (&mut self.session, self.plane) else { return 0 };
        clear_step_collision(session, &mut self.dynamic_diagnostic);
        let limit_velocity = self.config.limit_velocity;
        let mut step = CollisionStep { stats: &mut session.stats.collision, budget, trace: capture.then_some(&mut session.trace) };
        session.particles.retain_mut(|particle| {
            match particle.advance_age(self.config.ring_buffer) {
                AgeProgress::Expired => {
                    if let Some(events) = &mut events && particle.is_finite(&self.config, plane) { events.lifetime_end(particle.ordinal, particle.center(plane)); }
                    session.stats.expired += 1;
                    return false;
                }
                AgeProgress::Frozen => {
                    if particle.is_finite(&self.config, plane) { return true; }
                    self.dynamic_diagnostic = Some(ParticleDiagnostic2D::NonFiniteState);
                    session.stats.expired += 1;
                    return false;
                }
                AgeProgress::Advance => {}
            }
            particle.velocity += particle.acceleration * dt;
            perturb(particle);
            limit_velocity.apply(&mut particle.velocity);
            let sample = particle.motion_sample(&self.config, plane);
            let mut motion = Motion { ordinal: particle.ordinal, age: particle.age, life: particle.life, center: sample.center.truncate(),
                velocity: sample.velocity.truncate(), radius: sample.radius, first_hit: None };
            let result = step.advance(&mut motion, self.config.collision, query, dt);
            particle.age = motion.age;
            match result {
                MotionResult::Killed => {
                    if let Some(events) = &mut events {
                        let terminal = Vec2::from_array(step.stats.last_hit.unwrap().hit_point).extend(sample.center.z);
                        events.collision(particle.ordinal, motion.first_hit.unwrap().extend(sample.center.z), Some(terminal));
                    }
                    session.stats.expired += 1;
                    return false;
                }
                MotionResult::Adjusted => particle.apply_world_motion(&motion, plane),
                MotionResult::Free => particle.position += particle.velocity * dt,
                MotionResult::Unchanged | MotionResult::Invalid => {}
            }
            particle.wrap_age();
            if result != MotionResult::Invalid && particle.is_finite(&self.config, plane) {
                if let (Some(events), Some(first)) = (&mut events, motion.first_hit) { events.collision(particle.ordinal, first.extend(sample.center.z), None); }
                return true;
            }
            self.dynamic_diagnostic = Some(ParticleDiagnostic2D::NonFiniteState);
            session.stats.expired += 1;
            false
        });
        if step.stats.exhausted() && self.dynamic_diagnostic.is_none() {
            self.dynamic_diagnostic = Some(ParticleDiagnostic2D::CollisionBudgetExhausted);
        }
        session.stats.alive = session.particles.len();
        session.stats.alive
    }

    fn emit(&mut self, fixed_dt: f64, available: usize, normal_step: bool, script: &[u32], record: Option<&mut BirthRecorder<'_>>) -> usize {
        let (Some(session), Ok(schedule), Some(plane)) = (&mut self.session, &self.schedule, self.plane) else { return 0 };
        if !session.running { return 0; }
        if normal_step { session.frame += 1; }
        session.emission_step += 1;
        if self.config.trigger_only { return 0; }
        let [burst, rate] = if session.manual { [0, 0] } else { schedule.request_counts(session.emission_step, &mut session.phase, self.config.looping) };
        let explicit = if normal_step {
            self.pending_emit_batches = 0;
            std::mem::take(&mut self.pending_emit_count)
        } else { 0 };
        let groups = [(burst, ParticleBirthKind2D::Burst), (rate, ParticleBirthKind2D::Rate), (explicit, ParticleBirthKind2D::Explicit)]
            .into_iter().chain(script.iter().map(|&count| (u64::from(count), ParticleBirthKind2D::Explicit)));
        let previous_alive = session.particles.len();
        let births = OrdinaryBirths { config: &self.config, plane, fixed_dt, available, diagnostic: &mut self.dynamic_diagnostic };
        births.consume(session, groups, record);
        session.stats.alive = session.particles.len();
        if !session.manual && !self.config.looping && session.frame >= schedule.duration && session.particles.is_empty() { session.running = false; }
        session.stats.alive - previous_alive
    }
}

struct OrdinaryBirths<'a> {
    config: &'a ParticleSystem2D,
    plane: Plane2D,
    fixed_dt: f64,
    available: usize,
    diagnostic: &'a mut Option<ParticleDiagnostic2D>,
}

impl OrdinaryBirths<'_> {
    fn consume(mut self, session: &mut Session, groups: impl IntoIterator<Item = (u64, ParticleBirthKind2D)>, mut record: Option<&mut BirthRecorder<'_>>) {
        if self.config.ring_buffer == ParticleRingBuffer2D::Disabled {
            // Capacity admission is measured before validating the candidate's finite state.
            let mut slots = self.available.min(self.config.max_particles as usize - session.particles.len()) as u64;
            for (count, kind) in groups {
                let accepted = count.min(slots);
                let first = session.stats.requested;
                session.stats.requested += count;
                session.stats.spawned += accepted;
                session.stats.dropped_capacity += count - accepted;
                slots -= accepted;
                for ordinal in first..first + accepted { self.spawn(session, ordinal, kind, false, &mut record); }
            }
            return;
        }

        let capacity = self.config.max_particles as usize;
        for (count, kind) in groups {
            let mut ordinal = session.stats.requested;
            session.stats.requested += count;
            let end = session.stats.requested;
            let uniform_finite = if count > capacity as u64 { Particle::uniform_birth_finiteness(self.config, self.plane, self.fixed_dt) } else { None };
            if uniform_finite == Some(false) {
                if self.available > 0 || session.particles.len() == capacity {
                    session.stats.spawned += count;
                    *self.diagnostic = Some(ParticleDiagnostic2D::NonFiniteState);
                } else {
                    session.stats.dropped_capacity += count;
                }
                continue;
            }
            while ordinal < end {
                let replace = session.particles.len() == capacity;
                if !replace && self.available == 0 { session.stats.dropped_capacity += end - ordinal; break; }
                if replace && end - ordinal > capacity as u64 && uniform_finite == Some(true)
                    && record.is_none() && session.ring_buffer_trace.as_ref().is_none_or(|trace| trace.can_skip_replacements()) {
                    // The final capacity births replace every survivor. Count the intervening
                    // replacements without sampling them once the diagnostic prefix is full.
                    let skipped = end - ordinal - capacity as u64;
                    session.stats.spawned += skipped;
                    session.stats.replaced += skipped;
                    if let Some(trace) = &mut session.ring_buffer_trace { trace.truncated = true; }
                    ordinal += skipped;
                }
                session.stats.spawned += 1;
                if self.spawn(session, ordinal, kind, replace, &mut record) && !replace { self.available -= 1; }
                ordinal += 1;
            }
        }
    }

    fn spawn(&mut self, session: &mut Session, ordinal: u64, kind: ParticleBirthKind2D, replace: bool, record: &mut Option<&mut BirthRecorder<'_>>) -> bool {
        let particle = Particle::new(self.config, self.plane, session.seed, ordinal, self.fixed_dt);
        if !particle.is_finite(self.config, self.plane) {
            *self.diagnostic = Some(ParticleDiagnostic2D::NonFiniteState);
            return false;
        }
        if let Some(record) = record {
            let source = match kind {
                ParticleBirthKind2D::Burst => ParticleBirthSource2D::Burst,
                ParticleBirthKind2D::Rate => ParticleBirthSource2D::Continuous,
                ParticleBirthKind2D::Explicit => ParticleBirthSource2D::Script,
                ParticleBirthKind2D::SubEmitter => unreachable!(),
            };
            record(source, particle.ordinal, session.seed, session.frame, particle.age);
        }
        session.push_birth(particle, kind, replace);
        true
    }
}

type BirthRecorder<'a> = dyn FnMut(ParticleBirthSource2D, u64, u32, u64, u64) + 'a;

fn clear_step_collision(session: &mut Session, diagnostic: &mut Option<ParticleDiagnostic2D>) {
    session.stats.collision.begin_step();
    session.trace.clear();
    if matches!(diagnostic, Some(ParticleDiagnostic2D::CollisionBudgetExhausted)) { *diagnostic = None; }
}

struct Session {
    generation: u64,
    frame: u64,
    emission_step: u64,
    prewarm_steps: u64,
    prewarm_clipped_from: Option<u64>,
    seed: u32,
    phase: u64,
    running: bool,
    manual: bool,
    stats: ParticleStats2D,
    particles: VecDeque<Particle>,
    trace: Vec<ParticleCollisionTrace2D>,
    ring_buffer_trace: Option<Box<ParticleRingBufferStep2D>>,
    sub_rejections: [u8; 2],
    sub_drops: u8,
}

impl Session {
    fn new(seed: u32, generation: u64) -> Self {
        Self { generation, frame: 0, emission_step: 0, prewarm_steps: 0, prewarm_clipped_from: None, seed, phase: 0, running: true, manual: false, stats: ParticleStats2D::default(), particles: VecDeque::new(), trace: Vec::new(),
            ring_buffer_trace: None, sub_rejections: [0; 2], sub_drops: 0 }
    }

    fn set_ring_buffer_trace(&mut self, capture: bool) {
        if capture {
            self.ring_buffer_trace.get_or_insert_with(|| Box::new(ParticleRingBufferStep2D { frame: self.frame, seed: self.seed, ..Default::default() }));
        } else {
            self.ring_buffer_trace = None;
        }
    }

    fn push_birth(&mut self, particle: Particle, kind: ParticleBirthKind2D, replace: bool) {
        let replaced = replace.then(|| {
            self.stats.replaced += 1;
            self.particles.pop_front().unwrap().ordinal
        });
        if let Some(trace) = &mut self.ring_buffer_trace { trace.birth(particle.ordinal, kind, replaced); }
        self.particles.push_back(particle);
    }
}

#[cfg(test)]
#[path = "simulation_tests.rs"]
mod tests;
#[cfg(test)]
mod sub_emitter_tests;
#[cfg(test)]
mod script_emit_tests;
#[cfg(test)]
mod trails_tests;
