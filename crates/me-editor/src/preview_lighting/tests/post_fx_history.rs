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
    let author = SceneEnvironment { exposure_ev: -0.5, ibl_intensity: 1.6, ssao_enabled: false, ssao_radius: 0.55, ..Default::default() };
    set_scene_environment(&mut state, author, 0.75);
    let scene_history = app.world.resource::<TransactionLog>().undo_len();

    state.settings_category = SettingsCategory::QualityUrp;
    assert!(handle_tool_command("OpenProjectSettingsBtn", &mut state, &mut app));
    click_settings(&mut input, "UrpTier_Low", 0.5, &mut state, &mut app);
    let low = RenderPipelineAsset::from_tier(UrpQualityTier::Performant);
    check_viewports(&state, &app, low, author);

    click_settings(&mut input, "UrpUpscale_Cas", 0.5, &mut state, &mut app);
    let cas = RenderPipelineAsset { upscaling_filter: UpscalingFilter::FidelityFxCas, ..low };
    check_viewports(&state, &app, cas, author);
    click_settings(&mut input, "CloseModalBtn", 0.5, &mut state, &mut app);
    click(&mut input, "LightTab_Post", &mut state, &mut app);
    click(&mut input, "UrpUpscale_Linear", &mut state, &mut app);
    check_viewports(&state, &app, low, author);
    click(&mut input, "RenderPreviewUndo", &mut state, &mut app);
    check_viewports(&state, &app, cas, author);
    click(&mut input, "RenderPreviewRedo", &mut state, &mut app);
    check_viewports(&state, &app, low, author);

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
    let customized_environment = viewport_environment(&state);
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
        ambient_intensity: customized_environment.ambient_intensity,
        fog_enabled: customized_environment.fog_enabled,
        fog_color: customized_environment.fog_color,
        fog_density: customized_environment.fog_density,
        ..author
    };
    let reset = Snapshot::capture(&state, &app);
    assert_eq!(reset.environment_overrides, customized.environment_overrides.without_post_fx());
    assert_eq!(state.tools.fog_color[3], 0.75);
    assert_eq!(shadow_distance_override(&state), Some(0.70 * MAX_SHADOW_DISTANCE));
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

#[test]
fn post_fx_background_and_tone_mapping_preview_round_trips_and_fits_narrow_dock() {
    let fixture = project();
    let (mut state, mut app) = editor(fixture.path());
    let mut input = EditorInputController::default();
    app.tick_edit_only();
    let author = SceneEnvironment { ibl_intensity: 0.25, ..Default::default() };
    set_scene_environment(&mut state, author, 1.0);
    click(&mut input, "LightTab_Post", &mut state, &mut app);

    let narrow_tree = |state: &EditorState, app: &App| {
        let mut tree = UiTree::new();
        let root = crate::lighting_panel::build_lighting_panel(&mut tree, app, state, 216.0, 740.0);
        tree.set_root(root);
        tree.compute_layout(216.0, 740.0);
        tree
    };
    let tree = narrow_tree(&state, &app);
    for id in ["PreviewToneMappingToggle", "PreviewBackgroundToggle", "CustomizeBackgroundGain", "UrpTm_Neutral", "UrpTm_AgxBase", "UrpTm_AgxPunchy", "UrpTm_Aces", "UrpUpscale_Cas"] {
        let rect = find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        assert!(rect.width > 0.0 && rect.x + rect.width <= 216.0, "{id}: {rect:?}");
    }
    let check_gain_label = |tree: &UiTree, expected: &str| {
        let (_, node) = tree.iter().find(|(_, node)| node.name == "PostBackgroundGainValue").unwrap();
        assert!(matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text == expected));
        assert!(find_rect(tree, "Slider_BackgroundGain").is_none());
    };
    check_gain_label(&tree, "IBL 0.25");

    let path = fixture.path().join(FILE);
    click(&mut input, "UrpTm_Neutral", &mut state, &mut app);
    let saved = fs::read_to_string(&path).unwrap();
    for field in ["background_enabled", "background_intensity", "tone_mapping"] { assert!(!saved.contains(field)); }
    click(&mut input, "PreviewToneMappingToggle", &mut state, &mut app);
    assert!(!viewport_environment(&state).tone_mapping);
    let tree = narrow_tree(&state, &app);
    assert!(tree.iter().any(|(_, node)| matches!(&node.kind, me_ui::WidgetKind::Label { text, .. } if text == "Tone Mapping (Off)")));
    for id in ["UrpTm_Neutral", "UrpTm_AgxBase", "UrpTm_AgxPunchy", "UrpTm_Aces"] { assert!(find_rect(&tree, id).is_none()); }
    assert!(handle_tool_command("UrpTm_Aces", &mut state, &mut app));
    assert_eq!(app.world.resource::<RenderPipelineAsset>().tonemap_mode, TonemapMode::Neutral);
    click(&mut input, "RenderPreviewUndo", &mut state, &mut app);
    assert!(viewport_environment(&state).tone_mapping);
    click(&mut input, "RenderPreviewRedo", &mut state, &mut app);
    assert!(!viewport_environment(&state).tone_mapping);

    click(&mut input, "PreviewBackgroundToggle", &mut state, &mut app);
    assert!(!viewport_environment(&state).background_enabled);
    assert_eq!(viewport_environment(&state).ibl_intensity, 0.25);
    click(&mut input, "CustomizeBackgroundGain", &mut state, &mut app);
    assert_eq!(background_intensity_override(&state), Some(0.25));
    click_in(&mut input, &lighting(&state, &app), "Slider_BackgroundGain", 0.25, &mut state, &mut app);
    assert!((viewport_environment(&state).sky_gain() - 4.0).abs() < 1e-4);
    assert!(apply_tool_slider("Slider_BackgroundGain", 0.0, &mut state, &mut app));
    assert!(apply_tool_slider("Slider_IblIntensity", 0.4, &mut state, &mut app));
    let expected = SceneEnvironment { background_enabled: false, background_intensity: Some(0.0), tone_mapping: false, ibl_intensity: 1.0, ..author };
    check_viewports(&state, &app, *app.world.resource::<RenderPipelineAsset>(), expected);
    assert_eq!(viewport_environment(&state).sky_gain(), 0.0);

    let other_scene = SceneEnvironment { background_intensity: Some(2.75), ibl_intensity: 0.5, ..author };
    set_scene_environment(&mut state, other_scene, 1.0);
    assert_eq!(viewport_environment(&state), expected);
    click(&mut input, "UseSceneBackgroundGain", &mut state, &mut app);
    check_gain_label(&narrow_tree(&state, &app), "Scene 2.75");
    click(&mut input, "RenderPreviewUndo", &mut state, &mut app);
    assert_eq!(viewport_environment(&state).background_intensity, Some(0.0));
    click(&mut input, "RenderPreviewRedo", &mut state, &mut app);

    let (mut reopened, mut next_app) = editor(fixture.path());
    set_scene_environment(&mut reopened, other_scene, 1.0);
    assert_eq!(viewport_environment(&reopened), SceneEnvironment { background_intensity: Some(2.75), ..expected });
    assert!(command(&mut reopened, &mut next_app, "UseSceneEnvironment"));
    assert_eq!(viewport_environment(&reopened), other_scene);
    assert!(command(&mut reopened, &mut next_app, "RenderPreviewUndo"));
    assert!(command(&mut reopened, &mut next_app, "ResetPostFxBtn"));
    assert_eq!(viewport_environment(&reopened), other_scene);
    let reset: Snapshot = ron::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(reset.environment_overrides, EnvironmentOverrides::default());
}

#[test]
fn legacy_preview_layout_leaves_background_and_tone_mapping_scene_authored() {
    let fixture = project();
    let old_environment = ron::to_string(&SceneEnvironment::default()).unwrap().replace("background_enabled:true,", "").replace("tone_mapping:true,", "");
    let pipeline = ron::to_string(&RenderPipelineAsset::default()).unwrap();
    let legacy = format!("(environment:{old_environment},fog_alpha:1.0,pipeline:{pipeline})");
    layout_file::write(fixture.path(), FILE, &legacy).unwrap();
    let (mut state, mut app) = editor(fixture.path());
    let authored = SceneEnvironment { background_enabled: false, background_intensity: Some(2.75), tone_mapping: false, ..Default::default() };
    set_scene_environment(&mut state, authored, 1.0);
    assert_eq!(viewport_environment(&state), authored);
    assert!(apply_tool_slider("Slider_ExposureEv", 0.75, &mut state, &mut app));
    let saved = fs::read_to_string(fixture.path().join(FILE)).unwrap();
    for field in ["background_enabled", "background_intensity", "tone_mapping"] { assert!(!saved.contains(field)); }
}
