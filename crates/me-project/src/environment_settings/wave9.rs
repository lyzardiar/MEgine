//! Screen-space reflections and volumetric fog configuration for `ProjectEnvironmentSettings`.

use serde::{Deserialize, Serialize};

/// Optional project-level Screen-Space Reflections settings stored in `EnvironmentSettings.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectSsrSettings {
    pub enabled: bool,
    pub intensity: f32,
    pub max_distance: f32,
    pub max_roughness: f32,
    pub thickness: f32,
    pub max_steps: u32,
}

impl Default for ProjectSsrSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: 1.0,
            max_distance: 32.0,
            max_roughness: 0.55,
            thickness: 0.25,
            max_steps: 32,
        }
    }
}

impl ProjectSsrSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_valid(&self) -> bool {
        let in_range = |v: f32, min: f32, max: f32| v.is_finite() && (min..=max).contains(&v);
        in_range(self.intensity, 0.0, 2.0)
            && in_range(self.max_distance, 1.0, 256.0)
            && in_range(self.max_roughness, 0.05, 1.0)
            && in_range(self.thickness, 0.02, 5.0)
            && (8..=64).contains(&self.max_steps)
    }
}

/// Optional project-level Volumetric Fog settings stored in `EnvironmentSettings.ron`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectVolumetricFogSettings {
    pub enabled: bool,
    pub density: f32,
    pub anisotropy: f32,
    pub height_falloff: f32,
    pub base_height: f32,
    pub max_distance: f32,
    pub step_count: u32,
    pub scatter_color: [f32; 3],
    pub ambient_intensity: f32,
    pub shadow_strength: f32,
}

impl Default for ProjectVolumetricFogSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            density: 0.02,
            anisotropy: 0.65,
            height_falloff: 0.08,
            base_height: 0.0,
            max_distance: 96.0,
            step_count: 24,
            scatter_color: [0.78, 0.86, 0.96],
            ambient_intensity: 0.35,
            shadow_strength: 1.0,
        }
    }
}

impl ProjectVolumetricFogSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_valid(&self) -> bool {
        let in_range = |v: f32, min: f32, max: f32| v.is_finite() && (min..=max).contains(&v);
        in_range(self.density, 0.0, 0.5)
            && in_range(self.anisotropy, -0.9, 0.95)
            && in_range(self.height_falloff, 0.0, 2.0)
            && in_range(self.base_height, -1000.0, 1000.0)
            && in_range(self.max_distance, 4.0, 512.0)
            && (8..=64).contains(&self.step_count)
            && self.scatter_color.into_iter().all(|c| in_range(c, 0.0, 1.0))
            && in_range(self.ambient_intensity, 0.0, 2.0)
            && in_range(self.shadow_strength, 0.0, 1.0)
    }
}

#[cfg(all(test, feature = "ron-format"))]
mod tests {
    use super::*;
    use crate::environment_settings::ProjectEnvironmentSettings;

    #[test]
    fn ssr_and_volumetric_fog_defaults_omit_and_roundtrip() {
        let ssr = ProjectSsrSettings::default();
        let fog = ProjectVolumetricFogSettings::default();
        assert!(ssr.is_default() && ssr.is_valid());
        assert!(fog.is_default() && fog.is_valid());

        let legacy = ProjectEnvironmentSettings::from_ron_bytes(b"(exposure_ev: 0.25)").unwrap();
        assert!(legacy.ssr.is_default());
        assert!(legacy.volumetric_fog.is_default());
        let encoded_legacy = ron::to_string(&legacy).unwrap();
        assert!(!encoded_legacy.contains("ssr"));
        assert!(!encoded_legacy.contains("volumetric_fog"));

        let authored = ProjectEnvironmentSettings {
            ssr: ProjectSsrSettings {
                enabled: true,
                intensity: 1.4,
                max_distance: 64.0,
                max_roughness: 0.7,
                thickness: 0.5,
                max_steps: 48,
            },
            volumetric_fog: ProjectVolumetricFogSettings {
                enabled: true,
                density: 0.08,
                anisotropy: 0.5,
                height_falloff: 0.2,
                base_height: -12.5,
                max_distance: 180.0,
                step_count: 32,
                scatter_color: [0.6, 0.75, 0.9],
                ambient_intensity: 0.6,
                shadow_strength: 0.85,
            },
            ..Default::default()
        };
        let encoded = ron::to_string(&authored).unwrap();
        assert!(encoded.contains("ssr"));
        assert!(encoded.contains("volumetric_fog"));
        let decoded = ProjectEnvironmentSettings::from_ron_bytes(encoded.as_bytes()).unwrap();
        assert_eq!(decoded, authored);
    }

    #[test]
    fn ssr_and_volumetric_fog_reject_out_of_range_and_nonfinite() {
        let bad_ssr = [
            ProjectSsrSettings { intensity: -0.1, ..Default::default() },
            ProjectSsrSettings { intensity: 2.1, ..Default::default() },
            ProjectSsrSettings { intensity: f32::NAN, ..Default::default() },
            ProjectSsrSettings { max_distance: 0.5, ..Default::default() },
            ProjectSsrSettings { max_distance: 300.0, ..Default::default() },
            ProjectSsrSettings { max_roughness: 0.01, ..Default::default() },
            ProjectSsrSettings { max_roughness: 1.1, ..Default::default() },
            ProjectSsrSettings { thickness: 0.01, ..Default::default() },
            ProjectSsrSettings { thickness: 5.5, ..Default::default() },
            ProjectSsrSettings { max_steps: 7, ..Default::default() },
            ProjectSsrSettings { max_steps: 65, ..Default::default() },
        ];
        for (i, cfg) in bad_ssr.into_iter().enumerate() {
            assert!(!cfg.is_valid(), "bad_ssr[{i}] should be invalid");
        }
        assert!(ProjectEnvironmentSettings::from_ron_bytes(b"(ssr: (max_steps: 4))").is_err());
        assert!(ProjectEnvironmentSettings::from_ron_bytes(b"(ssr: (intensity: 3.0))").is_err());

        let bad_fog = [
            ProjectVolumetricFogSettings { density: -0.01, ..Default::default() },
            ProjectVolumetricFogSettings { density: 0.6, ..Default::default() },
            ProjectVolumetricFogSettings { anisotropy: -0.95, ..Default::default() },
            ProjectVolumetricFogSettings { anisotropy: 0.99, ..Default::default() },
            ProjectVolumetricFogSettings { height_falloff: -0.1, ..Default::default() },
            ProjectVolumetricFogSettings { height_falloff: 2.5, ..Default::default() },
            ProjectVolumetricFogSettings { base_height: -1001.0, ..Default::default() },
            ProjectVolumetricFogSettings { base_height: 1001.0, ..Default::default() },
            ProjectVolumetricFogSettings { max_distance: 3.9, ..Default::default() },
            ProjectVolumetricFogSettings { max_distance: 513.0, ..Default::default() },
            ProjectVolumetricFogSettings { step_count: 7, ..Default::default() },
            ProjectVolumetricFogSettings { step_count: 65, ..Default::default() },
            ProjectVolumetricFogSettings { scatter_color: [0.5, 1.2, 0.5], ..Default::default() },
            ProjectVolumetricFogSettings { scatter_color: [f32::INFINITY, 0.5, 0.5], ..Default::default() },
            ProjectVolumetricFogSettings { ambient_intensity: -0.1, ..Default::default() },
            ProjectVolumetricFogSettings { ambient_intensity: 2.1, ..Default::default() },
            ProjectVolumetricFogSettings { shadow_strength: -0.1, ..Default::default() },
            ProjectVolumetricFogSettings { shadow_strength: 1.1, ..Default::default() },
        ];
        for (i, cfg) in bad_fog.into_iter().enumerate() {
            assert!(!cfg.is_valid(), "bad_fog[{i}] should be invalid");
        }
        assert!(ProjectEnvironmentSettings::from_ron_bytes(b"(volumetric_fog: (step_count: 65))").is_err());
        assert!(ProjectEnvironmentSettings::from_ron_bytes(b"(volumetric_fog: (density: 1.0))").is_err());
    }
}
