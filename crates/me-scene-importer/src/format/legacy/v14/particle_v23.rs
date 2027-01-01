//! Frozen flipbook particle layouts before and after MSCENE31 added collision settings.

use super::*;
use me_vfx::{FlipbookStartPhase2D, FlipbookWrap2D, ParticleFlipbook2D, ParticleFlipbookFrame2D, ParticleFlipbookMode2D};

#[derive(Archive, Deserialize, Serialize)]
enum ParticleLightModeV23 {
    Unlit,
    Lit,
}

#[derive(Archive, Deserialize, Serialize)]
struct FlipbookFrameV23 {
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
}

#[derive(Archive, Deserialize, Serialize)]
enum FlipbookModeV23 { OverLifetime { cycles: u32 }, FixedFps { fps: f32 }, Static }

#[derive(Archive, Deserialize, Serialize)]
enum StartPhaseV23 { FixedFrame(u32), RandomFrame }

#[derive(Archive, Deserialize, Serialize)]
enum FlipbookWrapV23 { Loop, Clamp }

#[derive(Archive, Deserialize, Serialize)]
struct FlipbookV23 {
    enabled: bool,
    frames: Vec<FlipbookFrameV23>,
    mode: FlipbookModeV23,
    start_phase: StartPhaseV23,
    wrap: FlipbookWrapV23,
}

impl From<FlipbookV23> for ParticleFlipbook2D {
    fn from(old: FlipbookV23) -> Self {
        Self {
            enabled: old.enabled,
            frames: old.frames.into_iter().map(|frame| ParticleFlipbookFrame2D {
                sprite_guid: frame.sprite_guid, sprite_path: frame.sprite_path, sprite_slice_id: frame.sprite_slice_id,
            }).collect(),
            mode: match old.mode {
                FlipbookModeV23::OverLifetime { cycles } => ParticleFlipbookMode2D::OverLifetime { cycles },
                FlipbookModeV23::FixedFps { fps } => ParticleFlipbookMode2D::FixedFps { fps },
                FlipbookModeV23::Static => ParticleFlipbookMode2D::Static,
            },
            start_phase: match old.start_phase {
                StartPhaseV23::FixedFrame(frame) => FlipbookStartPhase2D::FixedFrame(frame),
                StartPhaseV23::RandomFrame => FlipbookStartPhase2D::RandomFrame,
            },
            wrap: match old.wrap {
                FlipbookWrapV23::Loop => FlipbookWrap2D::Loop,
                FlipbookWrapV23::Clamp => FlipbookWrap2D::Clamp,
            },
        }
    }
}

#[derive(Archive, Deserialize, Serialize)]
pub(in crate::format::legacy) struct ParticleV23<C = ()> {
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
    light_mode: ParticleLightModeV23,
    flipbook: FlipbookV23,
    // The collision branch appended this field in MSCENE31. Unit adds no archived bytes.
    collision: C,
}

impl From<ParticleV23> for ParticleSystem2D {
    fn from(old: ParticleV23) -> Self { old.into_system(|()| Default::default()) }
}

#[derive(Archive, Deserialize, Serialize)]
pub(in crate::format::legacy) struct ParticleCollisionV31 {
    enabled: bool,
    collides_with: u32,
    radius_scale: f32,
    restitution: f32,
    dampen: f32,
    lifetime_loss: f32,
    max_bounces_per_step: u8,
    max_queries_per_step: u32,
}

impl From<ParticleV23<ParticleCollisionV31>> for ParticleSystem2D {
    fn from(old: ParticleV23<ParticleCollisionV31>) -> Self {
        old.into_system(|collision| me_vfx::ParticleCollision2D { enabled: collision.enabled, collides_with: collision.collides_with,
            radius_scale: collision.radius_scale, restitution: collision.restitution, dampen: collision.dampen, lifetime_loss: collision.lifetime_loss,
            max_bounces_per_step: collision.max_bounces_per_step, max_queries_per_step: collision.max_queries_per_step })
    }
}

impl<C> ParticleV23<C> {
    fn into_system(self, collision: impl FnOnce(C) -> me_vfx::ParticleCollision2D) -> ParticleSystem2D {
        let old = self;
        let shape = match old.shape {
            ParticleShapeV14::Point => ParticleShape::Point,
            ParticleShapeV14::Box { half_extents } => ParticleShape::Box { half_extents },
            ParticleShapeV14::Disk { inner_radius, radius } => ParticleShape::Disk { inner_radius, radius },
        };
        let seed = match old.seed {
            ParticleSeedV14::Fixed(seed) => ParticleSeed::Fixed(seed),
            ParticleSeedV14::RandomOnPlay => ParticleSeed::RandomOnPlay,
        };
        let simulation_space = match old.simulation_space {
            ParticleSimulationSpaceV14::Local => ParticleSimulationSpace::Local,
            ParticleSimulationSpaceV14::World => ParticleSimulationSpace::World,
        };
        let sort_mode = match old.sort_mode {
            ParticleSortModeV14::OldestFirst => ParticleSortMode::OldestFirst,
            ParticleSortModeV14::YoungestFirst => ParticleSortMode::YoungestFirst,
        };
        let blend_mode = match old.blend_mode {
            ParticleBlendModeV14::Alpha => ParticleBlendMode::Alpha,
            ParticleBlendModeV14::Additive => ParticleBlendMode::Additive,
        };
        ParticleSystem2D {
            enabled: old.enabled, play_on_awake: old.play_on_awake, duration: old.duration, looping: old.looping, rate_per_second: old.rate_per_second,
            bursts: old.bursts.into_iter().map(|burst| ParticleBurst { time_seconds: burst.time_seconds, count: burst.count }).collect(),
            max_particles: old.max_particles, shape, direction_degrees: old.direction_degrees, start_speed: old.start_speed,
            lifetime: old.lifetime, acceleration: old.acceleration, start_size: old.start_size,
            size_curve: old.size_curve.into_iter().map(|key| ParticleSizeKey { t: key.t, value: key.value }).collect(),
            start_color: old.start_color, color_gradient: old.color_gradient.into_iter().map(|key| ParticleColorKey { t: key.t, value: key.value }).collect(),
            seed, simulation_space, sprite_guid: old.sprite_guid, sprite_path: old.sprite_path, sprite_slice_id: old.sprite_slice_id,
            sorting_layer: old.sorting_layer, order_in_layer: old.order_in_layer, sort_mode, blend_mode, light_mode: match old.light_mode {
                ParticleLightModeV23::Unlit => ParticleLightMode2D::Unlit,
                ParticleLightModeV23::Lit => ParticleLightMode2D::Lit,
            },
            flipbook: old.flipbook.into(), collision: collision(old.collision),
            prewarm: false, trigger_only: false, sub_emitters: Default::default(), noise: Default::default(), ring_buffer: Default::default(),
            trails: None, limit_velocity: Default::default(),
            simulation_backend: Default::default(),
        }
    }
}
