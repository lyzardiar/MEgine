//! Project quality preset conversion and runtime script host integration.

use super::SceneScriptHost;
use me_ecs::World;
use me_project::quality_settings::{
    MAX_RENDER_SCALE, MAX_SHADOW_DISTANCE, MIN_RENDER_SCALE, MIN_SHADOW_DISTANCE,
    ProjectQualitySettings, ProjectTransparencyMode, QualityAnisotropicFiltering,
    QualityAntiAliasing, QualityPresetDef, QualityTier,
};
use me_render::{
    AnisotropicMode, AntiAliasingMode, ExtractedScene, RenderPipelineAsset, SceneEnvironment,
    ShadowResolution, TransparencyMode, UrpQualityTier,
};

fn to_urp_tier(tier: QualityTier) -> UrpQualityTier {
    match tier {
        QualityTier::Performant => UrpQualityTier::Performant,
        QualityTier::Balanced => UrpQualityTier::Balanced,
        QualityTier::HighFidelity => UrpQualityTier::HighFidelity,
        QualityTier::Ultra => UrpQualityTier::Ultra,
    }
}

fn from_urp_tier(tier: UrpQualityTier) -> QualityTier {
    match tier {
        UrpQualityTier::Performant => QualityTier::Performant,
        UrpQualityTier::Balanced => QualityTier::Balanced,
        UrpQualityTier::HighFidelity => QualityTier::HighFidelity,
        UrpQualityTier::Ultra => QualityTier::Ultra,
    }
}

fn to_anti_aliasing(mode: QualityAntiAliasing) -> AntiAliasingMode {
    match mode {
        QualityAntiAliasing::Disabled => AntiAliasingMode::Disabled,
        QualityAntiAliasing::FxaaQuality => AntiAliasingMode::FxaaQuality,
        QualityAntiAliasing::Msaa4x => AntiAliasingMode::Msaa4x,
        QualityAntiAliasing::Taa => AntiAliasingMode::Taa,
    }
}

fn from_anti_aliasing(mode: AntiAliasingMode) -> QualityAntiAliasing {
    match mode {
        AntiAliasingMode::Disabled => QualityAntiAliasing::Disabled,
        AntiAliasingMode::FxaaQuality => QualityAntiAliasing::FxaaQuality,
        AntiAliasingMode::Msaa4x => QualityAntiAliasing::Msaa4x,
        AntiAliasingMode::Taa => QualityAntiAliasing::Taa,
    }
}

fn to_aniso(mode: QualityAnisotropicFiltering) -> AnisotropicMode {
    match mode {
        QualityAnisotropicFiltering::Disabled => AnisotropicMode::Disabled,
        QualityAnisotropicFiltering::PerTexture8x => AnisotropicMode::PerTexture8x,
        QualityAnisotropicFiltering::Forced16x => AnisotropicMode::Forced16x,
    }
}

fn from_aniso(mode: AnisotropicMode) -> QualityAnisotropicFiltering {
    match mode {
        AnisotropicMode::Disabled => QualityAnisotropicFiltering::Disabled,
        AnisotropicMode::PerTexture8x => QualityAnisotropicFiltering::PerTexture8x,
        AnisotropicMode::Forced16x => QualityAnisotropicFiltering::Forced16x,
    }
}

fn to_transparency_mode(mode: ProjectTransparencyMode) -> TransparencyMode {
    match mode {
        ProjectTransparencyMode::SortedAlpha => TransparencyMode::SortedAlpha,
        ProjectTransparencyMode::WeightedBlendedOit => TransparencyMode::WeightedBlendedOit,
    }
}

fn to_shadow_resolution(resolution: u32) -> ShadowResolution {
    match resolution {
        1024 => ShadowResolution::Res1024,
        2048 => ShadowResolution::Res2048,
        _ => ShadowResolution::Res4096,
    }
}

impl SceneScriptHost {
    /// Apply a `QualityPresetDef` onto an existing `RenderPipelineAsset`.
    pub fn apply_quality_preset(pipeline: &mut RenderPipelineAsset, preset: &QualityPresetDef) {
        let tier = to_urp_tier(preset.base_tier);
        let mut next = RenderPipelineAsset::from_tier(tier);
        next.render_scale = preset.render_scale.clamp(MIN_RENDER_SCALE, MAX_RENDER_SCALE);
        next.anti_aliasing = to_anti_aliasing(preset.anti_aliasing);
        next.main_light_shadow_resolution = to_shadow_resolution(preset.shadow_resolution);
        next.shadow_distance = preset.shadow_distance.clamp(MIN_SHADOW_DISTANCE, MAX_SHADOW_DISTANCE);
        next.hdr_enabled = preset.hdr_enabled;
        next.anisotropic_filtering = to_aniso(preset.anisotropic_filtering);
        *pipeline = next;
    }

    /// Apply a `QualityPresetDef`'s environment-facing overrides onto `SceneEnvironment`.
    pub fn apply_quality_preset_to_environment(
        environment: &mut SceneEnvironment,
        preset: &QualityPresetDef,
    ) {
        environment.transparency_mode = to_transparency_mode(preset.transparency_mode);
    }

    /// Construct a `RenderPipelineAsset` directly from a `QualityPresetDef`.
    pub fn pipeline_from_quality_preset(preset: &QualityPresetDef) -> RenderPipelineAsset {
        let mut pipeline = RenderPipelineAsset::from_tier(to_urp_tier(preset.base_tier));
        Self::apply_quality_preset(&mut pipeline, preset);
        pipeline
    }

    /// Capture relevant `RenderPipelineAsset` fields into an existing `QualityPresetDef`.
    pub fn quality_preset_from_pipeline(
        pipeline: &RenderPipelineAsset,
        existing: &QualityPresetDef,
    ) -> QualityPresetDef {
        let render_scale = if pipeline.render_scale.is_finite() {
            pipeline.render_scale.clamp(MIN_RENDER_SCALE, MAX_RENDER_SCALE)
        } else {
            existing.render_scale
        };
        let shadow_distance = if pipeline.shadow_distance.is_finite() {
            pipeline.shadow_distance.clamp(MIN_SHADOW_DISTANCE, MAX_SHADOW_DISTANCE)
        } else {
            existing.shadow_distance
        };
        QualityPresetDef {
            name: existing.name.clone(),
            base_tier: from_urp_tier(pipeline.quality_tier),
            render_scale,
            anti_aliasing: from_anti_aliasing(pipeline.anti_aliasing),
            shadow_resolution: pipeline.main_light_shadow_resolution.size(),
            shadow_cascades: existing.shadow_cascades,
            shadow_distance,
            ssao_enabled: existing.ssao_enabled,
            bloom_enabled: existing.bloom_enabled,
            hdr_enabled: pipeline.hdr_enabled,
            anisotropic_filtering: from_aniso(pipeline.anisotropic_filtering),
            transparency_mode: existing.transparency_mode,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn prepare(world: &mut World, project: &std::path::Path) {
    use me_project::quality_settings::QUALITY_SETTINGS_PATH;
    use me_script::quality_api::QualityRuntime;

    if world.contains_resource::<QualityRuntime>() {
        return;
    }
    #[cfg(feature = "ron-format")]
    let mut settings = ProjectQualitySettings::load(project).unwrap_or_default();
    #[cfg(not(feature = "ron-format"))]
    let mut settings = ProjectQualitySettings::default();

    let has_file = project.join(QUALITY_SETTINGS_PATH).is_file();
    if !has_file
        && let Some(pipeline) = world.get_resource::<RenderPipelineAsset>()
        && let Some(index) = settings
            .presets
            .iter()
            .position(|preset| to_urp_tier(preset.base_tier) == pipeline.quality_tier)
    {
        settings.active_level = index;
    }
    if has_file {
        let preset = settings.active_preset();
        if let Some(mut pipeline) = world.get_resource_mut::<RenderPipelineAsset>() {
            SceneScriptHost::apply_quality_preset(&mut pipeline, preset);
        }
        if let Some(mut extracted) = world.get_resource_mut::<ExtractedScene>() {
            SceneScriptHost::apply_quality_preset_to_environment(&mut extracted.env, preset);
        }
    }
    world.insert_resource(QualityRuntime(settings));
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn apply_level(world: &mut World, settings: &ProjectQualitySettings) {
    let preset = settings.active_preset();
    if let Some(mut pipeline) = world.get_resource_mut::<RenderPipelineAsset>() {
        SceneScriptHost::apply_quality_preset(&mut pipeline, preset);
    }
    if let Some(mut extracted) = world.get_resource_mut::<ExtractedScene>() {
        SceneScriptHost::apply_quality_preset_to_environment(&mut extracted.env, preset);
    }
}

#[cfg(all(test, not(target_arch = "wasm32"), feature = "ron-format"))]
mod tests {
    use super::*;
    use me_script::{
        LoadedScriptModule, ScriptComponents, ScriptPlugin, ScriptSessionOptions, ScriptSlot,
        ScriptSourceLoader, begin_play_session, call_canvas_entity_click, quality_api::QualityRuntime,
    };
    use std::sync::Arc;

    struct QualityScriptSource;

    impl ScriptSourceLoader for QualityScriptSource {
        fn load(
            &self,
            _: Option<me_base::AssetGuid>,
            path: &str,
        ) -> Result<LoadedScriptModule, me_script::ScriptError> {
            let executable_js = r#"
                export default {
                    onCanvasClick(ctx, step) {
                        const q = ctx.quality;
                        if (step === 1) {
                            if (q.getLevelCount() !== 4) throw Error("bad count");
                            if (q.getLevel() !== 3) throw Error("bad initial level");
                            if (q.getLevelNames().join(",") !== "Performant,Balanced,HighFidelity,Ultra") throw Error("bad names");
                            if (q.setLevel(99) !== false) throw Error("accepted out of range");
                            if (!q.setLevel(0)) throw Error("failed setLevel(0)");
                        } else if (step === 2) {
                            if (!q.setLevel("balanced")) throw Error("failed setLevel(balanced)");
                        } else if (step === 3) {
                            q.setLevel(3);
                            throw Error("abort quality change");
                        }
                    }
                };
            "#;
            Ok(LoadedScriptModule {
                module_specifier: path.into(),
                executable_js: executable_js.into(),
                source_map_v3: None,
                content_blake3: [2; 32],
            })
        }
    }

    #[test]
    fn script_host_quality_switching_updates_pipeline_and_rolls_back_on_throw() {
        let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let mut app = me_app::App::new();
        app.add_plugin(ScriptPlugin);
        app.world.insert_resource(RenderPipelineAsset::default());
        let actor = app
            .world
            .spawn(ScriptComponents::from_slots(
                vec![ScriptSlot {
                    slot_id: 1,
                    script_path: "assets/quality.js".into(),
                    ..Default::default()
                }],
                2,
            ))
            .id();

        let mut options = ScriptSessionOptions::player(dir.path(), None).with_adapter(SceneScriptHost);
        options.loader = Some(Arc::new(QualityScriptSource));
        begin_play_session(&mut app.world, options).unwrap();

        assert_eq!(app.world.resource::<QualityRuntime>().0.active_level, 3);
        assert_eq!(app.world.resource::<RenderPipelineAsset>().quality_tier, UrpQualityTier::Ultra);

        call_canvas_entity_click(&mut app.world, actor, 1);
        assert_eq!(app.world.resource::<QualityRuntime>().0.active_level, 0);
        let low = *app.world.resource::<RenderPipelineAsset>();
        assert_eq!(low.quality_tier, UrpQualityTier::Performant);
        assert_eq!(low.main_light_shadow_resolution, ShadowResolution::Res1024);
        assert_eq!(low.anisotropic_filtering, AnisotropicMode::Disabled);

        call_canvas_entity_click(&mut app.world, actor, 2);
        assert_eq!(app.world.resource::<QualityRuntime>().0.active_level, 1);
        let balanced = *app.world.resource::<RenderPipelineAsset>();
        assert_eq!(balanced.quality_tier, UrpQualityTier::Balanced);
        assert_eq!(balanced.anti_aliasing, AntiAliasingMode::FxaaQuality);
        assert_eq!(balanced.main_light_shadow_resolution, ShadowResolution::Res2048);

        call_canvas_entity_click(&mut app.world, actor, 3);
        assert_eq!(app.world.resource::<QualityRuntime>().0.active_level, 1);
        assert_eq!(*app.world.resource::<RenderPipelineAsset>(), balanced);
    }

    #[test]
    fn quality_preset_conversion_roundtrips_pipeline_fields() {
        let mut custom = QualityPresetDef::high_fidelity();
        custom.render_scale = 1.15;
        custom.shadow_resolution = 2048;
        custom.shadow_distance = 88.0;
        custom.hdr_enabled = false;
        custom.anti_aliasing = QualityAntiAliasing::FxaaQuality;
        custom.anisotropic_filtering = QualityAnisotropicFiltering::PerTexture8x;

        let pipeline = SceneScriptHost::pipeline_from_quality_preset(&custom);
        assert_eq!(pipeline.quality_tier, UrpQualityTier::HighFidelity);
        assert_eq!(pipeline.render_scale, 1.15);
        assert_eq!(pipeline.main_light_shadow_resolution, ShadowResolution::Res2048);
        assert_eq!(pipeline.shadow_distance, 88.0);
        assert!(!pipeline.hdr_enabled);
        assert_eq!(pipeline.anti_aliasing, AntiAliasingMode::FxaaQuality);
        assert_eq!(pipeline.anisotropic_filtering, AnisotropicMode::PerTexture8x);

        let captured = SceneScriptHost::quality_preset_from_pipeline(&pipeline, &custom);
        assert_eq!(captured, custom);
    }
}
