use bevy_ecs::prelude::Component;
use me_base::AssetGuid;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

use crate::backend_3d::ParticleSimulationBackend3D;
use crate::config::{check_curve, check_elements, check_number, check_range, check_sprite_path, invalid};
use crate::{ParticleBlendMode, ParticleBurst, ParticleColorKey, ParticleSimulationSpace, ParticleSizeKey, ParticleValidationError, ParticleValidationReason};

/// Birth volume in emitter-local units, centered on its origin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ParticleShape3D {
    #[default]
    Point,
    Sphere { radius: f32 },
    Box { half_extents: [f32; 3] },
}

/// Persistent author data shared by the game and independent scene preview.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleSystem3D {
    pub enabled: bool,
    pub play_on_awake: bool,
    pub looping: bool,
    pub duration: f64,
    pub seed: u32,
    pub rate_per_second: f64,
    pub bursts: Vec<ParticleBurst>,
    pub shape: ParticleShape3D,
    pub simulation_space: ParticleSimulationSpace,
    /// Local axis of the emission cone.
    pub direction: [f32; 3],
    /// Half angle in degrees. 0 follows the axis, 180 covers the entire sphere.
    pub spread_degrees: f32,
    pub start_speed: [f32; 2],
    /// Constant acceleration measured in simulation units per second squared.
    pub gravity: [f32; 3],
    pub lifetime: [f64; 2],
    pub start_size: [f32; 2],
    pub color_gradient: Vec<ParticleColorKey>,
    pub size_curve: Vec<ParticleSizeKey>,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
    pub blend_mode: ParticleBlendMode,
    pub max_particles: u32,
    #[serde(default)]
    #[rkyv(with = rkyv::with::Skip)]
    pub simulation_backend: ParticleSimulationBackend3D,
}

impl Default for ParticleSystem3D {
    fn default() -> Self {
        Self {
            enabled: true,
            play_on_awake: true,
            looping: true,
            duration: 1.0,
            seed: 1,
            rate_per_second: 10.0,
            bursts: Vec::new(),
            shape: ParticleShape3D::Point,
            simulation_space: ParticleSimulationSpace::World,
            direction: [0.0, 1.0, 0.0],
            spread_degrees: 0.0,
            start_speed: [1.0; 2],
            gravity: [0.0; 3],
            lifetime: [1.0; 2],
            start_size: [0.25; 2],
            color_gradient: [0.0, 1.0].map(|t| ParticleColorKey { t, value: [1.0; 4] }).to_vec(),
            size_curve: [0.0, 1.0].map(|t| ParticleSizeKey { t, value: 1.0 }).to_vec(),
            sprite_guid: None,
            sprite_path: String::new(),
            sprite_slice_id: 0,
            blend_mode: ParticleBlendMode::Alpha,
            max_particles: 256,
            simulation_backend: ParticleSimulationBackend3D::Auto,
        }
    }
}

impl ParticleSystem3D {
    pub fn validate(&self) -> Result<(), ParticleValidationError> {
        use ParticleValidationReason::OutOfRange;

        check_number(self.duration, &(0.0001..=300.0), "[0.0001, 300]", "duration")?;
        check_number(self.rate_per_second, &(0.0..=65536.0), "[0, 65536]", "rate_per_second")?;
        if self.bursts.len() > 32 { return Err(invalid("bursts", OutOfRange("0 to 32 rows"))); }
        for (row, burst) in self.bursts.iter().enumerate() {
            check_number(burst.time_seconds, &(0.0..self.duration), "[0, duration)", format_args!("bursts[{row}].time_seconds"))?;
            check_number(burst.count, &(1.0..=65536.0), "[1, 65536]", format_args!("bursts[{row}].count"))?;
        }
        match self.shape {
            ParticleShape3D::Point => {}
            ParticleShape3D::Sphere { radius } => check_number(radius, &(0.0..=1024.0), "[0, 1024]", "shape.radius")?,
            ParticleShape3D::Box { half_extents } => check_elements(half_extents, &(0.0..=1024.0), "[0, 1024]", "shape.half_extents")?,
        }
        check_elements(self.direction, &(..), "finite", "direction")?;
        if self.direction == [0.0; 3] { return Err(invalid("direction", OutOfRange("the set of nonzero vectors"))); }
        check_number(self.spread_degrees, &(0.0..=180.0), "[0, 180]", "spread_degrees")?;
        check_range(self.start_speed, &(0.0..=1024.0), "[0, 1024]", "start_speed")?;
        check_elements(self.gravity, &(-1000.0..=1000.0), "[-1000, 1000]", "gravity")?;
        check_range(self.lifetime, &(0.0001..=300.0), "[0.0001, 300]", "lifetime")?;
        check_range(self.start_size, &(0.0..=16.0), "[0, 16]", "start_size")?;
        check_lifetime_curve("color_gradient", &self.color_gradient, |key| key.t, |row, key| {
            check_elements(key.value, &(0.0..=1.0), "[0, 1]", format_args!("color_gradient[{row}].value"))
        })?;
        check_lifetime_curve("size_curve", &self.size_curve, |key| key.t, |row, key| {
            check_number(key.value, &(0.0..=4.0), "[0, 4]", format_args!("size_curve[{row}].value"))
        })?;
        check_sprite_path(&self.sprite_path, "sprite_path")?;
        check_number(self.max_particles, &(1.0..=4096.0), "[1, 4096]", "max_particles")
    }
}

fn check_lifetime_curve<K>(field: &str, keys: &[K], time: impl Fn(&K) -> f32, check_value: impl Fn(usize, &K) -> Result<(), ParticleValidationError>) -> Result<(), ParticleValidationError> {
    use ParticleValidationReason::OutOfRange;

    if !(2..=16).contains(&keys.len()) { return Err(invalid(field, OutOfRange("2 to 16 keys"))); }
    check_curve(field, keys, &time, check_value)?;
    if time(&keys[0]) != 0.0 { return Err(invalid(format_args!("{field}[0].t"), OutOfRange("[0, 0]"))); }
    let last = keys.len() - 1;
    if time(&keys[last]) != 1.0 { return Err(invalid(format_args!("{field}[{last}].t"), OutOfRange("[1, 1]"))); }
    Ok(())
}
