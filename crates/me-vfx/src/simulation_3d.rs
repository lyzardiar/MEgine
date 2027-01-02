use std::{collections::HashMap, fmt};

use me_base::{AssetGuid, Mat4, Vec3};

use crate::advanced_3d::CollisionStep3D;
use crate::emission::{EmissionSchedule, quantize_ticks};
use crate::sampling::{sample_range, sample_unit};
use crate::{ParticleBlendMode, ParticleCollisionQuery3D, ParticleModules3D, ParticlePlayback3D, ParticleShape3D, ParticleSimulationSpace, ParticleSystem3D, ParticleValidationError, sample_color_gradient, sample_size_curve};

pub const MAX_PARTICLES_PER_SESSION_3D: usize = 16_384;
pub const MAX_PARTICLES_PER_PREVIEW_3D: usize = 4_096;

#[derive(Clone, Copy, Debug)]
pub struct EmitterInput3D<'a> {
    pub key: u64,
    pub hierarchy_order: u32,
    pub hierarchy_active: bool,
    pub config: &'a ParticleSystem3D,
    pub world_transform: Mat4,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ParticleStats3D {
    pub requested: u64,
    pub spawned: u64,
    pub expired: u64,
    pub invalid: u64,
    pub dropped_capacity: u64,
    pub alive: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParticleDiagnostic3D {
    InvalidParameters(ParticleValidationError),
    InvalidTransform,
    NonFiniteState,
}

impl fmt::Display for ParticleDiagnostic3D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidParameters(error) => error.fmt(f),
            Self::InvalidTransform => f.write_str("expected a finite world transform with a nonzero transformed emission direction"),
            Self::NonFiniteState => f.write_str("reclaimed a particle with non-finite world state"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InvalidParticleFixedStep3D(pub f64);

impl fmt::Display for InvalidParticleFixedStep3D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        crate::fixed_step::fmt_invalid_fixed_step(f, self.0)
    }
}

impl std::error::Error for InvalidParticleFixedStep3D {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSnapshot3D<'a> {
    pub emitter_key: u64,
    pub hierarchy_order: u32,
    pub ordinal: u64,
    pub center: Vec3,
    pub velocity: Vec3,
    /// World-space billboard side length and uniform mesh scale.
    pub size: f32,
    /// Straight-alpha, linear RGBA.
    pub color: [f32; 4],
    pub age_ticks: u64,
    pub life_ticks: u64,
    pub blend_mode: ParticleBlendMode,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: &'a str,
    pub sprite_slice_id: u32,
    pub flipbook_frame: Option<u8>,
}

#[derive(Clone, Copy)]
pub struct EmitterSnapshot3D<'a> {
    pub key: u64,
    pub hierarchy_order: u32,
    pub config: &'a ParticleSystem3D,
    pub modules: Option<&'a ParticleModules3D>,
    pub fixed_step: u64,
    pub actual_seed: Option<u32>,
    pub stats: ParticleStats3D,
    pub diagnostic: Option<&'a ParticleDiagnostic3D>,
    particles: &'a [Particle],
    world_velocity: Option<Mat4>,
    fixed_dt: f64,
}

impl<'a> EmitterSnapshot3D<'a> {
    /// Includes live particles with zero alpha or size, in birth order.
    pub fn particles(self) -> impl Iterator<Item = ParticleSnapshot3D<'a>> + 'a {
        self.particles.iter().map(move |particle| {
            let t = (particle.age_ticks as f64 / particle.life_ticks as f64) as f32;
            let frame_index = self.modules.and_then(|modules| modules.frame(self.config.seed, particle.ordinal, particle.age_ticks, particle.life_ticks, self.fixed_dt));
            let frame = frame_index.and_then(|index| self.modules?.flipbook.frames.get(index as usize)).filter(|frame| !frame.is_empty());
            ParticleSnapshot3D {
                emitter_key: self.key,
                hierarchy_order: self.hierarchy_order,
                ordinal: particle.ordinal,
                center: particle.center,
                velocity: self.world_velocity.map_or(particle.velocity, |world| world.transform_vector3(particle.velocity)),
                size: particle.start_size * sample_size_curve(&self.config.size_curve, t),
                color: sample_color_gradient(&self.config.color_gradient, t),
                age_ticks: particle.age_ticks,
                life_ticks: particle.life_ticks,
                blend_mode: self.config.blend_mode,
                sprite_guid: frame.map_or(self.config.sprite_guid, |frame| frame.sprite_guid),
                sprite_path: frame.map_or(self.config.sprite_path.as_str(), |frame| frame.sprite_path.as_str()),
                sprite_slice_id: frame.map_or(self.config.sprite_slice_id, |frame| frame.sprite_slice_id),
                flipbook_frame: frame_index,
            }
        })
    }

    /// Drawable inputs before per-camera clipping and depth sorting.
    pub fn quads(self) -> impl Iterator<Item = ParticleSnapshot3D<'a>> + 'a {
        self.particles().filter(|particle| particle.size > 0.0 && particle.color[3] > 0.0)
    }
}

/// Deterministic fixed-step core shared by the game runtime and independent editor preview.
pub struct ParticleSimulation3D {
    fixed_dt: f64,
    fixed_step: u64,
    capacity: usize,
    emitters: HashMap<u64, Emitter>,
    order: Vec<u64>,
    order_dirty: bool,
    seen_count: usize,
    sync_generation: u64,
}

#[derive(Clone, Copy)]
pub(crate) enum SyncMode { Snapshot, BeforeStep }

impl ParticleSimulation3D {
    pub fn new(fixed_dt: f64) -> Result<Self, InvalidParticleFixedStep3D> { Self::with_capacity(fixed_dt, MAX_PARTICLES_PER_SESSION_3D) }

    /// Use with the single selected preview emitter.
    pub fn new_preview(fixed_dt: f64) -> Result<Self, InvalidParticleFixedStep3D> { Self::with_capacity(fixed_dt, MAX_PARTICLES_PER_PREVIEW_3D) }

    pub fn with_capacity(fixed_dt: f64, capacity: usize) -> Result<Self, InvalidParticleFixedStep3D> {
        if !crate::fixed_step::is_valid_fixed_step(fixed_dt) { return Err(InvalidParticleFixedStep3D(fixed_dt)); }
        Ok(Self { fixed_dt, fixed_step: 0, capacity: capacity.min(MAX_PARTICLES_PER_SESSION_3D), emitters: HashMap::new(), order: Vec::new(), order_dirty: false, seen_count: 0, sync_generation: 0 })
    }

    pub fn fixed_dt(&self) -> f64 { self.fixed_dt }
    pub fn fixed_step(&self) -> u64 { self.fixed_step }
    pub fn capacity(&self) -> usize { self.capacity }

    /// Publish the current pose even when the fixed clock is paused.
    pub fn sync_inputs<'a>(&mut self, inputs: impl IntoIterator<Item = EmitterInput3D<'a>>) {
        self.sync_inputs_with_modules(inputs.into_iter().map(|input| (input, None)));
    }

    pub fn sync_inputs_with_modules<'a>(&mut self, inputs: impl IntoIterator<Item = (EmitterInput3D<'a>, Option<&'a ParticleModules3D>)>) {
        self.sync(inputs, SyncMode::Snapshot);
    }

    pub(crate) fn sync_begin(&mut self) -> u64 {
        self.sync_generation = self.sync_generation.wrapping_add(1);
        self.seen_count = 0;
        self.order_dirty = false;
        self.sync_generation
    }

    pub(crate) fn sync_input<'a>(
        &mut self,
        input: EmitterInput3D<'a>,
        modules: Option<&'a ParticleModules3D>,
        config_maybe_changed: bool,
        modules_maybe_changed: bool,
        sync_generation: u64,
        mode: SyncMode,
    ) {
        let mut inserted = false;
        let emitter = self.emitters.entry(input.key).or_insert_with(|| {
            inserted = true;
            Emitter::new(input.config, modules, self.fixed_dt)
        });
        let prev_gen = emitter.sync_generation;
        let prev_order = emitter.hierarchy_order;
        if prev_gen != sync_generation {
            self.seen_count += 1;
            if inserted {
                self.order.push(input.key);
                self.order_dirty = true;
            }
        }
        emitter.sync_with_hints(input, modules, inserted || config_maybe_changed, inserted || modules_maybe_changed, self.fixed_dt, sync_generation, mode);
        if !inserted && prev_order != input.hierarchy_order {
            self.order_dirty = true;
        }
    }

    pub(crate) fn sync_finish(&mut self, sync_generation: u64) {
        if self.emitters.len() != self.seen_count {
            self.emitters.retain(|_, emitter| emitter.sync_generation == sync_generation);
            let emitters = &self.emitters;
            self.order.retain(|key| emitters.contains_key(key));
            self.order_dirty = true;
        }
        if self.order_dirty {
            // An ECS handle only breaks ties for inputs with no distinct authored order.
            self.order.sort_unstable_by_key(|key| (self.emitters[key].hierarchy_order, *key));
            self.order.dedup();
            self.order_dirty = false;
        }
    }

    pub(crate) fn sync<'a>(&mut self, inputs: impl IntoIterator<Item = (EmitterInput3D<'a>, Option<&'a ParticleModules3D>)>, mode: SyncMode) {
        let sync_gen = self.sync_begin();
        for (input, modules) in inputs {
            self.sync_input(input, modules, true, true, sync_gen, mode);
        }
        self.sync_finish(sync_gen);
    }

    /// Start an eligible emitter explicitly, including preview of a Play on Awake disabled emitter.
    pub fn play(&mut self, key: u64) -> bool {
        let Some(emitter) = self.emitters.get_mut(&key) else { return false };
        if emitter.pose.is_none() { return false; }
        emitter.session.get_or_insert_with(Session::default);
        true
    }

    pub(crate) fn apply_playback(&mut self, key: u64, command: ParticlePlayback3D) {
        if let Some(emitter) = self.emitters.get_mut(&key) {
            if emitter.pose.is_some() { emitter.diagnostic = None; }
            emitter.session = match command {
                ParticlePlayback3D::Restart => emitter.pose.map(|_| Session::default()),
                ParticlePlayback3D::Stop => None,
            };
        }
    }

    pub fn step(&mut self) {
        self.step_with_collision(None);
    }

    pub fn step_with_collision(&mut self, query: Option<&dyn ParticleCollisionQuery3D>) {
        self.fixed_step += 1;
        let mut collision = CollisionStep3D { query, remaining: self.capacity };
        let alive: usize = self.order.iter().map(|key| self.emitters.get_mut(key).expect("ordered emitter is synchronized").advance(*key, self.fixed_dt as f32, &mut collision)).sum();
        let mut available = self.capacity.saturating_sub(alive);
        for key in &self.order {
            let emitter = self.emitters.get_mut(key).expect("ordered emitter is synchronized");
            available = available.saturating_sub(emitter.emit(self.fixed_dt, available));
        }
    }

    pub fn emitter(&self, key: u64) -> Option<EmitterSnapshot3D<'_>> { Some(self.emitters.get(&key)?.snapshot(key, self.fixed_dt)) }

    pub fn emitters(&self) -> impl Iterator<Item = EmitterSnapshot3D<'_>> {
        self.order.iter().map(|key| self.emitters[key].snapshot(*key, self.fixed_dt))
    }

    pub fn quads(&self) -> impl Iterator<Item = ParticleSnapshot3D<'_>> {
        self.emitters().flat_map(EmitterSnapshot3D::quads)
    }
}

#[derive(Clone, Copy)]
struct Pose {
    world: Mat4,
    direction: Vec3,
    cone: Option<Cone>,
}

impl Pose {
    fn new(world: Mat4, config: &ParticleSystem3D) -> Option<Self> {
        if !world.is_finite() { return None; }
        // Normalize in f64 so very small or large finite scale does not underflow or overflow the length.
        let local = Vec3::from_array(config.direction).as_dvec3();
        let transformed = world.as_dmat4().transform_vector3(local).try_normalize()?;
        let direction = match config.simulation_space {
            ParticleSimulationSpace::World => transformed,
            ParticleSimulationSpace::Local => local.try_normalize()?,
        }.as_vec3();
        let cone = (config.spread_degrees > 0.0).then(|| {
            let (x, y) = direction.any_orthonormal_pair();
            let height = 2.0 * (f64::from(config.spread_degrees).to_radians() * 0.5).sin().powi(2);
            Cone { x, y, height }
        });
        Some(Self { world, direction, cone })
    }

    fn sample_direction(&self, seed: u32, ordinal: u64) -> Vec3 {
        let Some(cone) = self.cone else { return self.direction };
        // Uniform solid angle from a narrow cone up to the full sphere.
        let h = cone.height * sample_unit(seed, ordinal, 6);
        let (sin, cos) = (std::f64::consts::TAU * sample_unit(seed, ordinal, 7)).sin_cos();
        self.direction * (1.0 - h) as f32 + (cone.x * cos as f32 + cone.y * sin as f32) * (h * (2.0 - h)).sqrt() as f32
    }
}

#[derive(Clone, Copy)]
struct Cone {
    x: Vec3,
    y: Vec3,
    height: f64,
}

fn sample_position(shape: ParticleShape3D, seed: u32, ordinal: u64) -> Vec3 {
    let sample = |slot| sample_unit(seed, ordinal, slot);
    match shape {
        ParticleShape3D::Point => Vec3::ZERO,
        ParticleShape3D::Box { half_extents } => {
            Vec3::from_array(half_extents) * Vec3::from_array([0, 1, 2].map(|slot| (2.0 * sample(slot) - 1.0) as f32))
        }
        ParticleShape3D::Sphere { radius } => {
            let r = f64::from(radius) * sample(0).cbrt();
            let z = 2.0 * sample(1) - 1.0;
            let xy = r * (1.0 - z * z).sqrt();
            let (sin, cos) = (std::f64::consts::TAU * sample(2)).sin_cos();
            Vec3::new((xy * cos) as f32, (xy * sin) as f32, (r * z) as f32)
        }
    }
}

struct Particle {
    ordinal: u64,
    /// The integrator operates in simulation space. Snapshots always expose world centers.
    position: Vec3,
    center: Vec3,
    velocity: Vec3,
    age_ticks: u64,
    life_ticks: u64,
    start_size: f32,
}

#[derive(Default)]
struct Session {
    fixed_step: u64,
    phase: u64,
    stats: ParticleStats3D,
    invalid_on_sync: bool,
    particles: Vec<Particle>,
}

struct Emitter {
    config: ParticleSystem3D,
    modules: Option<ParticleModules3D>,
    schedule: Result<EmissionSchedule, ParticleDiagnostic3D>,
    pose: Option<Pose>,
    hierarchy_order: u32,
    sync_generation: u64,
    diagnostic: Option<ParticleDiagnostic3D>,
    session: Option<Session>,
}

impl Emitter {
    fn new(config: &ParticleSystem3D, modules: Option<&ParticleModules3D>, fixed_dt: f64) -> Self {
        Self { config: config.clone(), modules: modules.cloned(), schedule: Self::schedule(config, modules, fixed_dt), pose: None, hierarchy_order: 0, sync_generation: 0, diagnostic: None, session: None }
    }

    fn schedule(config: &ParticleSystem3D, modules: Option<&ParticleModules3D>, fixed_dt: f64) -> Result<EmissionSchedule, ParticleDiagnostic3D> {
        config.validate().map_err(ParticleDiagnostic3D::InvalidParameters)?;
        if let Some(modules) = modules { modules.validate().map_err(ParticleDiagnostic3D::InvalidParameters)?; }
        Ok(EmissionSchedule::new(config.duration, &config.bursts, config.rate_per_second, fixed_dt))
    }

    fn sync_with_hints(
        &mut self,
        input: EmitterInput3D<'_>,
        modules: Option<&ParticleModules3D>,
        config_maybe_changed: bool,
        modules_maybe_changed: bool,
        fixed_dt: f64,
        sync_generation: u64,
        mode: SyncMode,
    ) {
        let was_eligible = self.pose.is_some();
        let moved = self.pose.is_some_and(|pose| pose.world != input.world_transform);
        let config_changed = (config_maybe_changed && &self.config != input.config)
            || self.modules.is_some() != modules.is_some()
            || (modules_maybe_changed && self.modules.as_ref() != modules);
        self.sync_generation = sync_generation;
        self.hierarchy_order = input.hierarchy_order;
        if config_changed {
            self.config.clone_from(input.config);
            self.modules = modules.cloned();
            self.schedule = Self::schedule(input.config, modules, fixed_dt);
        }
        let active = input.hierarchy_active && input.config.enabled && self.schedule.is_ok();
        if !active { self.pose = None; }
        else if moved || config_changed || !was_eligible { self.pose = Pose::new(input.world_transform, input.config); }
        if self.pose.is_none() {
            self.session = None;
            self.diagnostic = active.then_some(ParticleDiagnostic3D::InvalidTransform);
        } else if config_changed || !was_eligible {
            let start = self.session.is_some() || self.config.play_on_awake;
            self.session = start.then(Session::default);
            self.diagnostic = None;
        } else if moved && matches!(mode, SyncMode::Snapshot) && self.config.simulation_space == ParticleSimulationSpace::Local && let Some(session) = &mut self.session {
            // A fixed step projects only surviving particles, after integration.
            session.particles.retain_mut(|particle| {
                particle.center = input.world_transform.transform_point3(particle.position);
                particle.center.is_finite()
            });
            let invalid = session.stats.alive.saturating_sub(session.particles.len());
            if invalid != 0 {
                session.stats.alive = session.stats.alive.saturating_sub(invalid);
                session.stats.invalid += invalid as u64;
                session.invalid_on_sync = true;
                self.diagnostic = Some(ParticleDiagnostic3D::NonFiniteState);
            }
        }
    }

    fn advance(&mut self, key: u64, dt: f32, collision: &mut CollisionStep3D<'_>) -> usize {
        let (Some(session), Some(pose)) = (&mut self.session, &self.pose) else { return 0 };
        self.diagnostic = std::mem::take(&mut session.invalid_on_sync).then_some(ParticleDiagnostic3D::NonFiniteState);
        session.fixed_step += 1;
        if session.particles.is_empty() {
            session.stats.alive = 0;
            return 0;
        }
        let local = self.config.simulation_space == ParticleSimulationSpace::Local;
        let delta_v = Vec3::from_array(self.config.gravity) * dt;
        let gravity_offset = delta_v * (0.5 * dt);
        let collides = self.modules.as_ref().filter(|modules| modules.collision.enabled && collision.query.is_some());
        let collision_space = collides.and_then(|_| if local { pose.world.try_inverse().map(|inverse| (pose.world, inverse)) } else { Some((Mat4::IDENTITY, Mat4::IDENTITY)) });
        session.particles.retain_mut(|particle| {
            particle.age_ticks += 1;
            if particle.age_ticks >= particle.life_ticks {
                session.stats.expired += 1;
                return false;
            }
            let previous = particle.position;
            let delta = particle.velocity * dt + gravity_offset;
            particle.position += delta;
            particle.velocity += delta_v;
            if let Some((modules, (world, inverse))) = collides.zip(collision_space) {
                let age = (particle.age_ticks as f64 / particle.life_ticks as f64) as f32;
                let radius = particle.start_size * sample_size_curve(&self.config.size_curve, age) * (0.5 * modules.collision.radius_scale);
                if local {
                    let from = world.transform_point3(previous);
                    if let Some((center, velocity)) = collision.bounce(key, from, world.transform_vector3(delta), world.transform_vector3(particle.velocity), radius, modules.collision) {
                        particle.position = inverse.transform_point3(center);
                        particle.velocity = inverse.transform_vector3(velocity);
                    }
                } else if let Some((center, velocity)) = collision.bounce(key, previous, delta, particle.velocity, radius, modules.collision) {
                    particle.position = center;
                    particle.velocity = velocity;
                }
            }
            particle.center = if local { pose.world.transform_point3(particle.position) } else { particle.position };
            if particle.center.is_finite() && particle.position.is_finite() && particle.velocity.is_finite() { return true; }
            session.stats.invalid += 1;
            self.diagnostic = Some(ParticleDiagnostic3D::NonFiniteState);
            false
        });
        session.stats.alive = session.particles.len();
        session.stats.alive
    }

    fn emit(&mut self, fixed_dt: f64, available: usize) -> usize {
        let (Some(session), Some(pose), Ok(schedule)) = (&mut self.session, &self.pose, &self.schedule) else { return 0 };
        let requested = schedule.requests(session.fixed_step, &mut session.phase, self.config.looping);
        let room = (self.config.max_particles as usize).saturating_sub(session.stats.alive).min(available);
        let accepted = requested.min(room as u64);
        let first_ordinal = session.stats.requested;
        session.stats.requested += requested;
        session.stats.spawned += accepted;
        session.stats.dropped_capacity += requested - accepted;
        let config = &self.config;
        let local = config.simulation_space == ParticleSimulationSpace::Local;
        session.particles.reserve(accepted as usize);
        for ordinal in first_ordinal..first_ordinal + accepted {
            let offset = self.modules.as_ref().and_then(|modules| modules.mesh.as_ref()).map_or_else(
                || sample_position(config.shape, config.seed, ordinal), |mesh| mesh.sample(config.seed, ordinal));
            let center = pose.world.transform_point3(offset);
            if !center.is_finite() {
                session.stats.invalid += 1;
                self.diagnostic = Some(ParticleDiagnostic3D::NonFiniteState);
                continue;
            }
            let speed = sample_range(config.start_speed, config.seed, ordinal, 3) as f32;
            let lifetime = sample_range(config.lifetime, config.seed, ordinal, 4);
            let start_size = sample_range(config.start_size, config.seed, ordinal, 5) as f32;
            session.particles.push(Particle {
                ordinal,
                position: if local { offset } else { center },
                center,
                velocity: pose.sample_direction(config.seed, ordinal) * speed,
                age_ticks: 0,
                life_ticks: quantize_ticks(lifetime, fixed_dt).max(1),
                start_size,
            });
        }
        let added = session.particles.len().saturating_sub(session.stats.alive);
        session.stats.alive = session.particles.len();
        added
    }

    fn snapshot(&self, key: u64, fixed_dt: f64) -> EmitterSnapshot3D<'_> {
        EmitterSnapshot3D {
            key,
            hierarchy_order: self.hierarchy_order,
            config: &self.config,
            modules: self.modules.as_ref(),
            fixed_step: self.session.as_ref().map_or(0, |session| session.fixed_step),
            actual_seed: self.session.as_ref().map(|_| self.config.seed),
            stats: self.session.as_ref().map_or(ParticleStats3D::default(), |session| session.stats),
            diagnostic: self.schedule.as_ref().err().or(self.diagnostic.as_ref()),
            particles: self.session.as_ref().map_or(&[], |session| session.particles.as_slice()),
            world_velocity: self.pose.filter(|_| self.config.simulation_space == ParticleSimulationSpace::Local).map(|pose| pose.world),
            fixed_dt,
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod advanced_tests;
