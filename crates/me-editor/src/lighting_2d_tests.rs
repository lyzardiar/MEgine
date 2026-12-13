//! Background checks through the editor's native input, transaction, and persistence paths.

use crate::control_actions::handle_unity_command;
use crate::controls::{EditorInputController, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::lighting_2d_actions::{self as actions, UNIT_BOX};
use crate::state::{EditorLayout, EditorState, OpenMenu};
use crate::theme_ext::build_ide_theme;
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_app::App;
use me_base::Vec3;
use me_ecs::Entity;
use me_render::{Light2D, Light2DKind, ShadowCaster2D, ShadowShape2D, SortingLayerMask2D, SpriteRenderer};
use me_scene::TransactionLog;
use me_ui::UiTree;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

fn setup() -> (App, EditorState) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    (app, state)
}

fn command(app: &mut App, state: &mut EditorState, id: &str) {
    assert!(handle_unity_command(id, state, app, None), "unrouted action {id}");
}

fn edit_field(app: &mut App, state: &mut EditorState, id: &str, value: &str) {
    command(app, state, id);
    assert!(state.numeric_field.is_some(), "unfocused field {id}");
    state.numeric_draft = value.to_owned();
    crate::inspector_2d_actions::commit_field(state, app);
}

fn undo_count(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

fn proof_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join("tmp/docs-artifacts/testing-batches/lighting-2d")
}

fn ui(app: &mut App, state: &EditorState, [w, h]: [f32; 2]) -> UiTree {
    build_editor_ui_tree(&build_ide_theme(), app, state, w, h)
}

fn click(control: &mut EditorInputController, tree: &UiTree, app: &mut App, state: &mut EditorState, position: [f32; 2], button: MouseButton) {
    control.handle_cursor_moved(position[0], position[1], Some(tree), state, app);
    control.handle_mouse_button(button, ElementState::Pressed, tree, state, app, None);
    control.handle_mouse_button(button, ElementState::Released, tree, state, app, None);
}

fn key(control: &mut EditorInputController, app: &mut App, state: &mut EditorState, code: KeyCode) {
    control.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, state, app, None);
    control.route_key(EditorKeyInput { code: Some(code), pressed: false, repeat: false, text: None }, state, app, None);
}

#[test]
fn lighting_2d_authoring_and_repairs_are_atomic() {
    let (mut app, mut state) = setup();
    command(&mut app, &mut state, "Create_GlobalLight2D");
    let global = state.selected.unwrap();
    assert_eq!(app.world.get::<Light2D>(global).unwrap().kind, Light2DKind::Global);
    assert_eq!(undo_count(&app), 1);
    state.scene_ctx_point_2d = Some(Vec3::new(2.0, -3.0, 4.0));
    command(&mut app, &mut state, "Create_PointLight2D");
    let point = state.selected.unwrap();
    assert_eq!(app.world.get::<me_ecs::LocalTransform>(point).unwrap().translation, [2.0, -3.0, 0.0]);

    edit_field(&mut app, &mut state, "Input_Light2dInnerRadius", "8.25");
    let light = app.world.get::<Light2D>(point).unwrap();
    assert_eq!([light.inner_radius, light.outer_radius], [8.25, 8.25]);
    assert_eq!(undo_count(&app), 3);
    command(&mut app, &mut state, "Seg_Light2dKind_Global");
    command(&mut app, &mut state, "Seg_Light2dKind_Point");
    assert_eq!(app.world.get::<Light2D>(point).unwrap().inner_radius, 8.25);
    edit_field(&mut app, &mut state, "Input_Light2dOuterRadius", "2.5");
    assert_eq!(app.world.get::<Light2D>(point).unwrap().inner_radius, 2.5);
    edit_field(&mut app, &mut state, "Input_Light2dColorHex", "#804020");
    assert_eq!(actions::hex(app.world.get::<Light2D>(point).unwrap().color), "#804020");
    edit_field(&mut app, &mut state, "Input_Light2dIntensity", "86");
    assert_eq!(app.world.get::<Light2D>(point).unwrap().intensity, 64.0);
    command(&mut app, &mut state, "Btn_Light2dLayersNone");
    assert_eq!(app.world.get::<Light2D>(point).unwrap().target_sorting_layers.bits(), 0);
    app.world.get_mut::<Light2D>(point).unwrap().target_sorting_layers = SortingLayerMask2D::Layers(vec!["Gmaeplay".into(), "Foreground".into()]);
    command(&mut app, &mut state, "Btn_Light2dCleanLayers");
    assert_eq!(app.world.get::<Light2D>(point).unwrap().target_sorting_layers, SortingLayerMask2D::Layers(vec!["Foreground".into()]));
    state.undo(&mut app);
    assert_eq!(app.world.get::<Light2D>(point).unwrap().target_sorting_layers.unknown_layers(), ["Gmaeplay"]);

    app.world.get_mut::<Light2D>(point).unwrap().inner_radius = 8.0;
    let log = undo_count(&app);
    command(&mut app, &mut state, "Btn_Light2dSwapRadii");
    let light = app.world.get::<Light2D>(point).unwrap();
    assert_eq!([light.inner_radius, light.outer_radius], [2.5, 8.0]);
    assert_eq!(undo_count(&app), log + 1);

    let count = undo_count(&app);
    command(&mut app, &mut state, "AddComp_Light2D");
    assert_eq!(undo_count(&app), count, "duplicate attachment must be a no-op");
    command(&mut app, &mut state, "AddComp_ShadowCaster2D");
    command(&mut app, &mut state, "Pick_Shadow2dShape_1");
    command(&mut app, &mut state, "Btn_Shadow2dResetRect");
    assert_eq!(app.world.get::<ShadowCaster2D>(point).unwrap().shape, ShadowShape2D::default());
    state.undo(&mut app);
    assert_eq!(app.world.get::<ShadowCaster2D>(point).unwrap().shape, ShadowShape2D::SpriteBounds);
    command(&mut app, &mut state, "Pick_Shadow2dShape_3");
    assert_eq!(app.world.get::<ShadowCaster2D>(point).unwrap().shape, ShadowShape2D::TilemapSolidCells);

    let crossed = ShadowShape2D::Polygon { vertices: vec![[0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]] };
    app.world.get_mut::<ShadowCaster2D>(point).unwrap().shape = crossed.clone();
    let tree = ui(&mut app, &state, [1600.0, 900.0]);
    assert!(find_rect(&tree, "Shadow2dPolyIssue").is_some());
    let count = undo_count(&app);
    command(&mut app, &mut state, "Btn_Shadow2dResetBox");
    assert_eq!(app.world.get::<ShadowCaster2D>(point).unwrap().shape, ShadowShape2D::Polygon { vertices: UNIT_BOX.into() });
    assert_eq!(undo_count(&app), count + 1);
    state.undo(&mut app);
    assert_eq!(app.world.get::<ShadowCaster2D>(point).unwrap().shape, crossed);
    command(&mut app, &mut state, "Btn_Shadow2dResetBox");
    let inherited = me_ecs::LocalTransform::from_trs(Vec3::ZERO, me_base::Quat::from_rotation_x(0.59), Vec3::new(2.0, 1.0, 3.0));
    let parent = app.world.spawn((me_scene::SceneName("Tilted Parent".to_owned()), inherited, me_ecs::WorldTransform::IDENTITY)).id();
    app.world.entity_mut(point).insert(me_ecs::ParentEntity(parent));
    app.tick_edit_only();
    let matrix = || actions::transform(&app.world, point).unwrap();
    assert!(crate::lighting_2d_geometry::polygon_world(&UNIT_BOX, matrix()).is_err());
    let count = undo_count(&app);
    command(&mut app, &mut state, "Btn_Shadow2dFlatten");
    assert_eq!(app.world.get::<me_ecs::LocalTransform>(parent), Some(&inherited));
    assert!(crate::lighting_2d_geometry::polygon_world(&UNIT_BOX, actions::transform(&app.world, point).unwrap()).is_ok());
    assert_eq!(undo_count(&app), count + 1);
}

#[test]
fn lighting_2d_creation_and_attachment_via_popover_hits() {
    let (mut app, mut state) = setup();
    let mut input = EditorInputController::default();
    for (menu, submenu, action) in [
        (OpenMenu::GameObject, "go-light", "Create_GlobalLight2D"),
        (OpenMenu::Create, "create-light", "Create_PointLight2D"),
        (OpenMenu::HierContext, "go-2d", "Create_ShadowCaster2D"),
        (OpenMenu::AddComponent, "comp-render-2d", "AddComp_Light2D"),
    ] {
        let parent = state.selected;
        let undo = undo_count(&app);
        state.open_menu = menu;
        state.submenu_id = Some(submenu.into());
        let tree = ui(&mut app, &state, [1600.0, 900.0]);
        let rect = find_rect(&tree, action).unwrap_or_else(|| panic!("Missing {action} in {submenu}"));
        let pos = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(hover_name(&tree, pos[0], pos[1]), action);
        click(&mut input, &tree, &mut app, &mut state, pos, MouseButton::Left);
        assert_eq!(undo_count(&app), undo + 1);
        if menu == OpenMenu::HierContext {
            let caster = selected_caster(&app, &state);
            assert_eq!(app.world.get::<me_ecs::ParentEntity>(caster).map(|p| p.0), parent);
        }
    }
    let selected = state.selected.unwrap();
    assert!(app.world.get::<Light2D>(selected).is_some());
    state.open_menu = OpenMenu::Component;
    state.submenu_id = Some("comp-render-2d".into());
    let tree = ui(&mut app, &state, [1600.0, 900.0]);
    assert!(find_rect(&tree, "AddComp_Light2D").is_none());
    let unavailable = tree.iter().filter_map(|(_, n)| match &n.kind {
        me_ui::WidgetKind::Label { text, .. } if text == "Already added" => Some(n),
        _ => None,
    }).count();
    assert_eq!(unavailable, 2);
}

#[test]
fn lighting_2d_layout_input_and_scene_only_preference() {
    let (mut app, mut state) = setup();
    let mut control = EditorInputController::default();
    state.apply_layout(EditorLayout::TwoByThree);
    command(&mut app, &mut state, "Create_PointLight2D");
    let point = state.selected.unwrap();
    state.scene_dirty = false;
    let log = undo_count(&app);
    let tree = ui(&mut app, &state, [880.0, 640.0]);
    let button = find_rect(&tree, "Btn_SceneToggle2dLighting").expect("Scene toolbar contains 2D lighting at 880x640");
    let center = [button.x + button.width * 0.5, button.y + button.height * 0.5];
    assert!(button.width <= 26.0, "the compact toggle occupies one icon cell");
    assert_eq!(hover_name(&tree, center[0], center[1]), "Btn_SceneToggle2dLighting");
    click(&mut control, &tree, &mut app, &mut state, center, MouseButton::Left);
    assert!(!state.scene_lighting_2d);
    assert!(!state.scene_dirty);
    assert_eq!(undo_count(&app), log);
    assert_eq!(crate::build_viewport_scene(&app, &state, false, 16.0 / 9.0).lighting_2d.active_lights(), 1);

    let mut inspector = UiTree::new();
    let pane = crate::inspector_panel::build_inspector(&mut inspector, &app, &state, 200.0, 640.0);
    inspector.set_root(pane);
    inspector.compute_layout(200.0, 640.0);
    let inner = find_rect(&inspector, "Input_Light2dInnerRadius").unwrap();
    let outer = find_rect(&inspector, "Input_Light2dOuterRadius").unwrap();
    assert_eq!(inner.y, outer.y);
    assert!(inner.width >= 55.0 && outer.width >= 55.0 && outer.x + outer.width <= 200.0);
    assert!(find_rect(&inspector, "Drop_Light2dLayers").is_some());
    assert!(find_rect(&inspector, "Chk_Light2dLayer_0").is_none());

    command(&mut app, &mut state, "Drop_Light2dLayers");
    assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
    let menu = actions::picker_entries(&state, &app, "Drop_Light2dLayers").unwrap();
    assert_eq!(menu.len(), 5);
    command(&mut app, &mut state, "Chk_Light2dLayer_0");
    assert_eq!(state.open_menu, OpenMenu::CanvasPicker);
    assert_eq!(app.world.get::<Light2D>(point).unwrap().target_sorting_layers.bits(), 0b11110);
    state.close_menus();

    let mut drag = actions::begin_number_drag(&state, &app, "Light2dInnerRadius", 0.0).unwrap();
    let history = undo_count(&app);
    drag.motion(&mut state, &mut app, 8.0);
    assert!((app.world.get::<Light2D>(point).unwrap().inner_radius - 0.7).abs() < 1e-5);
    drag.finish(&mut state, &mut app, true);
    assert_eq!(undo_count(&app), history + 1);
}

fn selected_caster(app: &App, state: &EditorState) -> Entity {
    state.selected.filter(|&e| app.world.get::<ShadowCaster2D>(e).is_some()).expect("selected caster")
}

#[test]
fn lighting_2d_native_gizmo_input_and_snapshot_roundtrip() {
    let (mut app, mut state) = setup();
    let mut control = EditorInputController::default();
    command(&mut app, &mut state, "Create_PointLight2D");
    let e = state.selected.unwrap();
    let tree = ui(&mut app, &state, [1600.0, 900.0]);
    let vp = find_rect(&tree, "scene_view").unwrap();
    let widget_count = tree.iter().filter(|(_, node)| node.name == "scene_view::light2d_handle").count();
    assert_eq!(widget_count, 8);
    let start = crate::rect_tool::screen_at(&state, Vec3::new(5.0, 0.0, 0.0), vp);
    let end = crate::rect_tool::screen_at(&state, Vec3::new(7.0, 0.0, 0.0), vp);
    let history = undo_count(&app);
    state.scene_dirty = false;
    control.handle_cursor_moved(start.x, start.y, Some(&tree), &mut state, &mut app);
    assert_eq!(hover_name(&tree, start.x, start.y), "scene_view");
    control.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    control.handle_cursor_moved(end.x, end.y, Some(&tree), &mut state, &mut app);
    assert!((app.world.get::<Light2D>(e).unwrap().outer_radius - 7.0).abs() < 1e-4);
    key(&mut control, &mut app, &mut state, KeyCode::Escape);
    control.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(app.world.get::<Light2D>(e).unwrap().outer_radius, 5.0);
    assert_eq!(undo_count(&app), history);
    assert!(!state.scene_dirty);

    control.handle_cursor_moved(start.x, start.y, Some(&tree), &mut state, &mut app);
    control.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    control.handle_cursor_moved(end.x, end.y, Some(&tree), &mut state, &mut app);
    control.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(undo_count(&app), history + 1);
    state.undo(&mut app);
    assert_eq!(app.world.get::<Light2D>(e).unwrap().outer_radius, 5.0);
    state.redo(&mut app);
    assert!((app.world.get::<Light2D>(e).unwrap().outer_radius - 7.0).abs() < 1e-4);

    command(&mut app, &mut state, "Create_ShadowCaster2D");
    let caster = selected_caster(&app, &state);
    command(&mut app, &mut state, "Pick_Shadow2dShape_2");
    command(&mut app, &mut state, "Btn_Shadow2dEditPoly");
    let tree = ui(&mut app, &state, [1600.0, 900.0]);
    let vp = find_rect(&tree, "scene_view").unwrap();
    let vertex = crate::rect_tool::screen_at(&state, Vec3::new(-0.5, -0.5, 0.0), vp);
    click(&mut control, &tree, &mut app, &mut state, vertex.to_array(), MouseButton::Left);
    key(&mut control, &mut app, &mut state, KeyCode::Delete);
    assert!(matches!(&app.world.get::<ShadowCaster2D>(caster).unwrap().shape, ShadowShape2D::Polygon { vertices } if vertices.len() == 3));
    key(&mut control, &mut app, &mut state, KeyCode::Delete);
    assert!(app.world.get_entity(caster).is_ok(), "Delete cannot remove the editing entity");
    state.undo(&mut app);
    assert_eq!(app.world.get::<ShadowCaster2D>(caster).unwrap().shape, ShadowShape2D::Polygon { vertices: UNIT_BOX.into() });
    key(&mut control, &mut app, &mut state, KeyCode::Escape);
    assert!(state.lighting_gizmo.polygon.is_none());
    state.delete_selected(&mut app);
    assert!(state.selected.is_none());
    state.undo(&mut app);
    let caster = selected_caster(&app, &state);

    let history = undo_count(&app);
    let saved = app.world.get::<ShadowCaster2D>(caster).unwrap().clone();
    state.scene_dirty = false;
    state.enter_play_mode(&mut app);
    command(&mut app, &mut state, "Chk_Shadow2dSelfShadows");
    assert!(app.world.get::<ShadowCaster2D>(caster).unwrap().self_shadows);
    state.exit_play_mode(&mut app);
    assert_eq!(undo_count(&app), history);
    assert!(!state.scene_dirty);
    assert_eq!(app.world.get::<ShadowCaster2D>(selected_caster(&app, &state)).unwrap(), &saved);

    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let project = proof_path().join(format!("editor-{stamp}"));
    let scenes = project.join("assets/scenes");
    std::fs::create_dir_all(&scenes).unwrap();
    state.project_root = project.clone();
    state.assets_root = project.join("assets");
    state.current_dir = state.assets_root.clone();
    let path = scenes.join("Authored.mscene.ron");
    state.active_scene_path = Some(path.clone());
    state.save_current_scene(&mut app);
    let meta = me_asset::AssetMeta::sidecar_path(&path);
    let original_meta = std::fs::read(&meta).unwrap();
    state.save_current_scene(&mut app);
    assert_eq!(std::fs::read(meta).unwrap(), original_meta);
    let saved_scene = me_scene::load_scene_ron(&path).unwrap();
    assert!(saved_scene.entities.iter().any(|record| record.shadow_caster_2d.as_ref() == Some(&saved)));
    assert!(saved_scene.entities.iter().any(|record| record.light_2d.as_ref().is_some_and(|light| (light.outer_radius - 7.0).abs() < 1e-4)));
    state.open_asset(&path, &mut app, None);
    state.select_by_name(&mut app, "Shadow Caster 2D");
    assert_eq!(app.world.get::<ShadowCaster2D>(selected_caster(&app, &state)).unwrap(), &saved);
}

#[test]
#[ignore = "requires an offscreen wgpu adapter"]
fn lighting_2d_compositor_preview_isolates_game_pixels() {
    use crate::compositor::EditorCompositor;
    use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("offscreen adapter");
    let (mut app, mut state) = setup();
    state.apply_layout(EditorLayout::TwoByThree);
    state.show_grid = false;
    state.show_gizmos = false;
    command(&mut app, &mut state, "CreateSpriteBtn");
    let sprite = state.selected.unwrap();
    let mut renderer = app.world.get_mut::<SpriteRenderer>(sprite).unwrap();
    renderer.draw_mode = me_base::SpriteDrawMode::Sliced;
    renderer.size = Some([8.0, 5.0]);
    command(&mut app, &mut state, "Create_GlobalLight2D");
    edit_field(&mut app, &mut state, "Input_Light2dIntensity", "0");
    state.scene_dirty = false;

    for size @ [width, height] in [[1600, 900], [880, 640]] {
        let target = OffscreenCaptureTarget::new(&gpu, width, height);
        let mut compositor = EditorCompositor::new(gpu.clone(), target.format);
        let mut capture = |app: &mut App, state: &mut EditorState| {
            let tree = ui(app, state, size.map(|n| n as f32));
            let paint = compositor.collect_ui_paint(&tree);
            let (scene, mesh, game) = compositor.prepare_viewports(app, state, &paint);
            let views: Vec<_> = [scene.as_ref(), mesh.as_ref(), game.as_ref()].into_iter().enumerate()
                .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
            let stats = compositor.render_frame(&views, crate::overlay_cfg(app, state), false, &paint, &target.view, size).unwrap();
            assert_eq!(stats.lighting.active_lights, 1);
            assert_eq!(stats.lighting.lightmap_slices, 1);
            let pixels = target.readback_rgba8(&gpu).unwrap();
            let image = image::RgbaImage::from_raw(width, height, pixels).unwrap();
            let sample = |name| {
                let r = find_rect(&tree, name).unwrap();
                image.get_pixel((r.x + r.width * 0.5) as u32, (r.y + r.height * 0.5) as u32).0
            };
            let game_rect = find_rect(&tree, "game_view").unwrap();
            let [x, y] = [game_rect.x.ceil() as u32, game_rect.y.ceil() as u32];
            let [right, bottom] = [(game_rect.x + game_rect.width).floor() as u32, (game_rect.y + game_rect.height).floor() as u32];
            let game_pixels = image::imageops::crop_imm(&image, x, y, right - x, bottom - y).to_image().into_raw();
            ([sample("scene_view"), sample("game_view")], game_pixels)
        };
        state.scene_lighting_2d = true;
        let (on, game_on) = capture(&mut app, &mut state);
        command(&mut app, &mut state, "Btn_SceneToggle2dLighting");
        let (off, game_off) = capture(&mut app, &mut state);
        assert_eq!(on[0], [0, 0, 0, 255], "lit zero-radiance sprite in Scene");
        assert_eq!(off[0], [255, 255, 255, 255], "Scene preview passthrough");
        assert_eq!(on[1], [0, 0, 0, 255], "lit zero-radiance sprite in Game");
        assert_eq!(on[1], off[1], "Game center must ignore the Scene switch");
        assert!(game_on == game_off, "Game region pixels differ after toggling Scene at {width}×{height}");
        assert!(!state.scene_dirty);
    }
}

#[test]
fn lighting_2d_zero_light_and_black_base_have_separate_status() {
    let (mut app, mut state) = setup();
    command(&mut app, &mut state, "Create_GlobalLight2D");
    let light = state.selected.unwrap();
    edit_field(&mut app, &mut state, "Input_Light2dIntensity", "0");
    let tree = ui(&mut app, &state, [1600.0, 900.0]);
    assert!(find_rect(&tree, "Light2dBlackBaseText").is_some());
    let sprite = app.world.spawn(SpriteRenderer::default()).id();
    let status = |app: &App, state: &EditorState| {
        let mut tree = UiTree::new();
        let body = tree.spawn("test", me_ui::WidgetKind::Panel, me_ui::UiStyle { width: Some(200.0), ..Default::default() });
        crate::inspector_lighting_2d::renderer_mode(&mut tree, app, state, body, sprite, app.world.get::<SpriteRenderer>(sprite).unwrap());
        tree.iter().filter_map(|(_, node)| match &node.kind {
            me_ui::WidgetKind::Label { text, .. } if node.name.starts_with("Renderer2dStatus::") => Some(text.as_str()), _ => None,
        }).collect::<Vec<_>>().join(" ")
    };
    assert!(status(&app, &state).contains("receives 0 light"));
    app.world.get_mut::<Light2D>(light).unwrap().enabled = false;
    assert!(status(&app, &state).contains("Zero-Light Passthrough"));
}

#[test]
fn realtime_light_inventory_scrolls_to_every_kind_and_keeps_row_identity() {
    use crate::tool_state::LightingTab;
    use me_render::{DirectionalLight, PointLight, SpotLight};
    use me_scene::SceneName;
    use winit::event::MouseScrollDelta;

    let (mut app, mut state) = setup();
    state.scene_is_2d = false;
    state.tools.light_tab = LightingTab::RealtimeLights;
    state.tools.light_folded.insert("LightSec_Sun".into());
    let parent = app.world.spawn_empty().id();
    let sun_a = app.world.spawn((SceneName("Twin Sun".into()), DirectionalLight::default())).id();
    let sun_b = app.world.spawn((SceneName("Twin Sun".into()), DirectionalLight::default(), me_ecs::ParentEntity(parent))).id();
    let points: Vec<_> = (0..12).map(|i| {
        app.world.spawn((SceneName(format!("Point {i:02}")), PointLight::default())).id()
    }).collect();
    let spot = app.world.spawn((SceneName("Spot".into()), SpotLight::default())).id();
    state.collapsed_nodes.insert(parent.to_bits());

    let panel = |app: &App, state: &EditorState| {
        let mut tree = UiTree::new();
        let root = crate::lighting_panel::build_lighting_panel(&mut tree, app, state, 200.0, 240.0);
        tree.set_root(root);
        tree.compute_layout(200.0, 240.0);
        if crate::lighting_panel::clamp_scroll(&mut tree, state) {
            tree.compute_layout(200.0, 240.0);
        }
        tree
    };
    let mut tree = panel(&app, &state);
    for id in ["LightTab_Env", "LightTab_Real", "LightTab_Post"] {
        let rect = find_rect(&tree, id).unwrap();
        assert!(rect.width > 20.0 && rect.x + rect.width <= 200.0);
    }
    for sun in [sun_a, sun_b] {
        assert!(find_rect(&tree, &format!("LightingSelect_Directional_{}", sun.to_bits())).is_some());
    }
    for point in &points {
        assert!(find_rect(&tree, &format!("LightingSelect_Point_{}", point.to_bits())).is_some());
    }
    let mut control = EditorInputController::default();
    for (kind, entity) in [("Directional", sun_b), ("Point", points[11]), ("Spot", spot)] {
        let id = format!("LightingSelect_{kind}_{}", entity.to_bits());
        let view = find_rect(&tree, "LightingScroll").unwrap();
        let row = find_rect(&tree, &id).unwrap();
        if row.y + row.height > view.y + view.height {
            control.handle_cursor_moved(view.x + 12.0, view.y + 12.0, Some(&tree), &mut state, &mut app);
            let dy = (row.y - view.y - 30.0) / 66.0;
            control.handle_wheel(MouseScrollDelta::LineDelta(0.0, -dy), Some(&tree), &mut state, &mut app);
            tree = panel(&app, &state);
        }
        let row = find_rect(&tree, &id).unwrap();
        let position = [row.x + row.width * 0.5, row.y + row.height * 0.5];
        assert_eq!(hover_name(&tree, position[0], position[1]), id);
        click(&mut control, &tree, &mut app, &mut state, position, MouseButton::Left);
        assert_eq!(state.selected, Some(entity));
        assert_eq!(state.script_ui.reveal_hierarchy.get(), Some(entity));
    }
    assert!(!state.collapsed_nodes.contains(&parent.to_bits()));

    let previous_max = state.tools.light_scroll_max.get();
    state.tools.light_scroll.set(previous_max);
    command(&mut app, &mut state, "LightSec_Points");
    let tree = panel(&app, &state);
    assert!(state.tools.light_scroll_max.get() < previous_max);
    assert_eq!(state.tools.light_scroll.get(), state.tools.light_scroll_max.get());
    assert!(find_rect(&tree, &format!("LightingSelect_Spot_{}", spot.to_bits())).is_some());
}

#[test]
fn lighting_mixer_reports_scene_and_game_frames_independently() {
    use crate::lighting_2d_panel::{self as mixer, PreviewStats};
    use me_render::{Lighting2DPreview, Lighting2DStats};
    use me_ui::{UiStyle, WidgetKind};

    let (mut app, mut state) = setup();
    let scene = Lighting2DStats {
        active_lights: 5,
        preview: Lighting2DPreview::Scene { enabled: true },
        ..Default::default()
    };
    let game = Lighting2DStats { active_lights: 7, lightmap_stride: 4, lightmap_slices: 2, ..Default::default() };
    let mut recorded = PreviewStats::default();
    recorded.record(2, false, game);
    recorded.record(1, true, game);
    assert!(recorded.game.is_none() && recorded.scene.is_none());
    recorded.record(2, true, game);
    recorded.record(0, false, scene);
    assert_eq!(recorded.scene, Some(scene));
    assert_eq!(recorded.game, Some(game));
    state.lighting_stats = recorded;

    let labels = |app: &App, state: &EditorState, prefix: &str| {
        let mut tree = UiTree::new();
        let root = tree.spawn("Lighting", WidgetKind::Panel, UiStyle { width: Some(200.0), ..Default::default() });
        tree.set_root(root);
        mixer::build(&mut tree, root, app, state);
        tree.iter().filter_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if node.name.starts_with(prefix) => Some(text.as_str()),
            _ => None,
        }).collect::<Vec<_>>().join(" ")
    };
    let scene_label = "Light2dMixerStatsScene";
    let game_label = "Light2dMixerStatsGame";
    assert_eq!(labels(&app, &state, scene_label), "Scene · Active lights: 5 · No light map");
    assert!(labels(&app, &state, game_label).contains("4×MRT Directional · 8 layer(s)"));
    command(&mut app, &mut state, "Btn_LightingScenePreview");
    assert_eq!(labels(&app, &state, scene_label), "Scene · 2D light preview off");
    assert!(labels(&app, &state, game_label).contains("Active lights: 7"));
    command(&mut app, &mut state, "Btn_LightingScenePreview");
    assert_eq!(labels(&app, &state, scene_label), "Scene · Preview stats unavailable");
    assert!(!state.scene_dirty);
    assert_eq!(mixer::preview_summary("Game", Some(game), true),
        "Game · Camera totals · Active lights: 7 · LightMap classes: 2");
    assert_eq!(mixer::preview_summary("Game", Some(Lighting2DStats::default()), false),
        "Game · Zero-light passthrough");
}

#[test]
fn high_2d_light_intensity_survives_slider_edits_and_undo() {
    let (mut app, mut state) = setup();
    command(&mut app, &mut state, "Create_GlobalLight2D");
    let entity = state.selected.unwrap();
    edit_field(&mut app, &mut state, "Input_Light2dIntensity", "32");
    let intensity = |app: &App| app.world.get::<Light2D>(entity).unwrap().intensity;
    assert!(actions::slider("Slider_Light2dIntensity", 0.515625, &mut state, &mut app));
    assert_eq!(intensity(&app), 33.0);
    assert!(actions::finish_slider(&mut state, &mut app, true));
    state.undo(&mut app);
    assert_eq!(intensity(&app), 32.0);
    assert!(actions::slider("Slider_Light2dIntensity", 1.0, &mut state, &mut app));
    assert_eq!(intensity(&app), 64.0);
    assert!(actions::finish_slider(&mut state, &mut app, false));
    assert_eq!(intensity(&app), 32.0);
}

#[cfg(test)]
#[path = "lighting_2d/lighting_2d_picker_entry_tests.rs"]
mod picker_entry_tests;

#[cfg(test)]
#[path = "lighting_2d/authoring_hit_tests.rs"]
mod authoring_hit_tests;
