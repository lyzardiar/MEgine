//! Wave 9 scene environment settings for screen-space reflections and volumetric fog.

use serde::{Deserialize, Serialize};

fn finite_clamp(v: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if v.is_finite() { v.clamp(min, max) } else { fallback }
}

/// Screen-space reflections configuration stored on `SceneEnvironment`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SsrSettings {
    pub enabled: bool,
    pub intensity: f32,
    pub max_distance: f32,
    pub max_roughness: f32,
    pub thickness: f32,
    pub max_steps: u32,
}

impl Default for SsrSettings {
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

impl SsrSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn sanitized(self) -> Self {
        Self {
            enabled: self.enabled,
            intensity: finite_clamp(self.intensity, 0.0, 4.0, 1.0),
            max_distance: finite_clamp(self.max_distance, 1.0, 256.0, 32.0),
            max_roughness: finite_clamp(self.max_roughness, 0.05, 1.0, 0.55),
            thickness: finite_clamp(self.thickness, 0.01, 4.0, 0.25),
            max_steps: self.max_steps.clamp(4, 128),
        }
    }

    pub fn is_active(&self) -> bool {
        let s = self.sanitized();
        s.enabled && s.intensity > 0.001
    }

    pub fn gpu_params(&self, internal_size: [u32; 2], active: bool) -> ([f32; 4], [f32; 4]) {
        let s = self.sanitized();
        let enabled = if active && s.enabled && s.intensity > 0.001 { 1.0 } else { 0.0 };
        (
            [enabled, s.intensity, s.max_distance, s.max_roughness],
            [s.thickness, s.max_steps as f32, internal_size[0].max(1) as f32, internal_size[1].max(1) as f32],
        )
    }
}

/// Ray-marched volumetric fog settings stored on `SceneEnvironment`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumetricFogSettings {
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

impl Default for VolumetricFogSettings {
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

impl VolumetricFogSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn sanitized(self) -> Self {
        Self {
            enabled: self.enabled,
            density: finite_clamp(self.density, 0.0, 2.0, 0.02),
            anisotropy: finite_clamp(self.anisotropy, -0.95, 0.95, 0.65),
            height_falloff: finite_clamp(self.height_falloff, 0.0, 2.0, 0.08),
            base_height: finite_clamp(self.base_height, -1000.0, 1000.0, 0.0),
            max_distance: finite_clamp(self.max_distance, 4.0, 512.0, 96.0),
            step_count: self.step_count.clamp(4, 64),
            scatter_color: [
                finite_clamp(self.scatter_color[0], 0.0, 4.0, 0.78),
                finite_clamp(self.scatter_color[1], 0.0, 4.0, 0.86),
                finite_clamp(self.scatter_color[2], 0.0, 4.0, 0.96),
            ],
            ambient_intensity: finite_clamp(self.ambient_intensity, 0.0, 4.0, 0.35),
            shadow_strength: finite_clamp(self.shadow_strength, 0.0, 1.0, 1.0),
        }
    }

    pub fn is_active(&self) -> bool {
        let s = self.sanitized();
        s.enabled && s.density > 0.0001
    }

    pub fn gpu_params(&self, active: bool) -> ([f32; 4], [f32; 4], [f32; 4]) {
        let s = self.sanitized();
        let enabled = if active && s.enabled && s.density > 0.0001 { 1.0 } else { 0.0 };
        (
            [enabled, s.density, s.anisotropy, s.height_falloff],
            [s.base_height, s.max_distance, s.step_count as f32, s.shadow_strength],
            [s.scatter_color[0], s.scatter_color[1], s.scatter_color[2], s.ambient_intensity],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssr_and_volumetric_fog_defaults_and_sanitize() {
        let ssr = SsrSettings::default();
        assert!(!ssr.is_active() && ssr.is_default());
        assert_eq!(ssr.max_steps, 32);
        let dirty_ssr = SsrSettings { enabled: true, intensity: 10.0, max_distance: -5.0, max_roughness: 0.0, thickness: f32::NAN, max_steps: 999 };
        let clean_ssr = dirty_ssr.sanitized();
        assert!(clean_ssr.is_active());
        assert_eq!(clean_ssr.intensity, 4.0);
        assert_eq!(clean_ssr.max_distance, 1.0);
        assert_eq!(clean_ssr.max_roughness, 0.05);
        assert_eq!(clean_ssr.thickness, 0.25);
        assert_eq!(clean_ssr.max_steps, 128);

        let fog = VolumetricFogSettings::default();
        assert!(!fog.is_active() && fog.is_default());
        assert_eq!(fog.step_count, 24);
        let dirty_fog = VolumetricFogSettings {
            enabled: true, density: f32::INFINITY, anisotropy: 1.5, height_falloff: -0.5,
            base_height: 2000.0, max_distance: 1.0, step_count: 1,
            scatter_color: [-1.0, 0.5, f32::NAN], ambient_intensity: 9.0, shadow_strength: 2.0,
        };
        let clean_fog = dirty_fog.sanitized();
        assert!(clean_fog.is_active());
        assert_eq!(clean_fog.density, 0.02);
        assert_eq!(clean_fog.anisotropy, 0.95);
        assert_eq!(clean_fog.height_falloff, 0.0);
        assert_eq!(clean_fog.base_height, 1000.0);
        assert_eq!(clean_fog.max_distance, 4.0);
        assert_eq!(clean_fog.step_count, 4);
        assert_eq!(clean_fog.scatter_color, [0.0, 0.5, 0.96]);
        assert_eq!(clean_fog.ambient_intensity, 4.0);
        assert_eq!(clean_fog.shadow_strength, 1.0);
    }
}
