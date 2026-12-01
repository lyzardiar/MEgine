//! Frozen MSCENE23 Particle2D fields, including authored flipbook frames.

use super::*;
use me_vfx::{FlipbookStartPhase2D, FlipbookWrap2D, ParticleFlipbook2D, ParticleFlipbookFrame2D, ParticleFlipbookMode2D};

#[derive(Archive, Deserialize)]
struct FrameV23 {
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
}

#[derive(Archive, Deserialize)]
enum ModeV23 { OverLifetime { cycles: u32 }, FixedFps { fps: f32 }, Static }

#[derive(Archive, Deserialize)]
enum PhaseV23 { FixedFrame(u32), RandomFrame }

#[derive(Archive, Deserialize)]
enum WrapV23 { Loop, Clamp }

#[derive(Archive, Deserialize)]
struct FlipbookV23 {
    enabled: bool,
    frames: Vec<FrameV23>,
    mode: ModeV23,
    start_phase: PhaseV23,
    wrap: WrapV23,
}

impl From<FlipbookV23> for ParticleFlipbook2D {
    fn from(old: FlipbookV23) -> Self {
        let mode = match old.mode {
            ModeV23::OverLifetime { cycles } => ParticleFlipbookMode2D::OverLifetime { cycles },
            ModeV23::FixedFps { fps } => ParticleFlipbookMode2D::FixedFps { fps },
            ModeV23::Static => ParticleFlipbookMode2D::Static,
        };
        let start_phase = match old.start_phase {
            PhaseV23::FixedFrame(index) => FlipbookStartPhase2D::FixedFrame(index),
            PhaseV23::RandomFrame => FlipbookStartPhase2D::RandomFrame,
        };
        let wrap = match old.wrap { WrapV23::Loop => FlipbookWrap2D::Loop, WrapV23::Clamp => FlipbookWrap2D::Clamp };
        let frames = old.frames.into_iter().map(|frame| ParticleFlipbookFrame2D {
            sprite_guid: frame.sprite_guid, sprite_path: frame.sprite_path, sprite_slice_id: frame.sprite_slice_id,
        }).collect();
        Self { enabled: old.enabled, frames, mode, start_phase, wrap }
    }
}

#[derive(Archive, Deserialize)]
pub(in crate::format::legacy) struct ParticleV23 {
    enabled: bool,
    play_on_awake: bool,
    duration: f64,
    looping: bool,
    rate_per_second: f64,
    bursts: Vec<ParticleBurstV14>,
    max_particles: u32,
    shape: ParticleShapeV14,
    direction_degrees: [f32; 2],
    start_speed: [f32; 2],
    lifetime: [f64; 2],
    acceleration: [f32; 2],
    start_size: [f32; 2],
    size_curve: Vec<ParticleSizeKeyV14>,
    start_color: [f32; 4],
    color_gradient: Vec<ParticleColorKeyV14>,
    seed: ParticleSeedV14,
    simulation_space: ParticleSimulationSpaceV14,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    sorting_layer: String,
    order_in_layer: i32,
    sort_mode: ParticleSortModeV14,
    blend_mode: ParticleBlendModeV14,
    light_mode: ParticleLightModeV17,
    flipbook: FlipbookV23,
}

impl From<ParticleV23> for ParticleSystem2D {
    fn from(old: ParticleV23) -> Self {
        let base = ParticleV17 {
            enabled: old.enabled, play_on_awake: old.play_on_awake, duration: old.duration, looping: old.looping, rate_per_second: old.rate_per_second,
            bursts: old.bursts, max_particles: old.max_particles, shape: old.shape, direction_degrees: old.direction_degrees, start_speed: old.start_speed,
            lifetime: old.lifetime, acceleration: old.acceleration, start_size: old.start_size, size_curve: old.size_curve,
            start_color: old.start_color, color_gradient: old.color_gradient, seed: old.seed, simulation_space: old.simulation_space,
            sprite_guid: old.sprite_guid, sprite_path: old.sprite_path, sprite_slice_id: old.sprite_slice_id,
            sorting_layer: old.sorting_layer, order_in_layer: old.order_in_layer, sort_mode: old.sort_mode, blend_mode: old.blend_mode,
            light_mode: old.light_mode,
        };
        Self { flipbook: old.flipbook.into(), ..base.into() }
    }
}
