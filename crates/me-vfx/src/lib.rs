//! Author data shared by the 2D particle systems.

pub mod collision;
pub mod config;

pub use collision::{DEFAULT_MAX_COLLISION_QUERIES_PER_STEP_2D, NoopParticleCollisionQuery2D, ParticleCollision2D, ParticleCollisionHit2D, ParticleCollisionQuery2D, ParticleCollisionStats2D, ParticleCollisionTrace2D, ParticleCollisionTraceKind2D, ParticleMotionSample2D};
pub mod flipbook;
mod sampling;
mod noise;
mod simulation;
mod runtime;
mod sub_emitters;

pub use simulation::*;
pub use noise::ParticleNoise2D;
pub use sub_emitters::*;
pub use runtime::{ParticlePlugin2D, ParticleRuntime2D, initialize_particle_simulation_2d, particle_fixed_update_2d, reset_particle_simulation_2d};

pub use config::{
    ParticleBlendMode, ParticleBurst, ParticleColorKey, ParticleLightMode2D, ParticleSeed, ParticleShape,
    ParticleSimulationSpace, ParticleSizeKey, ParticleSortMode, ParticleSystem2D,
    ParticleValidationError, ParticleValidationReason, SerializedParticleSystem2D,
    sample_color_gradient, sample_size_curve,
};
pub use flipbook::{
    FLIPBOOK_FPS_EPSILON, FlipbookStartPhase2D, FlipbookWrap2D, MAX_PARTICLE_FLIPBOOK_CYCLES,
    MAX_PARTICLE_FLIPBOOK_FPS, MAX_PARTICLE_FLIPBOOK_FRAMES, ParticleFlipbook2D, ParticleFlipbookFrame2D,
    ParticleFlipbookMode2D, eval_flipbook_raw_step,
};
