//! Render settings for legacy EnvironmentLight components.

use crate::environment_settings::normalized_background_intensity;
use me_project::LegacyEnvironment;
use me_render::SceneEnvironment;

pub fn scene_environment(environment: Option<&LegacyEnvironment>) -> (SceneEnvironment, f32) {
    let Some(env) = environment else { return (SceneEnvironment::default(), 1.0); };
    let fog_density = env.fog_density.unwrap_or(0.0).max(0.0);
    let [r, g, b, fog_alpha] = env.fog_color.unwrap_or([0.46, 0.56, 0.72, 1.0]);
    (SceneEnvironment {
        background_enabled: env.background_enabled.unwrap_or(true),
        background_intensity: normalized_background_intensity(env.background_intensity),
        tone_mapping: env.tone_mapping.unwrap_or(true),
        ambient_intensity: env.ambient(), ibl_intensity: env.ibl(), emissive_scale: env.emissive_scale.unwrap_or(1.0),
        exposure_ev: env.exposure, bloom_intensity: env.bloom_intensity.unwrap_or(0.16), bloom_threshold: env.bloom_threshold.unwrap_or(1.45),
        ssao_radius: env.ssao_radius.unwrap_or(0.42), fog_enabled: fog_density > 0.0001, fog_density, fog_color: [r, g, b], ..Default::default()
    }, fog_alpha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_component_uses_the_engine_default() {
        assert_eq!(scene_environment(None), (SceneEnvironment::default(), 1.0));
    }

    #[test]
    fn present_component_uses_legacy_defaults_and_clamps_negative_fog() {
        let env = LegacyEnvironment { fog_density: Some(-0.25), ..Default::default() };
        let (settings, alpha) = scene_environment(Some(&env));
        assert!((settings.ambient_intensity - 0.13).abs() < 1e-6);
        assert!((settings.ibl_intensity - 0.77).abs() < 1e-6);
        assert_eq!((settings.bloom_intensity, settings.bloom_threshold, settings.ssao_radius), (0.16, 1.45, 0.42));
        assert_eq!((settings.fog_enabled, settings.fog_density, settings.fog_color, alpha), (false, 0.0, [0.46, 0.56, 0.72], 1.0));
    }

    #[test]
    fn legacy_json_preserves_background_overrides_and_falls_back_when_missing() {
        for (source, expected) in [
            ("{}", (true, None, true)),
            (r#"{"background_enabled":false,"background_intensity":0,"tone_mapping":false}"#, (false, Some(0.0), false)),
            (r#"{"background_enabled":true,"background_intensity":0.9,"tone_mapping":true}"#, (true, Some(0.9), true)),
            (r#"{"background_intensity":null}"#, (true, None, true)),
            (r#"{"background_intensity":-1}"#, (true, Some(0.0), true)),
            (r#"{"background_intensity":32}"#, (true, Some(16.0), true)),
        ] {
            let legacy: LegacyEnvironment = serde_json::from_str(source).unwrap();
            let (settings, _) = scene_environment(Some(&legacy));
            assert_eq!((settings.background_enabled, settings.background_intensity, settings.tone_mapping), expected);
        }

        let legacy = LegacyEnvironment { background_intensity: Some(f32::INFINITY), ..Default::default() };
        assert_eq!(scene_environment(Some(&legacy)).0.background_intensity, None);
    }

    #[test]
    fn explicit_lighting_and_fog_alpha_are_preserved() {
        let env = LegacyEnvironment {
            ambient_intensity: Some(0.375), ibl_intensity: Some(1.25), emissive_scale: Some(0.5), exposure: -0.25,
            bloom_intensity: Some(0.5), bloom_threshold: Some(0.75), ssao_radius: Some(0.625),
            fog_density: Some(0.125), fog_color: Some([0.25, 0.5, 0.75, 0.625]), ..Default::default()
        };
        let expected = SceneEnvironment {
            ambient_intensity: 0.375, ibl_intensity: 1.25, emissive_scale: 0.5, exposure_ev: -0.25,
            bloom_intensity: 0.5, bloom_threshold: 0.75, ssao_radius: 0.625,
            fog_enabled: true, fog_density: 0.125, fog_color: [0.25, 0.5, 0.75], ..Default::default()
        };
        assert_eq!(scene_environment(Some(&env)), (expected, 0.625));
    }
}
