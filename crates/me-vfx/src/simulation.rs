use std::collections::{HashMap, hash_map::RandomState};
use std::hash::{BuildHasher, Hasher};

use me_base::{Mat4, Vec2, Vec3};

use crate::collision::{CollisionStep, Motion, MotionResult, QueryBudget, DEFAULT_MAX_COLLISION_QUERIES_PER_STEP_2D, NoopParticleCollisionQuery2D,
    ParticleCollisionQuery2D, ParticleCollisionStats2D, ParticleCollisionTrace2D, ParticleMotionSample2D};

use crate::sampling::sample_birth;
use crate::{ParticleSeed, ParticleSimulationSpace, ParticleSortMode, ParticleSystem2D, ParticleValidationError};

pub const MAX_PARTICLES_PER_SESSION_2D: usize = 262_144;
const EMISSION_PHASE_UNIT: u64 = 1 << 32;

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
    pub stats: ParticleStats2D,
    pub diagnostic: Option<&'a ParticleDiagnostic2D>,
    pub session_generation: Option<u64>,
}

pub struct ParticleSimulation2D {
    fixed_dt: f64,
    seed_source: Box<dyn FnMut() -> u32 + Send + Sync>,
    emitters: HashMap<u64, Emitter>,
    order: Vec<u64>,
    sync_generation: u64,
    capacity: usize,
    query_budget: QueryBudget,
    capture_collision_trace: bool,
}

impl ParticleSimulation2D {
    pub fn new(fixed_dt: f64) -> Result<Self, InvalidParticleFixedStep2D> {
        Self::with_seed_source(fixed_dt, || RandomState::new().build_hasher().finish() as u32)
    }

    pub fn with_seed_source(fixed_dt: f64, seed_source: impl FnMut() -> u32 + Send + Sync + 'static) -> Result<Self, InvalidParticleFixedStep2D> {
        if !(0.0001..=0.25).contains(&fixed_dt) { return Err(InvalidParticleFixedStep2D(fixed_dt)); }
        Ok(Self {
            fixed_dt,
            seed_source: Box::new(seed_source),
            emitters: HashMap::new(),
            order: Vec::new(),
            sync_generation: 0,
            capacity: MAX_PARTICLES_PER_SESSION_2D,
            query_budget: QueryBudget { used: 0, limit: DEFAULT_MAX_COLLISION_QUERIES_PER_STEP_2D },
            capture_collision_trace: false,
        })
    }

    pub fn fixed_dt(&self) -> f64 { self.fixed_dt }

    /// Clear all emitter identities and session state, retaining fixed-step and seed configuration.
    pub fn clear(&mut self) {
        self.emitters.clear();
        self.order.clear();
        self.query_budget.used = 0;
    }

    /// Synchronize inputs at initialization or just before a fixed step. Use unique session keys.
    /// The current transforms and F0 session records are available immediately.
    pub fn sync_inputs<'a>(&mut self, inputs: impl IntoIterator<Item = EmitterInput2D<'a>>) {
        self.sync_generation = self.sync_generation.wrapping_add(1);
        let generation = self.sync_generation;
        self.order.clear();
        for input in inputs {
            let emitter = self.emitters.entry(input.key).or_insert_with(|| Emitter::new(input.config, self.fixed_dt));
            if emitter.generation != generation { self.order.push(input.key); }
            emitter.sync(input, generation, self.fixed_dt);
        }
        self.emitters.retain(|_, emitter| emitter.generation == generation);
        self.order.sort_unstable_by_key(|key| (self.emitters[key].hierarchy_order, *key));
        for key in &self.order {
            let emitter = self.emitters.get_mut(key).unwrap();
            if emitter.awake {
                emitter.awake = false;
                emitter.start(&mut *self.seed_source);
            }
        }
    }

    pub fn play(&mut self, key: u64) -> bool {
        let Some(emitter) = self.emitters.get_mut(&key) else { return false };
        if !emitter.eligible() || emitter.running() { return false; }
        emitter.start(&mut *self.seed_source);
        true
    }

    pub fn restart(&mut self, key: u64) -> bool {
        let Some(emitter) = self.emitters.get_mut(&key) else { return false };
        if !emitter.eligible() { return false; }
        if let Some(session) = &emitter.session {
            let seed = session.seed;
            emitter.open_session(seed);
        } else {
            emitter.start(&mut *self.seed_source);
        }
        emitter.dynamic_diagnostic = None;
        true
    }

    pub fn stop(&mut self, key: u64) -> bool {
        let Some(emitter) = self.emitters.get_mut(&key) else { return false };
        emitter.dynamic_diagnostic = None;
        emitter.session.take().is_some()
    }

    /// Advance every emitter once. Reclaim particles globally before distributing any birth capacity.
    pub fn step(&mut self) { self.step_with_collision(&NoopParticleCollisionQuery2D); }

    pub fn set_max_collision_queries_per_step(&mut self, count: u32) { self.query_budget.limit = count; }
    pub fn max_collision_queries_per_step(&self) -> u32 { self.query_budget.limit }
    pub fn step_collision_queries_used(&self) -> u32 { self.query_budget.used }
    pub fn capture_collision_trace(&mut self, capture: bool) { self.capture_collision_trace = capture; }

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
        self.query_budget.used = 0;
        let mut alive = 0;
        let mut active_colliders = None;
        for key in &self.order {
            let emitter = self.emitters.get_mut(key).unwrap();
            let collision = emitter.config.collision;
            if emitter.running() && collision.enabled && collision.collides_with != 0 && *active_colliders.get_or_insert_with(|| query.has_active_colliders()) {
                alive += emitter.advance_collisions(self.fixed_dt as f32, query, &mut self.query_budget, self.capture_collision_trace);
            } else {
                alive += emitter.advance_particles(self.fixed_dt as f32);
            }
        }
        for key in &self.order {
            let emitter = self.emitters.get_mut(key).unwrap();
            alive += emitter.emit(self.fixed_dt, self.capacity - alive);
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

    /// Bounds of the surviving spawn ordinals, including particles with no visible quad.
    pub fn alive_ordinals(&self, key: u64) -> Option<[u64; 2]> {
        let particles = &self.emitters.get(&key)?.session.as_ref()?.particles;
        Some([particles.first()?.ordinal, particles.last()?.ordinal])
    }

    /// Extract visible quads for an emitter in the configured painter order.
    pub fn quads(&self, key: u64) -> Vec<ParticleQuad2D> {
        let Some(emitter) = self.emitters.get(&key) else { return Vec::new() };
        let (Some(session), Some(plane)) = (&emitter.session, emitter.plane) else { return Vec::new() };
        let mut quads: Vec<_> = session.particles.iter().filter_map(|particle| particle.quad(&emitter.config, plane, self.fixed_dt)).collect();
        if matches!(emitter.config.sort_mode, ParticleSortMode::YoungestFirst) { quads.reverse(); }
        quads
    }
}

fn quantize_ticks(seconds: f64, fixed_dt: f64) -> u64 { (seconds / fixed_dt).round() as u64 }

struct Schedule2D {
    duration: u64,
    bursts: Vec<(u64, u32)>,
    increment: u64,
}

impl Schedule2D {
    fn new(config: &ParticleSystem2D, fixed_dt: f64) -> Self {
        let duration = quantize_ticks(config.duration, fixed_dt).max(1);
        let mut bursts: Vec<_> = config.bursts.iter().map(|burst| (quantize_ticks(burst.time_seconds, fixed_dt).min(duration - 1), burst.count)).collect();
        bursts.sort_by_key(|burst| burst.0);
        let increment = (config.rate_per_second * fixed_dt * EMISSION_PHASE_UNIT as f64).round() as u64;
        Self { duration, bursts, increment }
    }

    fn requests(&self, session: &mut Session, looping: bool) -> u64 {
        let index = session.frame - 1;
        if !looping && index >= self.duration { return 0; }
        let tick = index % self.duration;
        let first = self.bursts.partition_point(|burst| burst.0 < tick);
        let end = self.bursts.partition_point(|burst| burst.0 <= tick);
        // Same-tick bursts occupy consecutive ordinal ranges in authored order, followed by rate requests.
        let burst_count: u64 = self.bursts[first..end].iter().map(|burst| u64::from(burst.1)).sum();
        session.phase += self.increment;
        let continuous = session.phase / EMISSION_PHASE_UNIT;
        session.phase %= EMISSION_PHASE_UNIT;
        burst_count + continuous
    }
}

struct Emitter {
    generation: u64,
    hierarchy_order: u32,
    config: ParticleSystem2D,
    schedule: Result<Schedule2D, ParticleDiagnostic2D>,
    plane: Option<Plane2D>,
    active: bool,
    awake: bool,
    session: Option<Session>,
    dynamic_diagnostic: Option<ParticleDiagnostic2D>,
    next_session_generation: u64,
}

impl Emitter {
    fn new(config: &ParticleSystem2D, fixed_dt: f64) -> Self {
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
            next_session_generation: 0,
        }
    }

    fn schedule(config: &ParticleSystem2D, fixed_dt: f64) -> Result<Schedule2D, ParticleDiagnostic2D> {
        config.validate().map_err(ParticleDiagnostic2D::InvalidParameters)?;
        Ok(Schedule2D::new(config, fixed_dt))
    }

    fn eligible(&self) -> bool { self.active && self.schedule.is_ok() && self.plane.is_some() }
    fn running(&self) -> bool { self.session.as_ref().is_some_and(|session| session.running) }

    fn sync(&mut self, input: EmitterInput2D<'_>, generation: u64, fixed_dt: f64) {
        let was_eligible = self.eligible();
        let was_running = self.running();
        let config_changed = &self.config != input.config;
        self.generation = generation;
        self.hierarchy_order = input.hierarchy_order;
        self.active = input.hierarchy_active && input.config.enabled;
        self.plane = Plane2D::from_matrix(input.world_transform);
        if config_changed {
            self.config.clone_from(input.config);
            self.schedule = Self::schedule(input.config, fixed_dt);
        }
        if !self.eligible() || config_changed {
            self.session = None;
            self.dynamic_diagnostic = None;
        }
        self.awake = self.eligible() && ((!was_eligible || config_changed) && self.config.play_on_awake || config_changed && was_running);
    }

    fn start(&mut self, seed_source: &mut dyn FnMut() -> u32) {
        let seed = match self.config.seed {
            ParticleSeed::Fixed(seed) => seed,
            ParticleSeed::RandomOnPlay => seed_source(),
        };
        self.open_session(seed);
    }

    fn open_session(&mut self, seed: u32) {
        self.next_session_generation = self.next_session_generation.wrapping_add(1);
        self.session = Some(Session::new(seed, self.next_session_generation));
        self.dynamic_diagnostic = None;
    }

    fn snapshot(&self, key: u64) -> EmitterSnapshot2D<'_> {
        EmitterSnapshot2D {
            key,
            hierarchy_order: self.hierarchy_order,
            world_z: self.plane.map_or(0.0, |plane| plane.origin.z),
            config: &self.config,
            frame: self.session.as_ref().map_or(0, |session| session.frame),
            actual_seed: self.session.as_ref().map(|session| session.seed),
            session_generation: self.session.as_ref().map(|session| session.generation),
            stats: self.session.as_ref().map_or_else(ParticleStats2D::default, |session| session.stats),
            diagnostic: self.schedule.as_ref().err().or_else(|| {
                if self.active && self.plane.is_none() { Some(&ParticleDiagnostic2D::InvalidTransform) } else { self.dynamic_diagnostic.as_ref() }
            }),
        }
    }

    fn advance_particles(&mut self, fixed_dt: f32) -> usize {
        let (Some(session), Some(plane)) = (&mut self.session, self.plane) else { return 0 };
        clear_step_collision(session, &mut self.dynamic_diagnostic);
        session.particles.retain_mut(|particle| {
            particle.age += 1;
            if particle.age >= particle.life {
                session.stats.expired += 1;
                return false;
            }
            particle.velocity += particle.acceleration * fixed_dt;
            particle.position += particle.velocity * fixed_dt;
            if particle.is_finite(&self.config, plane) { return true; }
            self.dynamic_diagnostic = Some(ParticleDiagnostic2D::NonFiniteState);
            false
        });
        session.stats.alive = session.particles.len();
        session.stats.alive
    }

    fn advance_collisions(&mut self, dt: f32, query: &dyn ParticleCollisionQuery2D, budget: &mut QueryBudget, capture: bool) -> usize {
        let (Some(session), Some(plane)) = (&mut self.session, self.plane) else { return 0 };
        clear_step_collision(session, &mut self.dynamic_diagnostic);
        let mut step = CollisionStep { stats: &mut session.stats.collision, budget, trace: capture.then_some(&mut session.trace) };
        session.particles.retain_mut(|particle| {
            particle.age += 1;
            if particle.age >= particle.life {
                session.stats.expired += 1;
                return false;
            }
            particle.velocity += particle.acceleration * dt;
            let sample = particle.motion_sample(&self.config, plane);
            let mut motion = Motion { ordinal: particle.ordinal, age: particle.age, life: particle.life, center: sample.center.truncate(),
                velocity: sample.velocity.truncate(), radius: sample.radius };
            let result = step.advance(&mut motion, self.config.collision, query, dt);
            particle.age = motion.age;
            match result {
                MotionResult::Killed => { session.stats.expired += 1; return false; }
                MotionResult::Adjusted => particle.apply_world_motion(&motion, plane),
                MotionResult::Free => particle.position += particle.velocity * dt,
                MotionResult::Unchanged | MotionResult::Invalid => {}
            }
            if result != MotionResult::Invalid && particle.is_finite(&self.config, plane) { return true; }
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

    fn emit(&mut self, fixed_dt: f64, available: usize) -> usize {
        let (Some(session), Ok(schedule), Some(plane)) = (&mut self.session, &self.schedule, self.plane) else { return 0 };
        if !session.running { return 0; }
        session.frame += 1;
        let requests = schedule.requests(session, self.config.looping);
        let available = available.min(self.config.max_particles as usize - session.particles.len());
        let accepted = requests.min(available as u64);
        let first = session.stats.requested;
        session.stats.requested += requests;
        session.stats.spawned += accepted;
        session.stats.dropped_capacity += requests - accepted;
        let previous_alive = session.particles.len();
        for ordinal in first..first + accepted {
            let particle = Particle::new(&self.config, plane, session.seed, ordinal, fixed_dt);
            if particle.is_finite(&self.config, plane) {
                session.particles.push(particle);
            } else {
                self.dynamic_diagnostic = Some(ParticleDiagnostic2D::NonFiniteState);
            }
        }
        session.stats.alive = session.particles.len();
        if !self.config.looping && session.frame >= schedule.duration && session.particles.is_empty() { session.running = false; }
        session.stats.alive - previous_alive
    }
}

fn clear_step_collision(session: &mut Session, diagnostic: &mut Option<ParticleDiagnostic2D>) {
    session.stats.collision.begin_step();
    session.trace.clear();
    if matches!(diagnostic, Some(ParticleDiagnostic2D::CollisionBudgetExhausted)) { *diagnostic = None; }
}

struct Session {
    generation: u64,
    frame: u64,
    seed: u32,
    phase: u64,
    running: bool,
    stats: ParticleStats2D,
    particles: Vec<Particle>,
    trace: Vec<ParticleCollisionTrace2D>,
}

impl Session {
    fn new(seed: u32, generation: u64) -> Self {
        Self { generation, frame: 0, seed, phase: 0, running: true, stats: ParticleStats2D::default(), particles: Vec::new(), trace: Vec::new() }
    }
}

#[derive(Clone, Copy)]
struct Plane2D {
    origin: Vec3,
    basis: [Vec3; 2],
}

impl Plane2D {
    fn from_matrix(matrix: Mat4) -> Option<Self> {
        if !matrix.is_finite() || matrix.x_axis.w != 0.0 || matrix.y_axis.w != 0.0 || matrix.z_axis.w != 0.0 || matrix.w_axis.w != 1.0 { return None; }
        let [x, y] = [matrix.x_axis.truncate().as_dvec3(), matrix.y_axis.truncate().as_dvec3()];
        if x.z.abs() > 1e-5 * x.x.hypot(x.y) || y.z.abs() > 1e-5 * y.x.hypot(y.y) || x.x * y.y - x.y * y.x == 0.0 { return None; }
        let basis = [Vec3::new(x.x as f32, x.y as f32, 0.0), Vec3::new(y.x as f32, y.y as f32, 0.0)];
        Some(Self { origin: matrix.w_axis.truncate(), basis })
    }

    fn vector(self, vector: Vec3) -> Vec3 { self.basis[0] * vector.x + self.basis[1] * vector.y }
    fn point(self, point: Vec3) -> Vec3 { self.origin + self.vector(point) }

    fn inverse_vector(self, [u, v]: [f64; 2]) -> Vec2 {
        let [x, y] = self.basis.map(|axis| axis.truncate().as_dvec2());
        let det = x.x * y.y - x.y * y.x;
        Vec2::new(((u * y.y - v * y.x) / det) as f32, ((x.x * v - x.y * u) / det) as f32)
    }
}

struct Particle {
    ordinal: u64,
    age: u64,
    life: u64,
    start_offset: u8,
    size: f32,
    position: Vec3,
    velocity: Vec3,
    acceleration: Vec3,
    birth_basis: Option<[Vec3; 2]>,
}

impl Particle {
    fn new(config: &ParticleSystem2D, plane: Plane2D, seed: u32, ordinal: u64, fixed_dt: f64) -> Self {
        let sample = sample_birth(config, seed, ordinal);
        let acceleration = Vec3::new(config.acceleration[0], config.acceleration[1], 0.0);
        let (position, velocity, acceleration, birth_basis) = if matches!(config.simulation_space, ParticleSimulationSpace::World) {
            (plane.point(sample.position), plane.vector(sample.velocity), plane.vector(acceleration), Some(plane.basis))
        } else {
            (sample.position, sample.velocity, acceleration, None)
        };
        Self {
            ordinal,
            age: 0,
            life: quantize_ticks(sample.lifetime, fixed_dt).max(1),
            start_offset: config.flipbook.sample_start_offset(seed, ordinal),
            size: sample.size,
            position,
            velocity,
            acceleration,
            birth_basis,
        }
    }

    fn normalized_age(&self) -> f32 { self.age as f32 / self.life as f32 }

    fn geometry(&self, config: &ParticleSystem2D, plane: Plane2D) -> (Vec3, [Vec3; 2], f32) {
        let size = self.size * config.sample_size_curve(self.normalized_age());
        let (center, basis) = self.birth_basis.map_or_else(|| (plane.point(self.position), plane.basis), |basis| (self.position, basis));
        (center, basis.map(|axis| axis * size), size)
    }

    fn motion_sample(&self, config: &ParticleSystem2D, plane: Plane2D) -> ParticleMotionSample2D {
        let (center, [edge_x, edge_y], _) = self.geometry(config, plane);
        let narrow = edge_x.x.hypot(edge_x.y).min(edge_y.x.hypot(edge_y.y));
        let radius = 0.5 * config.collision.radius_scale * narrow;
        let velocity = if self.birth_basis.is_some() { self.velocity } else { plane.vector(self.velocity) };
        ParticleMotionSample2D { ordinal: self.ordinal, age_ticks: self.age, life_ticks: self.life, center, velocity, radius }
    }

    fn apply_world_motion(&mut self, motion: &Motion, plane: Plane2D) {
        if self.birth_basis.is_some() {
            self.position = motion.center.extend(self.position.z);
            self.velocity = motion.velocity.extend(self.velocity.z);
        } else {
            self.position = plane.inverse_vector((motion.center.as_dvec2() - plane.origin.truncate().as_dvec2()).to_array()).extend(0.0);
            self.velocity = plane.inverse_vector(motion.velocity.as_dvec2().to_array()).extend(0.0);
        }
    }

    fn is_finite(&self, config: &ParticleSystem2D, plane: Plane2D) -> bool {
        let (center, [edge_x, edge_y], _) = self.geometry(config, plane);
        center.is_finite() && edge_x.is_finite() && edge_y.is_finite() && self.velocity.is_finite() && self.acceleration.is_finite()
    }

    fn quad(&self, config: &ParticleSystem2D, plane: Plane2D, fixed_dt: f64) -> Option<ParticleQuad2D> {
        let (center, [edge_x, edge_y], size) = self.geometry(config, plane);
        let gradient = config.sample_color_gradient(self.normalized_age());
        let color = std::array::from_fn(|i| config.start_color[i] * gradient[i]);
        (size > 0.0 && color[3] > 0.0 && center.is_finite() && edge_x.is_finite() && edge_y.is_finite()).then(|| ParticleQuad2D {
            ordinal: self.ordinal, center, edge_x, edge_y, color,
            frame_index: config.flipbook.frame_index(self.start_offset, self.age, self.life, fixed_dt),
        })
    }
}

#[cfg(test)]
#[path = "simulation_tests.rs"]
mod tests;
