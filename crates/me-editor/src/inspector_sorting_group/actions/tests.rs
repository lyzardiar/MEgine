use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, inspector_sorting_group as ui, keyboard::EditorKeyInput, workspace::find_rect};
use me_render::{Light2D, LightMode2D, SortingLayerMask2D, SpriteRenderer};
use me_scene::{RectTransform, TransactionLog, UiCanvas};
use me_ui::{UiTree, WidgetKind};
use winit::event::{ElementState, MouseButton};

#[cfg(test)]
#[path = "tests/layer_menu.rs"]
mod layer_menu;

struct Editor { app: App, state: EditorState, input: EditorInputController }

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(crate::state::EditorLayout::Default);
        state.new_2d_scene(&mut app);
        state.rect_tool = false;
        state.scene_dirty = false;
        Self { app, state, input: EditorInputController::default() }
    }

    fn node(&mut self, name: &str, parent: Option<Entity>) -> Entity {
        let mut entity = self.app.world.spawn((SceneName(name.into()), LocalTransform::IDENTITY, WorldTransform::default()));
        if let Some(parent) = parent { entity.insert(ParentEntity(parent)); }
        entity.id()
    }

    fn select(&mut self, entity: Entity) { self.state.select_entity(Some(entity), &self.app); cancel_stale(&mut self.state, &mut self.app); }
    fn group(&self, entity: Entity) -> &SortingGroup { self.app.world.get(entity).unwrap() }
    fn tx(&self) -> &TransactionLog { self.app.world.resource() }
    fn command(&mut self, id: &str) { assert!(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}"); }
    fn key(&mut self, code: Option<KeyCode>, text: Option<&str>) {
        self.input.route_key(EditorKeyInput { code, pressed: true, repeat: false, text }, &mut self.state, &mut self.app, None);
    }

    fn inspector(&self, width: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, width, 1600.0);
        tree.set_root(root);
        tree.compute_layout(width, 1600.0);
        tree
    }

    fn press(&mut self, tree: &UiTree, id: &str) -> [f32; 2] {
        let r = find_rect(tree, id).unwrap();
        let point = [r.x + r.width * 0.5, r.y + r.height * 0.5];
        assert_eq!(hover_name(tree, point[0], point[1]), id);
        self.input.cursor_px = point;
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, tree, &mut self.state, &mut self.app, None);
        point
    }

    fn move_x(&mut self, tree: &UiTree, point: [f32; 2], delta: f32) {
        self.input.handle_cursor_moved(point[0] + delta, point[1], Some(tree), &mut self.state, &mut self.app);
    }

    fn release(&mut self, tree: &UiTree) {
        self.input.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, &mut self.state, &mut self.app, None);
    }
}

fn labels(tree: &UiTree, id: &str) -> String {
    tree.iter().filter(|(_, node)| node.name.starts_with(id)).filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()), _ => None,
    }).collect::<Vec<_>>().join(" ")
}

fn color(tree: &UiTree, id: &str) -> [f32; 4] {
    tree.iter().find(|(_, node)| node.name == id).unwrap().1.style.border_color
}

#[test]
fn sorting_group_create_attach_search_duplicate_and_remove() {
    let mut ed = Editor::new();
    let parent = ed.node("Parent", None);
    ed.select(parent);
    ed.state.collapsed_nodes.insert(parent.to_bits());
    ed.command(CREATE);
    let child = ed.state.selected.unwrap();
    assert_eq!(ed.app.world.get::<ParentEntity>(child).unwrap().0, parent);
    assert_eq!(*ed.group(child), SortingGroup::default());
    assert_eq!(ed.tx().undo_len(), 1);
    assert!(!ed.state.collapsed_nodes.contains(&parent.to_bits()));
    assert!(ed.app.world.get::<RectTransform>(child).is_none() && !ed.state.rect_tool);
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Create Sorting Group"));
    assert!(ed.app.world.get_entity(child).is_err());
    assert_eq!(ed.state.redo(&mut ed.app).as_deref(), Some("Create Sorting Group"));

    let canvas = ed.node("Canvas", None);
    ed.app.world.entity_mut(canvas).insert(UiCanvas::default());
    ed.select(canvas);
    let canvas_tool = ed.state.rect_tool;
    ed.state.scene_ctx_point_2d = Some(me_base::Vec3::new(3.0, 4.0, 0.0));
    ed.command(CREATE);
    let root = ed.state.selected.unwrap();
    assert!(ed.app.world.get::<ParentEntity>(root).is_none());
    assert_eq!(ed.app.world.get::<LocalTransform>(root).unwrap().translation, [3.0, 4.0, 0.0]);
    assert!(ed.state.status_message.contains("Created Sorting Group at Scene Root"));
    assert_eq!(ed.state.rect_tool, canvas_tool);

    ed.select(parent);
    let mount_tool = ed.state.rect_tool;
    let tree = ed.inspector(320.0);
    ed.press(&tree, "OpenAddCompBtn");
    assert_eq!(ed.state.open_menu, OpenMenu::AddComponent);
    ed.key(None, Some("group"));
    ed.key(Some(KeyCode::Escape), None);
    assert_eq!(ed.state.open_menu, OpenMenu::None);
    ed.press(&tree, "OpenAddCompBtn");
    ed.key(None, Some("sort"));
    assert_eq!(crate::component_search::focused(&ed.state, &ed.app).as_deref(), Some(ADD));
    let mut popup = ed.inspector(320.0);
    let root = popup.root().unwrap();
    crate::menus::attach_active_popover(&mut popup, root, &mut ed.app, &ed.state, 1050.0, 1600.0);
    popup.compute_layout(1050.0, 1600.0);
    assert_eq!(find_rect(&popup, "AddCompSearchInput").unwrap().height, 24.0);
    assert!(find_rect(&popup, ADD).is_some());
    ed.key(Some(KeyCode::ArrowDown), None);
    ed.key(Some(KeyCode::ArrowUp), None);
    ed.key(Some(KeyCode::Enter), None);
    assert_eq!(*ed.group(parent), SortingGroup::default());
    assert!(ed.app.world.get::<RectTransform>(parent).is_none());
    assert_eq!(ed.state.rect_tool, mount_tool);
    let count = ed.tx().undo_len();
    ed.command(ADD);
    assert_eq!(ed.tx().undo_len(), count);
    assert!(matches!(add_entry(&ed.app.world, Some(parent), false, true), MenuEntry::Item { enabled: false, shortcut, .. } if shortcut == "Already added"));
    assert_eq!(color(&ed.inspector(320.0), FOLD), pk::WARN);
    ed.command(MENU);
    ed.command("CompCtx_Remove");
    assert!(ed.app.world.get::<SortingGroup>(parent).is_none());
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Remove Sorting Group"));
}

#[test]
fn sorting_group_unknown_layer_narrow_geometry_and_numeric_input() {
    let mut ed = Editor::new();
    let owner = ed.node("Legacy layer", None);
    ed.app.world.entity_mut(owner).insert(SortingGroup { sorting_layer: "UnknownFoo".into(), order_in_layer: i32::MIN, ..Default::default() });
    ed.select(owner);
    for (width, layer_min, order_min) in [(320.0, 168.0, 130.0), (260.0, 157.0, 104.0), (220.0, 146.0, 90.0), (200.0, 120.0, 90.0)] {
        let tree = ed.inspector(width);
        let rect = |id| find_rect(&tree, id).unwrap();
        assert_eq!(rect(FOLD).height, 28.0);
        assert_eq!(rect("SortingGroupEffectiveSep").height, 1.0);
        assert!(rect(LAYER).width >= layer_min);
        assert!(rect(ui::ORDER_INPUT).width >= order_min);
        assert_eq!(rect(SCRUB).y < rect(ui::ORDER_INPUT).y, width < 220.0);
        for id in [LAYER, SCRUB, ui::ORDER_INPUT, "SortingGroupOrderIncBtn", "SortingGroupOrderDecBtn", ui::FALLBACK] {
            let r = rect(id);
            assert_eq!(r.height, 24.0, "{width}: {id}");
            assert!(r.x >= 0.0 && r.x + r.width <= width + 0.01, "{width}: {id} {r:?}");
        }
        assert_eq!(color(&tree, LAYER), pk::WARN);
        assert!(labels(&tree, "SortingGroupUnknownLayerCard").contains("UnknownFoo"));
    }
    assert!(!ed.state.scene_dirty);
    assert_eq!(ed.tx().undo_len(), 0);
    ed.command(ui::FALLBACK);
    assert_eq!(ed.group(owner).sorting_layer, "Default");
    assert_eq!(ed.state.undo(&mut ed.app).as_deref(), Some("Repair Sorting Group Layer"));
    assert_eq!(ed.group(owner).sorting_layer, "UnknownFoo");
    ed.command(ui::ORDER_INPUT);
    ed.key(None, Some("999999999999999999999"));
    ed.key(Some(KeyCode::Tab), None);
    assert_eq!(ed.group(owner).order_in_layer, i32::MAX);
    ed.command(ui::ORDER_INPUT);
    ed.key(None, Some("3.5"));
    ed.key(Some(KeyCode::Enter), None);
    assert_eq!(ed.group(owner).order_in_layer, i32::MAX);
    assert_eq!(color(&ed.inspector(220.0), ui::ORDER_INPUT), pk::ERR);
}

#[test]
fn sorting_group_scrub_single_commit_and_cancellation() {
    let mut ed = Editor::new();
    let owner = ed.node("Group", None);
    let other = ed.node("Other", None);
    ed.app.world.entity_mut(owner).insert(SortingGroup::default());
    ed.select(owner);
    let tree = ed.inspector(220.0);
    let origin = ed.press(&tree, SCRUB);
    ed.move_x(&tree, origin, 3.9);
    assert_eq!(ed.group(owner).order_in_layer, 0);
    for n in 1..=15 { ed.move_x(&tree, origin, (n * 4) as f32); }
    assert_eq!(ed.group(owner).order_in_layer, 15);
    assert_eq!(ed.tx().undo_len(), 0);
    ed.release(&tree);
    assert_eq!(ed.tx().undo_len(), 1);
    ed.state.undo(&mut ed.app).unwrap();
    assert_eq!(ed.group(owner).order_in_layer, 0);
    ed.state.scene_dirty = false;
    let before = (ed.tx().undo_len(), ed.tx().redo_len());
    for interruption in 0..4 {
        ed.select(owner);
        let origin = ed.press(&tree, SCRUB);
        ed.state.sorting_group.modifiers = [true, false];
        ed.move_x(&tree, origin, 8.0);
        assert_eq!(ed.group(owner).order_in_layer, 20);
        ed.state.sorting_group.modifiers = [false, true];
        ed.move_x(&tree, origin, -24.0);
        assert_eq!(ed.group(owner).order_in_layer, -2);
        match interruption {
            0 => ed.key(Some(KeyCode::Escape), None),
            1 => ed.input.handle_window_focus_lost(&mut ed.state, &mut ed.app),
            2 => ed.select(other),
            _ => {
                ed.state.enter_play_mode_with(&mut ed.app, |_, _, _| Ok(()));
                assert_eq!(ed.group(owner).order_in_layer, 0);
                ed.state.exit_play_mode(&mut ed.app);
                assert_eq!((ed.tx().undo_len(), ed.tx().redo_len()), before);
                assert!(!ed.state.scene_dirty);
                return;
            }
        }
        ed.release(&tree);
        assert_eq!(ed.group(owner).order_in_layer, 0);
        assert_eq!((ed.tx().undo_len(), ed.tx().redo_len()), before);
        assert!(!ed.state.scene_dirty);
    }
}

#[test]
fn sorting_group_scopes_root_light_and_ping() {
    let mut ed = Editor::new();
    let root = ed.node("Outer", None);
    let nested = ed.node("Inner", Some(root));
    let leaf = ed.node("Three", Some(nested));
    ed.app.world.entity_mut(root).insert(SortingGroup { sorting_layer: "Gameplay".into(), ..Default::default() });
    ed.app.world.entity_mut(nested).insert(SortingGroup::default());
    ed.app.world.entity_mut(leaf).insert((SpriteRenderer { light_mode: LightMode2D::Lit, ..Default::default() }, me_ecs::tilemap::Tilemap::default(), me_vfx::ParticleSystem2D::default()));
    let light = ed.node("Foreground Light", None);
    ed.app.world.entity_mut(light).insert(Light2D { target_sorting_layers: SortingLayerMask2D::Layers(vec!["Foreground".into()]), ..Default::default() });
    ed.select(leaf);
    ed.command("Particle2DFoldRendering");
    let tree = ed.inspector(360.0);
    assert_eq!(tree.iter().filter(|(_, node)| node.name == "SgRendererScopeBanner").count(), 3);
    assert!(labels(&tree, "SgRendererScopeBanner::scope").contains("Outer"));
    assert!(labels(&tree, "Seg_Renderer2dLightMode::root").contains("Gameplay"));
    assert!(labels(&tree, "Renderer2dStatus").contains("receives 0 light"));
    assert_eq!(ui::light_root(&ed.app.world, leaf).unwrap().1, "Gameplay");
    ed.command("Btn_SgPingGroup");
    assert_eq!(ed.state.selected, Some(leaf));
    assert_eq!(ed.state.script_ui.hierarchy_flash.unwrap().0, nested);
    ed.command("Btn_SgSelectGroup");
    assert_eq!(ed.state.selected, Some(nested));
    assert_eq!(color(&ed.inspector(360.0), "SortingGroupEffectiveCard"), pk::INFO);
    ed.command("Chk_SortingGroupSortAtRoot");
    assert_eq!(color(&ed.inspector(360.0), "SortingGroupEffectiveCard"), pk::IC_LIGHT);
    assert_eq!(ui::light_root(&ed.app.world, leaf).unwrap().1, "Default");
    ed.command("Chk_SortingGroupEnabled");
    assert_eq!(color(&ed.inspector(360.0), "SortingGroupEffectiveCard"), pk::MUTED);
    ed.select(leaf);
    assert_eq!(color(&ed.inspector(360.0), "SgRendererScopeBanner"), pk::WARN);
    assert_eq!(ui::light_root(&ed.app.world, leaf).unwrap().1, "Gameplay");
    ed.command("Btn_SgSelectDisabledGroup");
    assert_eq!(ed.state.selected, Some(nested));
}
