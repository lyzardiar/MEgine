use me_base::Vec3;

use crate::{ParticleShape, ParticleSystem2D};

#[inline]
pub(crate) fn pcg_hash(x: u32) -> u32 {
    let s = x.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277_803_737);
    (w >> 22) ^ w
}

pub(crate) fn sample_unit(seed: u32, ordinal: u64, slot: u32) -> f64 {
    let x = seed ^ (ordinal as u32).wrapping_mul(0x9E3779B9) ^ ((ordinal >> 32) as u32).wrapping_mul(0x85EBCA6B) ^ (slot + 1).wrapping_mul(0xC2B2AE35);
    f64::from(pcg_hash(x) >> 8) * (1.0 / 16777216.0)
}

pub(crate) fn sample_range([min, max]: [impl Into<f64>; 2], seed: u32, ordinal: u64, slot: u32) -> f64 {
    let min = min.into();
    min + (max.into() - min) * sample_unit(seed, ordinal, slot)
}

pub(crate) struct BirthSample2D {
    pub position: Vec3,
    pub velocity: Vec3,
    pub lifetime: f64,
    pub size: f32,
}

pub(crate) fn sample_birth(config: &ParticleSystem2D, seed: u32, ordinal: u64) -> BirthSample2D {
    let sample = |slot| sample_unit(seed, ordinal, slot);
    let range = |bounds: [f32; 2], slot| sample_range(bounds, seed, ordinal, slot);
    let position = match config.shape {
        ParticleShape::Point => Vec3::ZERO,
        ParticleShape::Box { half_extents } => Vec3::new(
            (f64::from(half_extents[0]) * (2.0 * sample(0) - 1.0)) as f32,
            (f64::from(half_extents[1]) * (2.0 * sample(1) - 1.0)) as f32,
            0.0,
        ),
        ParticleShape::Disk { inner_radius, radius } => {
            let inner_sq = f64::from(inner_radius).powi(2);
            let radius = (inner_sq + (f64::from(radius).powi(2) - inner_sq) * sample(0)).sqrt();
            let (sin, cos) = (std::f64::consts::TAU * sample(1)).sin_cos();
            Vec3::new((radius * cos) as f32, (radius * sin) as f32, 0.0)
        }
    };
    let (sin, cos) = range(config.direction_degrees, 2).rem_euclid(360.0).to_radians().sin_cos();
    let speed = range(config.start_speed, 3);
    BirthSample2D {
        position,
        velocity: Vec3::new((speed * cos) as f32, (speed * sin) as f32, 0.0),
        lifetime: sample_range(config.lifetime, seed, ordinal, 4),
        size: range(config.start_size, 5) as f32,
    }
}
