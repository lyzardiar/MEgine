//! Render settings stored in ProjectSettings/EnvironmentSettings.ron.

use me_project::{MAX_BACKGROUND_INTENSITY, ProjectEnvironmentSettings};
use me_render::SceneEnvironment;

pub fn project_scene_environment(cfg: &ProjectEnvironmentSettings) -> SceneEnvironment {
    SceneEnvironment {
        ambient_intensity: cfg.ambient_intensity,
        ibl_intensity: cfg.ibl_intensity,
        exposure_ev: cfg.exposure_ev,
        bloom_enabled: cfg.bloom_enabled,
        bloom_intensity: cfg.bloom_intensity,
        bloom_threshold: cfg.bloom_threshold,
        ssao_enabled: cfg.ssao_enabled,
        ssao_radius: cfg.ssao_radius,
        fog_enabled: cfg.fog_enabled,
        fog_color: cfg.fog_color,
        fog_density: cfg.fog_density,
        background_enabled: cfg.background_enabled,
        background_intensity: normalized_background_intensity(cfg.background_intensity),
        tone_mapping: cfg.tone_mapping,
        ..Default::default()
    }
}

pub(crate) fn normalized_background_intensity(value: Option<f32>) -> Option<f32> {
    value.filter(|value| value.is_finite()).map(|value| value.clamp(0.0, MAX_BACKGROUND_INTENSITY))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_environment_preserves_defaults_and_explicit_switches() {
        let old: ProjectEnvironmentSettings = ron::from_str("(ibl_intensity: 0.4)").unwrap();
        let settings = project_scene_environment(&old);
        assert_eq!((settings.background_enabled, settings.background_intensity, settings.tone_mapping), (true, None, true));
        assert_eq!(settings.ibl_intensity, 0.4);

        let authored: ProjectEnvironmentSettings = ron::from_str("(background_enabled: false, background_intensity: Some(0.0), tone_mapping: false)").unwrap();
        let settings = project_scene_environment(&authored);
        assert_eq!((settings.background_enabled, settings.background_intensity, settings.tone_mapping), (false, Some(0.0), false));
    }

    #[test]
    fn invalid_background_intensity_keeps_other_project_settings() {
        let mut cfg = ProjectEnvironmentSettings { ibl_intensity: 0.25, background_enabled: false, tone_mapping: false, ..Default::default() };
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            cfg.background_intensity = Some(value);
            let settings = project_scene_environment(&cfg);
            assert_eq!(settings.background_intensity, None);
            assert_eq!((settings.ibl_intensity, settings.background_enabled, settings.tone_mapping), (0.25, false, false));
        }
        for (value, expected) in [(-1.0, 0.0), (32.0, MAX_BACKGROUND_INTENSITY)] {
            cfg.background_intensity = Some(value);
            assert_eq!(project_scene_environment(&cfg).background_intensity, Some(expected));
        }
    }
}
