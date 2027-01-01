//! Render settings stored in ProjectSettings/EnvironmentSettings.ron.

use me_project::{MAX_BACKGROUND_INTENSITY, MainLightShadows, ProjectEnvironmentSettings};
use me_render::{RenderPipelineAsset, SceneEnvironment, ShadowResolution};

pub fn project_scene_environment(cfg: &ProjectEnvironmentSettings) -> SceneEnvironment {
    let dof = cfg.dof.map_or_else(me_render::DofSettings::default, |d| me_render::DofSettings {
        enabled: d.enabled,
        focus_distance: d.focus_distance,
        aperture: d.aperture,
        max_blur: d.max_blur,
    }.validated());
    let motion_blur = cfg.motion_blur.map_or_else(me_render::MotionBlurSettings::default, |m| me_render::MotionBlurSettings {
        enabled: m.enabled,
        intensity: m.intensity,
        sample_count: m.sample_count,
        max_uv_step: m.max_uv_step,
    }.validated());
    let color_grading = cfg.color_grading.map_or_else(me_render::ColorGradingSettings::default, |c| me_render::ColorGradingSettings {
        enabled: c.enabled,
        temperature: c.temperature,
        tint: c.tint,
        contrast: c.contrast,
        saturation: c.saturation,
        lift: c.lift,
        gamma: c.gamma,
        gain: c.gain,
    }.validated());
    let vignette = cfg.vignette.map_or_else(me_render::VignetteSettings::default, |v| me_render::VignetteSettings {
        enabled: v.enabled,
        intensity: v.intensity,
        smoothness: v.smoothness,
        roundness: v.roundness,
        color: v.color,
    }.validated());
    let procedural_sky = me_render::ProceduralSkySettings {
        enabled: cfg.procedural_sky.enabled,
        zenith_color: cfg.procedural_sky.zenith_color,
        horizon_color: cfg.procedural_sky.horizon_color,
        ground_color: cfg.procedural_sky.ground_color,
        rayleigh_strength: cfg.procedural_sky.rayleigh_strength,
        mie_strength: cfg.procedural_sky.mie_strength,
        mie_anisotropy: cfg.procedural_sky.mie_anisotropy,
        sun_disc_size_deg: cfg.procedural_sky.sun_disc_size_deg,
        sun_disc_intensity: cfg.procedural_sky.sun_disc_intensity,
        exposure: cfg.procedural_sky.exposure,
    };
    let foliage_wind = me_render::FoliageWindSettings {
        direction_xz: cfg.foliage_wind.direction_xz,
        speed: cfg.foliage_wind.speed,
        gust_strength: cfg.foliage_wind.gust_strength,
        turbulence: cfg.foliage_wind.turbulence,
    };
    let transparency_mode = match cfg.transparency_mode {
        me_project::quality_settings::ProjectTransparencyMode::SortedAlpha => me_render::TransparencyMode::SortedAlpha,
        me_project::quality_settings::ProjectTransparencyMode::WeightedBlendedOit => me_render::TransparencyMode::WeightedBlendedOit,
    };
    let ssr = me_render::SsrSettings {
        enabled: cfg.ssr.enabled,
        intensity: cfg.ssr.intensity,
        max_distance: cfg.ssr.max_distance,
        max_roughness: cfg.ssr.max_roughness,
        thickness: cfg.ssr.thickness,
        max_steps: cfg.ssr.max_steps,
    }.sanitized();
    let volumetric_fog = me_render::VolumetricFogSettings {
        enabled: cfg.volumetric_fog.enabled,
        density: cfg.volumetric_fog.density,
        anisotropy: cfg.volumetric_fog.anisotropy,
        height_falloff: cfg.volumetric_fog.height_falloff,
        base_height: cfg.volumetric_fog.base_height,
        max_distance: cfg.volumetric_fog.max_distance,
        step_count: cfg.volumetric_fog.step_count,
        scatter_color: cfg.volumetric_fog.scatter_color,
        ambient_intensity: cfg.volumetric_fog.ambient_intensity,
        shadow_strength: cfg.volumetric_fog.shadow_strength,
    }.sanitized();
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
        dof,
        motion_blur,
        color_grading,
        vignette,
        procedural_sky,
        foliage_wind,
        transparency_mode,
        ssr,
        volumetric_fog,
        ..Default::default()
    }
}

pub fn normalized_background_intensity(value: Option<f32>) -> Option<f32> {
    value.filter(|value| value.is_finite()).map(|value| value.clamp(0.0, MAX_BACKGROUND_INTENSITY))
}

/// Apply the project's main-light shadow quality. The renderer limits software adapters to a 1024 atlas.
pub fn apply_main_light_shadows(urp: &mut RenderPipelineAsset, shadows: MainLightShadows) {
    if !shadows.is_valid() { return; }
    urp.main_light_shadow_resolution = match shadows.resolution {
        1024 => ShadowResolution::Res1024,
        2048 => ShadowResolution::Res2048,
        4096 => ShadowResolution::Res4096,
        _ => return,
    };
    urp.soft_shadows = shadows.soft_shadows;
    urp.shadow_softness = shadows.softness;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_main_light_shadows_only_update_the_three_quality_fields() {
        let original = RenderPipelineAsset { shadow_distance: 23.0, additional_light_shadows: false, ..Default::default() };
        for (resolution, mapped, soft_shadows, softness) in [(1024, ShadowResolution::Res1024, true, 0.2), (2048, ShadowResolution::Res2048, false, 1.25), (4096, ShadowResolution::Res4096, true, 2.0)] {
            let mut pipeline = original;
            apply_main_light_shadows(&mut pipeline, MainLightShadows { resolution, soft_shadows, softness });
            assert_eq!(pipeline, RenderPipelineAsset { main_light_shadow_resolution: mapped, soft_shadows, shadow_softness: softness, ..original });
        }
        let mut pipeline = original;
        apply_main_light_shadows(&mut pipeline, MainLightShadows { resolution: 2048, soft_shadows: false, softness: f32::NAN });
        assert_eq!(pipeline, original);
    }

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

    #[test]
    fn project_environment_converts_color_grading_and_vignette() {
        let cfg: ProjectEnvironmentSettings = ron::from_str(
            r#"(
                color_grading: Some((
                    enabled: true,
                    temperature: 0.4,
                    tint: -0.2,
                    contrast: 0.15,
                    saturation: -0.5,
                    lift: (0.05, 0.0, -0.05),
                    gamma: (0.1, 0.2, 0.3),
                    gain: (1.2, 1.0, 0.8),
                )),
                vignette: Some((
                    enabled: true,
                    intensity: 0.55,
                    smoothness: 0.65,
                    roundness: 0.75,
                    color: (0.1, 0.0, 0.2),
                )),
            )"#,
        ).unwrap();
        let env = project_scene_environment(&cfg);
        assert!(env.color_grading.enabled);
        assert_eq!(env.color_grading.temperature, 0.4);
        assert_eq!(env.color_grading.tint, -0.2);
        assert_eq!(env.color_grading.contrast, 0.15);
        assert_eq!(env.color_grading.saturation, -0.5);
        assert_eq!(env.color_grading.lift, [0.05, 0.0, -0.05]);
        assert_eq!(env.color_grading.gamma, [0.1, 0.2, 0.3]);
        assert_eq!(env.color_grading.gain, [1.2, 1.0, 0.8]);
        assert!(env.vignette.enabled);
        assert_eq!(env.vignette.intensity, 0.55);
        assert_eq!(env.vignette.smoothness, 0.65);
        assert_eq!(env.vignette.roundness, 0.75);
        assert_eq!(env.vignette.color, [0.1, 0.0, 0.2]);

        let omitted: ProjectEnvironmentSettings = ron::from_str("()").unwrap();
        let default_env = project_scene_environment(&omitted);
        assert_eq!(default_env.color_grading, me_render::ColorGradingSettings::default());
        assert_eq!(default_env.vignette, me_render::VignetteSettings::default());
    }
}
