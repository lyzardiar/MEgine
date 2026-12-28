use super::*;
use crate::controls::{EditorInputController, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::EditorLayout;
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_ecs::ParentEntity;
use me_physics::RigidBody2D;
use me_scene::{SceneActive, SceneName, TransactionLog};
use me_ui::{UiRect, WidgetKind};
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
        self.tree_at_height(570.0)
    }

    fn tree_at_height(&mut self, height: f32) -> UiTree {
        build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, 1600.0, height)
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
    fn leave_physics_menu(&mut self, parent: OpenMenu) {
        // Escape backs out one level of a cascading menu at a time.
        assert!(self.state.submenu_id.is_some());
        self.tap(KeyCode::Escape);
        assert_eq!(self.state.open_menu, parent);
        assert!(self.state.submenu_id.is_none());
        self.tap(KeyCode::Escape);
        assert_eq!(self.state.open_menu, OpenMenu::None);
        assert_ne!(self.state.canvas_controls.focus.as_deref(), Some(crate::component_search::INPUT));
    }
    fn type_value(&mut self, text: &str) { self.input.handle_ime_commit(text, &mut self.state); }
    fn history(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn value(&self) -> AreaDirectionalForce2D { *self.app.world.get::<AreaDirectionalForce2D>(self.entity).unwrap() }
    fn seed(&mut self, value: AreaDirectionalForce2D) { self.app.world.entity_mut(self.entity).insert(value); }

    #[track_caller]
    fn focused(&mut self, expected: &str) {
        assert_eq!(self.state.physics_ui.keyboard_target.as_deref(), Some(expected),
            "order={:?}, field={:?}, canvas={:?}, menu={:?}",
            self.state.physics_ui.keyboard_order.borrow().1.iter().map(|(name, _)| name).collect::<Vec<_>>(),
            self.state.numeric_field, self.state.canvas_controls.focus, self.state.open_menu);
        let tree = self.tree();
        contained(rect(&tree, "InspectorBody"), rect(&tree, expected));
        let style = tree.iter().find(|(_, node)| node.name == expected).unwrap().1.style;
        assert_eq!(style.border_color, pk::PINK);
        assert!(style.border_width >= 1.0);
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
        let tree = editor.tree_at_height(700.0);
        let bounds = rect(&tree, "InspectorBody");
        let header = rect(&tree, FOLD);
        contained(bounds, header);
        let title = find_rect(&tree, "P2FoldAreaForce::title").unwrap_or_else(|| rect(&tree, "P2FoldAreaForce::lbl"));
        let header_parts = [rect(&tree, "P2FoldAreaForce::chev"), rect(&tree, ENABLE), title, rect(&tree, MENU)];
        for part in header_parts { contained(header, part); }
        for pair in header_parts.windows(2) { assert!(pair[0].x + pair[0].width <= pair[1].x); }
        for (index, expected) in [FOLD, ENABLE, FOLD, MENU].into_iter().enumerate() {
            let part = header_parts[index];
            assert_eq!(hover_name(&tree, part.x + part.width / 2.0, part.y + part.height / 2.0), expected);
        }
        assert_eq!(text(&tree, "P2FoldAreaForce::lbl"), TITLE);
        if width == 200.0 {
            let first = rect(&tree, "P2FoldAreaForce::lbl");
            let second = rect(&tree, "P2FoldAreaForce::lbl::line_1");
            for line in [first, second] { contained(title, line); }
            assert!(first.y + first.height <= second.y);
        }
        assert!(text(&tree, MASK).contains("Layer 31"));
        for (row, field, title, stacked) in [("P2AreaDirectionRow", DIRECTION, "Direction (°)", width == 200.0), ("P2AreaForceRow", FORCE, "Force (N)", width == 200.0), ("P2AreaForceMaskRow", MASK, "Affected Layers", width < 300.0)] {
            let caption = rect(&tree, &format!("{row}::title"));
            let input = rect(&tree, field);
            assert_eq!(text(&tree, &format!("{row}::title")), title);
            contained(bounds, caption);
            contained(bounds, input);
            assert!(input.width > 90.0);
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
    editor.state.select_entity(None, &editor.app);
    assert!(matches!(menu_entry(&editor.state, &editor.app, None), MenuEntry::Item { enabled: false, shortcut, .. } if shortcut == "Select an object"));
    assert!(command(ADD, &mut editor.state, &mut editor.app));
    assert_eq!(editor.history(), 0);
    editor.state.select_entity(Some(editor.entity), &editor.app);
    for menu in ["Menu_Component", ADD_COMPONENT] {
        let before = editor.history();
        editor.state.canvas_fields_folded.insert(FOLD);
        if menu == ADD_COMPONENT { focus(&mut editor.state, ADD_COMPONENT); editor.tree(); }
        editor.click(menu);
        editor.click("MenuSub_comp-physics-2d");
        editor.click(ADD);
        assert_eq!(editor.value(), AreaDirectionalForce2D::default());
        assert_eq!(editor.history(), before + 1);
        editor.focused(FOLD);
        assert!(find_rect(&editor.tree(), DIRECTION).is_some());
        if menu == ADD_COMPONENT { focus(&mut editor.state, ADD_COMPONENT); editor.tree(); }
        editor.click(menu);
        editor.click("MenuSub_comp-physics-2d");
        assert!(find_rect(&editor.tree(), ADD).is_none());
        assert!(matches!(menu_entry(&editor.state, &editor.app, Some(editor.entity)), MenuEntry::Item { enabled: false, shortcut, .. } if shortcut == "Already added"));
        editor.leave_physics_menu(if menu == ADD_COMPONENT { OpenMenu::AddComponent } else { OpenMenu::Component });
        if menu == "Menu_Component" { assert!(editor.state.undo(&mut editor.app).is_some()); }
    }

    focus(&mut editor.state, FOLD);
    editor.focused(FOLD);
    editor.tap(KeyCode::Tab);
    editor.focused(ENABLE);
    editor.tap(KeyCode::Tab);
    editor.focused(DIRECTION);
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
    editor.type_value("-90");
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
    editor.tap(KeyCode::Enter);
    editor.tap(KeyCode::Tab); // Nothing
    editor.tap(KeyCode::Space);
    editor.tap(KeyCode::Tab); // Layer 0
    for _ in 0..31 { editor.tap(KeyCode::ArrowDown); }
    editor.tap(KeyCode::Space);
    editor.tap(KeyCode::Tab); // Cancel
    editor.tap(KeyCode::Tab); // Apply
    editor.tap(KeyCode::Enter);
    assert_eq!((editor.value().affected_layers, editor.history()), (1 << 31, 4));
    editor.focused(MASK);
    for name in [FORCE, DIRECTION, ENABLE] {
        editor.key(KeyCode::Tab, ModifiersState::SHIFT);
        assert_eq!(editor.state.physics_ui.keyboard_target.as_deref(), Some(name), "Shift-Tab");
        editor.tree();
    }
    editor.focused(ENABLE);
    editor.tap(KeyCode::Space);
    assert!(!editor.value().enabled);
    assert!(matches!(menu_entry(&editor.state, &editor.app, Some(editor.entity)), MenuEntry::Item { enabled: false, shortcut, .. } if shortcut == "Already added"));
    assert_eq!(editor.history(), 5);
    assert_eq!(text(&editor.tree(), "P2AreaForceStatus"), "Area force is disabled");
    let stable = editor.value();
    focus(&mut editor.state, MENU);
    editor.tree();
    editor.tap(KeyCode::Enter);
    editor.tap(KeyCode::ArrowDown);
    editor.tap(KeyCode::Enter);
    editor.focused(ADD_COMPONENT);
    assert!(editor.app.world.get::<AreaDirectionalForce2D>(editor.entity).is_none());
    assert_eq!(editor.history(), 6);
    assert_eq!(editor.state.selected, Some(editor.entity));
    assert_eq!(editor.app.world.get::<Collider2D>(editor.entity), Some(&collider));
    assert_eq!(editor.app.world.get::<RigidBody2D>(editor.entity), Some(&body));
    let masked = AreaDirectionalForce2D { enabled: true, ..stable };
    let unmasked = AreaDirectionalForce2D { affected_layers: u32::MAX, ..masked };
    let zero_force = AreaDirectionalForce2D { force_newtons: 0.0, ..unmasked };
    let steps = [None, Some(AreaDirectionalForce2D::default()), Some(zero_force), Some(unmasked), Some(masked), Some(stable), None];
    for (key, states) in [(KeyCode::KeyZ, (0..6).rev().collect::<Vec<_>>()), (KeyCode::KeyY, (1..=6).collect())] {
        for index in states {
            editor.key(key, ModifiersState::CONTROL);
            assert_eq!(editor.history(), index);
            assert_eq!(editor.app.world.get::<AreaDirectionalForce2D>(editor.entity).copied(), steps[index]);
            assert_eq!(find_rect(&editor.tree(), FOLD).is_some(), steps[index].is_some());
        }
    }
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    let dirty = editor.state.scene_dirty;
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    for phase in 0..3 {
        if phase == 1 { editor.state.toggle_pause(); }
        if phase == 2 { editor.state.step_play_frame(&mut editor.app); }
        let tree = editor.tree();
        for control in [DIRECTION, FORCE, MASK, MENU, ENABLE] { assert!(find_rect(&tree, control).is_none()); }
        assert_eq!(text(&tree, "P2Readonly::P2_AreaDirection_0"), "270");
        assert_eq!(text(&tree, "P2Readonly::P2_AreaForce_0"), "60");
        assert_eq!(text(&tree, "P2AreaForceMask::value"), "Layer 31");
        assert!(find_rect(&tree, "P2AreaForceEnabled::readonly").is_some());
        assert!(find_rect(&tree, "P2AreaForceEnabled::readonly::ck").is_none());
        assert!(text(&tree, "P2ReadOnly").contains("Read-only while playing"));
        editor.click("Menu_Component");
        editor.click("MenuSub_comp-physics-2d");
        assert!(find_rect(&editor.tree(), ADD).is_none());
        editor.leave_physics_menu(OpenMenu::Component);
    }
    editor.app.world.entity_mut(editor.entity).remove::<AreaDirectionalForce2D>();
    editor.state.exit_play_mode(&mut editor.app);
    editor.entity = editor.state.inspected_entity().unwrap();
    assert_eq!(editor.value(), stable);
    assert_eq!(editor.history(), 5);
    assert_eq!(editor.state.scene_dirty, dirty);
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert!(find_rect(&editor.tree(), FOLD).is_none());
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.value(), stable);
}

#[test]
fn ae2_continuous_number_drag_commits_on_release_and_cancels_on_escape() {
    let mut editor = Editor::new();
    editor.seed(AreaDirectionalForce2D::default());
    for (dx, cancel, expected, history) in [(60.0, false, 60.0, 1), (20.0, true, 60.0, 1), (0.0, false, 60.0, 1)] {
        let tree = editor.tree();
        let input = rect(&tree, FORCE);
        let [x, y] = [input.x + input.width * 0.5, input.y + input.height * 0.5];
        editor.input.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
        editor.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut editor.state, &mut editor.app, None);
        let before = editor.value();
        let count = editor.history();
        for offset in [dx * 0.5, dx] { editor.input.handle_cursor_moved(x + offset, y, Some(&tree), &mut editor.state, &mut editor.app); }
        assert_eq!(editor.value(), before);
        assert_eq!(editor.history(), count);
        if cancel { editor.tap(KeyCode::Escape); }
        editor.input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut editor.state, &mut editor.app, None);
        assert_eq!((editor.value().force_newtons, editor.history()), (expected, history));
    }
}

#[test]
fn af04_status_priority() {
    let mut editor = Editor::new();
    let mut force = AreaDirectionalForce2D { enabled: false, direction_degrees: 90.0, force_newtons: 60.0, affected_layers: 1 << 2 };
    let parent = editor.app.world.spawn((LocalTransform::default(), SceneActive(false))).id();
    editor.app.world.entity_mut(editor.entity).insert(ParentEntity(parent));
    let expected = |editor: &mut Editor, force, message: &str| {
        editor.seed(force);
        let tree = editor.tree();
        assert_eq!(text(&tree, "P2AreaForceStatus"), message);
        assert_eq!(find_rect(&tree, "P2AreaForceEnabled::ck").is_some(), force.enabled);
        assert_eq!(editor.value(), force);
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
    expected(&mut editor, force, "Ready to apply force");
    force.force_newtons = 0.0;
    expected(&mut editor, force, "Force is 0 N");
    force.force_newtons = 60.0;
    force.affected_layers = 0;
    expected(&mut editor, force, "No affected layers selected");
    force.affected_layers = 1 << 2;
    expected(&mut editor, force, "Ready to apply force");

    me_physics::sync_bodies_and_colliders_2d(&mut editor.app.world);
    editor.state.is_playing = true;
    editor.app.world.get_mut::<LocalTransform>(editor.entity).unwrap().scale[0] = 0.0;
    assert_eq!(text(&editor.tree(), "P2AreaForceStatus"), "Ready to apply force");
    me_physics::sync_bodies_and_colliders_2d(&mut editor.app.world);
    assert_eq!(text(&editor.tree(), "P2AreaForceStatus"), "Sensor geometry is invalid");
}

#[test]
fn ae2_reopens_enabled_disabled_absent_and_closed_prefab_override() {
    let mut editor = Editor::new();
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let artifacts = project.join(format!("tmp/docs-artifacts/subtask_b52ca5d0/author-{}", std::process::id()));
    std::fs::create_dir_all(artifacts.join("assets")).unwrap();
    editor.state.project_root = artifacts.clone();
    editor.app.world.entity_mut(editor.entity).insert(Collider2D { is_sensor: true, ..Default::default() });
    let enabled = AreaDirectionalForce2D { direction_degrees: 90.0, force_newtons: 60.0, affected_layers: 1 << 2, ..Default::default() };
    let disabled = AreaDirectionalForce2D { enabled: false, ..enabled };
    for (name, force, status, arrow_color) in [
        ("enabled", Some(enabled), "Ready to apply force", Some(crate::physics_2d::SENSOR)),
        ("disabled", Some(disabled), "Area force is disabled", Some(pk::MUTED)),
        ("absent", None, "", None),
        ("prefab-override", Some(disabled), "Area force is disabled", Some(pk::MUTED)),
    ] {
        if name == "prefab-override" {
            editor.seed(enabled);
            let saved = me_scene::save_prefab_subtree(&mut editor.app.world, editor.entity, &artifacts, "assets/Area.prefab.ron").unwrap();
            for (owner, link) in saved.links { editor.app.world.entity_mut(owner).insert(link); }
            assert!(command(ENABLE, &mut editor.state, &mut editor.app));
            assert_eq!(editor.value(), disabled);
        } else if let Some(value) = force { editor.seed(value); }
        else { editor.app.world.entity_mut(editor.entity).remove::<AreaDirectionalForce2D>(); }

        let path = artifacts.join(format!("{name}.mscene.ron"));
        let snapshot = me_scene::capture_scene_document(&mut editor.app.world, name);
        me_scene::save_scene_ron(&path, &snapshot).unwrap();
        editor.state.open_scene_document(&path, &mut editor.app).unwrap();
        editor.entity = editor.app.world.query::<(Entity, &SceneName)>().iter(&editor.app.world)
            .find_map(|(entity, name)| (name.0 == "Area").then_some(entity)).unwrap();
        editor.state.select_entity(Some(editor.entity), &editor.app);
        editor.state.scene_is_2d = true;
        editor.state.cam_target = me_base::Vec3::ZERO;
        editor.state.cam_distance = 20.0;
        editor.state.show_gizmos = true;
        assert_eq!(editor.app.world.get::<AreaDirectionalForce2D>(editor.entity).copied(), force);
        let tree = editor.tree();
        assert_eq!(find_rect(&tree, FOLD).is_some(), force.is_some());
        assert_eq!(text(&tree, "P2AreaForceStatus"), status);
        assert_eq!(tree.iter().find(|(_, n)| n.name == "scene_view::area_force_arrow").map(|(_, n)| n.style.fill_color), arrow_color);
        if name == "prefab-override" {
            let link = editor.app.world.get::<me_scene::PrefabInstanceNode>(editor.entity).unwrap();
            assert!(link.overridden_fields.contains("area_directional_force_2d.enabled"));
        }
    }
    let legacy = project.join("assets/physics-2d-mvp/scenes/Main.mscene.ron");
    editor.state.auto_convert_legacy_scenes_on_load = false;
    editor.state.open_scene_document(&legacy, &mut editor.app).unwrap();
    let entity = editor.app.world.query_filtered::<Entity, me_ecs::bevy_ecs::query::With<Collider2D>>().iter(&editor.app.world).next().unwrap();
    editor.state.select_entity(Some(entity), &editor.app);
    let tree = editor.tree();
    assert!(find_rect(&tree, FOLD).is_none());
    assert!(!tree.iter().any(|(_, n)| n.name == "scene_view::area_force_arrow"));
}
