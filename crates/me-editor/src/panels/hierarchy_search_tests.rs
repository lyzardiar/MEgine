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

#[test]
fn hierarchy_order_reuses_rows_and_refreshes_live_edits_before_redraw() {
    use super::hierarchy_order::{rows, selectable};
    use me_ecs::{SiblingIndex, SiblingOrdinal};
    use std::sync::Arc;

    let mut app = App::new();
    let mut state = EditorState::default();
    let root = app.world.spawn((LocalTransform::IDENTITY, SiblingIndex(0))).id();
    let front = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(root), SiblingIndex(1), SiblingOrdinal(1), SceneName("Before".into()))).id();
    let back = app.world.spawn((LocalTransform::IDENTITY, ParentEntity(root), SiblingIndex(1), SiblingOrdinal(2))).id();
    let original = rows(&mut app, &state);
    assert!(Arc::ptr_eq(&original, &rows(&mut app, &state)));
    assert_eq!(selectable(&mut app, &state), [root, front, back]);

    app.world.get_mut::<SiblingOrdinal>(back).unwrap().0 = 0;
    assert_eq!(selectable(&mut app, &state), [root, back, front]);
    app.world.get_mut::<SiblingIndex>(front).unwrap().0 = 0;
    assert_eq!(selectable(&mut app, &state), [root, front, back]);
    state.collapsed_nodes.insert(root.to_bits());
    assert_eq!(selectable(&mut app, &state), [root]);
    app.world.entity_mut(front).remove::<ParentEntity>();
    assert_eq!(selectable(&mut app, &state), [front, root]);

    app.world.get_mut::<SceneName>(front).unwrap().0 = "After".into();
    state.hierarchy_search = "After".into();
    assert_eq!(selectable(&mut app, &state), [front]);
    state.hierarchy_search.clear();
    let created = app.world.spawn((LocalTransform::IDENTITY, SiblingIndex(2))).id();
    app.world.despawn(front);
    assert_eq!(selectable(&mut app, &state), [root, created]);
    app.world.entity_mut(created).insert(TransientSceneEntity);
    assert_eq!(selectable(&mut app, &state), [root]);
}

#[test]
fn hierarchy_viewport_keeps_a_folded_sort_peer_and_the_next_rail() {
    use me_ecs::{HierarchyOrder, SiblingIndex};
    use me_ui::WidgetKind;

    let mut editor = Editor::new();
    let group = editor.app.world.spawn((SortingGroup::default(), SiblingIndex(0))).id();
    let front = editor.app.world.spawn((ParentEntity(group), SiblingIndex(0), HierarchyOrder(0), SpriteRenderer::default())).id();
    let folder = editor.app.world.spawn((LocalTransform::IDENTITY, ParentEntity(group), SiblingIndex(1))).id();
    let peer = editor.app.world.spawn((ParentEntity(folder), HierarchyOrder(1), SpriteRenderer::default())).id();
    editor.state.collapsed_nodes.insert(folder.to_bits());
    editor.state.selected = Some(peer);
    let front_id = format!("EntityRow_{}", front.to_bits());
    let folder_id = format!("EntityRow_{}", folder.to_bits());
    let rail = format!("{front_id}::rail_1");
    let rank = format!("{front_id}::tie_rank");

    let tree = editor.tree(344.0, 2.0);
    assert_eq!(editor.state.visible_hier_order.borrow().as_slice(), &[group, front, folder]);
    assert!(!tree.iter().any(|(_, n)| n.name == folder_id));
    assert_eq!(tree.iter().find(|(_, n)| n.name == rail).unwrap().1.style.height, Some(ROW_H));
    assert!(tree.iter().any(|(_, n)| n.name == rank && matches!(&n.kind, WidgetKind::Label { text, .. } if text == "#1/2 ↓")));

    let is_ranked = |editor: &mut Editor| editor.tree(344.0, 2.0).iter().any(|(_, n)| n.name == rank);
    editor.state.hidden_entities.insert(peer.to_bits());
    assert!(is_ranked(&mut editor));
    editor.app.world.entity_mut(folder).insert(me_scene::SceneActive(false));
    assert!(!is_ranked(&mut editor));
    editor.app.world.entity_mut(folder).remove::<me_scene::SceneActive>();
    editor.app.world.get_mut::<SpriteRenderer>(peer).unwrap().enabled = false;
    assert!(!is_ranked(&mut editor));
    editor.app.world.get_mut::<SpriteRenderer>(peer).unwrap().enabled = true;
    editor.app.world.entity_mut(folder).insert(SortingGroup::default());
    assert!(!is_ranked(&mut editor));
    editor.app.world.get_mut::<SortingGroup>(folder).unwrap().enabled = false;
    assert!(is_ranked(&mut editor));
    editor.app.world.entity_mut(folder).insert(me_scene::UiCanvas::default());
    assert!(!is_ranked(&mut editor));
    editor.app.world.entity_mut(folder).remove::<me_scene::UiCanvas>();
    assert!(is_ranked(&mut editor));

    editor.app.world.entity_mut(folder).remove::<ParentEntity>();
    let tree = editor.tree(344.0, 2.0);
    assert!(!tree.iter().any(|(_, n)| n.name == rank));
    assert_eq!(tree.iter().find(|(_, n)| n.name == rail).unwrap().1.style.height, Some(13.0));

    editor.app.world.entity_mut(peer).insert((ParentEntity(group), SiblingIndex(1)));
    assert!(editor.tree(344.0, 2.0).iter().any(|(_, n)| n.name == rank));
    editor.app.world.despawn(peer);
    assert!(!editor.tree(344.0, 2.0).iter().any(|(_, n)| n.name == rank));
}

#[test]
fn hierarchy_search_lists_cycle_members_without_sort_ranks() {
    let mut editor = Editor::new();
    let a = editor.app.world.spawn((SortingGroup::default(), SceneName("Cycle A".into()))).id();
    let b = editor.app.world.spawn((SortingGroup::default(), SceneName("Cycle B".into()), ParentEntity(a))).id();
    editor.app.world.entity_mut(a).insert(ParentEntity(b));
    let front = editor.app.world.spawn((SceneName("Cycle Sprite A".into()), ParentEntity(b), SpriteRenderer::default())).id();
    let peer = editor.app.world.spawn((SceneName("Cycle Sprite B".into()), ParentEntity(b), SpriteRenderer::default())).id();
    let front_rank = format!("EntityRow_{}::tie_rank", front.to_bits());
    let tree = editor.tree(344.0, 8.0);
    assert!(editor.state.visible_hier_order.borrow().is_empty());
    assert!(!tree.iter().any(|(_, n)| n.name.starts_with("EntityRow_")));

    editor.state.hierarchy_search = "Cycle".into();
    editor.state.selected = Some(b);
    let tree = editor.tree(344.0, 8.0);
    assert_eq!(editor.state.visible_hier_order.borrow().as_slice(), &[a, b, front, peer]);
    assert!(!tree.iter().any(|(_, n)| n.name.ends_with("::tie_rank")));
    assert!(!EditorState::is_entity_active(&editor.app, a));
    editor.app.world.entity_mut(a).remove::<ParentEntity>();
    assert!(EditorState::is_entity_active(&editor.app, b));
    editor.state.hierarchy_search.clear();
    let tree = editor.tree(344.0, 8.0);
    assert_eq!(editor.state.visible_hier_order.borrow().as_slice(), &[a, b, front, peer]);
    assert!(tree.iter().any(|(_, n)| n.name == front_rank));
}

#[test]
#[ignore = "manual CPU timing"]
fn hierarchy_profiler_cpu_timing() {
    use std::{hint::black_box, time::Instant};

    fn measure(editor: &mut Editor, case: &str, drag: bool) {
        const WARMUP: usize = 8;
        const SAMPLES: usize = 41;
        let mut timings = Vec::with_capacity(SAMPLES);
        for sample in 0..WARMUP + SAMPLES {
            let start = Instant::now();
            let mut tree = UiTree::new();
            let root = build_hierarchy_pane(&mut tree, &mut editor.app, &editor.state, 344.0, 560.0);
            if drag {
                tree.set_root(root);
                tree.compute_layout(344.0, 560.0);
                assert!(crate::hierarchy_reparent::overlay(&mut tree, root, &editor.state, &editor.app, [344.0, 560.0]));
            }
            black_box(&tree);
            let elapsed = start.elapsed().as_micros();
            if sample >= WARMUP { timings.push(elapsed); }
        }
        timings.sort_unstable();
        println!("hierarchy_cpu {case} n={SAMPLES} median_us={} p95_us={}", timings[SAMPLES / 2], timings[(SAMPLES * 95).div_ceil(100) - 1]);
    }

    let mut wide = Editor::new();
    for _ in 0..20_000 {
        wide.app.world.spawn(LocalTransform::IDENTITY);
    }
    wide.state.collapsed_nodes.insert(SCENE_ROOT_KEY);
    measure(&mut wide, "wide_root_collapsed", false);
    wide.state.collapsed_nodes.clear();
    measure(&mut wide, "wide_expanded", false);

    let mut deep = Editor::new();
    let source = deep.app.world.spawn(LocalTransform::IDENTITY).id();
    let group = deep.app.world.spawn(SortingGroup::default()).id();
    for _ in 0..64 {
        let mut parent = group;
        for _ in 0..80 {
            parent = deep.app.world.spawn((ParentEntity(parent), SpriteRenderer::default())).id();
        }
    }
    deep.state.selected = Some(group);
    deep.state.collapsed_nodes.insert(group.to_bits());
    measure(&mut deep, "deep_group_collapsed", false);
    deep.state.collapsed_nodes.clear();
    measure(&mut deep, "deep_group_expanded", false);

    crate::hierarchy_reparent::begin(&mut deep.state, &mut deep.app, source);
    let tree = deep.tree(344.0, (560.0 - TOOLBAR_H) / ROW_H);
    let target = find_named_rect(&tree, &format!("EntityRow_{}", group.to_bits())).expect("group row");
    let cursor = [target.x + target.width / 2.0, target.y + target.height / 2.0];
    crate::hierarchy_reparent::track(&tree, &mut deep.state, &deep.app, cursor);
    assert_eq!(deep.state.hier_drop_target, Some(group.to_bits()));
    measure(&mut deep, "deep_group_drag_preview", true);
}
