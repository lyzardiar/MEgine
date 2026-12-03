use super::*;
use crate::controls::{EditorInputController, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorLayout, FocusedInput};
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_ecs::ParentEntity;
use me_physics::RigidBody2D;
use me_scene::{SceneActive, SceneName, TransactionLog};
use me_ui::UiRect;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

const DIRECTION: &str = "CanvasEdit_P2_AreaDirection_0";
const FORCE: &str = "CanvasEdit_P2_AreaForce_0";

struct Editor {
    app: App,
    state: EditorState,
    input: EditorInputController,
    entity: Entity,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(EditorLayout::Default);
        state.show_activity_bar = false;
        let entity = app.world.spawn((SceneName("Area".into()), LocalTransform::default())).id();
        app.tick_edit_only();
        state.select_entity(Some(entity), &app);
        Self { app, state, input: EditorInputController::default(), entity }
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, 570.0)
    }

    fn width(&mut self, width: f32) {
        let span = 1600.0 - crate::dock_host::DOCK_SPLIT_PX;
        self.state.dock.set_split_ratio("r", (span - width + 0.5) / span);
        assert_eq!(rect(&self.tree(), "InspectorBody").width, width);
    }

    fn pointer(&mut self, tree: &UiTree, control: &str) {
        let r = rect(tree, control);
        let [x, y] = [r.x + r.width * 0.5, r.y + r.height * 0.5];
        assert_eq!(hover_name(tree, x, y), control);
        self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app);
        for action in [ElementState::Pressed, ElementState::Released] {
            self.input.handle_mouse_button(MouseButton::Left, action, tree, &mut self.state, &mut self.app, None);
        }
    }

    fn click(&mut self, control: &str) {
        let tree = self.tree();
        self.pointer(&tree, control);
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn tap(&mut self, code: KeyCode) { self.key(code, ModifiersState::empty()); }
    fn type_value(&mut self, text: &str) { self.input.handle_ime_commit(text, &mut self.state); }
    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn value(&self) -> AreaDirectionalForce2D { *self.app.world.get::<AreaDirectionalForce2D>(self.entity).unwrap() }
    fn seed(&mut self, value: AreaDirectionalForce2D) { self.app.world.entity_mut(self.entity).insert(value); }

    fn focused(&mut self, expected: &str) {
        assert_eq!(self.state.physics_ui.keyboard_target.as_deref(), Some(expected));
        let tree = self.tree();
        contained(rect(&tree, "InspectorBody"), rect(&tree, expected));
    }
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}")) }

fn contained(parent: UiRect, child: UiRect) {
    const TOLERANCE: f32 = 0.1;
    assert!(child.x >= parent.x - TOLERANCE && child.y >= parent.y - TOLERANCE
        && child.x + child.width <= parent.x + parent.width + TOLERANCE
        && child.y + child.height <= parent.y + parent.height + TOLERANCE, "{child:?} outside {parent:?}");
}

fn text(tree: &UiTree, prefix: &str) -> String {
    tree.iter().filter(|(_, node)| node.name.starts_with(prefix)).filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

#[test]
fn af04_layout_keyboard_and_mask() {
    let mut editor = Editor::new();
    editor.seed(AreaDirectionalForce2D { affected_layers: 1 << 31, ..Default::default() });
    for width in [300.0, 280.0, 200.0] {
        editor.width(width);
        let tree = editor.tree();
        let bounds = rect(&tree, "InspectorBody");
        let header = rect(&tree, FOLD);
        for control in [ENABLE, MENU] { contained(header, rect(&tree, control)); }
        assert!(rect(&tree, ENABLE).x + rect(&tree, ENABLE).width < rect(&tree, MENU).x);
        assert!(text(&tree, MASK).contains("Layer 31"));
        for (row, field, stacked) in [("P2AreaDirectionRow", DIRECTION, width == 200.0), ("P2AreaForceRow", FORCE, width == 200.0), ("P2AreaForceMaskRow", MASK, width < 300.0)] {
            let caption = rect(&tree, &format!("{row}::title"));
            let input = rect(&tree, field);
            assert!(input.x + input.width <= bounds.x + bounds.width && input.width > 90.0);
            if stacked { assert!(caption.y + caption.height <= input.y); }
            else { assert!(caption.y < input.y + input.height && caption.x + caption.width <= input.x); }
        }
    }

    // Put the card below the fold and traverse using the same focus/scroll path as the editor.
    editor.app.world.entity_mut(editor.entity).insert((Collider2D::default(), RigidBody2D::default()));
    focus(&mut editor.state, FOLD);
    editor.focused(FOLD);
    assert!(editor.state.insp_scroll > 0.0 || editor.state.script_ui.reveal_scroll.get().is_some());
    let sequence = [FOLD, ENABLE, DIRECTION, FORCE, MASK, MENU, ADD_COMPONENT];
    for expected in &sequence[1..] { editor.tap(KeyCode::Tab); editor.focused(expected); }
    for expected in sequence[..sequence.len() - 1].iter().rev() {
        editor.key(KeyCode::Tab, ModifiersState::SHIFT);
        editor.focused(expected);
    }
    editor.tap(KeyCode::Space);
    assert!(find_rect(&editor.tree(), MASK).is_none());
    editor.tap(KeyCode::Tab);
    editor.focused(ENABLE);
    editor.tap(KeyCode::Tab);
    editor.focused(MENU);
    focus(&mut editor.state, FOLD);
    editor.tree();
    editor.tap(KeyCode::Enter);
    focus(&mut editor.state, MASK);
    editor.tree();

    editor.tap(KeyCode::Enter);
    editor.tap(KeyCode::Space); // Everything is the first stop.
    editor.tap(KeyCode::Tab);
    editor.tap(KeyCode::Space); // Nothing is the second stop.
    editor.tap(KeyCode::Tab);
    for _ in 0..31 { editor.tap(KeyCode::ArrowDown); }
    let popup = editor.tree();
    contained(rect(&popup, "EditorRoot"), rect(&popup, "P2LayerPopup"));
    contained(rect(&popup, "P2LayerList"), rect(&popup, "P2PopupLayer_31"));
    editor.tap(KeyCode::Space);
    editor.tap(KeyCode::Tab);
    editor.tap(KeyCode::Enter); // Cancel
    editor.focused(MASK);
    assert_eq!((editor.value().affected_layers, editor.history()), (1 << 31, 0));

    editor.tap(KeyCode::Enter);
    editor.tap(KeyCode::Space);
    editor.tap(KeyCode::Escape);
    editor.focused(MASK);
    editor.tap(KeyCode::Enter);
    editor.tap(KeyCode::Space);
    editor.click("Menu_File"); // Outside the popup dismisses the draft.
    editor.focused(MASK);
    assert_eq!((editor.value().affected_layers, editor.history()), (1 << 31, 0));

    editor.tap(KeyCode::Enter);
    editor.tap(KeyCode::Tab);
    editor.tap(KeyCode::Space);
    editor.tap(KeyCode::Tab);
    for _ in 0..31 { editor.tap(KeyCode::ArrowDown); }
    editor.tap(KeyCode::Space);
    editor.tap(KeyCode::ArrowUp);
    editor.tap(KeyCode::Space);
    for _ in 0..3 { editor.tap(KeyCode::Tab); }
    editor.tap(KeyCode::Enter);
    editor.focused(MASK);
    assert_eq!((editor.value().affected_layers, editor.history()), (3 << 30, 1));
    assert!(text(&editor.tree(), MASK).contains("2 layers"));
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(text(&editor.tree(), MASK).contains("Layer 31"));
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert!(text(&editor.tree(), MASK).contains("2 layers"));
    editor.tap(KeyCode::Enter);
    editor.key(KeyCode::Tab, ModifiersState::SHIFT); // Apply the unchanged draft.
    editor.tap(KeyCode::Enter);
    assert_eq!(editor.history(), 1);
}

#[test]
fn af04_menu_transactions_validation_and_read_only() {
    let mut editor = Editor::new();
    let collider = Collider2D { is_sensor: true, collision_mask: 123, ..Default::default() };
    let body = RigidBody2D { gravity_scale: 2.0, ..Default::default() };
    editor.app.world.entity_mut(editor.entity).insert((collider.clone(), body));
    for menu in ["Menu_Component", ADD_COMPONENT] {
        let before = editor.history();
        editor.state.canvas_fields_folded.insert(FOLD);
        if menu == ADD_COMPONENT { focus(&mut editor.state, ADD_COMPONENT); editor.tree(); }
        editor.click(menu);
        editor.click("MenuSub_comp-physics-2d");
        editor.click(ADD);
        assert_eq!(editor.value(), AreaDirectionalForce2D::default());
        assert_eq!(editor.history(), before + 1);
        assert!(find_rect(&editor.tree(), DIRECTION).is_some());
        if menu == ADD_COMPONENT { focus(&mut editor.state, ADD_COMPONENT); editor.tree(); }
        editor.click(menu);
        editor.click("MenuSub_comp-physics-2d");
        assert!(find_rect(&editor.tree(), ADD).is_none());
        editor.tap(KeyCode::Escape);
        if menu == "Menu_Component" { assert!(editor.state.undo(&mut editor.app).is_some()); }
    }

    focus(&mut editor.state, FOLD);
    editor.tree();
    editor.tap(KeyCode::Tab); // Enabled
    editor.tap(KeyCode::Tab); // Direction
    for invalid in ["NaN", "Infinity", "abc"] {
        editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
        editor.type_value(invalid);
        editor.tap(KeyCode::Enter);
        assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
        assert!(text(&editor.tree(), "P2AreaDirectionRowError").contains("Enter a finite number"));
        assert_eq!(editor.history(), 1);
    }
    editor.tap(KeyCode::Escape);
    assert_eq!(editor.value().direction_degrees, 0.0);
    editor.tap(KeyCode::Enter);
    editor.type_value("-90");
    editor.tap(KeyCode::Enter);
    assert_eq!((editor.value().direction_degrees, editor.history()), (270.0, 2));
    assert!(text(&editor.tree(), DIRECTION).contains("270"));
    editor.tap(KeyCode::Enter);
    editor.type_value("630");
    editor.tap(KeyCode::Enter);
    assert_eq!(editor.history(), 2);
    editor.tap(KeyCode::Tab);
    editor.type_value("-30");
    editor.tap(KeyCode::Enter);
    assert_eq!((editor.value().force_newtons, editor.history()), (0.0, 2));
    editor.tap(KeyCode::Enter);
    editor.type_value("60");
    editor.tap(KeyCode::Tab); // Valid blur commits one transaction.
    assert_eq!((editor.value().force_newtons, editor.history()), (60.0, 3));
    editor.key(KeyCode::Tab, ModifiersState::SHIFT);
    editor.tap(KeyCode::Backspace);
    editor.tap(KeyCode::Enter);
    assert!(text(&editor.tree(), "P2AreaForceRowError").contains("Enter a finite number"));
    editor.tap(KeyCode::Tab); // Invalid blur restores the last valid value.
    editor.focused(MASK);
    assert_eq!((editor.value().force_newtons, editor.history()), (60.0, 3));
    assert!(text(&editor.tree(), FORCE).contains("60"));
    editor.tap(KeyCode::Tab);
    editor.tap(KeyCode::Enter);
    editor.tap(KeyCode::ArrowDown);
    editor.tap(KeyCode::Enter);
    editor.focused(ADD_COMPONENT);
    assert!(editor.app.world.get::<AreaDirectionalForce2D>(editor.entity).is_none());
    assert_eq!(editor.history(), 4);
    assert_eq!(editor.app.world.get::<Collider2D>(editor.entity), Some(&collider));
    assert_eq!(editor.app.world.get::<RigidBody2D>(editor.entity), Some(&body));
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.value().direction_degrees, 270.0);
    assert!(text(&editor.tree(), DIRECTION).contains("270"));
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert!(find_rect(&editor.tree(), FOLD).is_none());
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    let stable = editor.value();
    let dirty = editor.state.scene_dirty;
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    for phase in 0..3 {
        if phase == 1 { editor.state.toggle_pause(); }
        if phase == 2 { editor.state.step_play_frame(&mut editor.app); }
        let tree = editor.tree();
        for control in [DIRECTION, FORCE, MASK, MENU, ENABLE] { assert!(find_rect(&tree, control).is_none()); }
        assert!(text(&tree, "P2ReadOnly").contains("Read-only while playing"));
        editor.click("Menu_Component");
        editor.click("MenuSub_comp-physics-2d");
        assert!(find_rect(&editor.tree(), ADD).is_none());
        editor.tap(KeyCode::Escape);
    }
    editor.app.world.entity_mut(editor.entity).remove::<AreaDirectionalForce2D>();
    editor.state.exit_play_mode(&mut editor.app);
    editor.entity = editor.state.inspected_entity().unwrap();
    assert_eq!(editor.value(), stable);
    assert_eq!(editor.history(), 3);
    assert_eq!(editor.state.scene_dirty, dirty);

    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let artifacts = project.join("tmp/docs-artifacts/subtask_5ce8ba39");
    std::fs::create_dir_all(&artifacts).unwrap();
    let path = artifacts.join(format!("author-{}.mscene.ron", std::process::id()));
    let snapshot = me_scene::capture_scene_document(&mut editor.app.world, "AF-04");
    me_scene::save_scene_ron(&path, &snapshot).unwrap();
    editor.state.project_root = artifacts;
    editor.state.open_scene_document(&path, &mut editor.app).unwrap();
    editor.entity = editor.app.world.query::<(Entity, &SceneName)>().iter(&editor.app.world)
        .find_map(|(entity, name)| (name.0 == "Area").then_some(entity)).unwrap();
    editor.state.select_entity(Some(editor.entity), &editor.app);
    assert_eq!(editor.value(), stable);
    assert!(text(&editor.tree(), DIRECTION).contains("270"));
}

#[test]
fn af04_status_priority() {
    let mut editor = Editor::new();
    let mut force = AreaDirectionalForce2D { enabled: false, affected_layers: 0, ..Default::default() };
    let parent = editor.app.world.spawn((LocalTransform::default(), SceneActive(false))).id();
    editor.app.world.entity_mut(editor.entity).insert(ParentEntity(parent));
    let expected = |editor: &mut Editor, force, message: &str| {
        editor.seed(force);
        assert_eq!(text(&editor.tree(), "P2AreaForceStatus"), message);
    };
    expected(&mut editor, force, "Object or parent is inactive");
    editor.app.world.get_mut::<SceneActive>(parent).unwrap().0 = true;
    expected(&mut editor, force, "No Collider 2D on this object");
    editor.app.world.entity_mut(editor.entity).insert(Collider2D { enabled: false, ..Default::default() });
    expected(&mut editor, force, "Collider 2D is disabled");
    editor.app.world.get_mut::<Collider2D>(editor.entity).unwrap().enabled = true;
    expected(&mut editor, force, "Collider 2D is not a Sensor");
    editor.app.world.get_mut::<Collider2D>(editor.entity).unwrap().is_sensor = true;
    editor.app.world.get_mut::<LocalTransform>(editor.entity).unwrap().scale[0] = 0.0;
    expected(&mut editor, force, "Sensor geometry is invalid");
    editor.app.world.get_mut::<LocalTransform>(editor.entity).unwrap().scale[0] = 1.0;
    expected(&mut editor, force, "Area force is disabled");
    force.enabled = true;
    expected(&mut editor, force, "Force is 0 N");
    force.force_newtons = 60.0;
    expected(&mut editor, force, "No affected layers selected");
    force.affected_layers = 1 << 31;
    expected(&mut editor, force, "Ready to apply force");
}
