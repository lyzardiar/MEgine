//! Author data shared by the 2D particle systems.

pub mod config;

pub use config::{
    ParticleBlendMode, ParticleBurst, ParticleColorKey, ParticleSeed, ParticleShape,
    ParticleSimulationSpace, ParticleSizeKey, ParticleSortMode, ParticleSystem2D,
    ParticleValidationError, ParticleValidationReason, SerializedParticleSystem2D,
    sample_color_gradient, sample_size_curve,
};
