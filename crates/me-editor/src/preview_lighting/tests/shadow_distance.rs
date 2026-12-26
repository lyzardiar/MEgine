use super::*;
use crate::tool_actions::{apply_tool_slider, handle_tool_command};
use me_ecs::Entity;
use me_render::{AuthoritativeScene, DirectionalLight, ExtractedScene, MeshRenderer, UrpQualityTier};

fn author_distance(app: &mut App, distance: f32) -> Entity {
    app.tick_edit_only();
    let sun = app.world.resource::<ExtractedScene>().dir_light.unwrap().source.unwrap();
    app.world.get_mut::<DirectionalLight>(sun).unwrap().shadow_distance = Some(distance);
    app.tick_edit_only();
    sun
}

fn assert_view_distance(state: &EditorState, app: &App, expected: Option<f32>) {
    for is_scene_view in [true, false] {
        let scene = crate::build_viewport_scene(app, state, is_scene_view, 1.0);
        assert_eq!(scene.dir_light.unwrap().shadow_distance, expected);
    }
}

fn assert_mesh_preview_distance(state: &EditorState, app: &App, expected: Option<f32>) {
    let scene = crate::viewport_scene::build_preview_scene(app, state, 1.0);
    let light = scene.dir_light.unwrap();
    assert_eq!(light.source, None);
    assert_eq!(light.shadow_distance, expected);
}

#[test]
fn shadow_distance_preview_survives_quality_and_undo_without_editing_the_scene() {
    let project = project();
    let (mut state, mut app) = editor(project.path());
    let history = app.world.resource::<TransactionLog>().undo_len();
    let initial = RenderPipelineAsset::default();
    app.tick_edit_only();
    assert_view_distance(&state, &app, None);
    assert_eq!(crate::build_viewport_scene(&app, &state, true, 1.0).pipeline.shadow_distance, initial.shadow_distance);
    let sun = author_distance(&mut app, 105.0);
    state.selected = Some(app.world.spawn(MeshRenderer::default()).id());
    assert_view_distance(&state, &app, Some(105.0));
    assert_mesh_preview_distance(&state, &app, None);

    begin(&mut state, &app, Gesture::Slider);
    assert!(apply_tool_slider("Slider_UrpShadowDist", 0.0, &mut state, &mut app));
    assert_view_distance(&state, &app, Some(0.0));
    assert!(finish(&mut state, &mut app, Gesture::Slider, false));
    assert_view_distance(&state, &app, Some(105.0));
    assert!(state.preview_lighting.undo.is_empty());

    begin(&mut state, &app, Gesture::Slider);
    assert!(apply_tool_slider("Slider_UrpShadowDist", 0.25, &mut state, &mut app));
    assert!(apply_tool_slider("Slider_UrpShadowDist", 0.0, &mut state, &mut app));
    assert!(finish(&mut state, &mut app, Gesture::Slider, true));
    assert_eq!(state.preview_lighting.undo.len(), 1);
    assert_eq!(*app.world.resource::<RenderPipelineAsset>(), initial);
    assert_mesh_preview_distance(&state, &app, Some(0.0));
    assert!(handle_tool_command("RenderPreviewUndo", &mut state, &mut app));
    assert_view_distance(&state, &app, Some(105.0));
    assert!(handle_tool_command("RenderPreviewRedo", &mut state, &mut app));
    assert_view_distance(&state, &app, Some(0.0));

    assert!(handle_tool_command("UrpTier_Low", &mut state, &mut app));
    assert_eq!(*app.world.resource::<RenderPipelineAsset>(), RenderPipelineAsset::from_tier(UrpQualityTier::Performant));
    assert_view_distance(&state, &app, Some(0.0));
    assert_eq!(author_distance(&mut app, 88.0), sun);
    assert_view_distance(&state, &app, Some(0.0));
    assert!(handle_tool_command("UseSceneShadowDistance", &mut state, &mut app));
    assert_view_distance(&state, &app, Some(88.0));
    assert_mesh_preview_distance(&state, &app, None);
    assert!(handle_tool_command("RenderPreviewUndo", &mut state, &mut app));
    assert_view_distance(&state, &app, Some(0.0));
    assert!(handle_tool_command("RenderPreviewRedo", &mut state, &mut app));
    assert_view_distance(&state, &app, Some(88.0));
    assert_eq!(app.world.get::<DirectionalLight>(sun).unwrap().shadow_distance, Some(88.0));
    assert_eq!(AuthoritativeScene::get(&app.world).dir_light.unwrap().shadow_distance, Some(88.0));
    assert_eq!(app.world.resource::<ExtractedScene>().dir_light.unwrap().shadow_distance, Some(88.0));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), history);
    assert!(!state.scene_dirty);
    let (reopened, mut next_app) = editor(project.path());
    author_distance(&mut next_app, 100.0);
    assert_view_distance(&reopened, &next_app, Some(100.0));
}

#[test]
fn legacy_saved_distance_overrides_only_when_it_differs_from_its_tier() {
    #[derive(Serialize)]
    struct LegacySnapshot {
        environment: SceneEnvironment,
        fog_alpha: f32,
        pipeline: RenderPipelineAsset,
        environment_override: bool,
    }
    let tier = RenderPipelineAsset::from_tier(UrpQualityTier::Balanced);
    for (saved, expected) in [(tier.shadow_distance, None), (42.0, None), (70.0, Some(70.0))] {
        let project = project();
        let legacy = LegacySnapshot {
            environment: SceneEnvironment { exposure_ev: 2.5, ..Default::default() },
            fog_alpha: 1.0,
            pipeline: RenderPipelineAsset { shadow_distance: saved, ..tier },
            environment_override: false,
        };
        layout_file::write(project.path(), FILE, &ron::to_string(&legacy).unwrap()).unwrap();
        let (mut state, mut app) = editor(project.path());
        author_distance(&mut app, 86.0);
        assert_eq!(*app.world.resource::<RenderPipelineAsset>(), tier);
        assert_eq!(shadow_distance_override(&state), expected);
        assert_eq!(viewport_environment(&state), SceneEnvironment::default());
        assert_view_distance(&state, &app, expected.or(Some(86.0)));

        assert!(apply_tool_slider("Slider_UrpShadowDist", tier.shadow_distance / MAX_SHADOW_DISTANCE, &mut state, &mut app));
        let (reopened, mut next_app) = editor(project.path());
        author_distance(&mut next_app, 91.0);
        assert_eq!(shadow_distance_override(&reopened), Some(tier.shadow_distance));
        assert_view_distance(&reopened, &next_app, Some(tier.shadow_distance));
    }
}
