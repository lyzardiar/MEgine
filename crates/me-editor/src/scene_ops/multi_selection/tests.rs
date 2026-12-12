use super::*;
use crate::controls::EditorInputController;
use crate::keyboard::EditorKeyInput;
use me_ecs::SiblingIndex;
use me_scene::{SceneName, TransactionLog};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState as Mods}};

struct Editor {
    state: EditorState,
    app: App,
    input: EditorInputController,
}

impl Editor {
    fn new() -> Self {
        let mut state = EditorState::default();
        state.focus_panel = FocusPanel::Hierarchy;
        state.show_sidebar_assets = false;
        Self { state, app: crate::build_editor_shell_app(true), input: EditorInputController::default() }
    }

    fn node(&mut self, name: &str, index: u32) -> Entity {
        self.app.world.spawn((LocalTransform::IDENTITY, SceneName(name.into()), SiblingIndex(index))).id()
    }

    fn click(&mut self, entity: Option<Entity>, mods: Mods) {
        let mut tree = UiTree::new();
        let root = crate::panels::build_hierarchy_pane(&mut tree, &mut self.app, &self.state, 400.0, 560.0);
        tree.set_root(root);
        tree.compute_layout(400.0, 560.0);
        let id = entity.map_or_else(|| "HierarchyBody".into(), |e| format!("EntityRow_{}", e.to_bits()));
        let rect = crate::controls_ctx::find_named_rect(&tree, &id).unwrap();
        let x = rect.x + rect.width / 2.0;
        let y = rect.y + if entity.is_some() { rect.height / 2.0 } else { rect.height - 5.0 };
        assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
        self.input.cursor_px = [x, y];
        self.input.modifiers = mods;
        for phase in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, phase, &tree, &mut self.state, &mut self.app, None);
        }
        assert!(self.input.active_drag.is_none());
    }

    fn key(&mut self, code: KeyCode, mods: Mods) {
        self.input.modifiers = mods;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                &mut self.state, &mut self.app, None);
        }
    }
}

#[test]
fn multient_hierarchy_clicks_use_visible_anchor_and_clear_without_editing() {
    let mut editor = Editor::new();
    let a = editor.node("A", 0);
    let child = editor.node("Child", 0);
    editor.app.world.entity_mut(child).insert(ParentEntity(a));
    let b = editor.node("B", 1);
    let c = editor.node("C", 2);
    editor.state.collapsed_nodes.insert(a.to_bits());
    editor.click(Some(a), Mods::empty());
    editor.click(Some(c), Mods::SHIFT);
    assert_eq!(editor.state.selected_entities(), &[a, b, c]);
    editor.key(KeyCode::ArrowUp, Mods::SHIFT);
    assert_eq!(editor.state.selected_entities(), &[a, b]);
    editor.click(Some(c), Mods::CONTROL);
    editor.click(Some(b), Mods::CONTROL);
    assert_eq!(editor.state.selected_entities(), &[a, c]);
    assert_eq!(editor.state.selected, Some(c));
    assert!(editor.state.inspected_entity().is_none());
    let mut tree = UiTree::new();
    crate::inspector_panel::build_inspector(&mut tree, &editor.app, &editor.state, 380.0, 620.0);
    assert!(tree.iter().any(|(_, n)| n.name == "InspSelectionCount"));
    for code in [KeyCode::KeyD, KeyCode::KeyX, KeyCode::KeyC] { editor.key(code, Mods::CONTROL); }
    editor.key(KeyCode::Delete, Mods::empty());
    for id in ["HierDupBtn", "HierCutBtn", "HierDelBtn", "CreateParentBtn", "ToggleActiveBtn", "UnparentBtn"] {
        assert!(crate::control_actions::handle_unity_command(id, &mut editor.state, &mut editor.app, None));
    }
    assert_eq!(editor.state.selected_entities(), &[a, c]);
    assert!(editor.state.copied_entity.is_none());
    editor.state.move_sibling(&mut editor.app, -1);
    editor.state.move_selected_to_view(&mut editor.app);
    editor.state.create_empty_parent_selected(&mut editor.app);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 0);
    assert!(!editor.state.scene_dirty);
    editor.key(KeyCode::Escape, Mods::empty());
    assert!(editor.state.selected.is_none());
    editor.click(Some(c), Mods::empty());
    editor.click(Some(a), Mods::SHIFT);
    assert_eq!(editor.state.selected_entities(), &[c, b, a]);
    editor.click(None, Mods::empty());
    assert!(!editor.state.multi_selected() && editor.state.selected.is_none());
}

#[test]
fn multient_selection_filters_descendants_and_rejects_stale_or_locked_members() {
    let mut editor = Editor::new();
    let a = editor.node("Root", 0);
    let middle = editor.node("Middle", 0);
    let leaf = editor.node("Leaf", 0);
    let other = editor.node("Second", 1);
    editor.app.world.entity_mut(middle).insert(ParentEntity(a));
    editor.app.world.entity_mut(leaf).insert(ParentEntity(middle));
    editor.state.select_entity(Some(a), &editor.app);
    editor.state.toggle_entity_selection(other, &editor.app);
    editor.state.toggle_entity_selection(leaf, &editor.app);
    assert_eq!(editor.state.selected_roots(&editor.app).unwrap(), vec![a, other]);
    editor.state.locked_entities.insert(leaf.to_bits());
    assert!(editor.state.selected_roots(&editor.app).is_err());
    editor.state.locked_entities.clear();
    editor.state.hidden_entities.insert(other.to_bits());
    assert!(editor.state.selected_roots(&editor.app).is_err());
    editor.state.hidden_entities.clear();
    editor.app.world.entity_mut(a).insert(ParentEntity(middle));
    assert!(editor.state.selected_roots(&editor.app).is_err());
    editor.app.world.entity_mut(a).remove::<ParentEntity>();
    editor.app.world.despawn(other);
    assert!(editor.state.selected_roots(&editor.app).is_err());
    editor.state.reconcile_entity_selection(&editor.app);
    assert!(editor.state.selected.is_none());
    editor.state.select_entity(Some(a), &editor.app);
    editor.state.toggle_entity_selection(leaf, &editor.app);
    editor.state.focus_panel = FocusPanel::Project;
    editor.state.reconcile_entity_selection(&editor.app);
    assert!(editor.state.selected.is_none());
}

#[test]
fn multient_filtered_anchor_and_scene_replacement_do_not_reuse_hidden_rows() {
    let mut editor = Editor::new();
    let a = editor.node("Hidden", 0);
    let b = editor.node("Visible A", 1);
    let c = editor.node("Visible C", 2);
    editor.click(Some(a), Mods::empty());
    editor.state.hierarchy_search = "Visible".into();
    editor.click(Some(b), Mods::SHIFT);
    assert_eq!(editor.state.selected, Some(b));
    assert!(!editor.state.multi_selected());
    editor.click(Some(c), Mods::SHIFT);
    assert_eq!(editor.state.selected_entities(), &[b, c]);
    editor.state.new_2d_scene(&mut editor.app);
    assert!(!editor.state.multi_selected());
    assert!(!editor.state.entity_selected(b) && !editor.state.entity_selected(c));
}

fn render_menu(editor: &mut Editor, hierarchy_target: Option<Entity>) -> UiTree {
    use crate::state::OpenMenu;
    let mut tree = UiTree::new();
    let root = crate::panels::build_hierarchy_pane(&mut tree, &mut editor.app, &editor.state, 520.0, 960.0);
    tree.set_root(root);
    tree.compute_layout(520.0, 960.0);
    if let Some(entity) = hierarchy_target {
        let id = format!("EntityRow_{}", entity.to_bits());
        let rect = crate::controls_ctx::find_named_rect(&tree, &id).unwrap();
        crate::controls_ctx::dispatch_right_click([rect.x + 60.0, rect.y + 8.0], &id, &tree, &mut editor.state, &mut editor.app);
        assert_eq!(editor.state.open_menu, OpenMenu::HierContext);
    }
    crate::menus::attach_active_popover(&mut tree, root, &mut editor.app, &editor.state, 520.0, 960.0);
    tree.compute_layout(520.0, 960.0);
    tree
}

fn click_menu_item(editor: &mut Editor, tree: &UiTree, id: &str) {
    let rect = crate::controls_ctx::find_named_rect(tree, id).unwrap();
    let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    assert_eq!(crate::controls_ctx::hover_name(tree, x, y), id);
    editor.input.cursor_px = [x, y];
    editor.input.modifiers = Mods::empty();
    for phase in [ElementState::Pressed, ElementState::Released] {
        editor.input.handle_mouse_button(MouseButton::Left, phase, tree, &mut editor.state, &mut editor.app, None);
    }
}

#[test]
fn hierarchy_stale_menu_cannot_delete_a_new_selection_after_keyboard_or_reopen() {
    use crate::state::OpenMenu;
    let mut editor = Editor::new();
    let a = editor.node("A", 0);
    let b = editor.node("B", 1);
    let old = render_menu(&mut editor, Some(a));
    editor.key(KeyCode::ArrowDown, Mods::CONTROL);
    assert_eq!(editor.state.selected, Some(b));
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    click_menu_item(&mut editor, &old, "HierDelBtn");
    assert!(editor.app.world.get_entity(b).is_ok());
    let current = render_menu(&mut editor, Some(b));
    click_menu_item(&mut editor, &old, "HierDelBtn");
    assert_eq!(editor.state.open_menu, OpenMenu::HierContext);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 0);
    click_menu_item(&mut editor, &current, "HierDelBtn");
    assert!(editor.app.world.get_entity(a).is_ok());
    assert!(editor.app.world.get_entity(b).is_err());
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 1);
}

#[test]
fn hierarchy_stale_unparent_preserves_selection_and_allows_live_shared_commands() {
    use crate::state::OpenMenu;
    let mut editor = Editor::new();
    let parent = editor.node("Parent", 0);
    let a = editor.node("A", 0);
    let b = editor.node("B", 1);
    for child in [a, b] {
        editor.app.world.entity_mut(child).insert(ParentEntity(parent));
    }

    let old = render_menu(&mut editor, Some(a));
    editor.key(KeyCode::ArrowDown, Mods::CONTROL);
    assert_eq!(editor.state.selected, Some(b));
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    click_menu_item(&mut editor, &old, "UnparentBtn");
    assert_eq!(editor.app.world.get::<ParentEntity>(b).map(|value| value.0), Some(parent));
    let current = render_menu(&mut editor, Some(b));
    click_menu_item(&mut editor, &old, "UnparentBtn");
    assert_eq!(editor.state.open_menu, OpenMenu::HierContext);
    assert_eq!(editor.app.world.get::<ParentEntity>(b).map(|value| value.0), Some(parent));
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 0);

    click_menu_item(&mut editor, &current, "UnparentBtn");
    assert!(editor.app.world.get::<ParentEntity>(b).is_none());
    assert_eq!(editor.app.world.get::<ParentEntity>(a).map(|value| value.0), Some(parent));
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 1);

    editor.state.select_entity(Some(a), &editor.app);
    editor.state.open_menu = OpenMenu::GameObject;
    let game_object_menu = render_menu(&mut editor, None);
    click_menu_item(&mut editor, &game_object_menu, "UnparentBtn");
    assert!(editor.app.world.get::<ParentEntity>(a).is_none());
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 2);

    editor.key(KeyCode::KeyA, Mods::ALT | Mods::SHIFT);
    assert!(!EditorState::is_entity_active(&editor.app, a));
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), 3);
}
