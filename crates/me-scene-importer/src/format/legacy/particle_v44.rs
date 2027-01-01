//! Frozen MSCENE34–44 particle layout before noise was added.

use me_base::AssetGuid;
use me_vfx::{ParticleBlendMode, ParticleBurst, ParticleCollision2D, ParticleColorKey, ParticleFlipbook2D, ParticleLightMode2D, ParticleSeed, ParticleShape, ParticleSimulationSpace, ParticleSizeKey, ParticleSortMode, ParticleSubEmitters2D, SerializedParticleSystem2D};
use rkyv::{Archive, Deserialize, Serialize};

#[derive(Archive, Deserialize, Serialize)]
#[cfg_attr(test, derive(Clone, serde::Deserialize), serde(default))]
pub(super) struct ParticleV44 {
    pub(super) enabled: bool,
    pub(super) play_on_awake: bool,
    pub(super) duration: f64,
    pub(super) looping: bool,
    pub(super) rate_per_second: f64,
    pub(super) bursts: Vec<ParticleBurst>,
    pub(super) max_particles: u32,
    pub(super) shape: ParticleShape,
    pub(super) direction_degrees: [f32; 2],
    pub(super) start_speed: [f32; 2],
    pub(super) lifetime: [f64; 2],
    pub(super) acceleration: [f32; 2],
    pub(super) start_size: [f32; 2],
    pub(super) size_curve: Vec<ParticleSizeKey>,
    pub(super) start_color: [f32; 4],
    pub(super) color_gradient: Vec<ParticleColorKey>,
    pub(super) seed: ParticleSeed,
    pub(super) simulation_space: ParticleSimulationSpace,
    pub(super) sprite_guid: Option<AssetGuid>,
    pub(super) sprite_path: String,
    pub(super) sprite_slice_id: u32,
    pub(super) sorting_layer: String,
    pub(super) order_in_layer: i32,
    pub(super) sort_mode: ParticleSortMode,
    pub(super) blend_mode: ParticleBlendMode,
    pub(super) light_mode: ParticleLightMode2D,
    pub(super) flipbook: ParticleFlipbook2D,
    pub(super) collision: ParticleCollision2D,
    pub(super) trigger_only: bool,
    pub(super) sub_emitters: ParticleSubEmitters2D,
}

impl From<ParticleV44> for SerializedParticleSystem2D {
    fn from(old: ParticleV44) -> Self {
        Self {
            enabled: old.enabled,
            play_on_awake: old.play_on_awake,
            duration: old.duration,
            looping: old.looping,
            rate_per_second: old.rate_per_second,
            bursts: old.bursts,
            max_particles: old.max_particles,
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
            noise: Default::default(), ring_buffer: Default::default(), prewarm: false,
            trails: None, limit_velocity: Default::default(),
            simulation_backend: Default::default(),
        }
    }
}

#[cfg(test)]
impl Default for ParticleV44 {
    fn default() -> Self {
        let old = SerializedParticleSystem2D::default();
        Self {
            enabled: old.enabled,
            play_on_awake: old.play_on_awake,
            duration: old.duration,
            looping: old.looping,
            rate_per_second: old.rate_per_second,
            bursts: old.bursts,
            max_particles: old.max_particles,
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
        }
    }
}
