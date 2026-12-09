use super::{Particle, ParticleSystem2D, Plane2D};

/// Each list in the opt-in per-emitter probe keeps at most this many records per step.
pub const MAX_PARTICLE_RING_BUFFER_TRACE_RECORDS_2D: usize = 16_384;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleBirthKind2D { Burst, Rate, Explicit, SubEmitter }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleRingBufferBirth2D {
    pub ordinal: u64,
    pub kind: ParticleBirthKind2D,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticleRingBufferSample2D {
    pub ordinal: u64,
    pub age: u64,
    pub life: u64,
    pub frozen: bool,
    /// Whether ordinary extraction produces a quad, before viewport culling.
    pub visible: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParticleRingBufferStep2D {
    pub frame: u64,
    pub seed: u32,
    pub births: Vec<ParticleRingBufferBirth2D>,
    pub replacements: Vec<(u64, u64)>,
    pub evictions: Vec<u64>,
    pub particles: Vec<ParticleRingBufferSample2D>,
    pub truncated: bool,
}

impl ParticleRingBufferStep2D {
    pub(super) fn begin_step(&mut self) {
        self.births.clear();
        self.replacements.clear();
        self.evictions.clear();
        self.particles.clear();
        self.truncated = false;
    }

    pub(super) fn birth(&mut self, ordinal: u64, kind: ParticleBirthKind2D, replaced: Option<u64>) {
        self.truncated |= !push(&mut self.births, ParticleRingBufferBirth2D { ordinal, kind });
        if let Some(old) = replaced { self.truncated |= !push(&mut self.replacements, (old, ordinal)); }
    }

    pub(super) fn evict(&mut self, ordinal: u64) { self.truncated |= !push(&mut self.evictions, ordinal); }

    pub(super) fn can_skip_replacements(&self) -> bool {
        self.replacements.len() == MAX_PARTICLE_RING_BUFFER_TRACE_RECORDS_2D
    }

    pub(super) fn sample<'a>(&mut self, particles: impl IntoIterator<Item = &'a Particle>, config: &ParticleSystem2D, plane: Plane2D, dt: f64) {
        self.particles.clear();
        for particle in particles {
            self.truncated |= !push(&mut self.particles, ParticleRingBufferSample2D {
                ordinal: particle.ordinal, age: particle.age, life: particle.life, frozen: particle.age == particle.life,
                visible: particle.quad(config, plane, dt).is_some(),
            });
        }
    }
}

fn push<T>(records: &mut Vec<T>, value: T) -> bool {
    if records.len() == MAX_PARTICLE_RING_BUFFER_TRACE_RECORDS_2D { return false; }
    records.push(value);
    true
}
