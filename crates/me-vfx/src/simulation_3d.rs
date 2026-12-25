use std::{collections::HashMap, fmt};

use me_base::{AssetGuid, Mat4, Vec3};

use crate::emission::{EmissionSchedule, quantize_ticks};
use crate::sampling::sample_range;
use crate::{ParticleBlendMode, ParticlePlayback3D, ParticleSystem3D, ParticleValidationError, sample_color_gradient, sample_size_curve};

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
        write!(f, "particle fixed step must be in [0.0001, 0.25] seconds, got {}", self.0)
    }
}

impl std::error::Error for InvalidParticleFixedStep3D {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSnapshot3D<'a> {
    pub emitter_key: u64,
    pub hierarchy_order: u32,
    pub ordinal: u64,
    pub center: Vec3,
    /// Full world-space side length of the square billboard.
    pub size: f32,
    /// Straight-alpha, linear RGBA.
    pub color: [f32; 4],
    pub age_ticks: u64,
    pub life_ticks: u64,
    pub blend_mode: ParticleBlendMode,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: &'a str,
    pub sprite_slice_id: u32,
}

#[derive(Clone, Copy)]
pub struct EmitterSnapshot3D<'a> {
    pub key: u64,
    pub hierarchy_order: u32,
    pub config: &'a ParticleSystem3D,
    pub fixed_step: u64,
    pub actual_seed: Option<u32>,
    pub stats: ParticleStats3D,
    pub diagnostic: Option<&'a ParticleDiagnostic3D>,
    particles: &'a [Particle],
}

impl<'a> EmitterSnapshot3D<'a> {
    /// Includes live particles with zero alpha or size, in birth order.
    pub fn particles(self) -> impl Iterator<Item = ParticleSnapshot3D<'a>> + 'a {
        self.particles.iter().map(move |particle| {
            let t = (particle.age_ticks as f64 / particle.life_ticks as f64) as f32;
            ParticleSnapshot3D {
                emitter_key: self.key,
                hierarchy_order: self.hierarchy_order,
                ordinal: particle.ordinal,
                center: particle.center,
                size: particle.start_size * sample_size_curve(&self.config.size_curve, t),
                color: sample_color_gradient(&self.config.color_gradient, t),
                age_ticks: particle.age_ticks,
                life_ticks: particle.life_ticks,
                blend_mode: self.config.blend_mode,
                sprite_guid: self.config.sprite_guid,
                sprite_path: &self.config.sprite_path,
                sprite_slice_id: self.config.sprite_slice_id,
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
    sync_generation: u64,
}

impl ParticleSimulation3D {
    pub fn new(fixed_dt: f64) -> Result<Self, InvalidParticleFixedStep3D> { Self::with_capacity(fixed_dt, MAX_PARTICLES_PER_SESSION_3D) }

    /// Use with the single selected preview emitter.
    pub fn new_preview(fixed_dt: f64) -> Result<Self, InvalidParticleFixedStep3D> { Self::with_capacity(fixed_dt, MAX_PARTICLES_PER_PREVIEW_3D) }

    pub fn with_capacity(fixed_dt: f64, capacity: usize) -> Result<Self, InvalidParticleFixedStep3D> {
        if !(0.0001..=0.25).contains(&fixed_dt) { return Err(InvalidParticleFixedStep3D(fixed_dt)); }
        Ok(Self { fixed_dt, fixed_step: 0, capacity: capacity.min(MAX_PARTICLES_PER_SESSION_3D), emitters: HashMap::new(), order: Vec::new(), sync_generation: 0 })
    }

    pub fn fixed_dt(&self) -> f64 { self.fixed_dt }
    pub fn fixed_step(&self) -> u64 { self.fixed_step }
    pub fn capacity(&self) -> usize { self.capacity }

    /// Synchronize the complete emitter set at F0 or immediately before a fixed step.
    pub fn sync_inputs<'a>(&mut self, inputs: impl IntoIterator<Item = EmitterInput3D<'a>>) {
        self.sync_generation = self.sync_generation.wrapping_add(1);
        self.order.clear();
        for input in inputs {
            let emitter = self.emitters.entry(input.key).or_insert_with(|| Emitter::new(input.config, self.fixed_dt));
            emitter.sync(input, self.fixed_dt, self.sync_generation);
            self.order.push(input.key);
        }
        self.emitters.retain(|_, emitter| emitter.sync_generation == self.sync_generation);
        // An ECS handle only breaks ties for inputs with no distinct authored order.
        self.order.sort_unstable_by_key(|key| (self.emitters[key].hierarchy_order, *key));
        self.order.dedup();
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
            emitter.session = match command {
                ParticlePlayback3D::Restart => emitter.pose.map(|_| Session::default()),
                ParticlePlayback3D::Stop => None,
            };
        }
    }

    pub fn step(&mut self) {
        self.fixed_step += 1;
        let alive: usize = self.emitters.values_mut().map(|emitter| emitter.advance(self.fixed_dt as f32)).sum();
        let mut available = self.capacity - alive;
        for key in &self.order {
            let emitter = self.emitters.get_mut(key).expect("ordered emitter is synchronized");
            available -= emitter.emit(self.fixed_dt, available);
        }
    }

    pub fn emitter(&self, key: u64) -> Option<EmitterSnapshot3D<'_>> { Some(self.emitters.get(&key)?.snapshot(key)) }

    pub fn emitters(&self) -> impl Iterator<Item = EmitterSnapshot3D<'_>> {
        self.order.iter().map(|key| self.emitters[key].snapshot(*key))
    }

    pub fn quads(&self) -> impl Iterator<Item = ParticleSnapshot3D<'_>> {
        self.emitters().flat_map(EmitterSnapshot3D::quads)
    }
}

#[derive(Clone, Copy)]
struct Pose {
    center: Vec3,
    direction: Vec3,
}

impl Pose {
    fn new(matrix: Mat4, direction: [f32; 3]) -> Option<Self> {
        if !matrix.is_finite() { return None; }
        // Normalize in f64 so very small or large finite scale does not underflow or overflow the length.
        let linear = matrix.as_dmat4();
        let [x, y, z] = direction.map(f64::from);
        let direction = (linear.x_axis.truncate() * x + linear.y_axis.truncate() * y + linear.z_axis.truncate() * z).try_normalize()?.as_vec3();
        Some(Self { center: matrix.w_axis.truncate(), direction })
    }
}

struct Particle {
    ordinal: u64,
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
    particles: Vec<Particle>,
}

struct Emitter {
    config: ParticleSystem3D,
    schedule: Result<EmissionSchedule, ParticleDiagnostic3D>,
    pose: Option<Pose>,
    hierarchy_order: u32,
    sync_generation: u64,
    diagnostic: Option<ParticleDiagnostic3D>,
    session: Option<Session>,
}

impl Emitter {
    fn new(config: &ParticleSystem3D, fixed_dt: f64) -> Self {
        Self { config: config.clone(), schedule: Self::schedule(config, fixed_dt), pose: None, hierarchy_order: 0, sync_generation: 0, diagnostic: None, session: None }
    }

    fn schedule(config: &ParticleSystem3D, fixed_dt: f64) -> Result<EmissionSchedule, ParticleDiagnostic3D> {
        config.validate().map_err(ParticleDiagnostic3D::InvalidParameters)?;
        Ok(EmissionSchedule::new(config.duration, &config.bursts, config.rate_per_second, fixed_dt))
    }

    fn sync(&mut self, input: EmitterInput3D<'_>, fixed_dt: f64, sync_generation: u64) {
        let was_eligible = self.pose.is_some();
        let config_changed = &self.config != input.config;
        self.sync_generation = sync_generation;
        self.hierarchy_order = input.hierarchy_order;
        if config_changed {
            self.config.clone_from(input.config);
            self.schedule = Self::schedule(input.config, fixed_dt);
        }
        let active = input.hierarchy_active && input.config.enabled && self.schedule.is_ok();
        self.pose = active.then(|| Pose::new(input.world_transform, input.config.direction)).flatten();
        if self.pose.is_none() {
            self.session = None;
            self.diagnostic = active.then_some(ParticleDiagnostic3D::InvalidTransform);
        } else if config_changed || !was_eligible {
            let start = self.session.is_some() || self.config.play_on_awake;
            self.session = start.then(Session::default);
            self.diagnostic = None;
        }
    }

    fn advance(&mut self, dt: f32) -> usize {
        let Some(session) = &mut self.session else { return 0 };
        self.diagnostic = None;
        session.fixed_step += 1;
        session.particles.retain_mut(|particle| {
            particle.age_ticks += 1;
            if particle.age_ticks >= particle.life_ticks {
                session.stats.expired += 1;
                return false;
            }
            particle.center += particle.velocity * dt;
            if particle.center.is_finite() { return true; }
            session.stats.invalid += 1;
            self.diagnostic = Some(ParticleDiagnostic3D::NonFiniteState);
            false
        });
        session.stats.alive = session.particles.len();
        session.stats.alive
    }

    fn emit(&mut self, fixed_dt: f64, available: usize) -> usize {
        let (Some(session), Some(pose), Ok(schedule)) = (&mut self.session, self.pose, &self.schedule) else { return 0 };
        let requested = schedule.requests(session.fixed_step, &mut session.phase, self.config.looping);
        let room = (self.config.max_particles as usize - session.stats.alive).min(available);
        let accepted = requested.min(room as u64);
        let first_ordinal = session.stats.requested;
        session.stats.requested += requested;
        session.stats.spawned += accepted;
        session.stats.dropped_capacity += requested - accepted;
        session.stats.alive += accepted as usize;
        let config = &self.config;
        session.particles.reserve(accepted as usize);
        for ordinal in first_ordinal..first_ordinal + accepted {
            let speed = sample_range(config.start_speed, config.seed, ordinal, 3) as f32;
            let lifetime = sample_range(config.lifetime, config.seed, ordinal, 4);
            let start_size = sample_range(config.start_size, config.seed, ordinal, 5) as f32;
            session.particles.push(Particle {
                ordinal,
                center: pose.center,
                velocity: pose.direction * speed,
                age_ticks: 0,
                life_ticks: quantize_ticks(lifetime, fixed_dt).max(1),
                start_size,
            });
        }
        accepted as usize
    }

    fn snapshot(&self, key: u64) -> EmitterSnapshot3D<'_> {
        EmitterSnapshot3D {
            key,
            hierarchy_order: self.hierarchy_order,
            config: &self.config,
            fixed_step: self.session.as_ref().map_or(0, |session| session.fixed_step),
            actual_seed: self.session.as_ref().map(|_| self.config.seed),
            stats: self.session.as_ref().map_or(ParticleStats3D::default(), |session| session.stats),
            diagnostic: self.schedule.as_ref().err().or(self.diagnostic.as_ref()),
            particles: self.session.as_ref().map_or(&[], |session| session.particles.as_slice()),
        }
    }
}

#[cfg(test)]
mod tests;
