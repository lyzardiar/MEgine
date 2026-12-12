use super::*;
use crate::control_actions::handle_unity_command;
use crate::state::{ColorTarget, OpenMenu};
use me_ecs::{ParentEntity, SceneActive};
use me_render::{CameraTargetTexture, VirtualCamera2D};

#[test]
fn environment_clear_edits_the_screen_camera_and_never_retargets_an_open_picker() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);

    let camera = find_main_camera(&app).expect("default screen camera");
    let original = app.world.get::<Camera3D>(camera).unwrap().clear_color;
    app.world.entity_mut(camera).insert(CameraTargetTexture::default());
    let virtual_camera = app.world.spawn((Camera3D::default(), WorldTransform::IDENTITY, VirtualCamera2D::default())).id();
    let parent = app.world.spawn(SceneActive(false)).id();
    let inactive = app.world.spawn((Camera3D::default(), WorldTransform::IDENTITY, ParentEntity(parent))).id();
    app.tick_edit_only();
    assert_eq!(find_main_camera(&app), None);
    let mut tree = UiTree::new();
    build_lighting_panel(&mut tree, &app, &state, 280.0, 400.0);
    assert!(tree.iter().any(|(_, node)| node.name == "SkyColorUnavailable"));
    assert!(!tree.iter().any(|(_, node)| node.name == "OpenColor_Sky"));

    let screen = app.world.spawn((Camera3D::default(), WorldTransform::IDENTITY)).id();
    app.tick_edit_only();
    assert_eq!(app.world.resource::<ExtractedScene>().active_camera, Some(screen));
    assert!(handle_unity_command("OpenColor_Sky", &mut state, &mut app, None));
    assert_eq!(state.open_menu, OpenMenu::ColorPicker);
    assert_eq!(state.color_target, Some(ColorTarget::SkyColor(screen)));
    let replacement = [0.25, 0.5, 0.75, 1.0];
    crate::color_picker::apply_color(&mut app, &mut state, replacement);
    assert_eq!(app.world.resource::<ExtractedScene>().camera.clear_color, replacement);
    assert_eq!(app.world.get::<Camera3D>(camera).unwrap().clear_color, original);
    assert_eq!(app.world.get::<Camera3D>(virtual_camera).unwrap().clear_color, Camera3D::default().clear_color);
    assert_eq!(app.world.get::<Camera3D>(inactive).unwrap().clear_color, Camera3D::default().clear_color);

    app.world.entity_mut(screen).insert(CameraTargetTexture::default());
    let next = app.world.spawn((Camera3D::default(), WorldTransform::IDENTITY)).id();
    app.tick_edit_only();
    assert_eq!(app.world.resource::<ExtractedScene>().active_camera, Some(next));
    assert_eq!(find_main_camera(&app), Some(next));
    crate::color_picker::apply_color(&mut app, &mut state, [1.0; 4]);
    assert_eq!(app.world.get::<Camera3D>(next).unwrap().clear_color, Camera3D::default().clear_color);
    assert_eq!(app.world.get::<Camera3D>(screen).unwrap().clear_color, replacement);
}

#[test]
fn lighting_window_and_inspector_toggle_the_extracted_sun_without_changing_its_intensity() {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    let parent = app.world.spawn(SceneActive(false)).id();
    let inactive = app.world.spawn((DirectionalLight::default(), WorldTransform::IDENTITY, ParentEntity(parent))).id();
    let light = DirectionalLight { intensity: 2.25, ..Default::default() };
    let sun = app.world.spawn((light, WorldTransform::IDENTITY)).id();
    app.tick_edit_only();
    assert_eq!(find_sun_entity(&app), Some(sun));

    assert!(handle_unity_command("SunShadowsToggle", &mut state, &mut app, None));
    let extracted = app.world.resource::<ExtractedScene>().dir_light.unwrap();
    assert_eq!(extracted.source, Some(sun));
    assert!(!extracted.cast_shadows);
    assert_eq!(extracted.intensity, light.intensity);
    assert!(app.world.get::<DirectionalLight>(inactive).unwrap().cast_shadows);

    state.select_entity(Some(sun), &app);
    assert!(handle_unity_command("DirLightShadowsToggle", &mut state, &mut app, None));
    assert!(app.world.resource::<ExtractedScene>().dir_light.unwrap().cast_shadows);
}
