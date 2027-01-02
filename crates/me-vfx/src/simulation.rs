use std::collections::{HashMap, hash_map::RandomState};
use std::hash::{BuildHasher, Hasher};

use me_base::{Mat4, Vec3};

use crate::collision::{DEFAULT_MAX_COLLISION_QUERIES_PER_STEP_2D, Motion, NoopParticleCollisionQuery2D, ParticleCollisionQuery2D,
    ParticleCollisionStats2D, ParticleCollisionTrace2D, ParticleMotionSample2D, QueryBudget};
use crate::emission::quantize_ticks;
use crate::script_emit::{ParticleStepBirth2D, ParticleStepEmitter2D, ScriptEmitQueue};

use crate::{MAX_SUB_EMITTER_BIRTHS_PER_STEP_2D, ParticleRingBuffer2D, ParticleSeed, ParticleSortMode, ParticleSubEmitterBirth2D,
    ParticleSubEmitterRequest2D, ParticleSubEmitterStep2D, ParticleSystem2D, ParticleValidationError};
mod emitter;
mod gpu_mirror;
mod particle;
mod ring_buffer;
mod sub_emitters;
mod trails;
use emitter::{Emitter, Session, emit_emitter};
use gpu_mirror::GpuMirrorRegistry2D;
pub use gpu_mirror::{MAX_GPU_MIRROR_PARTICLES, ParticleGpuMirrorJournal2D, ParticleGpuMirrorStep2D, gpu_mirror_block_reason};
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
        crate::fixed_step::fmt_invalid_fixed_step(f, self.0)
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

type BirthRecorder<'a> = dyn FnMut(crate::script_emit::ParticleBirthSource2D, u64, u32, u64, u64) + 'a;

pub struct ParticleSimulation2D {
    fixed_dt: f64,
    seed_source: Box<dyn FnMut() -> u32 + Send + Sync>,
    sub_emitter_seed_source: Box<dyn FnMut() -> u32 + Send + Sync>,
    emitters: HashMap<u64, Emitter>,
    order: Vec<u64>,
    emit_candidates: Vec<u64>,
    queued_emit_total: usize,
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
        if !crate::fixed_step::is_valid_fixed_step(fixed_dt) { return Err(InvalidParticleFixedStep2D(fixed_dt)); }
        Ok(Self {
            fixed_dt,
            seed_source: Box::new(seed_source),
            sub_emitter_seed_source: Box::new(sub_emitter_seed_source),
            emitters: HashMap::new(),
            order: Vec::new(),
            emit_candidates: Vec::new(),
            queued_emit_total: 0,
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
        self.queued_emit_total = 0;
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
        self.sync_inputs_with_record_ids_and_hints(inputs.into_iter().map(|input| (input, true)), record_ids);
    }

    pub(crate) fn sync_inputs_with_record_ids_and_hints<'a>(&mut self, inputs: impl IntoIterator<Item = (EmitterInput2D<'a>, bool)>, record_ids: impl IntoIterator<Item = (u64, u64)>) {
        self.sync_generation = self.sync_generation.wrapping_add(1);
        let generation = self.sync_generation;
        let mut seen = 0usize;
        let mut order_dirty = false;
        let mut trails_dirty = false;
        let mut reset = false;
        let mut has_sources = false;
        let mut cancelled_batches = 0usize;
        for (input, config_maybe_changed) in inputs {
            let mut inserted = false;
            let emitter = self.emitters.entry(input.key).or_insert_with(|| {
                inserted = true;
                Emitter::new(input.config, self.fixed_dt, self.capture_ring_buffer_trace)
            });
            let prev_order = emitter.hierarchy_order;
            let prev_trail = emitter.eligible() && emitter.config.trails.is_some();
            if emitter.generation != generation {
                seen += 1;
                if inserted {
                    self.order.push(input.key);
                    order_dirty = true;
                }
            }
            let (emitter_reset, cancelled) = emitter.sync_with_hint(input, inserted || config_maybe_changed, generation, self.fixed_dt, self.script_emit.as_mut());
            if !inserted && prev_order != input.hierarchy_order {
                order_dirty = true;
            }
            let now_trail = emitter.eligible() && emitter.config.trails.is_some();
            if inserted || prev_trail != now_trail {
                trails_dirty = true;
            }
            cancelled_batches += cancelled;
            if emitter_reset { self.gpu_mirrors.reject_incompatible(input.key); }
            reset |= emitter_reset;
            has_sources |= !input.config.trigger_only && !input.config.sub_emitters.is_empty();
        }
        let removed_any = self.emitters.len() != seen;
        reset |= removed_any;
        let mut alive = 0;
        self.emitters.retain(|key, emitter| {
            if emitter.generation != generation {
                cancelled_batches += emitter.pending_emit_batches;
                if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(*key); }
                self.gpu_mirrors.reject_removed(*key);
                return false;
            }
            alive += emitter.alive_count();
            true
        });
        if removed_any {
            let emitters = &self.emitters;
            self.order.retain(|key| emitters.contains_key(key));
            order_dirty = true;
            trails_dirty = true;
        }
        self.queued_emit_total = self.queued_emit_total.saturating_sub(cancelled_batches);
        if order_dirty {
            self.order.sort_unstable_by_key(|key| (self.emitters[key].hierarchy_order, *key));
            trails_dirty = true;
        }
        self.sub_emitters.sync_records(has_sources, record_ids);
        if reset { self.trails.reclaim(&self.emitters); }
        if trails_dirty {
            self.trail_emitters.clear();
        }
        for key in &self.order {
            let emitter = self.emitters.get_mut(key).unwrap();
            if trails_dirty && emitter.eligible() && emitter.config.trails.is_some() {
                self.trail_emitters.push(*key);
            }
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
        let cancelled = emitter.cancel_emits().1;
        emitter.start(&mut *self.seed_source, &mut *self.sub_emitter_seed_source, &mut self.session_generation);
        if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(key); }
        self.trails.remove_emitter(key);
        emitter.prewarm(self.fixed_dt, available, key, &mut self.trails);
        self.queued_emit_total = self.queued_emit_total.saturating_sub(cancelled);
        self.reset_sub_emitter_reports();
        true
    }

    pub fn restart(&mut self, key: u64) -> bool {
        let alive = self.alive_count();
        let Some(emitter) = self.emitters.get_mut(&key) else { return false };
        if !emitter.eligible() { return false; }
        let available = self.capacity.saturating_sub(alive - emitter.alive_count());
        let cancelled = emitter.cancel_emits().1;
        if let Some(session) = &emitter.session {
            let seed = session.seed;
            emitter.open_session(seed, &mut self.session_generation);
        } else {
            emitter.start(&mut *self.seed_source, &mut *self.sub_emitter_seed_source, &mut self.session_generation);
        }
        if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(key); }
        self.trails.remove_emitter(key);
        emitter.prewarm(self.fixed_dt, available, key, &mut self.trails);
        self.queued_emit_total = self.queued_emit_total.saturating_sub(cancelled);
        self.gpu_mirrors.reject_restarted(key);
        self.reset_sub_emitter_reports();
        true
    }

    pub fn stop(&mut self, key: u64) -> bool {
        if let Some(queue) = self.script_emit.as_mut() { queue.invalidate(key); }
        let Some(emitter) = self.emitters.get_mut(&key) else { return false };
        emitter.dynamic_diagnostic = None;
        let (had_emits, cancelled) = emitter.cancel_emits();
        let removed = emitter.session.take().is_some() | had_emits;
        self.queued_emit_total = self.queued_emit_total.saturating_sub(cancelled);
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
            let (had_emits, cancelled) = emitter.cancel_emits();
            self.queued_emit_total = self.queued_emit_total.saturating_sub(cancelled);
            if emitter.session.take().is_some() | had_emits {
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
        if let Some(removed) = self.emitters.remove(&key) {
            self.queued_emit_total = self.queued_emit_total.saturating_sub(removed.pending_emit_batches);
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
        let (had_emits, cancelled) = emitter.cancel_emits();
        self.queued_emit_total = self.queued_emit_total.saturating_sub(cancelled);
        let Some(session) = &mut emitter.session else { return had_emits };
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
        if self.queued_emit_total >= MAX_PENDING_PARTICLE_EMITS_2D {
            return ParticleEmitResult2D::QueueFull;
        }
        let emitter = self.emitters.get_mut(&key).unwrap();
        emitter.pending_emit_batches += 1;
        emitter.pending_emit_count += u64::from(count);
        self.queued_emit_total += 1;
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
        let mut consumed_batches = 0usize;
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
                    let (emitted, consumed) = emit_emitter(*key, emitter, self.fixed_dt, self.capacity.saturating_sub(alive),
                        &mut pending, has_pending, &mut *self.seed_source, &mut *self.sub_emitter_seed_source,
                        &mut self.session_generation, self.script_emit.as_ref(), global_step,
                        self.capture_step_births.then_some(&mut self.step_births));
                    alive += emitted;
                    consumed_batches += consumed;
                }
            } else if needs_emit {
                self.emit_candidates.push(*key);
            }
        }
        let mut cpu_demand_before = 0u32;
        for key in &self.emit_candidates {
            let emitter = self.emitters.get_mut(key).unwrap();
            let (emitted, consumed) = emit_emitter(*key, emitter, self.fixed_dt, self.capacity.saturating_sub(alive),
                &mut pending, has_pending, &mut *self.seed_source, &mut *self.sub_emitter_seed_source,
                &mut self.session_generation, self.script_emit.as_ref(), global_step,
                self.capture_step_births.then_some(&mut self.step_births));
            if !mirror_steps.is_empty() { GpuMirrorRegistry2D::note_emitted(&mut mirror_steps, *key, emitted, &mut cpu_demand_before); }
            alive += emitted;
            consumed_batches += consumed;
        }
        self.queued_emit_total = self.queued_emit_total.saturating_sub(consumed_batches);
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

    /// Extract visible quads for an emitter into a reusable caller-owned buffer.
    pub fn quads_into(&self, key: u64, out: &mut Vec<ParticleQuad2D>) {
        out.clear();
        let Some(emitter) = self.emitters.get(&key) else { return };
        let (Some(session), Some(plane)) = (&emitter.session, emitter.plane) else { return };
        out.reserve(session.particles.len());
        for particle in &session.particles {
            if let Some(quad) = particle.quad(&emitter.config, plane, self.fixed_dt) { out.push(quad); }
        }
        if matches!(emitter.config.sort_mode, ParticleSortMode::YoungestFirst) { out.reverse(); }
    }

    /// Extract visible quads for an emitter in the configured painter order.
    pub fn quads(&self, key: u64) -> Vec<ParticleQuad2D> {
        let mut quads = Vec::new();
        self.quads_into(key, &mut quads);
        quads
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
