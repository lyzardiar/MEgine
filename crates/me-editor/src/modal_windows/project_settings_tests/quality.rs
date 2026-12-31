use super::*;
use me_project::quality_settings::{ProjectQualitySettings, QUALITY_SETTINGS_PATH};
use me_render::{AnisotropicMode, AntiAliasingMode, RenderPipelineAsset, ShadowResolution, UrpQualityTier};

#[test]
fn quality_presets_ui_switches_applies_saves_and_resets() {
    let mut editor = Editor::new([1000.0, 760.0]);
    crate::preview_lighting::restore(&mut editor.state, &mut editor.app);
    let root = editor.state.project_root.clone();
    let path = root.join(QUALITY_SETTINGS_PATH);
    assert!(!path.exists());

    editor.settings("SettingsCat_Quality");
    editor.click("UrpQualityPreset_1");
    let balanced = *editor.app.world.resource::<RenderPipelineAsset>();
    assert_eq!(balanced.quality_tier, UrpQualityTier::Balanced);
    assert_eq!(balanced.anti_aliasing, AntiAliasingMode::FxaaQuality);
    assert_eq!(balanced.main_light_shadow_resolution, ShadowResolution::Res2048);
    assert_eq!(balanced.anisotropic_filtering, AnisotropicMode::PerTexture8x);
    assert!(!path.exists());

    editor.click("UrpAniso_16x");
    editor.click("UrpQualityApplyBtn");
    editor.click("UrpQualitySaveBtn");
    assert!(path.is_file());

    let saved = ProjectQualitySettings::load(&root).unwrap();
    assert_eq!(saved.active_level, 1);
    assert_eq!(saved.active_preset().name, "Balanced");
    assert_eq!(
        saved.active_preset().anisotropic_filtering,
        me_project::quality_settings::QualityAnisotropicFiltering::Forced16x
    );

    editor.click("UrpQualityResetBtn");
    let reset = *editor.app.world.resource::<RenderPipelineAsset>();
    assert_eq!(reset.quality_tier, UrpQualityTier::Ultra);
    assert_eq!(reset.render_scale, 1.25);
    assert_eq!(editor.app.world.resource::<crate::urp_settings::EditorQualityPresets>().settings.active_level, 3);
}
