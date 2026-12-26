use super::*;
use crate::state::GameAspect;
use me_render::{DebugViewMode, ExtractedScene};
use me_scene::{CanvasRenderMode, CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage};
use me_ui::UiPainter;
use me_ui_bridge::CanvasRuntime;

fn checked(tree: &UiTree, id: &str) -> bool {
    let row = tree.iter().find(|(_, node)| node.name == id).unwrap().1;
    row.children.iter().any(|child| {
        tree.get(*child).is_some_and(|node| matches!(&node.kind,
            WidgetKind::Icon { glyph, .. } if *glyph == me_ui::icons::lucide::CHECK))
    })
}

#[test]
fn terminal_scene_shading_menu_and_shortcuts_reach_scene_view_extraction() {
    let mut editor = Editor::new();
    let mesh = editor.node("Display mesh", None, 0);
    editor.app.world.entity_mut(mesh).insert(MeshRenderer::default());
    let camera = editor.node("Game camera", None, 1);
    editor.app.world.entity_mut(camera).insert(Camera3D::default());
    editor.state.scene_is_2d = false;
    editor.state.focus_panel = FocusPanel::Scene;
    editor.app.tick_edit_only();
    let expect_view = |editor: &Editor, expected| {
        let published = editor.app.world.resource::<ExtractedScene>();
        assert_eq!(published.debug_mode, expected);
        let viewport = crate::viewport_scene::build_viewport_scene(&editor.app, &editor.state, true, 1.5);
        assert_eq!(viewport.debug_mode, expected);
        assert!(viewport.draws.iter().any(|draw| draw.entity == mesh));
        let game = crate::viewport_scene::build_viewport_scene(&editor.app, &editor.state, false, 1.5);
        assert_eq!(game.active_camera, Some(camera));
        assert_eq!(game.debug_mode, DebugViewMode::Lit);
    };
    editor.key(KeyCode::Digit2, Mods::empty());
    let modes = [
        ("ViewMode_Lit", KeyCode::Digit1, DebugViewMode::Lit),
        ("ViewMode_ShadedWire", KeyCode::Digit7, DebugViewMode::ShadedWireframe),
        ("ViewMode_Wireframe", KeyCode::Digit4, DebugViewMode::Wireframe),
        ("ViewMode_Normal", KeyCode::Digit2, DebugViewMode::Normal),
        ("ViewMode_Albedo", KeyCode::Digit3, DebugViewMode::Albedo),
        ("ViewMode_Depth", KeyCode::Digit5, DebugViewMode::Depth),
        ("ViewMode_Overdraw", KeyCode::Digit6, DebugViewMode::Overdraw),
    ];
    for (id, key, mode) in modes {
        let menu = editor.top(OpenMenu::Shading, "ShadingBtn");
        assert!(!checked(&menu, id));
        editor.click(&menu, id, MouseButton::Left);
        editor.app.tick_edit_only();
        expect_view(&editor, mode);
        let menu = editor.top(OpenMenu::Shading, "ShadingBtn");
        assert!(checked(&menu, id));
        assert_eq!(has(&menu, "OverdrawLegend"), mode == DebugViewMode::Overdraw);
        let other = if mode == DebugViewMode::Lit { "ViewMode_Normal" } else { "ViewMode_Lit" };
        editor.click(&menu, other, MouseButton::Left);
        editor.key(key, Mods::empty());
        expect_view(&editor, mode);
    }

    assert_eq!(editor.history(), 0);
    assert!(!editor.state.scene_dirty);
}

#[test]
fn terminal_hierarchy_create_toolbar_spawns_undoable_root_while_parent_selected() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", None, 0);
    let child = editor.node("Child", Some(parent), 0);
    let focus = Vec3::new(3.0, 1.75, -4.0);
    editor.state.cam_target = focus;
    editor.select(Some(parent));
    let menu = editor.top(OpenMenu::Create, "Hier_Create");
    editor.click(&menu, "CreateEmptyBtn", MouseButton::Left);
    let created = editor.selected();
    assert_ne!(created, parent);
    assert_eq!(editor.parent(created), None);
    assert_eq!(editor.children(parent), [child]);
    near(editor.app.world.get::<LocalTransform>(created).unwrap().translation_vec(), focus);
    assert!(editor.app.world.get::<MeshRenderer>(created).is_none());
    assert_eq!(editor.history(), 1);
    editor.undo();
    assert!(editor.app.world.get_entity(created).is_err());
    assert_eq!(editor.children(parent), [child]);
}

#[test]
fn terminal_shader_picker_pbr_and_unlit_publish_material_and_restore_history() {
    let mut editor = Editor::new();
    let original = MeshRenderer {
        shading_model: 1,
        base_color: [0.21, 0.42, 0.63, 1.0],
        metallic: 0.37,
        ..Default::default()
    };
    let template = editor.node("Material owner", None, 0);
    editor.app.world.entity_mut(template).insert(original);
    let light = editor.node("Sun", None, 1);
    editor.app.world.entity_mut(light).insert(DirectionalLight::default());
    let prefab = me_scene::capture_prefab_subtree(&mut editor.app.world, template).unwrap().prefab;
    let linked = me_scene::instantiate_linked_prefab(
        &mut editor.app.world,
        &prefab,
        me_scene::PrefabSourceRef { path: "assets/Material.prefab.ron".into(), guid: None },
        Vec3::X,
    ).unwrap()[0];

    let published_shader = |editor: &Editor, entity| {
        let scene = crate::viewport_scene::build_viewport_scene(&editor.app, &editor.state, true, 1.5);
        assert!(scene.dir_light.is_some());
        scene.draws.iter().find(|draw| draw.entity == entity).unwrap().metallic_roughness_model[2]
    };

    for owner in [template, linked] {
        editor.select(Some(owner));
        editor.state.focus_panel = FocusPanel::Inspector;
        editor.state.fold_material = false;
        for (id, shader) in [("Shader_0", 0), ("Shader_2", 2)] {
            let menu = editor.top(OpenMenu::ShaderPick, "CycleShaderBtn");
            assert!(checked(&menu, "Shader_1"));
            editor.click(&menu, id, MouseButton::Left);
            let mesh = editor.app.world.get::<MeshRenderer>(owner).unwrap();
            assert_eq!(mesh.shading_model, shader);
            assert_eq!(mesh.base_color, original.base_color);
            assert_eq!(mesh.metallic, original.metallic);
            assert_eq!(published_shader(&editor, owner), shader as f32);
            if owner == linked {
                assert!(editor.app.world.get::<PrefabInstanceNode>(linked).unwrap().overridden_fields.contains("mesh.shading_model"));
                assert_eq!(editor.app.world.get::<MeshRenderer>(template).unwrap().shading_model, 1);
            }
            let menu = editor.top(OpenMenu::ShaderPick, "CycleShaderBtn");
            assert!(checked(&menu, id));
            editor.state.close_menus();
            assert_eq!(editor.history(), 1);
            editor.undo();
            assert_eq!(editor.app.world.get::<MeshRenderer>(owner).unwrap().shading_model, 1);
            assert_eq!(published_shader(&editor, owner), 1.0);
            if owner == linked {
                assert!(!editor.app.world.get::<PrefabInstanceNode>(linked).unwrap().overridden_fields.contains("mesh.shading_model"));
            }
        }
    }
}

fn live_game(editor: &mut Editor) -> UiTree {
    editor.state.build_live_viewport_tree(
        &mut editor.app, [WIDTH as u32, HEIGHT as u32], UiPainter::collect,
    ).0
}

#[test]
fn terminal_game_aspect_menu_reflows_canvas_and_releases_capture_at_both_ratios() {
    let mut editor = Editor::new();
    let camera = editor.node("Game camera", None, 0);
    editor.app.world.entity_mut(camera).insert(Camera3D::default());
    let canvas = editor.node("Canvas", None, 1);
    editor.app.world.entity_mut(canvas).insert((
        UiCanvas { render_mode: CanvasRenderMode::ScreenSpaceOverlay, ..Default::default() },
        CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() },
    ));
    let button = editor.node("Button", Some(canvas), 0);
    editor.app.world.entity_mut(button).insert((
        RectTransform { anchor_min: [0.0, 0.0], anchor_max: [1.0, 1.0], size_delta: [-80.0, -60.0], ..Default::default() },
        UiImage::default(),
        UiButton::default(),
    ));
    editor.app.tick_edit_only();
    editor.state.open_dock_panel("game_view", "Game", &["scene_view"]);
    editor.state.focus_panel = FocusPanel::Game;
    editor.state.toggle_maximize_focused_panel();
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    assert!(editor.state.dock.is_tab_active("game_view"));

    let initial = live_game(&mut editor);
    let initial_slot = find_rect(&initial, "game_view").unwrap();
    let mut last_width = editor.app.world.resource::<CanvasRuntime>().frame().layout(canvas).unwrap().logical_size[0];
    let first = center(initial_slot);
    editor.mouse(&initial, first, MouseButton::Left);
    assert!(editor.state.game_capture_owned());
    assert_eq!(editor.state.game_input.last_hit, Some(button));

    for (id, aspect, ratio) in [
        ("Aspect_4x3", GameAspect::Ratio4x3, 4.0 / 3.0),
        ("Aspect_9x16", GameAspect::Ratio9x16, 9.0 / 16.0),
    ] {
        let pane = live_game(&mut editor);
        editor.click(&pane, "GameAspectBtn", MouseButton::Left);
        assert_eq!(editor.state.open_menu, OpenMenu::GameAspect);
        let menu = live_game(&mut editor);
        editor.click(&menu, id, MouseButton::Left);
        assert_eq!(editor.state.game_aspect, aspect);
        assert_eq!(editor.app.world.get_resource::<GameAspect>(), Some(&aspect));
        assert!(!editor.state.game_capture_owned());
        let pane = live_game(&mut editor);
        let stage = find_rect(&pane, "GameViewportStage").unwrap();
        let slot = find_rect(&pane, "game_view").unwrap();
        assert!((slot.width / slot.height - ratio).abs() < 0.002, "{slot:?}");
        assert!(slot.width < stage.width);
        assert!((center(stage)[0] - center(slot)[0]).abs() < 1.0);
        let frame = editor.app.world.resource::<CanvasRuntime>().frame();
        let width = frame.layout(canvas).unwrap().logical_size[0];
        assert!(width < last_width);
        last_width = width;

        let bar = [stage.x + 2.0, center(slot)[1]];
        assert!(!crate::game_input::game_view_hit(&pane, bar));
        editor.mouse(&pane, bar, MouseButton::Left);
        assert!(!editor.state.game_capture_owned());
        editor.mouse(&pane, center(slot), MouseButton::Left);
        assert!(editor.state.game_capture_owned());
        assert_eq!(editor.state.game_input.last_hit, Some(button));
        editor.input.handle_cursor_moved(bar[0], bar[1], Some(&pane), &mut editor.state, &mut editor.app);
        editor.state.flush_game_pointer(&mut editor.app);
        assert_eq!(editor.state.game_input.last_hit, None);
    }

    assert_eq!(editor.history(), 0);
    assert!(!editor.state.scene_dirty);
}
const NESTED_FIXTURE: &str = "assets/prefab-nested-instances";

fn open_nested_fixture(editor: &mut Editor) {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let stage = editor.state.project_root.join(NESTED_FIXTURE);
    crate::headless_canvas::copy_fixture(&repo.join(NESTED_FIXTURE), &stage).unwrap();
    editor.state.open_scene_document(&stage.join("scenes/TwoInstances.mscene.ron"), &mut editor.app).unwrap();
}

fn record_entity(editor: &mut Editor, id: u64) -> Entity {
    editor.app.world.query::<Entity>().iter(&editor.app.world)
        .find(|&entity| me_scene::scene_record_id(&editor.app.world, entity) == Some(id))
        .unwrap_or_else(|| panic!("Missing scene record {id}"))
}

fn position_popup(editor: &mut Editor, field: &str) -> UiTree {
    let tree = editor.tree();
    editor.click(&tree, field, MouseButton::Right);
    assert_eq!(editor.state.open_menu, OpenMenu::PrefabFieldContext);
    editor.tree()
}

#[test]
fn terminal_prefab_inherited_placement_popup_is_read_only_for_mouse_and_keyboard() {
    let mut editor = Editor::new();
    open_nested_fixture(&mut editor);
    let nested = record_entity(&mut editor, 130);
    let before = *editor.app.world.get::<RectTransform>(nested).unwrap();
    assert_ne!(before.anchored_position, [0.0; 2]);
    editor.select(Some(nested));

    let popup = position_popup(&mut editor, "CanvasEdit_RectPosX");
    assert!(has_text(&popup, "Position inherited from P"));
    assert!(has_text(&popup, "Nested placement is locked in the scene"));
    assert!(!has(&popup, "FieldCtx_RevertField"));
    assert!(!has(&popup, "FieldCtx_RevertRootOrigin"));
    assert!(editor.state.menu_navigation.focus.is_none());
    for code in [KeyCode::ArrowDown, KeyCode::Tab, KeyCode::Enter, KeyCode::Space] {
        editor.key(code, Mods::empty());
        assert_eq!(editor.state.open_menu, OpenMenu::PrefabFieldContext);
        assert!(editor.state.menu_navigation.focus.is_none());
    }

    let disabled = center(find_rect(&popup, "ActivePopoverMenu_Disabled_0").unwrap());
    editor.mouse(&popup, disabled, MouseButton::Left);
    assert_eq!(editor.app.world.get::<RectTransform>(nested), Some(&before));
    assert_eq!(editor.history(), 0);
    assert!(!editor.state.scene_dirty);
}

#[test]
fn terminal_prefab_position_origin_keeps_root_name_and_nested_overrides() {
    let mut editor = Editor::new();
    open_nested_fixture(&mut editor);
    let root = record_entity(&mut editor, 200);
    let overridden_member = record_entity(&mut editor, 221);
    let before = *editor.app.world.get::<RectTransform>(root).unwrap();
    assert_ne!(before.anchored_position, [0.0; 2]);
    let overrides = editor.app.world.get::<PrefabInstanceNode>(overridden_member).unwrap().overridden_fields.clone();
    assert!(overrides.contains("ui_image.color"));
    let color = editor.app.world.get::<UiImage>(overridden_member).unwrap().color;
    editor.select(Some(root));
    editor.key(KeyCode::F2, Mods::empty());
    editor.state.rename_draft = "Custom instance name".into();
    editor.key(KeyCode::Enter, Mods::empty());
    assert_eq!(editor.app.world.get::<SceneName>(root).unwrap().0, "Custom instance name");

    let popup = position_popup(&mut editor, "CanvasEdit_RectPosX");
    assert!(popup.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. }
        if text.starts_with("Revert Position to Prefab Origin ("))));
    editor.click(&popup, "FieldCtx_RevertRootOrigin", MouseButton::Left);
    assert_eq!(editor.app.world.get::<RectTransform>(root).unwrap().anchored_position, [0.0; 2]);
    assert_eq!(editor.app.world.get::<SceneName>(root).unwrap().0, "Custom instance name");
    assert_eq!(editor.app.world.get::<PrefabInstanceNode>(overridden_member).unwrap().overridden_fields, overrides);
    assert_eq!(editor.app.world.get::<UiImage>(overridden_member).unwrap().color, color);
    editor.undo();
    assert_eq!(editor.app.world.get::<RectTransform>(root), Some(&before));
}

#[test]
fn terminal_prefab_transform_origin_uses_the_same_position_menu() {
    let mut editor = Editor::new();
    let template = editor.node("Template", None, 0);
    let prefab = me_scene::capture_prefab_subtree(&mut editor.app.world, template).unwrap().prefab;
    let offset = Vec3::new(12.0, -3.0, 5.0);
    let root = me_scene::instantiate_linked_prefab(
        &mut editor.app.world, &prefab,
        me_scene::PrefabSourceRef { path: "assets/Transform.prefab.ron".into(), guid: None }, offset,
    ).unwrap()[0];
    editor.select(Some(root));
    editor.state.fold_transform = false;
    let popup = position_popup(&mut editor, "Scrub_Pos_X");
    assert!(has(&popup, "FieldCtx_RevertRootOrigin"));
    editor.key(KeyCode::Enter, Mods::empty());
    assert_eq!(editor.app.world.get::<LocalTransform>(root).unwrap().translation, [0.0; 3]);
    assert_eq!(editor.history(), 1);
    let popup = position_popup(&mut editor, "Scrub_Pos_X");
    assert!(has_text(&popup, "Revert Position to Prefab Origin"));
    assert!(!has(&popup, "FieldCtx_RevertRootOrigin"));
    editor.key(KeyCode::Escape, Mods::empty());
    editor.undo();
    assert_eq!(editor.app.world.get::<LocalTransform>(root).unwrap().translation, offset.to_array());
}
