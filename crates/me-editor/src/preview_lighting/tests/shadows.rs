use super::*;
use me_project::{PROJECT_ENVIRONMENT_SETTINGS_REL_PATH, PROJECT_FILE, ProjectEnvironmentSettings};
use me_render::ShadowResolution;

const SOFTNESS: &str = "Slider_UrpShadowSoftness";
const SAVED: &str = "(main_light_shadows: Some((resolution: 1024, soft_shadows: true, softness: 1.3)), exposure_ev: 1.5)";
const EXTERNAL: &str = "(main_light_shadows: Some((resolution: 4096, soft_shadows: false, softness: 0.8)), exposure_ev: 2.5)";

fn owned_project() -> me_project::StagingDir {
    let project = project();
    let root = project.path();
    fs::create_dir(root.join("assets")).unwrap();
    fs::write(root.join(PROJECT_FILE), r#"(schema_version:1,name:"Test",engine_version:"2.0.0",startup_scene:"assets/Main.mscene.ron")"#).unwrap();
    project
}

fn write_project_shadows(root: &Path, source: &str) -> PathBuf {
    let path = root.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, source).unwrap();
    path
}

fn assert_shadows(app: &App, resolution: u32, enabled: bool, softness: f32) {
    let pipeline = app.world.resource::<RenderPipelineAsset>();
    assert_eq!(pipeline.main_light_shadow_resolution.size(), resolution);
    assert_eq!(pipeline.soft_shadows, enabled);
    assert!((pipeline.shadow_softness - softness).abs() < 1e-6);
}

#[test]
fn project_shadows_bind_without_local_layout_and_migrate_legacy_softness() {
    let project = owned_project();
    let root = project.path();
    let settings = write_project_shadows(root, SAVED);
    let layout = root.join(FILE);
    let (state, app) = editor(root);
    assert_shadows(&app, 1024, true, 1.3);
    assert_eq!(project_shadow_status(&state, &app), ("Project", true, true));
    assert!(!layout.exists());

    fs::create_dir_all(layout.parent().unwrap()).unwrap();
    fs::write(&layout, "corrupt").unwrap();
    let (_, app) = editor(root);
    assert_shadows(&app, 1024, true, 1.3);
    assert_eq!(fs::read_to_string(&layout).unwrap(), "corrupt");

    #[derive(Serialize)]
    struct OldPreview {
        environment_overrides: EnvironmentOverrides,
        pipeline: RenderPipelineAsset,
        shadow_distance: PreviewShadowDistance,
    }
    let old = OldPreview {
        environment_overrides: EnvironmentOverrides { fog_enabled: Some(true), ..Default::default() },
        pipeline: RenderPipelineAsset { render_scale: 0.75, shadow_softness: 0.1, ..Default::default() },
        shadow_distance: PreviewShadowDistance::Override(61.0),
    };
    fs::write(&layout, ron::to_string(&old).unwrap()).unwrap();
    let (mut state, mut app) = editor(root);
    assert_shadows(&app, 1024, true, 0.2);
    assert_eq!(app.world.resource::<RenderPipelineAsset>().render_scale, 0.75);
    assert!(state.tools.fog_enabled);
    assert_eq!(shadow_distance_override(&state), Some(61.0));
    assert!(slider(&mut state, &mut app, SOFTNESS, 1.0));
    let (_, app) = editor(root);
    assert_shadows(&app, 1024, true, 2.0);
    assert_eq!(fs::read_to_string(settings).unwrap(), SAVED);
}

#[test]
fn project_shadows_gesture_history_preserves_other_fields_and_rebases_tier() {
    let project = owned_project();
    let root = project.path();
    let settings = write_project_shadows(root, SAVED);
    let layout = root.join(FILE);
    let (mut state, mut app) = editor(root);
    begin(&mut state, &app, Gesture::Slider);
    assert!(slider(&mut state, &mut app, SOFTNESS, 1.0));
    assert_shadows(&app, 1024, true, 2.0);
    assert_eq!(project_shadow_status(&state, &app), ("Local preview", false, false));
    assert!(command(&mut state, &mut app, "SaveProjectShadows"));
    assert!(command(&mut state, &mut app, "ReloadProjectShadows"));
    assert!(!layout.exists());
    assert!(finish(&mut state, &mut app, Gesture::Slider, false));
    assert_shadows(&app, 1024, true, 1.3);
    assert!(state.preview_lighting.undo.is_empty());

    begin(&mut state, &app, Gesture::Slider);
    assert!(slider(&mut state, &mut app, SOFTNESS, 0.5));
    assert!(slider(&mut state, &mut app, SOFTNESS, 1.0));
    assert!(finish(&mut state, &mut app, Gesture::Slider, true));
    assert_eq!(state.preview_lighting.undo.len(), 1);
    let pipeline = RenderPipelineAsset { main_light_shadow_resolution: ShadowResolution::Res2048, ..*app.world.resource::<RenderPipelineAsset>() };
    set_pipeline(&mut state, &mut app, pipeline, false);
    state.new_2d_scene(&mut app);
    assert_shadows(&app, 2048, true, 2.0);
    assert!(command(&mut state, &mut app, "RenderPreviewUndo"));
    assert_shadows(&app, 1024, true, 2.0);
    assert!(command(&mut state, &mut app, "RenderPreviewRedo"));
    assert_shadows(&app, 2048, true, 2.0);

    let tier = RenderPipelineAsset::from_tier(UrpQualityTier::Ultra);
    set_pipeline(&mut state, &mut app, tier, true);
    assert_shadows(&app, 1024, true, 1.3);
    assert!(command(&mut state, &mut app, "RenderPreviewUndo"));
    assert_shadows(&app, 2048, true, 2.0);
    assert_eq!(fs::read_to_string(settings).unwrap(), SAVED);
}

#[test]
fn project_shadows_save_missing_and_reject_stale_until_reload() {
    let project = owned_project();
    let root = project.path();
    let (mut state, mut app) = editor(root);
    let tier = RenderPipelineAsset::from_tier(UrpQualityTier::Performant);
    set_pipeline(&mut state, &mut app, tier, true);
    assert_eq!(project_shadow_status(&state, &app), ("Follow tier", true, true));
    assert_shadows(&app, 1024, false, 0.45);
    assert!(slider(&mut state, &mut app, SOFTNESS, 1.0));
    state.is_playing = true;
    assert!(command(&mut state, &mut app, "SaveProjectShadows"));
    let settings = root.join(PROJECT_ENVIRONMENT_SETTINGS_REL_PATH);
    assert!(!settings.exists());
    state.is_playing = false;

    assert!(command(&mut state, &mut app, "SaveProjectShadows"));
    assert_eq!(project_shadow_status(&state, &app), ("Project", true, true));
    assert_eq!(state.preview_lighting.shadow_overrides, Default::default());
    let saved = fs::read(&settings).unwrap();
    let shadows = ProjectEnvironmentSettings::from_ron_bytes(&saved).unwrap().main_light_shadows.unwrap();
    assert_eq!((shadows.resolution, shadows.soft_shadows, shadows.softness), (1024, false, 2.0));

    fs::write(&settings, EXTERNAL).unwrap();
    assert!(slider(&mut state, &mut app, "Slider_UrpRenderScale", 0.5));
    assert!(slider(&mut state, &mut app, "Slider_UrpShadowDist", 0.25));
    assert!(slider(&mut state, &mut app, SOFTNESS, 0.0));
    assert!(command(&mut state, &mut app, "SaveProjectShadows"));
    assert_eq!(project_shadow_status(&state, &app), ("Reload needed", false, true));
    assert_eq!(fs::read_to_string(&settings).unwrap(), EXTERNAL);
    assert_shadows(&app, 1024, false, 0.2);
    fs::write(&settings, &saved).unwrap();
    assert!(command(&mut state, &mut app, "SaveProjectShadows"));
    assert_eq!(fs::read(&settings).unwrap(), saved);

    fs::write(&settings, EXTERNAL).unwrap();
    assert!(command(&mut state, &mut app, "ReloadProjectShadows"));
    assert_shadows(&app, 4096, false, 0.8);
    assert_eq!(app.world.resource::<RenderPipelineAsset>().render_scale, 1.25);
    assert_eq!(shadow_distance_override(&state), Some(40.0));
    assert!(command(&mut state, &mut app, "RenderPreviewUndo"));
    assert_shadows(&app, 4096, false, 0.2);
    assert!(command(&mut state, &mut app, "SaveProjectShadows"));
    let reloaded = ProjectEnvironmentSettings::load(root).unwrap();
    assert_eq!(reloaded.exposure_ev, 2.5);
    let (state, app) = editor(root);
    assert_shadows(&app, 4096, false, 0.2);
    assert_eq!(app.world.resource::<RenderPipelineAsset>().render_scale, 1.25);
    assert_eq!(shadow_distance_override(&state), Some(40.0));
}

#[test]
fn project_shadows_are_read_only_without_project_ownership() {
    let project = project();
    let root = project.path();
    let settings = write_project_shadows(root, SAVED);
    let (mut state, mut app) = editor(root);
    assert_shadows(&app, 1024, true, 1.3);
    assert_eq!(project_shadow_status(&state, &app), ("Read only", false, true));
    assert!(slider(&mut state, &mut app, SOFTNESS, 0.0));
    assert!(command(&mut state, &mut app, "SaveProjectShadows"));
    assert_shadows(&app, 1024, true, 0.2);
    assert_eq!(fs::read_to_string(&settings).unwrap(), SAVED);
}
