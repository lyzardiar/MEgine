//! Particle author data and CPU simulations.

pub mod collision;
pub mod config;

pub use collision::{DEFAULT_MAX_COLLISION_QUERIES_PER_STEP_2D, NoopParticleCollisionQuery2D, ParticleCollision2D, ParticleCollisionHit2D, ParticleCollisionQuery2D, ParticleCollisionStats2D, ParticleCollisionTrace2D, ParticleCollisionTraceKind2D, ParticleMotionSample2D};
pub mod flipbook;
mod sampling;
mod emission;
mod fixed_step;
mod limit_velocity;
mod noise;
mod simulation;
mod runtime;
mod script_emit;
mod sub_emitters;
mod config_3d;
mod advanced_3d;
mod backend_3d;
mod simulation_3d;
mod runtime_3d;

pub use simulation::*;
pub use script_emit::{MAX_PARTICLE_SCRIPT_EMIT_REQUESTS_2D, ParticleBirthSource2D, ParticleScriptEmitResult2D, ParticleScriptEmitTarget2D, ParticleStepBirth2D, ParticleStepEmitter2D, begin_particle_script_emit_session_2d, check_particle_script_emit_2d, commit_particle_script_emit_2d, invalidate_particle_script_emit_target_2d};
pub use limit_velocity::ParticleLimitVelocity2D;
pub use noise::ParticleNoise2D;
pub use sub_emitters::*;
pub use runtime::{ParticlePause2D, ParticlePlugin2D, ParticleRuntime2D, ParticleState2D, get_particle_state_2d, initialize_particle_simulation_2d, particle_fixed_update_2d, reset_particle_simulation_2d};
pub use script_emit::detach_particle_runtime_target_2d;
pub use config_3d::{ParticleShape3D, ParticleSystem3D};
pub use backend_3d::{ParticleActiveBackend3D, ParticleBackendDecision3D, ParticleGpuEmitterSnapshot3D, ParticleGpuJournal3D, ParticleGpuStepRecord3D, ParticleSimulationBackend3D, select_backend_3d, unsupported_gpu_module_reason_3d};
pub use advanced_3d::{ParticleCollision3D, ParticleCollisionQuery3D, ParticleContact3D, ParticleEmissionMesh3D, ParticleModules3D, ParticleRenderMesh3D, SerializedParticleModules3D};
pub use simulation_3d::{EmitterInput3D, EmitterSnapshot3D, InvalidParticleFixedStep3D, ParticleDiagnostic3D, ParticleSimulation3D, ParticleSnapshot3D, ParticleStats3D, MAX_PARTICLES_PER_SESSION_3D, MAX_PARTICLES_PER_PREVIEW_3D};
pub use runtime_3d::{ParticlePlayback3D, ParticlePlaybackResult3D, ParticleRuntime3D, begin_particle_playback_3d, check_particle_playback_3d, initialize_particle_simulation_3d, particle_fixed_update_3d, queue_particle_playback_3d, reset_particle_simulation_3d};
pub use runtime::sync_particle_simulation_2d;
pub use runtime_3d::sync_particle_simulation_3d;

pub use config::{
    ParticleBlendMode, ParticleBurst, ParticleColorKey, ParticleLightMode2D, ParticleRingBuffer2D, ParticleSeed, ParticleShape,
    ParticleSimulationBackend2D, ParticleSimulationSpace, ParticleSizeKey, ParticleSortMode, ParticleSystem2D, ParticleTrails2D,
    ParticleValidationError, ParticleValidationReason, SerializedParticleSystem2D,
    sample_color_gradient, sample_size_curve,
};
pub use flipbook::{
    FLIPBOOK_FPS_EPSILON, FlipbookStartPhase2D, FlipbookWrap2D, MAX_PARTICLE_FLIPBOOK_CYCLES,
    MAX_PARTICLE_FLIPBOOK_FPS, MAX_PARTICLE_FLIPBOOK_FRAMES, ParticleFlipbook2D, ParticleFlipbookFrame2D,
    ParticleFlipbookMode2D, eval_flipbook_raw_step,
};

#[cfg(test)]
mod m4_tests;
