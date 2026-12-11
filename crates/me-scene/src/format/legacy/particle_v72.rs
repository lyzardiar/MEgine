//! Frozen ParticleSystem2D layout from the MSCENE72 writer.

use me_base::AssetGuid;
use me_vfx::{ParticleBlendMode, ParticleBurst, ParticleCollision2D, ParticleColorKey, ParticleFlipbook2D, ParticleLightMode2D, ParticleNoise2D, ParticleRingBuffer2D, ParticleSeed, ParticleShape, ParticleSimulationSpace, ParticleSizeKey, ParticleSortMode, ParticleSubEmitters2D, SerializedParticleSystem2D};
use rkyv::{Archive, Deserialize};

#[derive(Archive, Deserialize)]
#[cfg_attr(test, derive(rkyv::Serialize))]
pub(in crate::format) struct ParticleV72 {
    enabled: bool,
    play_on_awake: bool,
    duration: f64,
    looping: bool,
    prewarm: bool,
    rate_per_second: f64,
    bursts: Vec<ParticleBurst>,
    max_particles: u32,
    ring_buffer: ParticleRingBuffer2D,
    shape: ParticleShape,
    direction_degrees: [f32; 2],
    start_speed: [f32; 2],
    lifetime: [f64; 2],
    acceleration: [f32; 2],
    start_size: [f32; 2],
    size_curve: Vec<ParticleSizeKey>,
    start_color: [f32; 4],
    color_gradient: Vec<ParticleColorKey>,
    seed: ParticleSeed,
    simulation_space: ParticleSimulationSpace,
    sprite_guid: Option<AssetGuid>,
    sprite_path: String,
    sprite_slice_id: u32,
    sorting_layer: String,
    order_in_layer: i32,
    sort_mode: ParticleSortMode,
    blend_mode: ParticleBlendMode,
    light_mode: ParticleLightMode2D,
    flipbook: ParticleFlipbook2D,
    collision: ParticleCollision2D,
    trigger_only: bool,
    sub_emitters: ParticleSubEmitters2D,
    noise: ParticleNoise2D,
}

impl From<ParticleV72> for SerializedParticleSystem2D {
    fn from(old: ParticleV72) -> Self {
        Self {
            enabled: old.enabled,
            play_on_awake: old.play_on_awake,
            duration: old.duration,
            looping: old.looping,
            prewarm: old.prewarm,
            rate_per_second: old.rate_per_second,
            bursts: old.bursts,
            max_particles: old.max_particles,
            ring_buffer: old.ring_buffer,
            shape: old.shape,
            direction_degrees: old.direction_degrees,
            start_speed: old.start_speed,
            lifetime: old.lifetime,
            acceleration: old.acceleration,
            start_size: old.start_size,
            size_curve: old.size_curve,
            start_color: old.start_color,
            color_gradient: old.color_gradient,
            seed: old.seed,
            simulation_space: old.simulation_space,
            sprite_guid: old.sprite_guid,
            sprite_path: old.sprite_path,
            sprite_slice_id: old.sprite_slice_id,
            sorting_layer: old.sorting_layer,
            order_in_layer: old.order_in_layer,
            sort_mode: old.sort_mode,
            blend_mode: old.blend_mode,
            light_mode: old.light_mode,
            flipbook: old.flipbook,
            collision: old.collision,
            trigger_only: old.trigger_only,
            sub_emitters: old.sub_emitters,
            noise: old.noise,
            trails: None,
        }
    }
}
