//! Frozen particle layout for the MSCENE72 writer with Prewarm.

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
            prewarm: old.prewarm,
            limit_velocity: Default::default(),
        }
    }
}

#[cfg(test)]
impl From<SerializedParticleSystem2D> for ParticleV72 {
    fn from(current: SerializedParticleSystem2D) -> Self {
        Self {
            enabled: current.enabled,
            play_on_awake: current.play_on_awake,
            duration: current.duration,
            looping: current.looping,
            prewarm: current.prewarm,
            rate_per_second: current.rate_per_second,
            bursts: current.bursts,
            max_particles: current.max_particles,
            ring_buffer: current.ring_buffer,
            shape: current.shape,
            direction_degrees: current.direction_degrees,
            start_speed: current.start_speed,
            lifetime: current.lifetime,
            acceleration: current.acceleration,
            start_size: current.start_size,
            size_curve: current.size_curve,
            start_color: current.start_color,
            color_gradient: current.color_gradient,
            seed: current.seed,
            simulation_space: current.simulation_space,
            sprite_guid: current.sprite_guid,
            sprite_path: current.sprite_path,
            sprite_slice_id: current.sprite_slice_id,
            sorting_layer: current.sorting_layer,
            order_in_layer: current.order_in_layer,
            sort_mode: current.sort_mode,
            blend_mode: current.blend_mode,
            light_mode: current.light_mode,
            flipbook: current.flipbook,
            collision: current.collision,
            trigger_only: current.trigger_only,
            sub_emitters: current.sub_emitters,
            noise: current.noise,
        }
    }
}
