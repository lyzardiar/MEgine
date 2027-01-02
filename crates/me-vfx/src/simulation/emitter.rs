use std::collections::{HashMap, VecDeque};

use me_base::Vec2;

use super::{
    AgeProgress, BirthRecorder, EmitterInput2D, EmitterSnapshot2D, Particle, ParticleBirthKind2D,
    ParticleCollisionQuery2D, ParticleCollisionTrace2D, ParticleDiagnostic2D, ParticleRingBuffer2D,
    ParticleRingBufferStep2D, ParticleSeed, ParticleStats2D, ParticleSystem2D, Plane2D,
    QueryBudget, ScriptEmitQueue, TrailRuntime, TriggerCapture,
};
use crate::collision::{CollisionStep, Motion, MotionResult};
use crate::emission::EmissionSchedule;
use crate::script_emit::{ParticleBirthSource2D, ParticleStepBirth2D};

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_emitter(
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
) -> (usize, usize) {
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

pub(super) struct Emitter {
    pub(super) generation: u64,
    pub(super) hierarchy_order: u32,
    pub(super) config: ParticleSystem2D,
    pub(super) schedule: Result<EmissionSchedule, ParticleDiagnostic2D>,
    pub(super) plane: Option<Plane2D>,
    pub(super) active: bool,
    pub(super) awake: bool,
    pub(super) session: Option<Session>,
    pub(super) dynamic_diagnostic: Option<ParticleDiagnostic2D>,
    pub(super) pending_emit_batches: usize,
    pub(super) pending_emit_count: u64,
    pub(super) capture_ring_buffer_trace: bool,
}

impl Emitter {
    pub(super) fn new(config: &ParticleSystem2D, fixed_dt: f64, capture_ring_buffer_trace: bool) -> Self {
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

    pub(super) fn eligible(&self) -> bool { self.active && self.schedule.is_ok() && self.plane.is_some() }
    pub(super) fn running(&self) -> bool { self.session.as_ref().is_some_and(|session| session.running) }
    pub(super) fn automatic_running(&self) -> bool { self.session.as_ref().is_some_and(|session| session.running && !session.manual) }

    /// Clear queued explicit emit batches and return `(had_queued_count, cancelled_batches)`.
    pub(super) fn cancel_emits(&mut self) -> (bool, usize) {
        let batches = std::mem::take(&mut self.pending_emit_batches);
        (std::mem::take(&mut self.pending_emit_count) > 0, batches)
    }

    pub(super) fn sync_with_hint(&mut self, input: EmitterInput2D<'_>, config_maybe_changed: bool, generation: u64, fixed_dt: f64, queue: Option<&mut ScriptEmitQueue>) -> (bool, usize) {
        let was_eligible = self.eligible();
        let was_running = self.automatic_running();
        let allow_resize = self.schedule.is_ok() && self.config.ring_buffer != ParticleRingBuffer2D::Disabled
            && (1..=16_384).contains(&input.config.max_particles);
        let config_changed = if !config_maybe_changed {
            false
        } else if allow_resize && self.config.max_particles != input.config.max_particles {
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
        let mut cancelled_batches = 0;
        if reset {
            self.session = None;
            self.dynamic_diagnostic = None;
            cancelled_batches = self.cancel_emits().1;
        }
        self.awake = eligible && ((!was_eligible || config_changed) && self.config.play_on_awake || config_changed && was_running);
        (reset, cancelled_batches)
    }

    pub(super) fn start(&mut self, seed_source: &mut dyn FnMut() -> u32, sub_emitter_seed_source: &mut dyn FnMut() -> u32, generation: &mut u64) {
        let seed = match self.config.seed {
            ParticleSeed::Fixed(seed) => seed,
            ParticleSeed::RandomOnPlay if self.config.trigger_only => sub_emitter_seed_source(),
            ParticleSeed::RandomOnPlay => seed_source(),
        };
        self.open_session(seed, generation);
    }

    pub(super) fn open_session(&mut self, seed: u32, generation: &mut u64) {
        *generation = generation.wrapping_add(1);
        let mut session = Session::new(seed, *generation);
        session.set_ring_buffer_trace(self.capture_ring_buffer_trace);
        self.session = Some(session);
        self.dynamic_diagnostic = None;
    }

    pub(super) fn alive_count(&self) -> usize { self.session.as_ref().map_or(0, |session| session.particles.len()) }

    pub(super) fn prewarm(&mut self, fixed_dt: f64, capacity: usize, key: u64, trails: &mut TrailRuntime) -> usize {
        if !self.config.prewarm || !self.config.looping || self.config.trigger_only { return 0; }
        let duration = self.schedule.as_ref().unwrap().duration;
        let steps = duration.min(600);
        let session = self.session.as_mut().unwrap();
        session.prewarm_steps = steps;
        session.prewarm_clipped_from = (steps < duration).then_some(duration);
        for _ in 0..steps {
            let survivors = self.advance_particles(fixed_dt as f32, None);
            let _ = self.emit(fixed_dt, capacity.saturating_sub(survivors), false, &[], None);
            trails.sample_prewarm(key, self);
        }
        self.alive_count()
    }

    pub(super) fn snapshot(&self, key: u64) -> EmitterSnapshot2D<'_> {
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

    pub(super) fn emission_ended(&self) -> bool {
        self.session.as_ref().zip(self.schedule.as_ref().ok()).is_some_and(|(session, schedule)| {
            !session.manual && !self.config.trigger_only && !self.config.looping && session.frame >= schedule.duration
        })
    }

    pub(super) fn shrink_to_capacity(&mut self) -> usize {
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

    pub(super) fn finish_ring_buffer_trace(&mut self, dt: f64) {
        let (Some(session), Some(plane)) = (&mut self.session, self.plane) else { return };
        if let Some(trace) = &mut session.ring_buffer_trace {
            trace.frame = session.frame;
            trace.sample(&session.particles, &self.config, plane, dt);
        }
    }

    pub(super) fn advance_particles(&mut self, fixed_dt: f32, events: Option<&mut TriggerCapture<'_>>) -> usize {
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
        if session.particles.is_empty() {
            session.stats.alive = 0;
            return 0;
        }
        let limit_velocity = self.config.limit_velocity;
        session.particles.retain_mut(|particle| {
            match particle.advance_age(self.config.ring_buffer) {
                AgeProgress::Expired => {
                    if let Some(events) = &mut events && particle.is_finite_state(plane) { events.lifetime_end(particle.ordinal, particle.center(plane)); }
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
            if particle.is_finite_state(plane) { return true; }
            self.dynamic_diagnostic = Some(ParticleDiagnostic2D::NonFiniteState);
            false
        });
        session.stats.alive = session.particles.len();
        session.stats.alive
    }

    pub(super) fn advance_collisions(&mut self, dt: f32, query: &dyn ParticleCollisionQuery2D, budget: &mut QueryBudget, capture: bool, events: Option<&mut TriggerCapture<'_>>) -> usize {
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
        if session.particles.is_empty() {
            session.stats.alive = 0;
            return 0;
        }
        let limit_velocity = self.config.limit_velocity;
        let mut step = CollisionStep { stats: &mut session.stats.collision, budget, trace: capture.then_some(&mut session.trace) };
        session.particles.retain_mut(|particle| {
            match particle.advance_age(self.config.ring_buffer) {
                AgeProgress::Expired => {
                    if let Some(events) = &mut events && particle.is_finite_state(plane) { events.lifetime_end(particle.ordinal, particle.center(plane)); }
                    session.stats.expired += 1;
                    return false;
                }
                AgeProgress::Frozen => {
                    if particle.is_finite_state(plane) { return true; }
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
            if result != MotionResult::Invalid && particle.is_finite_state(plane) {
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

    pub(super) fn emit(&mut self, fixed_dt: f64, available: usize, normal_step: bool, script: &[u32], record: Option<&mut BirthRecorder<'_>>) -> (usize, usize) {
        let (Some(session), Ok(schedule), Some(plane)) = (&mut self.session, &self.schedule, self.plane) else { return (0, 0) };
        if !session.running { return (0, 0); }
        if normal_step { session.frame += 1; }
        session.emission_step += 1;
        if self.config.trigger_only { return (0, 0); }
        let [burst, rate] = if session.manual { [0, 0] } else { schedule.request_counts(session.emission_step, &mut session.phase, self.config.looping) };
        let (explicit, consumed_batches) = if normal_step {
            let batches = std::mem::take(&mut self.pending_emit_batches);
            (std::mem::take(&mut self.pending_emit_count), batches)
        } else { (0, 0) };
        let groups = [(burst, ParticleBirthKind2D::Burst), (rate, ParticleBirthKind2D::Rate), (explicit, ParticleBirthKind2D::Explicit)]
            .into_iter().chain(script.iter().map(|&count| (u64::from(count), ParticleBirthKind2D::Explicit)));
        let previous_alive = session.particles.len();
        let births = OrdinaryBirths { config: &self.config, plane, fixed_dt, available, diagnostic: &mut self.dynamic_diagnostic };
        births.consume(session, groups, record);
        session.stats.alive = session.particles.len();
        if !session.manual && !self.config.looping && session.frame >= schedule.duration && session.particles.is_empty() { session.running = false; }
        (session.stats.alive.saturating_sub(previous_alive), consumed_batches)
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
            let mut slots = self.available.min((self.config.max_particles as usize).saturating_sub(session.particles.len())) as u64;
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

fn clear_step_collision(session: &mut Session, diagnostic: &mut Option<ParticleDiagnostic2D>) {
    session.stats.collision.begin_step();
    session.trace.clear();
    if matches!(diagnostic, Some(ParticleDiagnostic2D::CollisionBudgetExhausted)) { *diagnostic = None; }
}

pub(super) struct Session {
    pub(super) generation: u64,
    pub(super) frame: u64,
    pub(super) emission_step: u64,
    pub(super) prewarm_steps: u64,
    pub(super) prewarm_clipped_from: Option<u64>,
    pub(super) seed: u32,
    pub(super) phase: u64,
    pub(super) running: bool,
    pub(super) manual: bool,
    pub(super) stats: ParticleStats2D,
    pub(super) particles: VecDeque<Particle>,
    pub(super) trace: Vec<ParticleCollisionTrace2D>,
    pub(super) ring_buffer_trace: Option<Box<ParticleRingBufferStep2D>>,
    pub(super) sub_rejections: [u8; 2],
    pub(super) sub_drops: u8,
}

impl Session {
    fn new(seed: u32, generation: u64) -> Self {
        Self { generation, frame: 0, emission_step: 0, prewarm_steps: 0, prewarm_clipped_from: None, seed, phase: 0, running: true, manual: false, stats: ParticleStats2D::default(), particles: VecDeque::new(), trace: Vec::new(),
            ring_buffer_trace: None, sub_rejections: [0; 2], sub_drops: 0 }
    }

    pub(super) fn set_ring_buffer_trace(&mut self, capture: bool) {
        if capture {
            self.ring_buffer_trace.get_or_insert_with(|| Box::new(ParticleRingBufferStep2D { frame: self.frame, seed: self.seed, ..Default::default() }));
        } else {
            self.ring_buffer_trace = None;
        }
    }

    pub(super) fn push_birth(&mut self, particle: Particle, kind: ParticleBirthKind2D, replace: bool) {
        let replaced = replace.then(|| {
            self.stats.replaced += 1;
            self.particles.pop_front().unwrap().ordinal
        });
        if let Some(trace) = &mut self.ring_buffer_trace { trace.birth(particle.ordinal, kind, replaced); }
        self.particles.push_back(particle);
    }
}
