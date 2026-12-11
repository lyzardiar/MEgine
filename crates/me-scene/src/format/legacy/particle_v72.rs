//! Frozen particle layouts from the MSCENE72 writer and the trail and velocity limit branches.

use me_base::AssetGuid;
use me_vfx::{ParticleBlendMode, ParticleBurst, ParticleCollision2D, ParticleColorKey, ParticleFlipbook2D, ParticleLightMode2D, ParticleNoise2D, ParticleRingBuffer2D, ParticleSeed, ParticleShape, ParticleSimulationSpace, ParticleSizeKey, ParticleSortMode, ParticleSubEmitters2D, SerializedParticleSystem2D};
use rkyv::{Archive, Deserialize};

macro_rules! particle_layout {
    (@fields $name:ident [$($extra:ident: $extra_ty:ty),*] [$($field:ident: $ty:ty),+ $(,)?]) => {
        #[derive(Archive, Deserialize)]
        #[cfg_attr(test, derive(rkyv::Serialize))]
        pub(in crate::format) struct $name {
            $($field: $ty,)+
            $($extra: $extra_ty,)*
        }

        impl From<$name> for SerializedParticleSystem2D {
            fn from(old: $name) -> Self {
                Self {
                    $($field: old.$field,)+
                    $($extra: old.$extra,)*
                    ..Self::default()
                }
            }
        }

        #[cfg(test)]
        impl From<SerializedParticleSystem2D> for $name {
            fn from(particle: SerializedParticleSystem2D) -> Self {
                Self {
                    $($field: particle.$field,)+
                    $($extra: particle.$extra,)*
                }
            }
        }
    };
    ($name:ident $(, $extra:ident: $extra_ty:ty)*) => {
        particle_layout!(@fields $name [$($extra: $extra_ty),*] [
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
        ]);
    };
}

particle_layout!(ParticleV72);
particle_layout!(TrailParticle, trails: Option<me_vfx::ParticleTrails2D>);
particle_layout!(LimitParticle, limit_velocity: me_vfx::ParticleLimitVelocity2D);
particle_layout!(TrailLimitParticle, limit_velocity: me_vfx::ParticleLimitVelocity2D, trails: Option<me_vfx::ParticleTrails2D>);
