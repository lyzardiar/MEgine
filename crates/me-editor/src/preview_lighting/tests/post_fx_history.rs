use super::*;
use crate::state::SettingsCategory;
use crate::tool_actions::{apply_tool_slider, handle_tool_command};
use me_render::{TonemapMode, UpscalingFilter, UrpQualityTier};

#[test]
fn audit_route_preview_post_fx_reset_and_filter_history() {
    let fixture = project();
    let root = fixture.path();
    let (mut state, mut app) = editor(root);
    app.tick_edit_only();
    let mut input = EditorInputController::default();
    let baseline = Snapshot::capture(&state, &app);
    let scene_history = app.world.resource::<TransactionLog>().undo_len();

    state.settings_category = SettingsCategory::QualityUrp;
    assert!(handle_tool_command("OpenProjectSettingsBtn", &mut state, &mut app));
    click_settings(&mut input, "UrpTier_Low", 0.5, &mut state, &mut app);
    let low = RenderPipelineAsset::from_tier(UrpQualityTier::Performant);
    check_viewports(&state, &app, low, baseline.environment);

    click_settings(&mut input, "UrpUpscale_Cas", 0.5, &mut state, &mut app);
    let cas = RenderPipelineAsset { upscaling_filter: UpscalingFilter::FidelityFxCas, ..low };
    check_viewports(&state, &app, cas, baseline.environment);
    click_settings(&mut input, "CloseModalBtn", 0.5, &mut state, &mut app);
    click(&mut input, "LightTab_Post", &mut state, &mut app);
    click(&mut input, "UrpUpscale_Linear", &mut state, &mut app);
    check_viewports(&state, &app, low, baseline.environment);
    click(&mut input, "RenderPreviewUndo", &mut state, &mut app);
    check_viewports(&state, &app, cas, baseline.environment);
    click(&mut input, "RenderPreviewRedo", &mut state, &mut app);
    check_viewports(&state, &app, low, baseline.environment);

    click(&mut input, "UrpTm_Neutral", &mut state, &mut app);
    click(&mut input, "LightBloomToggle", &mut state, &mut app);
    click(&mut input, "LightSsaoToggle", &mut state, &mut app);
    click(&mut input, "LightTab_Env", &mut state, &mut app);
    click(&mut input, "LightFogToggle", &mut state, &mut app);
    click(&mut input, "LightTab_Post", &mut state, &mut app);
    for (id, value) in [
        ("Slider_LightAmbient", 0.65),
        ("Slider_FogDensity", 0.70),
        ("Slider_IblIntensity", 0.80),
        ("Slider_ExposureEv", 0.75),
        ("Slider_BloomIntensity", 0.10),
        ("Slider_BloomThreshold", 0.30),
        ("Slider_SsaoRadius", 0.40),
        ("Slider_UrpRenderScale", 0.60),
        ("Slider_UrpCasSharp", 0.80),
        ("Slider_UrpSsaoIntensity", 0.60),
        ("Slider_UrpSsaoDirect", 0.40),
        ("Slider_UrpMipBias", 0.20),
        ("Slider_UrpShadowDist", 0.70),
    ] {
        assert!(apply_tool_slider(id, value, &mut state, &mut app), "{id}");
    }
    let customized = Snapshot::capture(&state, &app);
    assert_eq!(customized.pipeline.tonemap_mode, TonemapMode::Neutral);
    assert_eq!(customized.pipeline.upscaling_filter, UpscalingFilter::Bilinear);
    let (reopened, reopened_app) = editor(root);
    assert_eq!(Snapshot::capture(&reopened, &reopened_app), customized);

    let path = root.join(FILE);
    let customized_disk = fs::read(&path).unwrap();
    let undo_count = state.preview_lighting.undo.len();
    click(&mut input, "ResetPostFxBtn", &mut state, &mut app);
    let defaults = RenderPipelineAsset::default();
    let expected_pipeline = RenderPipelineAsset {
        tonemap_mode: defaults.tonemap_mode,
        render_scale: defaults.render_scale,
        cas_sharpness: defaults.cas_sharpness,
        upscaling_filter: defaults.upscaling_filter,
        ssao_full_resolution: defaults.ssao_full_resolution,
        ssao_intensity: defaults.ssao_intensity,
        ssao_direct_lighting_strength: defaults.ssao_direct_lighting_strength,
        ..customized.pipeline
    };
    let expected_environment = SceneEnvironment {
        ambient_intensity: customized.environment.ambient_intensity,
        fog_enabled: customized.environment.fog_enabled,
        fog_color: customized.environment.fog_color,
        fog_density: customized.environment.fog_density,
        ..SceneEnvironment::default()
    };
    let reset = Snapshot::capture(&state, &app);
    assert_eq!(reset.fog_alpha, customized.fog_alpha);
    check_viewports(&state, &app, expected_pipeline, expected_environment);
    assert_eq!(state.preview_lighting.undo.len(), undo_count + 1);
    let reset_disk = fs::read(&path).unwrap();
    assert_ne!(reset_disk, customized_disk);

    click(&mut input, "ResetPostFxBtn", &mut state, &mut app);
    assert_eq!(state.preview_lighting.undo.len(), undo_count + 1);
    assert_eq!(fs::read(&path).unwrap(), reset_disk);
    click(&mut input, "RenderPreviewUndo", &mut state, &mut app);
    assert_eq!(Snapshot::capture(&state, &app), customized);
    assert_eq!(fs::read(&path).unwrap(), customized_disk);
    click(&mut input, "RenderPreviewRedo", &mut state, &mut app);
    assert_eq!(Snapshot::capture(&state, &app), reset);
    assert_eq!(fs::read(&path).unwrap(), reset_disk);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), scene_history);
    assert!(!state.scene_dirty);

    let (reopened, reopened_app) = editor(root);
    assert_eq!(Snapshot::capture(&reopened, &reopened_app), reset);
    assert!(reopened.preview_lighting.undo.is_empty());
    assert!(reopened.preview_lighting.redo.is_empty());

    let separate = project();
    let (other, other_app) = editor(separate.path());
    assert_eq!(Snapshot::capture(&other, &other_app), baseline);
    assert!(!separate.path().join(FILE).exists());
}
