//! Procedural physical sky (Rayleigh/Mie + solar disc), foliage wind globals,
//! and transparent rendering mode configuration.

use me_base::Vec3;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Controls how transparent 3D meshes are composited in the forward pipeline.
#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Hash,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
pub enum TransparencyMode {
    /// Traditional back-to-front sorted alpha blending.
    #[default]
    SortedAlpha,
    /// Order-independent McGuire-Bavoil weighted blended transparency (non-GLES).
    WeightedBlendedOit,
}

impl TransparencyMode {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Parameters for the analytical Rayleigh + Mie procedural sky dome.
#[derive(
    Clone, Copy, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct ProceduralSkySettings {
    pub enabled: bool,
    pub zenith_color: [f32; 3],
    pub horizon_color: [f32; 3],
    pub ground_color: [f32; 3],
    pub rayleigh_strength: f32,
    pub mie_strength: f32,
    pub mie_anisotropy: f32,
    pub sun_disc_size_deg: f32,
    pub sun_disc_intensity: f32,
    pub exposure: f32,
}

impl Default for ProceduralSkySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            zenith_color: [0.12, 0.34, 0.78],
            horizon_color: [0.68, 0.80, 0.94],
            ground_color: [0.16, 0.14, 0.12],
            rayleigh_strength: 1.0,
            mie_strength: 0.4,
            mie_anisotropy: 0.78,
            sun_disc_size_deg: 0.55,
            sun_disc_intensity: 12.0,
            exposure: 1.0,
        }
    }
}

impl ProceduralSkySettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Packs settings into `(sky_params, sky_zenith, sky_horizon, sky_ground)`.
    pub fn to_gpu_uniforms(&self) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
        let half_angle_rad = (self.sun_disc_size_deg.clamp(0.05, 15.0) * 0.5).to_radians();
        let sun_disc_cos = half_angle_rad.cos();
        let sky_params = [
            f32::from(self.enabled),
            self.rayleigh_strength.max(0.0),
            self.mie_strength.max(0.0),
            self.mie_anisotropy.clamp(0.0, 0.99),
        ];
        let sky_zenith = [
            self.zenith_color[0].max(0.0),
            self.zenith_color[1].max(0.0),
            self.zenith_color[2].max(0.0),
            sun_disc_cos,
        ];
        let sky_horizon = [
            self.horizon_color[0].max(0.0),
            self.horizon_color[1].max(0.0),
            self.horizon_color[2].max(0.0),
            self.sun_disc_intensity.max(0.0),
        ];
        let sky_ground = [
            self.ground_color[0].max(0.0),
            self.ground_color[1].max(0.0),
            self.ground_color[2].max(0.0),
            self.exposure.clamp(0.0, 16.0),
        ];
        (sky_params, sky_zenith, sky_horizon, sky_ground)
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// CPU reference matching the WGSL `evaluate_procedural_sky` shader evaluation.
/// Both `ray_dir` and `sun_dir` point outward from the viewer (i.e. `sun_dir` is toward the sun).
pub fn evaluate_procedural_sky_cpu(settings: &ProceduralSkySettings, ray_dir: Vec3, sun_dir: Vec3) -> Vec3 {
    let d = ray_dir.normalize_or_zero();
    let s = sun_dir.normalize_or_zero();
    let d = if d.length_squared() < 1e-6 { Vec3::Y } else { d };
    let s = if s.length_squared() < 1e-6 { Vec3::Y } else { s };

    let (params, zenith_u, horizon_u, ground_u) = settings.to_gpu_uniforms();
    let rayleigh = params[1];
    let mie_strength = params[2];
    let g = params[3];
    let zenith = Vec3::new(zenith_u[0], zenith_u[1], zenith_u[2]);
    let sun_disc_cos = zenith_u[3];
    let horizon = Vec3::new(horizon_u[0], horizon_u[1], horizon_u[2]);
    let sun_intensity = horizon_u[3];
    let ground = Vec3::new(ground_u[0], ground_u[1], ground_u[2]);
    let exposure = ground_u[3];

    let y = d.y.clamp(-1.0, 1.0);
    let up = y.max(0.0);
    let horizon_t = (1.0 - up).powf(2.6);
    let mut color = zenith.lerp(horizon, horizon_t) * rayleigh;

    let mu = d.dot(s).clamp(-1.0, 1.0);
    let g2 = g * g;
    let denom = (1.0 + g2 - 2.0 * g * mu).max(1e-4);
    let hg = (1.0 - g2) / (4.0 * PI * denom.powf(1.5));
    let sun_vis = smoothstep(-0.08, 0.08, s.y);
    let mie_tint = Vec3::new(1.0, 0.95, 0.85);
    color += mie_tint * (mie_strength * hg.min(8.0) * sun_vis);

    let above_horizon = smoothstep(-0.04, 0.02, y);
    let disc = smoothstep(sun_disc_cos - 0.0008, sun_disc_cos + 0.0002, mu);
    color += mie_tint * (disc * sun_intensity * above_horizon * sun_vis);

    if y < 0.0 {
        let ground_t = smoothstep(0.0, -0.35, y);
        let ground_col = ground * rayleigh.max(0.25);
        color = (horizon * rayleigh).lerp(ground_col, ground_t);
    }
    color * exposure
}

/// Global wind parameters driving synchronized foliage vertex sway and shadow motion.
#[derive(
    Clone, Copy, Debug, PartialEq,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(default)]
pub struct FoliageWindSettings {
    pub direction_xz: [f32; 2],
    pub speed: f32,
    pub gust_strength: f32,
    pub turbulence: f32,
}

impl Default for FoliageWindSettings {
    fn default() -> Self {
        Self {
            direction_xz: [1.0, 0.35],
            speed: 1.2,
            gust_strength: 0.35,
            turbulence: 0.5,
        }
    }
}

impl FoliageWindSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Packs settings into `(wind_params, wind_extra)`.
    pub fn to_gpu_uniforms(&self) -> ([f32; 4], [f32; 4]) {
        let dx = self.direction_xz[0];
        let dz = self.direction_xz[1];
        let len = (dx * dx + dz * dz).sqrt();
        let (nx, nz) = if len > 1e-4 { (dx / len, dz / len) } else { (1.0, 0.0) };
        (
            [nx, nz, self.speed.max(0.0), self.gust_strength.max(0.0)],
            [self.turbulence.max(0.0), 0.0, 0.0, 0.0],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_sky_radiance_and_uniform_packing() {
        let mut sky = ProceduralSkySettings::default();
        assert!(sky.is_default());
        let (params, zenith, horizon, ground) = sky.to_gpu_uniforms();
        assert_eq!(params[0], 0.0);
        assert!(zenith[3] > 0.999 && zenith[3] < 1.0);
        assert_eq!(horizon[3], sky.sun_disc_intensity);
        assert_eq!(ground[3], sky.exposure);

        sky.enabled = true;
        let sun_dir = Vec3::new(0.0, 0.6, 0.8).normalize();
        let sun_col = evaluate_procedural_sky_cpu(&sky, sun_dir, sun_dir);
        let zenith_col = evaluate_procedural_sky_cpu(&sky, Vec3::Y, sun_dir);
        let horizon_col = evaluate_procedural_sky_cpu(&sky, Vec3::new(0.0, 0.0, -1.0), sun_dir);
        let ground_col = evaluate_procedural_sky_cpu(&sky, Vec3::NEG_Y, sun_dir);

        assert!(sun_col.length() > zenith_col.length() * 5.0, "sun disc must outshine zenith");
        assert!(zenith_col.z > zenith_col.x, "zenith must be blue-dominant");
        assert!(horizon_col.length() > ground_col.length(), "horizon must be brighter than ground");
        assert!(ground_col.length() < zenith_col.length() * 0.6, "ground should be darker than sky");
    }

    #[test]
    fn foliage_wind_normalizes_direction_and_handles_zero() {
        let default_wind = FoliageWindSettings::default();
        assert!(default_wind.is_default());
        let (p, e) = default_wind.to_gpu_uniforms();
        let len = (p[0] * p[0] + p[1] * p[1]).sqrt();
        assert!((len - 1.0).abs() < 1e-5);
        assert_eq!(e[0], default_wind.turbulence);

        let zero = FoliageWindSettings { direction_xz: [0.0, 0.0], ..default_wind };
        let (zp, _) = zero.to_gpu_uniforms();
        assert_eq!([zp[0], zp[1]], [1.0, 0.0]);
    }

    #[test]
    fn transparency_mode_default_check() {
        assert!(TransparencyMode::SortedAlpha.is_default());
        assert!(!TransparencyMode::WeightedBlendedOit.is_default());
    }
}
