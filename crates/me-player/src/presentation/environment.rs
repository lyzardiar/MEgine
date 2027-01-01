use me_ecs::World;
use me_project::MainLightShadows;
use me_render::{ExtractedScene, RenderPipelineAsset, SceneEnvironment, SceneRenderer};
use std::{path::Path, thread::{Builder, JoinHandle}};

pub(crate) struct ProjectEnvironment {
    scene: Option<SceneEnvironment>,
    hdr: Option<Vec<u8>>,
    main_light_shadows: Option<MainLightShadows>,
}

use me_ecs::bevy_ecs;

#[derive(bevy_ecs::prelude::Resource)]
struct QualityEnvironmentActive;

impl ProjectEnvironment {
    /// Prepare only CPU data while the window creates its device. A failed launch
    /// or an unavailable worker leaves the synchronous load path intact.
    pub(crate) fn start(project: &Path, legacy: bool) -> Option<JoinHandle<Self>> {
        if legacy {
            me_render::MaterialTextureBank::prewarm_studio_environment();
            return None;
        }
        let project = project.to_owned();
        Builder::new().name("project-environment".into()).spawn(move || {
            let prepared = Self::load(&project);
            if prepared.hdr.is_none() { me_render::MaterialTextureBank::prewarm_studio_environment(); }
            prepared
        }).ok()
    }

    pub(crate) fn load(project: &Path) -> Self {
        let config = me_project::ProjectEnvironmentSettings::load(project);
        let hdr = config.as_ref().and_then(|cfg| {
            let Some(path) = cfg.resolve_hdr_path(project) else {
                if let Some(raw) = cfg.hdr_texture.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    tracing::warn!(hdr = raw, "Project environment HDR not found or outside project root");
                }
                return None;
            };
            match std::fs::read(&path) {
                Ok(bytes) => match me_render::decode_radiance_hdr_rgba32f(&bytes) {
                    Ok((w, h, rgba)) => me_render::prepare_environment_hdr_f16(w, h, &rgba),
                    Err(err) => { tracing::warn!(path = %path.display(), %err, "Failed to decode project environment HDR"); None }
                },
                Err(err) => { tracing::warn!(path = %path.display(), %err, "Failed to read project environment HDR"); None }
            }
        });
        Self { scene: config.as_ref().map(me_scene::project_scene_environment), hdr, main_light_shadows: config.and_then(|cfg| cfg.main_light_shadows) }
    }

    fn apply_pipeline(&self, world: &mut World) {
        let Some(shadows) = self.main_light_shadows else { return; };
        me_scene::apply_main_light_shadows(&mut world.resource_mut::<RenderPipelineAsset>(), shadows);
        // Replacement detected during frame preparation may already have extracted this frame.
        me_scene::apply_main_light_shadows(&mut world.resource_mut::<ExtractedScene>().pipeline, shadows);
    }

    pub(crate) fn load_and_apply_quality(world: &mut World, project: &Path) -> me_project::Result<()> {
        let mut settings = me_project::quality_settings::ProjectQualitySettings::load(project)?;
        if project.join(me_project::quality_settings::QUALITY_SETTINGS_PATH).is_file() {
            let level = settings.active_level_for_platform(me_project::quality_settings::QualityPlatform::Desktop);
            settings.active_level = level;
            let preset = settings.active_preset();
            if let Some(mut pipeline) = world.get_resource_mut::<RenderPipelineAsset>() {
                me_scene::SceneScriptHost::apply_quality_preset(&mut pipeline, preset);
            }
            if let Some(mut extracted) = world.get_resource_mut::<ExtractedScene>() {
                me_scene::SceneScriptHost::apply_quality_preset(&mut extracted.pipeline, preset);
                me_scene::SceneScriptHost::apply_quality_preset_to_environment(&mut extracted.env, preset);
            }
            world.insert_resource(QualityEnvironmentActive);
        }
        #[cfg(not(target_arch = "wasm32"))]
        world.insert_resource(me_script::quality_api::QualityRuntime(settings));
        Ok(())
    }

    pub(super) fn reapply_quality_environment(world: &mut World) {
        #[cfg(not(target_arch = "wasm32"))]
        if world.contains_resource::<QualityEnvironmentActive>()
            && let Some(preset) = world
                .get_resource::<me_script::quality_api::QualityRuntime>()
                .map(|runtime| runtime.0.active_preset().clone())
            && let Some(mut extracted) = world.get_resource_mut::<ExtractedScene>()
        {
            me_scene::SceneScriptHost::apply_quality_preset_to_environment(&mut extracted.env, &preset);
        }
    }

    pub(super) fn install(self, world: &mut World, renderer: &mut SceneRenderer, reset_hdr_on_fallback: bool) -> Option<SceneEnvironment> {
        self.apply_pipeline(world);
        if let Some(blob) = self.hdr {
            renderer.upload_environment_hdr_f16(&blob);
        } else if reset_hdr_on_fallback {
            renderer.reset_default_environment();
        }
        self.scene
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn project_main_light_shadows_reach_first_extract_from_either_startup_path() {
        let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = project.path();
        let original = RenderPipelineAsset { shadow_distance: 61.0, additional_light_shadows: true, ..RenderPipelineAsset::from_tier(me_render::UrpQualityTier::Performant) };
        let check = |prepared: ProjectEnvironment, expected| {
            let mut app = me_app::App::new();
            app.add_plugin(me_render::RenderPlugin);
            app.world.insert_resource(original);
            app.world.resource_mut::<ExtractedScene>().pipeline.shadow_distance = 17.0;
            prepared.apply_pipeline(&mut app.world);
            assert_eq!(app.world.resource::<ExtractedScene>().pipeline.shadow_distance, 17.0);
            app.tick_edit_only();
            assert_eq!(app.world.resource::<ExtractedScene>().pipeline, expected);
        };
        check(ProjectEnvironment::load(root), original);

        let settings = root.join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(settings, "(main_light_shadows: Some((resolution: 2048, soft_shadows: true, softness: 2.0)))").unwrap();
        let expected = RenderPipelineAsset { main_light_shadow_resolution: me_render::ShadowResolution::Res2048, soft_shadows: true, shadow_softness: 2.0, ..original };
        check(ProjectEnvironment::load(root), expected);
        check(ProjectEnvironment::start(root, false).unwrap().join().unwrap(), expected);
    }

    #[test]
    fn project_hdr_preparation_preserves_lighting_on_missing_or_broken_images() {
        let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = project.path();
        assert!(ProjectEnvironment::load(root).scene.is_none());
        let settings = root.join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(settings, r#"(hdr_texture: Some("sky.hdr"), ambient_intensity: 0.375)"#).unwrap();
        for bytes in [None, Some(&b"broken"[..])] {
            if let Some(bytes) = bytes { fs::write(root.join("sky.hdr"), bytes).unwrap(); }
            let fallback = ProjectEnvironment::load(root);
            assert!(fallback.hdr.is_none());
            assert_eq!(fallback.scene.unwrap().ambient_intensity, 0.375);
        }
        let bytes = b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n\x20\x40\x80\x81";
        fs::write(root.join("sky.hdr"), bytes).unwrap();
        let prepared = ProjectEnvironment::start(root, false).unwrap().join().unwrap();
        assert_eq!(prepared.scene.unwrap().ambient_intensity, 0.375);
        let (w, h, rgba) = me_render::decode_radiance_hdr_rgba32f(bytes).unwrap();
        assert!(prepared.hdr.unwrap() == me_render::prepare_environment_hdr_f16(w, h, &rgba).unwrap());
    }

    #[test]
    fn project_quality_settings_apply_active_preset_and_reject_corrupt_ron() {
        let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = dir.path();
        let mut app = me_app::App::new();
        app.add_plugin(me_render::RenderPlugin);
        let default_pipeline = *app.world.resource::<RenderPipelineAsset>();

        ProjectEnvironment::load_and_apply_quality(&mut app.world, root).unwrap();
        assert_eq!(*app.world.resource::<RenderPipelineAsset>(), default_pipeline);
        assert_eq!(app.world.resource::<me_script::quality_api::QualityRuntime>().0.active_level, 3);

        let mut custom = me_project::quality_settings::ProjectQualitySettings::default();
        custom.active_level = 0;
        custom.presets[0].render_scale = 0.75;
        custom.save(root).unwrap();
        ProjectEnvironment::load_and_apply_quality(&mut app.world, root).unwrap();
        let applied = *app.world.resource::<RenderPipelineAsset>();
        assert_eq!(applied.quality_tier, me_render::UrpQualityTier::Performant);
        assert_eq!(applied.render_scale, 0.75);
        assert_eq!(applied.main_light_shadow_resolution, me_render::ShadowResolution::Res1024);
        assert_eq!(app.world.resource::<me_script::quality_api::QualityRuntime>().0.active_level, 0);

        fs::write(root.join(me_project::quality_settings::QUALITY_SETTINGS_PATH), b"broken").unwrap();
        assert!(ProjectEnvironment::load_and_apply_quality(&mut app.world, root).is_err());
    }

    #[test]
    fn project_quality_desktop_override_and_transparency_mode_apply() {
        use me_project::quality_settings::{ProjectQualitySettings, ProjectTransparencyMode, QualityPlatform};
        let dir = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let root = dir.path();
        let mut app = me_app::App::new();
        app.add_plugin(me_render::RenderPlugin);

        let mut custom = ProjectQualitySettings::default();
        custom.active_level = 3;
        custom.set_platform_override(QualityPlatform::Desktop, Some(1)).unwrap();
        custom.presets[1].render_scale = 0.8;
        custom.presets[1].transparency_mode = ProjectTransparencyMode::WeightedBlendedOit;
        custom.save(root).unwrap();

        ProjectEnvironment::load_and_apply_quality(&mut app.world, root).unwrap();
        assert_eq!(app.world.resource::<me_script::quality_api::QualityRuntime>().0.active_level, 1);
        assert_eq!(app.world.resource::<RenderPipelineAsset>().quality_tier, me_render::UrpQualityTier::Balanced);
        assert_eq!(app.world.resource::<RenderPipelineAsset>().render_scale, 0.8);
        assert_eq!(app.world.resource::<ExtractedScene>().env.transparency_mode, me_render::TransparencyMode::WeightedBlendedOit);

        app.world.resource_mut::<ExtractedScene>().env.transparency_mode = me_render::TransparencyMode::SortedAlpha;
        ProjectEnvironment::reapply_quality_environment(&mut app.world);
        assert_eq!(app.world.resource::<ExtractedScene>().env.transparency_mode, me_render::TransparencyMode::WeightedBlendedOit);
    }
}
