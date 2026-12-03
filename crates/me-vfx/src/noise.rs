//! Deterministic two-channel value noise in the emitter's simulation space.

use me_base::Vec2;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct ParticleNoise2D {
    pub enabled: bool,
    pub strength: f32,
    pub frequency: f32,
    pub seed: u32,
}

impl Default for ParticleNoise2D {
    fn default() -> Self { Self { enabled: false, strength: 1.0, frequency: 1.0, seed: 1 } }
}

impl ParticleNoise2D {
    pub fn is_default(&self) -> bool { *self == Self::default() }

    pub(crate) fn active(self) -> bool { self.enabled && self.strength != 0.0 }

    pub(crate) fn acceleration(self, position: Vec2) -> Vec2 {
        let [(x, tx), (y, ty)] = position.to_array().map(|p| {
            let q = f64::from(p) * f64::from(self.frequency);
            let i = q.floor();
            let t = q - i;
            (i.rem_euclid(4_294_967_296.0) as u32, t * t * (3.0 - 2.0 * t))
        });
        let lerp = |a, b, t| a + (b - a) * t;
        Vec2::from_array([0xA511_E9B3, 0x63D8_3595].map(|salt| {
            let row = |iy| lerp(lattice(self.seed, x, iy, salt), lattice(self.seed, x.wrapping_add(1), iy, salt), tx);
            (f64::from(self.strength) * lerp(row(y), row(y.wrapping_add(1)), ty)) as f32
        }))
    }
}

fn lattice(seed: u32, x: u32, y: u32, salt: u32) -> f64 {
    let key = seed ^ x.wrapping_mul(0x9E37_79B9) ^ y.wrapping_mul(0x85EB_CA6B) ^ salt;
    let s = key.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277_803_737);
    let h = (w >> 22) ^ w;
    f64::from(h >> 8) / 8_388_608.0 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuous_and_periodic_across_signed_lattice_boundaries() {
        for seed in [0, 3, 4, u32::MAX] {
            let noise = ParticleNoise2D { enabled: true, seed, ..Default::default() };
            for line in [-1.0, 0.0, 1.0] {
                let a = noise.acceleration(Vec2::new(line - 0.0001, -1.25));
                let b = noise.acceleration(Vec2::new(line + 0.0001, -1.25));
                assert!(a.is_finite() && b.is_finite() && a.distance(b) < 1e-5);
            }
            assert_eq!(noise.acceleration(Vec2::new(-512.0, 0.0)), noise.acceleration(Vec2::new(4_294_966_784.0, 0.0)));
        }
    }
}
