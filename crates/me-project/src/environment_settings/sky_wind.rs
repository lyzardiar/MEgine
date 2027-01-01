//! Procedural sky and foliage wind configuration types for `ProjectEnvironmentSettings`.

use serde::{Deserialize, Serialize};

/// Optional procedural atmospheric sky configuration stored in `EnvironmentSettings.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProceduralSkyConfig {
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

impl Default for ProceduralSkyConfig {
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

impl ProceduralSkyConfig {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn is_valid(self) -> bool {
        let non_neg = |v: f32| v.is_finite() && v >= 0.0;
        self.zenith_color.into_iter().all(non_neg)
            && self.horizon_color.into_iter().all(non_neg)
            && self.ground_color.into_iter().all(non_neg)
            && self.rayleigh_strength.is_finite() && (0.0..=16.0).contains(&self.rayleigh_strength)
            && self.mie_strength.is_finite() && (0.0..=16.0).contains(&self.mie_strength)
            && self.mie_anisotropy.is_finite() && (-0.99..=0.99).contains(&self.mie_anisotropy)
            && self.sun_disc_size_deg.is_finite() && (0.05..=20.0).contains(&self.sun_disc_size_deg)
            && self.sun_disc_intensity.is_finite() && (0.0..=1000.0).contains(&self.sun_disc_intensity)
            && self.exposure.is_finite() && (0.0..=16.0).contains(&self.exposure)
    }
}

/// Optional project-level foliage wind configuration stored in `EnvironmentSettings.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FoliageWindConfig {
    pub direction_xz: [f32; 2],
    pub speed: f32,
    pub gust_strength: f32,
    pub turbulence: f32,
}

impl Default for FoliageWindConfig {
    fn default() -> Self {
        Self {
            direction_xz: [1.0, 0.35],
            speed: 1.2,
            gust_strength: 0.35,
            turbulence: 0.5,
        }
    }
}

impl FoliageWindConfig {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn is_valid(self) -> bool {
        self.direction_xz.into_iter().all(f32::is_finite)
            && self.speed.is_finite() && (0.0..=100.0).contains(&self.speed)
            && self.gust_strength.is_finite() && (0.0..=10.0).contains(&self.gust_strength)
            && self.turbulence.is_finite() && (0.0..=10.0).contains(&self.turbulence)
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;
    use crate::environment_settings::ProjectEnvironmentSettings;
    use crate::quality_settings::ProjectTransparencyMode;

    #[test]
    fn sky_wind_and_transparency_roundtrip_and_omit_defaults() {
        let legacy = ProjectEnvironmentSettings::from_ron_bytes(b"(exposure_ev: 0.5)").unwrap();
        assert!(legacy.procedural_sky.is_default());
        assert!(legacy.foliage_wind.is_default());
        assert!(legacy.transparency_mode.is_default());
        let text = ron::to_string(&legacy).unwrap();
        assert!(!text.contains("procedural_sky"));
        assert!(!text.contains("foliage_wind"));
        assert!(!text.contains("transparency_mode"));

        let authored = ProjectEnvironmentSettings {
            procedural_sky: ProceduralSkyConfig { enabled: true, exposure: 1.35, ..Default::default() },
            foliage_wind: FoliageWindConfig { direction_xz: [-0.8, 0.6], speed: 2.4, ..Default::default() },
            transparency_mode: ProjectTransparencyMode::WeightedBlendedOit,
            ..Default::default()
        };
        let encoded = ron::to_string(&authored).unwrap();
        assert_eq!(ProjectEnvironmentSettings::from_ron_bytes(encoded.as_bytes()).unwrap(), authored);

        assert!(ProjectEnvironmentSettings::from_ron_bytes(b"(procedural_sky: (mie_anisotropy: 1.5))").is_err());
        assert!(ProjectEnvironmentSettings::from_ron_bytes(b"(foliage_wind: (speed: -1.0))").is_err());
    }
}
