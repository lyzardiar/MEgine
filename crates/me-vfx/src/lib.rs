//! Author data shared by the 2D particle systems.

pub mod config;
mod sampling;
mod simulation;
mod runtime;

pub use simulation::*;
pub use runtime::{ParticlePlugin2D, ParticleRuntime2D, initialize_particle_simulation_2d, particle_fixed_update_2d, reset_particle_simulation_2d};

pub use config::{
    ParticleBlendMode, ParticleBurst, ParticleColorKey, ParticleLightMode2D, ParticleSeed, ParticleShape,
    ParticleSimulationSpace, ParticleSizeKey, ParticleSortMode, ParticleSystem2D,
    ParticleValidationError, ParticleValidationReason, SerializedParticleSystem2D,
    sample_color_gradient, sample_size_curve,
};
