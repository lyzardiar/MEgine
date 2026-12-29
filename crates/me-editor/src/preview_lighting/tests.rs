use super::*;
use std::fs;

use crate::{controls::EditorInputController, keyboard::EditorKeyInput, state::ColorTarget, workspace::find_rect};
use me_scene::TransactionLog;
use winit::{event::{ElementState, MouseButton}, keyboard::KeyCode};

fn project() -> me_project::StagingDir {
    let parent = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&parent).unwrap();
    me_project::StagingDir::new(&parent.canonicalize().unwrap()).unwrap()
}

fn editor(path: &std::path::Path) -> (EditorState, App) {
    let mut state = EditorState::for_project(path.into(), path.join("assets"));
    let mut app = crate::build_editor_app(true);
    restore(&mut state, &mut app);
    (state, app)
}

fn lighting(state: &EditorState, app: &App) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::lighting_panel::build_lighting_panel(&mut tree, app, state, 460.0, 740.0);
    tree.set_root(root);
    tree.compute_layout(460.0, 740.0);
    tree
}

fn point(tree: &UiTree, id: &str, fraction: f32) -> [f32; 2] {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    [rect.x + rect.width * fraction, rect.y + rect.height * 0.5]
}

fn move_to(input: &mut EditorInputController, tree: &UiTree, [x, y]: [f32; 2], state: &mut EditorState, app: &mut App) {
    input.handle_cursor_moved(x, y, Some(tree), state, app);
}

fn click(input: &mut EditorInputController, id: &str, state: &mut EditorState, app: &mut App) {
    click_in(input, &lighting(state, app), id, 0.5, state, app);
}

fn click_in(input: &mut EditorInputController, tree: &UiTree, id: &str, fraction: f32, state: &mut EditorState, app: &mut App) {
    let [x, y] = point(tree, id, fraction);
    assert_eq!(crate::controls::hover_name(tree, x, y), id);
    move_to(input, tree, [x, y], state, app);
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, tree, state, app, None);
    }
}

mod post_fx_history;
mod shadow_distance;
mod shadows;

#[test]
fn render_preview_and_dock_limit_reads_and_replace_only_their_own_files() {
    let project = project();
    let root = project.path();
    let (mut state, mut app) = editor(root);
    let shared = root.join("shared");
    let dock = "Library/EditorLayouts/custom.ron";
    fs::create_dir_all(root.join("Library/EditorLayouts")).unwrap();
    fs::write(&shared, vec![b'a'; MAX_BYTES as usize + 1]).unwrap();
    fs::hard_link(&shared, root.join(FILE)).unwrap();
    fs::hard_link(&shared, root.join(dock)).unwrap();
    assert_eq!(layout_file::read(root, FILE, MAX_BYTES).unwrap_err().kind(), io::ErrorKind::InvalidData);
    assert!(layout_file::write(root, "Library/EditorLayouts/../../shared", "oops").is_err());
    change(&mut state, &mut app, |state, _| state.tools.fog_enabled = !state.tools.fog_enabled);
    let snapshot = Snapshot::capture(&state, &app);
    assert!(snapshot.environment_overrides.fog_enabled.is_some());
    state.save_custom_layout();
    assert_eq!(fs::read(&shared).unwrap(), vec![b'a'; MAX_BYTES as usize + 1]);
    let (reopened, next_app) = editor(root);
    assert_eq!(Snapshot::capture(&reopened, &next_app), snapshot);
    assert!(matches!(reopened.layout, crate::state::EditorLayout::Custom));
}

#[test]
fn render_preview_lighting_pointer_history_and_reopen() {
    let project = project();
    let path = project.path().join(FILE);
    let (mut state, mut app) = editor(project.path());
    let mut input = EditorInputController::default();
    let original = viewport_environment(&state);
    let history = app.world.resource::<TransactionLog>().undo_len();
    state.scene_dirty = false;

    click(&mut input, "LightFogToggle", &mut state, &mut app);
    assert_ne!(state.tools.fog_enabled, original.fog_enabled);
    let toggled = fs::read(&path).unwrap();
    let tree = lighting(&state, &app);
    move_to(&mut input, &tree, point(&tree, "Slider_FogDensity", 0.45), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    move_to(&mut input, &tree, point(&tree, "Slider_FogDensity", 0.8), &mut state, &mut app);

    let dragged = state.tools.fog_density;
    assert_ne!(dragged, original.fog_density);
    assert_eq!(fs::read(&path).unwrap(), toggled);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(state.preview_lighting.undo.len(), 2);
    assert_ne!(fs::read(&path).unwrap(), toggled);

    click(&mut input, "RenderPreviewUndo", &mut state, &mut app);
    assert_eq!(state.tools.fog_density, original.fog_density);
    assert_eq!(fs::read(&path).unwrap(), toggled);
    click(&mut input, "RenderPreviewRedo", &mut state, &mut app);
    assert_eq!(state.tools.fog_density, dragged);

    let tree = lighting(&state, &app);
    move_to(&mut input, &tree, point(&tree, "Slider_FogDensity", 0.2), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    input.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(state.tools.fog_density, dragged);
    assert_eq!(state.preview_lighting.undo.len(), 2);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);

    let (mut reopened, mut next_app) = editor(project.path());
    assert_eq!(Snapshot::capture(&reopened, &next_app), Snapshot::capture(&state, &app));
    assert!(reopened.preview_lighting.undo.is_empty());
    reopened.new_2d_scene(&mut next_app);
    assert_eq!(reopened.tools.fog_density, dragged);
}

#[test]
fn render_preview_fog_color_and_cas_keep_scene_clean_and_share_history() {
    let project = project();
    let (mut state, mut app) = editor(project.path());
    let path = project.path().join(FILE);
    state.scene_dirty = false;

    assert!(crate::tool_actions::handle_tool_command("OpenColor_Fog", &mut state, &mut app));
    assert!(matches!(state.color_target, Some(ColorTarget::FogColor)));
    crate::color_picker::begin_input_color_drag(&app, &mut state);
    crate::color_picker::apply_color(&mut app, &mut state, [0.1, 0.3, 0.6, 1.0]);
    assert!(!path.exists());
    let color = [0.2, 0.4, 0.7, 1.0];
    crate::color_picker::apply_color(&mut app, &mut state, color);
    assert!(crate::color_picker::finish_input_color_drag(&mut app, &mut state, true));
    assert_eq!(state.preview_lighting.undo.len(), 1);

    assert!(crate::tool_actions::handle_tool_command("UrpUpscale_Linear", &mut state, &mut app));
    assert!(crate::tool_actions::handle_tool_command("UrpTm_Neutral", &mut state, &mut app));
    assert!(crate::tool_actions::apply_tool_slider("Slider_UrpCasSharp", 0.75, &mut state, &mut app));
    assert!(crate::tool_actions::apply_tool_slider("Slider_UrpCasSharp", 0.0, &mut state, &mut app));
    let current = Snapshot::capture(&state, &app);
    assert_eq!(current.pipeline.upscaling_filter, me_render::UpscalingFilter::Bilinear);
    assert_eq!(current.pipeline.tonemap_mode, me_render::TonemapMode::Neutral);
    assert_eq!(current.pipeline.cas_sharpness, 0.0);
    assert_eq!(state.tools.fog_color, color);

    assert!(crate::tool_actions::handle_tool_command("RenderPreviewUndo", &mut state, &mut app));
    assert_eq!(app.world.resource::<RenderPipelineAsset>().cas_sharpness, 0.75);
    assert!(crate::tool_actions::handle_tool_command("RenderPreviewRedo", &mut state, &mut app));
    let (reopened, next_app) = editor(project.path());
    assert_eq!(Snapshot::capture(&reopened, &next_app), current);
    assert!(!state.scene_dirty);
}

fn click_settings(input: &mut EditorInputController, id: &str, fraction: f32, state: &mut EditorState, app: &mut App) {
    let mut tree = UiTree::new();
    let root = tree.spawn("TestWorkspace", me_ui::WidgetKind::Panel, me_ui::UiStyle::default());
    tree.set_root(root);
    crate::modal_windows::attach_active_modal(&mut tree, root, app, state, 1000.0, 700.0);
    tree.compute_layout(1000.0, 700.0);
    click_in(input, &tree, id, fraction, state, app);
}

fn check_viewports(state: &EditorState, app: &App, pipeline: RenderPipelineAsset, environment: SceneEnvironment) {
    for is_scene_view in [true, false] {
        let view = crate::build_viewport_scene(app, state, is_scene_view, 16.0 / 9.0);
        assert_eq!(view.active_camera.is_some(), !is_scene_view);
        assert_eq!(view.pipeline, pipeline);
        assert_eq!(view.env, environment);
    }
}

#[test]
fn quality_settings_pointer_changes_reach_scene_and_game_in_edit_and_play() {
    use crate::state::SettingsCategory;
    use me_render::{AnisotropicMode, UrpQualityTier};

    let project = project();
    let (mut state, mut app) = editor(project.path());
    let mut input = EditorInputController::default();
    let environment = SceneEnvironment::default();
    app.tick_edit_only();
    let history = app.world.resource::<TransactionLog>().undo_len();

    state.settings_category = SettingsCategory::TagsLayers;
    assert!(crate::tool_actions::handle_tool_command("OpenProjectSettingsBtn", &mut state, &mut app));
    click_settings(&mut input, "SettingsCat_Quality", 0.5, &mut state, &mut app);
    assert_eq!(state.settings_category, SettingsCategory::QualityUrp);

    for (id, tier) in [
        ("UrpTier_Low", UrpQualityTier::Performant),
        ("UrpTier_Med", UrpQualityTier::Balanced),
        ("UrpTier_High", UrpQualityTier::HighFidelity),
        ("UrpTier_Ultra", UrpQualityTier::Ultra),
    ] {
        click_settings(&mut input, id, 0.5, &mut state, &mut app);
        check_viewports(&state, &app, RenderPipelineAsset::from_tier(tier), environment);
    }
    click_settings(&mut input, "Slider_UrpRenderScale", 0.25, &mut state, &mut app);
    let mut expected = RenderPipelineAsset { render_scale: 0.875, ..Default::default() };
    // The slider's pointer coordinate is derived from the computed layout.
    let edited_scale = app.world.resource::<RenderPipelineAsset>().render_scale;
    assert!((edited_scale - expected.render_scale).abs() < 1e-5);
    expected.render_scale = edited_scale;
    check_viewports(&state, &app, expected, environment);

    click_settings(&mut input, "CloseModalBtn", 0.5, &mut state, &mut app);
    state.enter_play_mode_with(&mut app, |_, _, _| Ok(()));
    assert!(state.is_playing);
    check_viewports(&state, &app, expected, environment);
    assert!(crate::tool_actions::handle_tool_command("OpenProjectSettingsBtn", &mut state, &mut app));
    click_settings(&mut input, "UrpAniso_8x", 0.5, &mut state, &mut app);
    expected.anisotropic_filtering = AnisotropicMode::PerTexture8x;
    check_viewports(&state, &app, expected, environment);

    click_settings(&mut input, "CloseModalBtn", 0.5, &mut state, &mut app);
    state.exit_play_mode(&mut app);
    assert!(!state.is_playing);
    check_viewports(&state, &app, expected, environment);
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);
    let (reopened, next_app) = editor(project.path());
    let persisted = Snapshot::capture(&reopened, &next_app);
    assert_eq!(persisted.pipeline, expected);
    assert_eq!(persisted.environment_overrides, EnvironmentOverrides::default());
}

fn switch_example_environment(state: &mut EditorState, app: &mut App, title: &str, exposure_ev: f32, emissive_scale: f32) -> SceneEnvironment {
    let environment = SceneEnvironment {
        exposure_ev,
        emissive_scale,
        fog_enabled: true,
        fog_density: 0.045,
        ..Default::default()
    };
    state.apply_loaded_orca_scene(app, crate::asset_import::LoadedOrcaScene {
        source_path: state.assets_root.join("scenes").join(format!("{title}.mscene")),
        title: title.into(),
        count: 0,
        total_tris: 0,
        point_light_count: 0,
        cam_pos: me_base::Vec3::new(0.6, 2.2, 5.2),
        cam_rot: me_base::Quat::IDENTITY,
        cam_fov: 55.0,
        environment,
        fog_alpha: 1.0,
        environment_hdr: Default::default(),
        hdr_warning: None,
        load_ms: 0.0,
        first_mesh_name: None,
        assets_dir: state.assets_root.clone(),
    });
    app.tick_edit_only();
    environment
}

#[test]
fn legacy_hdr_fallback_warns_and_preserves_scene_lighting() {
    let project = project();
    let (mut state, mut app) = editor(project.path());
    let scenes = project.path().join("scenes");
    fs::create_dir(&scenes).unwrap();
    let scene = scenes.join("Fallback.mscene");
    let gpu = me_gpu::GpuDevice::new_headless(Default::default()).unwrap();
    let mut renderer = me_render::SceneRenderer::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    let revision = |renderer: &me_render::SceneRenderer| renderer.static_preview_resources(0, [0.0; 4]).unwrap()[1];
    fs::write(project.path().join("invalid.hdr"), b"invalid HDR").unwrap();
    assert!(slider(&mut state, &mut app, "Slider_ExposureEv", 0.75));
    for (i, texture) in ["missing.hdr", "invalid.hdr"].into_iter().enumerate() {
        fs::write(&scene, format!(r#"{{"world":{{"entities":[{{"name":"Environment","components":{{"EnvironmentLight":{{"texture":"{texture}","ambient_intensity":0.25,"emissive_scale":0.375}}}}}}]}}}}"#)).unwrap();
        state.try_load_mscene_path_into_viewport(&scene, &mut app, Some(&mut renderer)).unwrap();
        let settings = viewport_environment(&state);
        assert_eq!((settings.ambient_intensity, settings.emissive_scale, settings.exposure_ev), (0.25, 0.375, 1.5));
        assert!(state.console_logs.iter().any(|entry| entry.level == "WARN" && entry.message.contains(texture)));
        assert_eq!(revision(&renderer), i as u64 + 1);
    }
    fs::write(&scene, r#"{"world":{"entities":[]}}"#).unwrap();
    state.try_load_mscene_path_into_viewport(&scene, &mut app, Some(&mut renderer)).unwrap();
    assert_eq!(viewport_environment(&state), SceneEnvironment { exposure_ev: 1.5, ..Default::default() });
    assert_eq!(revision(&renderer), 3);
}

#[test]
fn quality_only_preference_keeps_each_scene_environment_and_undo_returns_to_current_scene() {
    use me_render::UrpQualityTier;

    let project = project();
    let (mut state, mut app) = editor(project.path());
    let first = switch_example_environment(&mut state, &mut app, "Courtyard", 0.4, 1.0);
    assert!(crate::tool_actions::handle_tool_command("UrpTier_Low", &mut state, &mut app));
    let quality = RenderPipelineAsset::from_tier(UrpQualityTier::Performant);
    check_viewports(&state, &app, quality, first);
    let saved_path = project.path().join(FILE);
    let saved = fs::read(&saved_path).unwrap();
    let second = switch_example_environment(&mut state, &mut app, "Interior", 1.6, 1.25);
    check_viewports(&state, &app, quality, second);
    assert_eq!(fs::read(&saved_path).unwrap(), saved);

    let (mut reopened, mut next_app) = editor(project.path());
    switch_example_environment(&mut reopened, &mut next_app, "Interior", 1.6, 1.25);
    check_viewports(&reopened, &next_app, quality, second);
    click(&mut EditorInputController::default(), "LightFogToggle", &mut reopened, &mut next_app);
    let saved_override = fs::read_to_string(&saved_path).unwrap();
    assert!(!saved_override.contains("emissive_scale"));
    let override_env = SceneEnvironment { fog_enabled: false, ..first };
    switch_example_environment(&mut reopened, &mut next_app, "Courtyard", 0.4, 1.0);
    check_viewports(&reopened, &next_app, quality, override_env);
    assert!(command(&mut reopened, &mut next_app, "RenderPreviewUndo"));
    check_viewports(&reopened, &next_app, quality, first);
    assert!(command(&mut reopened, &mut next_app, "RenderPreviewRedo"));
    check_viewports(&reopened, &next_app, quality, override_env);
    assert!(command(&mut reopened, &mut next_app, "RenderPreviewUndo"));
    reopened.new_2d_scene(&mut next_app);
    check_viewports(&reopened, &next_app, quality, SceneEnvironment::default());
    assert_eq!(Snapshot::capture(&reopened, &next_app).environment_overrides, EnvironmentOverrides::default());
    assert_eq!(*next_app.world.resource::<RenderPipelineAsset>(), quality);
}

#[test]
fn legacy_render_preview_file_preserves_its_environment_override() {
    #[derive(Serialize)]
    struct LegacySnapshot {
        environment: SceneEnvironment,
        fog_alpha: f32,
        pipeline: RenderPipelineAsset,
    }

    let project = project();
    let path = project.path();
    let legacy = LegacySnapshot {
        environment: SceneEnvironment { exposure_ev: 1.2, ..Default::default() },
        fog_alpha: 1.0,
        pipeline: RenderPipelineAsset::from_tier(me_render::UrpQualityTier::Balanced),
    };
    layout_file::write(path, FILE, &ron::to_string(&legacy).unwrap()).unwrap();
    let (mut state, mut app) = editor(path);
    switch_example_environment(&mut state, &mut app, "Interior", 1.6, 1.25);
    check_viewports(&state, &app, legacy.pipeline, SceneEnvironment { emissive_scale: 1.25, ..legacy.environment });
}

#[test]
fn exposure_preview_follows_disk_scene_environment_and_preserves_authoring_files() {
    let project = project();
    let root = project.path();
    let (mut state, mut app) = editor(root);
    let mut fixtures = Vec::new();
    for (folder, environment) in [
        ("Courtyard", "(exposure_ev: 0.5, ibl_intensity: 0.25, fog_density: 0.04, ssao_enabled: false)"),
        ("Interior", "(exposure_ev: -0.25, ibl_intensity: 1.5, fog_density: 0.12, ssao_enabled: true)"),
    ] {
        let relative = format!("{folder}/Scene.mscene.ron");
        let scene = state.assets_root.join(&relative);
        let settings = scene.parent().unwrap().join(me_project::PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(&settings, environment).unwrap();
        crate::scene_document::save_scene_document(&scene, &relative, &crate::canvas_ops::new_2d_template()).unwrap();
        let authored = [&scene, &me_asset::AssetMeta::sidecar_path(&scene), &settings].map(|path| (path.to_path_buf(), fs::read(path).unwrap()));
        fixtures.push((scene, authored));
    }
    state.try_load_mscene_path_into_viewport(&fixtures[0].0, &mut app, None).unwrap();
    assert_eq!(viewport_environment(&state).exposure_ev, 0.5);
    assert!(slider(&mut state, &mut app, "Slider_ExposureEv", 0.75));
    let layout = root.join(FILE);
    let preview = fs::read_to_string(&layout).unwrap();
    let saved: Snapshot = ron::from_str(&preview).unwrap();
    assert_eq!(saved.environment_overrides, EnvironmentOverrides { exposure_ev: Some(1.5), ..Default::default() });
    assert!(!preview.contains("ibl_intensity") && !preview.contains("fog_density") && !preview.contains("ssao_enabled"));

    state.try_load_mscene_path_into_viewport(&fixtures[1].0, &mut app, None).unwrap();
    let interior = SceneEnvironment { exposure_ev: -0.25, ibl_intensity: 1.5, fog_density: 0.12, ssao_enabled: true, ..Default::default() };
    let overridden = SceneEnvironment { exposure_ev: 1.5, ..interior };
    assert_eq!(viewport_environment(&state), overridden);
    assert_eq!(fs::read_to_string(&layout).unwrap(), preview);
    assert!(command(&mut state, &mut app, "RenderPreviewUndo"));
    assert_eq!(viewport_environment(&state), interior);
    assert!(command(&mut state, &mut app, "RenderPreviewRedo"));
    assert_eq!(viewport_environment(&state), overridden);
    assert_eq!(fs::read_to_string(&layout).unwrap(), preview);

    let (mut reopened, mut next_app) = editor(root);
    reopened.try_load_mscene_path_into_viewport(&fixtures[1].0, &mut next_app, None).unwrap();
    assert_eq!(viewport_environment(&reopened), overridden);
    assert!(slider(&mut reopened, &mut next_app, "Slider_UrpShadowDist", 0.25));
    let mut input = EditorInputController::default();
    click(&mut input, "UseSceneEnvironment", &mut reopened, &mut next_app);
    assert_eq!(viewport_environment(&reopened), interior);
    assert!(find_rect(&lighting(&reopened, &next_app), "UseSceneEnvironment").is_none());
    assert!(command(&mut reopened, &mut next_app, "RenderPreviewUndo"));
    assert_eq!(viewport_environment(&reopened), overridden);
    assert!(command(&mut reopened, &mut next_app, "RenderPreviewRedo"));
    assert_eq!(viewport_environment(&reopened), interior);
    assert_eq!(shadow_distance_override(&reopened), Some(40.0));
    let reset: Snapshot = ron::from_str(&fs::read_to_string(&layout).unwrap()).unwrap();
    assert_eq!(reset.environment_overrides, EnvironmentOverrides::default());
    let (mut reopened, mut next_app) = editor(root);
    reopened.try_load_mscene_path_into_viewport(&fixtures[1].0, &mut next_app, None).unwrap();
    assert_eq!(viewport_environment(&reopened), interior);
    assert_eq!(Snapshot::capture(&reopened, &next_app), reset);
    assert!(!reopened.scene_dirty);
    for (_, authored) in fixtures {
        for (path, bytes) in authored { assert_eq!(fs::read(path).unwrap(), bytes); }
    }
}

#[test]
fn failed_hdr_undo_and_redo_preserve_other_preview_history() {
    let project = project();
    let (mut state, mut app) = editor(project.path());
    let gpu = me_gpu::GpuDevice::new_headless(Default::default()).unwrap();
    let mut renderer = me_render::SceneRenderer::new(gpu, me_gpu::wgpu::TextureFormat::Rgba8UnormSrgb);
    let removed = project.path().join("removed.hdr");
    let valid = project.path().join("valid.hdr");
    let header = b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n";
    let replace_removed = || fs::write(&removed, [header.as_slice(), &[0x20, 0x40, 0x80, 0x81]].concat()).unwrap();
    replace_removed();
    fs::write(&valid, [header.as_slice(), &[0x80, 0x40, 0x20, 0x81]].concat()).unwrap();
    let scene_exposure = viewport_environment(&state).exposure_ev;

    state.open_asset(&removed, &mut app, Some(&mut renderer));
    assert_eq!(hdr_override(&state), Some(removed.as_path()));
    assert!(slider(&mut state, &mut app, "Slider_ExposureEv", 0.75));
    state.open_asset(&valid, &mut app, Some(&mut renderer));
    assert_eq!(hdr_override(&state), Some(valid.as_path()));
    fs::remove_file(&removed).unwrap();
    assert!(command(&mut state, &mut app, "RenderPreviewUndo"));
    state.sync_environment_hdr(&mut renderer);
    assert_eq!(hdr_override(&state), None);
    assert_eq!(viewport_environment(&state).exposure_ev, 1.5);
    assert!(command(&mut state, &mut app, "RenderPreviewUndo"));
    assert_eq!(viewport_environment(&state).exposure_ev, scene_exposure);
    assert!(state.preview_lighting.undo.is_empty());
    assert!(command(&mut state, &mut app, "RenderPreviewRedo"));
    assert_eq!(viewport_environment(&state).exposure_ev, 1.5);
    assert!(command(&mut state, &mut app, "RenderPreviewRedo"));
    state.sync_environment_hdr(&mut renderer);
    assert_eq!(hdr_override(&state), Some(valid.as_path()));

    replace_removed();
    state.open_asset(&removed, &mut app, Some(&mut renderer));
    assert_eq!(hdr_override(&state), Some(removed.as_path()));
    assert!(command(&mut state, &mut app, "RenderPreviewUndo"));
    state.sync_environment_hdr(&mut renderer);
    fs::remove_file(&removed).unwrap();
    assert!(command(&mut state, &mut app, "RenderPreviewRedo"));
    state.sync_environment_hdr(&mut renderer);
    assert_eq!(hdr_override(&state), None);
    assert!(command(&mut state, &mut app, "RenderPreviewUndo"));
    state.sync_environment_hdr(&mut renderer);
    assert_eq!(hdr_override(&state), Some(valid.as_path()));
    assert!(command(&mut state, &mut app, "RenderPreviewRedo"));
    assert_eq!(hdr_override(&state), None);
    state.sync_environment_hdr(&mut renderer);
    assert_eq!(viewport_environment(&state).exposure_ev, 1.5);
}

#[test]
fn restored_preview_overrides_clear_to_the_default_scene_environment() {
    let project = project();
    let (mut state, mut app) = editor(project.path());
    let original = viewport_environment(&state);
    assert!(slider(&mut state, &mut app, "Slider_ExposureEv", 0.75));
    let overridden = SceneEnvironment { exposure_ev: 1.5, ..original };

    let (mut reopened, mut next_app) = editor(project.path());
    assert_eq!(viewport_environment(&reopened), overridden);
    assert!(command(&mut reopened, &mut next_app, "UseSceneEnvironment"));
    assert_eq!(viewport_environment(&reopened), original);
    assert!(command(&mut reopened, &mut next_app, "RenderPreviewUndo"));
    assert_eq!(viewport_environment(&reopened), overridden);
    assert!(command(&mut reopened, &mut next_app, "RenderPreviewRedo"));
    assert_eq!(viewport_environment(&reopened), original);

    let (reopened, _) = editor(project.path());
    assert_eq!(viewport_environment(&reopened), original);
}
