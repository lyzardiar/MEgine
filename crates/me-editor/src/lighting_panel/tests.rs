use super::*;
use crate::control_actions::handle_unity_command;
use crate::state::{ColorTarget, OpenMenu};
use me_ecs::{ParentEntity, SceneActive};
use me_render::{CameraTargetTexture, VirtualCamera2D};

#[path = "tests/light_routes.rs"]
mod light_routes;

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
fn environment_clear_follows_selected_game_camera_and_rejects_stale_picker() {
    use crate::game_input::{camera, sync_game_view};
    use me_render::{CameraClearFlags, CameraProjection};
    use me_ui::UiRect;

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    state.scene_is_2d = false;
    let first = state.selected.unwrap();
    let initial = Camera3D { projection: CameraProjection::Perspective, clear_flags: CameraClearFlags::SolidColor, ..Default::default() };
    app.world.entity_mut(first).insert(initial);
    let second = app.world.spawn((SceneName("Other camera".into()), LocalTransform::default(), WorldTransform::IDENTITY,
        Camera3D { clear_color: [0.6, 0.2, 0.1, 1.0], ..initial })).id();
    app.tick_edit_only();
    let automatic = app.world.resource::<ExtractedScene>().active_camera.unwrap();
    let picked = if automatic == first { second } else { first };
    app.world.entity_mut(picked).insert(VirtualCamera2D { enabled: false, ..Default::default() });
    let automatic_color = app.world.get::<Camera3D>(automatic).unwrap().clear_color;
    let picked_color = app.world.get::<Camera3D>(picked).unwrap().clear_color;
    let replacement = [0.25, 0.5, 0.75, 1.0];
    let slot = UiRect { width: 320.0, height: 180.0, ..Default::default() };
    let assert_game_clear = |app: &mut App, state: &EditorState, entity, color| {
        let (packet, _) = sync_game_view(app, state, slot);
        let scene = packet.unwrap().0;
        assert_eq!((scene.active_camera, scene.camera.clear_color), (Some(entity), color));
        let mut tree = UiTree::new();
        build_lighting_panel(&mut tree, app, state, 280.0, 400.0);
        let swatch = tree.iter().find(|(_, node)| node.name == "OpenColor_Sky::fill").unwrap().1;
        assert_eq!(swatch.style.fill_color, color);
    };

    let pick = format!("GameCameraPick_{}", picked.to_bits());
    assert!(handle_unity_command(&pick, &mut state, &mut app, None));
    assert_game_clear(&mut app, &state, picked, picked_color);
    assert!(handle_unity_command("OpenColor_Sky", &mut state, &mut app, None));
    assert_eq!(state.color_target, Some(ColorTarget::SkyColor(picked)));
    crate::color_picker::apply_color(&mut app, &mut state, replacement);
    assert_game_clear(&mut app, &state, picked, replacement);
    assert_eq!(app.world.get::<Camera3D>(automatic).unwrap().clear_color, automatic_color);

    state.undo(&mut app).unwrap();
    assert_game_clear(&mut app, &state, picked, picked_color);
    state.redo(&mut app).unwrap();
    assert_game_clear(&mut app, &state, picked, replacement);

    assert!(handle_unity_command("OpenColor_Sky", &mut state, &mut app, None));
    assert!(handle_unity_command("GameCameraAutomatic", &mut state, &mut app, None));
    assert_game_clear(&mut app, &state, automatic, automatic_color);
    assert_eq!(state.color_target, Some(ColorTarget::SkyColor(picked)));
    crate::color_picker::apply_color(&mut app, &mut state, [1.0; 4]);
    assert_eq!(app.world.get::<Camera3D>(automatic).unwrap().clear_color, automatic_color);
    assert_eq!(app.world.get::<Camera3D>(picked).unwrap().clear_color, replacement);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 1);

    assert!(handle_unity_command(&pick, &mut state, &mut app, None));
    assert!(handle_unity_command("OpenColor_Sky", &mut state, &mut app, None));
    app.world.get_mut::<VirtualCamera2D>(picked).unwrap().enabled = true;
    crate::color_picker::apply_color(&mut app, &mut state, [1.0; 4]);
    assert_eq!(app.world.get::<Camera3D>(picked).unwrap().clear_color, replacement);
    assert_game_clear(&mut app, &state, automatic, automatic_color);
    app.world.get_mut::<VirtualCamera2D>(picked).unwrap().enabled = false;
    assert!(handle_unity_command(&pick, &mut state, &mut app, None));
    let inactive_parent = app.world.spawn(SceneActive(false)).id();
    app.world.entity_mut(picked).insert(ParentEntity(inactive_parent));
    assert_eq!(find_main_camera(&app), Some(automatic));
    assert_game_clear(&mut app, &state, automatic, automatic_color);
    assert_eq!(camera::selected(&app.world), None);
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

fn laid_out_lighting(app: &App, state: &EditorState, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = build_lighting_panel(&mut tree, app, state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    if clamp_scroll(&mut tree, state) {
        tree.compute_layout(width, height);
    }
    tree
}

fn click_lighting(
    input: &mut crate::controls::EditorInputController,
    tree: &UiTree,
    app: &mut App,
    state: &mut EditorState,
    id: &str,
) {
    use winit::event::{ElementState, MouseButton};

    let rect = crate::workspace::find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    let (x, y) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    assert_eq!(crate::controls::hover_name(tree, x, y), id);
    input.handle_cursor_moved(x, y, Some(tree), state, app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, state, app, None);
    input.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, state, app, None);
}

pub(super) fn render_preview_project() -> (me_project::StagingDir, EditorState, App) {
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    std::fs::create_dir_all(&scratch).unwrap();
    let project = me_project::StagingDir::new(&scratch.canonicalize().unwrap()).unwrap();
    let (state, app) = open_render_preview(project.path());
    (project, state, app)
}

#[test]
fn reflection_probe_fields_and_fold_route_in_a_short_narrow_pane() {
    use crate::{controls::EditorInputController, state::{FocusedInput, SceneMetaIdentity}, workspace::find_rect};
    use winit::event::MouseScrollDelta;

    let (_project, mut state, mut app) = render_preview_project();
    let path = state.project_root.join("Probe.mscene.ron");
    state.active_scene_path = Some(path.clone());
    state.scene_document.scene_disk_revision = Some((path.clone(), blake3::hash(b"scene")));
    state.scene_document.scene_meta_identity = Some((path, SceneMetaIdentity::Missing));
    super::probe::open_document(&mut state);
    state.tools.light_folded.extend(["LightSec_Env".into(), "LightSec_Fog".into()]);
    let mut input = EditorInputController::default();
    let panel = |app: &App, state: &EditorState| laid_out_lighting(app, state, 170.0, 140.0);
    let tree = panel(&app, &state);
    click_lighting(&mut input, &tree, &mut app, &mut state, "LightSec_Probe");
    let tree = panel(&app, &state);
    assert!(find_rect(&tree, "LightProbeBody").is_none());
    click_lighting(&mut input, &tree, &mut app, &mut state, "LightSec_Probe");
    let tree = panel(&app, &state);
    let view = find_rect(&tree, "LightingScroll").unwrap();
    input.handle_cursor_moved(view.x + 12.0, view.y + 10.0, Some(&tree), &mut state, &mut app);
    input.handle_wheel(MouseScrollDelta::LineDelta(0.0, -30.0), Some(&tree), &mut state, &mut app);
    assert!(state.tools.light_scroll.get() > 0.0);
    let tree = panel(&app, &state);
    let id = |prefix: &str| tree.iter().find(|(_, node)| node.name.starts_with(prefix) && super::probe::is_action(&node.name))
        .map(|(_, node)| node.name.clone()).unwrap();
    let bake = find_rect(&tree, &id("LightProbeBake::")).unwrap();
    assert!(bake.y >= view.y && bake.y + bake.height <= view.y + view.height);
    let radius = id("LightProbeRadius::");
    let field = find_rect(&tree, &radius).unwrap();
    let offset = view.y + (view.height - field.height) * 0.5 - field.y;
    input.handle_wheel(MouseScrollDelta::LineDelta(0.0, offset / 66.0), Some(&tree), &mut state, &mut app);
    let tree = panel(&app, &state);
    let field = find_rect(&tree, &radius).unwrap();
    assert!(field.y >= view.y && field.y + field.height <= view.y + view.height);
    click_lighting(&mut input, &tree, &mut app, &mut state, &radius);
    assert_eq!(state.focused_input, FocusedInput::InspectorNumber);
    crate::keyboard::handle_ime_commit(&mut state, "-2");
    crate::inspector_actions::commit_inspector_number(&mut state, &mut app);
    assert_eq!(state.tools.reflection_probe.draft().0.radius, 10.0);
    assert_eq!(state.focused_input, FocusedInput::InspectorNumber);
    assert!(super::probe::clear_field(&mut state));
    click_lighting(&mut input, &tree, &mut app, &mut state, &radius);
    crate::keyboard::handle_ime_commit(&mut state, "2.5");
    crate::inspector_actions::commit_inspector_number(&mut state, &mut app);
    assert_eq!(state.tools.reflection_probe.draft().0.radius, 2.5);
    assert!(!state.scene_dirty);
}

fn open_render_preview(path: &std::path::Path) -> (EditorState, App) {
    let mut state = EditorState::for_project(path.to_owned(), path.join("assets"));
    let mut app = crate::build_editor_app(true);
    crate::preview_lighting::restore(&mut state, &mut app);
    (state, app)
}

#[test]
fn lighting_narrow_tabs_reset_scroll_and_keep_section_folds() {
    use crate::{controls::EditorInputController, workspace::find_rect};
    use winit::event::MouseScrollDelta;

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = false;
    for index in 0..12 {
        app.world.spawn((SceneName(format!("Point {index}")), PointLight::default()));
    }
    let mut input = EditorInputController::default();
    let panel = |app: &App, state: &EditorState| laid_out_lighting(app, state, 240.0, 180.0);
    let pages = [
        ("LightTab_Real", LightingTab::RealtimeLights, "LightSec_Sun", "LightSunBody"),
        ("LightTab_Post", LightingTab::PostProcessing, "PostSec_Ibl", "PostIblBody"),
        ("LightTab_Env", LightingTab::Environment, "LightSec_Env", "LightEnvBody"),
    ];

    for (tab, page, _, _) in pages {
        let tree = panel(&app, &state);
        let view = find_rect(&tree, "LightingScroll").unwrap();
        input.handle_cursor_moved(view.x + 10.0, view.y + 12.0, Some(&tree), &mut state, &mut app);
        input.handle_wheel(MouseScrollDelta::LineDelta(0.0, -1.0), Some(&tree), &mut state, &mut app);
        assert!(state.tools.light_scroll.get() > 0.0);
        let tab_rect = find_rect(&tree, tab).unwrap();
        assert!(tab_rect.width > 20.0 && tab_rect.x + tab_rect.width <= 240.0);
        click_lighting(&mut input, &tree, &mut app, &mut state, tab);
        assert_eq!(state.tools.light_tab, page);
        assert_eq!(state.tools.light_scroll.get(), 0.0);
    }

    for (tab, _, header, body) in pages {
        let tree = panel(&app, &state);
        click_lighting(&mut input, &tree, &mut app, &mut state, tab);
        let tree = panel(&app, &state);
        assert!(find_rect(&tree, body).is_some());
        click_lighting(&mut input, &tree, &mut app, &mut state, header);
        assert!(find_rect(&panel(&app, &state), body).is_none());
    }

    for (tab, _, _, body) in pages {
        let tree = panel(&app, &state);
        click_lighting(&mut input, &tree, &mut app, &mut state, tab);
        assert!(find_rect(&panel(&app, &state), body).is_none());
    }
    let tree = panel(&app, &state);
    click_lighting(&mut input, &tree, &mut app, &mut state, "LightSec_Env");
    assert!(find_rect(&panel(&app, &state), "LightEnvBody").is_some());
    assert!(state.tools.light_folded.contains("LightSec_Sun"));
    assert!(state.tools.light_folded.contains("PostSec_Ibl"));
}

#[test]
fn lighting_shading_buttons_change_only_the_scene_view_in_all_six_modes() {
    use crate::controls::EditorInputController;
    use me_render::MeshRenderer;
    use me_ui::{PaintOutput, UiRect, ViewportSlotRect};

    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.scene_is_2d = false;
    let camera = find_main_camera(&app).expect("default scene screen camera");
    let mesh = app.world.spawn((MeshRenderer::default(), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    app.tick_edit_only();
    let rect = UiRect { width: 300.0, height: 200.0, ..Default::default() };
    let paint = PaintOutput {
        viewports: vec![ViewportSlotRect { view_id: 0, rect }, ViewportSlotRect { view_id: 2, rect }],
        ..Default::default()
    };
    let mut input = EditorInputController::default();
    for (id, mode) in [
        ("ViewMode_ShadedWire", DebugViewMode::ShadedWireframe),
        ("ViewMode_Wireframe", DebugViewMode::Wireframe),
        ("ViewMode_Normal", DebugViewMode::Normal),
        ("ViewMode_Albedo", DebugViewMode::Albedo),
        ("ViewMode_Overdraw", DebugViewMode::Overdraw),
        ("ViewMode_Lit", DebugViewMode::Lit),
    ] {
        let tree = laid_out_lighting(&app, &state, 360.0, 500.0);
        click_lighting(&mut input, &tree, &mut app, &mut state, id);
        let (scene, _, game) = crate::viewport_scene::collect_active_views(&mut app, &state, &paint);
        let (scene, _, _) = scene.expect("Scene viewport");
        let (game, _, _) = game.expect("Game viewport");
        assert_eq!(scene.debug_mode, mode, "{id}");
        assert!(scene.draws.iter().any(|draw| draw.entity == mesh));
        assert_eq!(game.active_camera, Some(camera));
        assert_eq!(game.debug_mode, DebugViewMode::Lit, "{id}");
    }
    assert!(!state.scene_dirty);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
}

#[test]
fn lighting_post_fx_render_scale_drag_resizes_game_except_pixel_perfect_and_reopens() {
    use crate::{controls::EditorInputController, game_input::sync_game_view, state::GameAspect, workspace::find_rect};
    use me_render::{PixelPerfectCamera2D, RenderPipelineAsset};
    use me_ui::UiRect;
    use winit::event::{ElementState, MouseButton};

    let (project, mut state, mut app) = render_preview_project();
    state.new_2d_scene(&mut app);
    state.game_aspect = GameAspect::Free;
    let camera = find_main_camera(&app).expect("2D camera");
    let slot = UiRect { width: 320.0, height: 180.0, ..Default::default() };
    let game_target = |app: &mut App, state: &EditorState| {
        let (scene, view) = sync_game_view(app, state, slot);
        let (scene, width, height) = scene.expect("Game viewport");
        assert_eq!(scene.active_camera, Some(camera));
        assert_eq!(view.viewport.target_size, [width, height]);
        [width, height]
    };
    app.world.get_mut::<Camera3D>(camera).unwrap().pixel_perfect_2d = None;
    let mut input = EditorInputController::default();
    let tree = laid_out_lighting(&app, &state, 460.0, 740.0);
    click_lighting(&mut input, &tree, &mut app, &mut state, "LightTab_Post");
    for (end_fraction, scale, size) in [(-0.1, 0.5, [160, 90]), (1.1, 2.0, [640, 360])] {
        let tree = laid_out_lighting(&app, &state, 460.0, 740.0);
        let id = "Slider_UrpRenderScale";
        let bar = find_rect(&tree, id).expect("Render Scale slider");
        let (x, y) = (bar.x + bar.width * 0.5, bar.y + bar.height * 0.5);
        assert_eq!(crate::controls::hover_name(&tree, x, y), id);
        input.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        input.handle_cursor_moved(bar.x + bar.width * end_fraction, y, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
        assert_eq!(app.world.resource::<RenderPipelineAsset>().render_scale, scale);
        assert_eq!(game_target(&mut app, &state), size);

        app.world.get_mut::<Camera3D>(camera).unwrap().pixel_perfect_2d = Some(PixelPerfectCamera2D::default());
        assert_eq!(game_target(&mut app, &state), [320, 180]);
        assert!(matches!(
            crate::game_input::game_pixel_status_for_slot(&app.world, slot),
            crate::game_input::GamePixelStatus::Active(_)
        ));
        app.world.get_mut::<Camera3D>(camera).unwrap().pixel_perfect_2d = None;
    }
    assert_eq!(crate::game_input::viewport_dimensions(&app.world, [20.0, 4098.0]), [128, 4096]);
    assert!(!state.scene_dirty);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
    let (_, reopened) = open_render_preview(project.path());
    assert_eq!(reopened.world.resource::<RenderPipelineAsset>().render_scale, 2.0);
}

#[test]
fn lighting_post_fx_ssao_resolution_toggle_persists_and_reaches_scene_extraction() {
    use crate::controls::EditorInputController;
    use me_render::RenderPipelineAsset;

    let (project, mut state, mut app) = render_preview_project();
    let initial = *app.world.resource::<RenderPipelineAsset>();
    let mut input = EditorInputController::default();
    let tree = laid_out_lighting(&app, &state, 460.0, 740.0);
    click_lighting(&mut input, &tree, &mut app, &mut state, "LightTab_Post");
    let tree = laid_out_lighting(&app, &state, 460.0, 740.0);
    click_lighting(&mut input, &tree, &mut app, &mut state, "UrpSsaoFullBtn");

    let expected = RenderPipelineAsset { ssao_full_resolution: !initial.ssao_full_resolution, ..initial };
    let pipeline = |state: &EditorState, app: &App| crate::viewport_scene::build_viewport_scene(app, state, true, 1.5).pipeline;
    assert_eq!(pipeline(&state, &app), expected);
    assert!(handle_unity_command("RenderPreviewUndo", &mut state, &mut app, None));
    assert_eq!(pipeline(&state, &app), initial);
    assert!(handle_unity_command("RenderPreviewRedo", &mut state, &mut app, None));
    assert_eq!(pipeline(&state, &app), expected);
    let (reopened, next_app) = open_render_preview(project.path());
    assert_eq!(pipeline(&reopened, &next_app), expected);
    assert!(!state.scene_dirty);
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), 0);
}
