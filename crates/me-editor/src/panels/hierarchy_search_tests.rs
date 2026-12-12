use super::{ROW_H, SCENE_ROOT_KEY, TOOLBAR_H, build_hierarchy_pane, hierarchy_search};
use crate::controls::EditorInputController;
use crate::controls_ctx::{find_named_rect, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusPanel, FocusedInput};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity, tilemap::Tilemap};
use me_render::{Camera3D, CameraProjection, DirectionalLight, Light2D, MeshRenderer, PointLight, SortingGroup, SpotLight, SpriteRenderer};
use me_scene::{LocalizedTextBinding, RectMask2D, SceneName, TransientSceneEntity, UiButton, UiImage, UiInputField, UiMask};
use me_ui::UiTree;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

fn expect_hits(app: &mut App, state: &mut EditorState, query: &str, expected: &[Entity]) {
    state.hierarchy_search = query.into();
    let mut expected = expected.to_vec();
    expected.sort_unstable_by_key(|e| e.index());
    assert_eq!(hierarchy_search::entities(app, state), expected, "{query}");
}

#[test]
fn hierarchy_search_matches_all_components_independently_of_icons() {
    let mut app = App::new();
    let mut state = EditorState::default();
    let field = app.world.spawn((SceneName("用户 Name".into()), UiImage::default(), UiInputField::default())).id();
    let fake = app.world.spawn((SceneName("InputField".into()), UiButton::default())).id();
    let mesh = app.world.spawn((LocalTransform::IDENTITY, MeshRenderer::default(), me_physics::RigidBody3D::default())).id();
    let collider = app.world.spawn((LocalTransform::IDENTITY, me_physics::Collider3D::default())).id();
    let sprite = app.world.spawn((SpriteRenderer::default(), SortingGroup::default(), Camera3D::default())).id();
    app.world.spawn((TransientSceneEntity, UiInputField::default(), SpriteRenderer::default()));

    for key in ["t:InputField", "T:UIInputField", "t:Image", "用户 t:inputfield name", "t:InputField t:image"] {
        expect_hits(&mut app, &mut state, key, &[field]);
    }
    expect_hits(&mut app, &mut state, "InputField", &[fake]);
    expect_hits(&mut app, &mut state, "t:ui", &[field, fake]);
    expect_hits(&mut app, &mut state, "t:Button", &[fake]);
    for key in ["t:MeshRenderer", "t:Mesh", "t:RigidBody", "t:MeshRenderer t:Physics"] {
        expect_hits(&mut app, &mut state, key, &[mesh]);
    }
    expect_hits(&mut app, &mut state, "t:Collider", &[collider]);
    expect_hits(&mut app, &mut state, "t:physics", &[mesh, collider]);
    for key in ["t:Sprite", "t:SpriteRenderer", "t:SortingGroup", "t:Group2D", "t:Camera"] {
        expect_hits(&mut app, &mut state, key, &[sprite]);
    }
    expect_hits(&mut app, &mut state, "t:renderer", &[sprite, mesh]);
    expect_hits(&mut app, &mut state, "t:UnknownComponent", &[]);
    expect_hits(&mut app, &mut state, "t:mesh t:SpriteRenderer", &[]);
    app.world.entity_mut(field).remove::<UiInputField>();
    expect_hits(&mut app, &mut state, "t:InputField", &[]);
}

#[test]
fn hierarchy_search_handles_lights_camera_masks_localization_and_tilemaps() {
    let mut app = App::new();
    let mut state = EditorState::default();
    let sun = app.world.spawn((LocalTransform::IDENTITY, DirectionalLight::default())).id();
    let point = app.world.spawn((LocalTransform::IDENTITY, PointLight::default())).id();
    let spot = app.world.spawn((SpotLight::default(), MeshRenderer::default())).id();
    let light2d = app.world.spawn((Light2D::default(), Camera3D { projection: CameraProjection::Orthographic, ..Default::default() })).id();
    let image = app.world.spawn((UiMask::default(), LocalizedTextBinding { enabled: true, ..Default::default() })).id();
    let rect = app.world.spawn(RectMask2D::default()).id();
    let map = app.world.spawn(Tilemap::default()).id();
    let empty = app.world.spawn(LocalTransform::IDENTITY).id();
    expect_hits(&mut app, &mut state, "t:light", &[sun, point, spot, light2d]);
    expect_hits(&mut app, &mut state, "t:SpotLight", &[spot]);
    expect_hits(&mut app, &mut state, "t:camera2d", &[light2d]);
    expect_hits(&mut app, &mut state, "t:mask", &[image, rect]);
    expect_hits(&mut app, &mut state, "t:UiMask", &[image]);
    expect_hits(&mut app, &mut state, "t:loc", &[image]);
    expect_hits(&mut app, &mut state, "t:missingloc", &[]);
    expect_hits(&mut app, &mut state, "t:tilemap", &[map]);
    expect_hits(&mut app, &mut state, "t:empty", &[empty]);
    expect_hits(&mut app, &mut state, &format!("Entity#{} t:empty", empty.index()), &[empty]);
}

struct Editor {
    app: App,
    state: EditorState,
    input: EditorInputController,
}

impl Editor {
    fn new() -> Self {
        let mut state = EditorState::default();
        state.focus_panel = FocusPanel::Hierarchy;
        state.show_sidebar_assets = false;
        Self { app: crate::build_editor_shell_app(true), state, input: EditorInputController::default() }
    }

    fn tree(&mut self, width: f32, rows: f32) -> UiTree {
        let height = TOOLBAR_H + rows * ROW_H;
        let mut tree = UiTree::new();
        let root = build_hierarchy_pane(&mut tree, &mut self.app, &self.state, width, height);
        tree.set_root(root);
        tree.compute_layout(width, height);
        tree
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn click(&mut self, tree: &UiTree, id: &str) {
        let rect = find_named_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
        self.input.cursor_px = [rect.x + rect.width / 2.0, rect.y + rect.height / 2.0];
        assert_eq!(hover_name(tree, self.input.cursor_px[0], self.input.cursor_px[1]), id);
        for phase in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, phase, tree, &mut self.state, &mut self.app, None);
        }
    }
}

#[test]
fn hierarchy_search_clear_button_and_empty_states_at_normal_and_narrow_widths() {
    for width in [320.0, 168.0] {
        let mut editor = Editor::new();
        let tree = editor.tree(width, 10.0);
        assert!(find_named_rect(&tree, "HierarchyEmpty").is_some());
        assert!(find_named_rect(&tree, "HierarchyNoResults").is_none());
        let parent = editor.app.world.spawn((LocalTransform::IDENTITY, SceneName("Root".into()))).id();
        let child = editor.app.world.spawn((ParentEntity(parent), SceneName("Child".into()), SpriteRenderer::default())).id();
        editor.state.collapsed_nodes.insert(parent.to_bits());
        let tree = editor.tree(width, 10.0);
        editor.click(&tree, "HierarchySearchInput");
        assert_eq!(editor.state.focused_input, FocusedInput::HierarchySearch);
        editor.input.handle_ime_commit("t:SpriteRenderer", &mut editor.state);
        let tree = editor.tree(width, 10.0);
        assert_eq!(editor.state.visible_hier_order.borrow().as_slice(), &[child]);
        assert!(find_named_rect(&tree, &format!("EntityRow_{}", child.to_bits())).is_some());
        editor.input.handle_ime_commit(" missing", &mut editor.state);
        let tree = editor.tree(width, 10.0);
        assert!(editor.state.visible_hier_order.borrow().is_empty());
        assert!(find_named_rect(&tree, "HierarchyNoResults").is_some());
        assert!(find_named_rect(&tree, "HierarchyEmpty").is_none());
        assert!(find_named_rect(&tree, "HierCollapseAll").is_none());
        let add = find_named_rect(&tree, "Hier_Create").unwrap();
        let field = find_named_rect(&tree, "HierarchySearchInput").unwrap();
        let clear = find_named_rect(&tree, "HierClearSearch").unwrap();
        assert!(add.x >= 0.0 && add.x + add.width <= field.x && field.width >= 64.0);
        assert!(field.x + field.width <= clear.x && clear.x + clear.width <= width);
        editor.state.hier_scroll = 320.0;
        editor.state.script_ui.hierarchy_scroll.set(Some(88.0));
        editor.click(&tree, "HierClearSearch");
        assert!(editor.state.hierarchy_search.is_empty());
        assert_eq!(editor.state.hier_scroll, 0.0);
        assert_eq!(editor.state.script_ui.hierarchy_scroll.get(), None);
        let tree = editor.tree(width, 10.0);
        assert!(find_named_rect(&tree, "HierCollapseAll").is_some());
        assert!(find_named_rect(&tree, "HierSceneRoot").is_some());
        assert_eq!(editor.state.visible_hier_order.borrow().as_slice(), &[parent]);
    }
}

#[test]
fn hierarchy_search_keyboard_and_ime_do_not_select_stale_rows() {
    let mut editor = Editor::new();
    let stale = editor.app.world.spawn(LocalTransform::IDENTITY).id();
    let a = editor.app.world.spawn((UiInputField::default(), SceneName("账号 A".into()))).id();
    let b = editor.app.world.spawn((UiInputField::default(), SceneName("账号 B".into()))).id();
    editor.state.visible_hier_order.borrow_mut().push(stale);
    editor.state.fold_hierarchy = true;
    editor.key(KeyCode::KeyF, ModifiersState::CONTROL);
    assert_eq!(editor.state.focused_input, FocusedInput::HierarchySearch);
    assert!(!editor.state.fold_hierarchy);
    editor.state.hier_scroll = 200.0;
    editor.state.script_ui.hierarchy_scroll.set(Some(120.0));
    editor.state.script_ui.reveal_hierarchy.set(Some(stale));
    editor.input.handle_ime_commit("t:InputField 账号无", &mut editor.state);
    assert_eq!(editor.state.hier_scroll, 0.0);
    assert_eq!(editor.state.script_ui.hierarchy_scroll.get(), None);
    assert_eq!(editor.state.script_ui.reveal_hierarchy.get(), None);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.selected, None);
    assert_eq!(editor.state.focused_input, FocusedInput::HierarchySearch);
    editor.key(KeyCode::Backspace, ModifiersState::empty());
    editor.key(KeyCode::ArrowDown, ModifiersState::empty());
    assert_eq!(editor.state.selected, Some(a));
    editor.key(KeyCode::ArrowDown, ModifiersState::empty());
    assert_eq!(editor.state.selected, Some(b));
    editor.key(KeyCode::ArrowUp, ModifiersState::empty());
    assert_eq!(editor.state.selected, Some(a));
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    assert_eq!(editor.state.hierarchy_search, "t:InputField 账号");
    editor.key(KeyCode::ArrowLeft, ModifiersState::empty());
    assert!(!editor.state.collapsed_nodes.contains(&a.to_bits()));
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert!(editor.state.hierarchy_search.is_empty());
    assert_eq!(editor.state.selected, Some(a));
    editor.state.focus_panel = FocusPanel::Scene;
    editor.key(KeyCode::KeyF, ModifiersState::CONTROL);
    assert_eq!(editor.state.focused_input, FocusedInput::None);
}

#[test]
fn hierarchy_search_flat_results_do_not_fold_or_jump_visible_rows() {
    let mut editor = Editor::new();
    let mut rows = vec![editor.app.world.spawn(SpriteRenderer::default()).id()];
    for _ in 1..8 { rows.push(editor.app.world.spawn((ParentEntity(rows[0]), SpriteRenderer::default())).id()); }
    editor.state.collapsed_nodes.insert(SCENE_ROOT_KEY);
    editor.state.hierarchy_search = "t:sprite".into();
    editor.state.script_ui.reveal_hierarchy.set(Some(rows[1]));
    let tree = editor.tree(240.0, 3.0);
    assert!(find_named_rect(&tree, &format!("Fold_Ent_{}", rows[0].to_bits())).is_none());
    assert_eq!(editor.state.script_ui.hierarchy_scroll.get(), Some(0.0));
    editor.state.script_ui.reveal_hierarchy.set(Some(rows[6]));
    editor.tree(240.0, 3.0);
    assert_eq!(editor.state.script_ui.hierarchy_scroll.get(), Some(ROW_H * 4.0));
    editor.state.script_ui.reveal_hierarchy.set(Some(rows[7]));
    let tree = editor.tree(168.0, 0.75);
    assert!(find_named_rect(&tree, &format!("EntityRow_{}", rows[7].to_bits())).is_some());
}
