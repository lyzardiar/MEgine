use super::*;

#[test]
fn hierarchy_entry_select_child_follows_rendered_order_and_active_filter() {
    let mut editor = Editor::new();
    let parent = editor.node("Match parent", None, 0);
    let original = editor.node("Match later", Some(parent), 0);
    let first = editor.node("Other first", Some(parent), 1);
    let temporary = editor.node("Match transient", Some(parent), 0);
    editor.app.world.entity_mut(temporary).insert(TransientSceneEntity);

    // The ECS created the original first. Reorder the actual authored list.
    let menu = editor.hierarchy(first);
    editor.click(&menu, "HierMoveUpBtn", MouseButton::Left);
    assert_eq!(editor.children(parent), [first, original]);
    let history = editor.history();
    editor.state.collapsed_nodes.insert(parent.to_bits());
    let menu = editor.hierarchy(parent);
    editor.click(&menu, "HierSelectChildrenBtn", MouseButton::Left);
    assert_eq!(editor.state.selected, Some(first));
    assert!(!editor.state.collapsed_nodes.contains(&parent.to_bits()));
    assert_eq!(editor.history(), history);

    editor.state.hierarchy_search = "Match".into();
    let menu = editor.hierarchy(parent);
    editor.click(&menu, "HierSelectChildrenBtn", MouseButton::Left);
    assert_eq!(editor.state.selected, Some(original));
    assert_eq!(editor.state.hierarchy_search, "Match");
    editor.state.hierarchy_search = "Match parent".into();
    let menu = editor.hierarchy(parent);
    assert!(!has(&menu, "HierSelectChildrenBtn"));
    assert_eq!(editor.state.selected, Some(parent));
    assert_eq!(editor.history(), history);
}

#[test]
fn hierarchy_entry_move_up_and_down_respect_sibling_boundaries_and_undo() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", None, 0);
    let first = editor.node("First", Some(parent), 1);
    let middle = editor.node("Middle", Some(parent), 3);
    let last = editor.node("Last", Some(parent), 7);
    let initial = [first, middle, last];

    let menu = editor.hierarchy(middle);
    editor.click(&menu, "HierMoveUpBtn", MouseButton::Left);
    assert_eq!(editor.children(parent), [middle, first, last]);
    editor.undo();
    assert_eq!(editor.children(parent), initial);
    let menu = editor.hierarchy(middle);
    editor.click(&menu, "HierMoveDownBtn", MouseButton::Left);
    assert_eq!(editor.children(parent), [first, last, middle]);
    editor.undo();
    assert_eq!(editor.children(parent), initial);

    editor.select(Some(middle));
    editor.key(KeyCode::ArrowUp, Mods::ALT);
    assert_eq!(editor.children(parent), [middle, first, last]);
    editor.key(KeyCode::ArrowUp, Mods::ALT);
    assert_eq!(editor.history(), 1);
    editor.undo();
    editor.select(Some(middle));
    editor.key(KeyCode::ArrowDown, Mods::ALT);
    assert_eq!(editor.children(parent), [first, last, middle]);
    editor.key(KeyCode::ArrowDown, Mods::ALT);
    assert_eq!(editor.history(), 1);
    editor.undo();
    assert_eq!(editor.children(parent), initial);
    assert_eq!(editor.app.world.get::<SiblingIndex>(middle).unwrap().0, 3);
}

#[test]
fn hierarchy_entry_unparent_preserves_world_transform_and_restores_ancestry() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", None, 0);
    let child = editor.node("Child", Some(parent), 0);
    *editor.app.world.get_mut::<LocalTransform>(parent).unwrap() =
        LocalTransform::from_trs(Vec3::new(6.0, -2.0, 1.0), Quat::from_rotation_z(0.63), Vec3::splat(2.3));
    let local = LocalTransform::from_translation(Vec3::new(3.0, 2.0, -1.0));
    *editor.app.world.get_mut::<LocalTransform>(child).unwrap() = local;
    editor.app.tick_edit_only();
    let world = editor.app.world.get::<WorldTransform>(child).unwrap().translation();

    let menu = editor.hierarchy(child);
    editor.click(&menu, "UnparentBtn", MouseButton::Left);
    assert_eq!(editor.parent(child), None);
    editor.app.tick_edit_only();
    near(editor.app.world.get::<WorldTransform>(child).unwrap().translation(), world);
    assert_eq!(editor.history(), 1);
    editor.undo();
    assert_eq!(editor.parent(child), Some(parent));
    assert_eq!(editor.app.world.get::<LocalTransform>(child), Some(&local));
}

#[test]
fn game_object_entry_creation_covers_root_parent_child_order_and_undo() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", None, 0);
    let child = editor.node("Existing child", Some(parent), 7);
    let menu = editor.hierarchy(child);
    editor.click(&menu, "CreateEmptyBtn", MouseButton::Left);
    let empty = editor.selected();
    assert_ne!(empty, child);
    assert_eq!(editor.parent(empty), None);
    assert_eq!(editor.history(), 1);
    editor.undo();
    assert!(editor.app.world.get_entity(empty).is_err());

    editor.select(Some(child));
    editor.key(KeyCode::KeyN, Mods::CONTROL | Mods::SHIFT);
    let empty = editor.selected();
    assert_ne!(empty, child);
    assert_eq!(editor.parent(empty), None);
    editor.undo();

    editor.select(Some(child));
    editor.game_object("CreateEmptyBtn");
    let empty = editor.selected();
    assert_ne!(empty, child);
    assert_eq!(editor.parent(empty), None);
    assert_eq!(editor.children(parent), [child]);
    editor.undo();

    editor.select(Some(child));
    editor.game_object("CreateParentBtn");
    let wrapper = editor.selected();
    assert_ne!(wrapper, child);
    assert_eq!(editor.parent(wrapper), Some(parent));
    assert_eq!(editor.parent(child), Some(wrapper));
    editor.undo();
    assert!(editor.app.world.get_entity(wrapper).is_err());
    assert_eq!(editor.children(parent), [child]);

    editor.select(Some(parent));
    editor.game_object("CreateChildBtn");
    let added = editor.selected();
    assert_eq!(editor.children(parent), [child, added]);
    editor.undo();
    assert_eq!(editor.children(parent), [child]);

    editor.select(Some(parent));
    editor.key(KeyCode::KeyN, Mods::ALT | Mods::SHIFT);
    let added = editor.selected();
    assert_eq!(editor.children(parent), [child, added]);
    editor.undo();
    assert_eq!(editor.children(parent), [child]);

    editor.select(None);
    editor.key(KeyCode::KeyN, Mods::ALT | Mods::SHIFT);
    assert_eq!(editor.state.selected, None);
    assert_eq!(editor.history(), 0);

    editor.select(Some(parent));
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
    assert!(!has(&menu, "CreateParentBtn"));
    assert!(!has(&menu, "CreateChildBtn"));
    assert!(has(&menu, "CreateEmptyBtn"));
    editor.state.close_menus();
    editor.key(KeyCode::KeyN, Mods::ALT | Mods::SHIFT);
    assert_eq!(editor.history(), 0);
    assert_eq!(editor.children(parent), [child]);
}

#[test]
fn game_object_entry_wrap_respects_picking_lock() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", None, 0);
    let child = editor.node("Child", Some(parent), 0);
    for entity in [child, parent] {
        editor.select(Some(child));
        let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
        editor.state.locked_entities.insert(entity.to_bits());
        editor.click(&menu, "CreateParentBtn", MouseButton::Left);
        editor.key(KeyCode::KeyG, Mods::CONTROL | Mods::SHIFT);
        assert_eq!(editor.selected(), child);
        assert_eq!(editor.children(parent), [child]);
        assert_eq!(editor.history(), 0);
        editor.state.locked_entities.remove(&entity.to_bits());
    }
}

#[test]
fn game_object_entry_alignment_activation_and_detach_are_undoable() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", None, 0);
    let child = editor.node("Child", Some(parent), 0);
    let original = LocalTransform::from_translation(Vec3::new(2.0, 3.0, 4.0));
    *editor.app.world.get_mut::<LocalTransform>(child).unwrap() = original;
    *editor.app.world.get_mut::<LocalTransform>(parent).unwrap() =
        LocalTransform::from_trs(Vec3::new(7.0, 1.0, -2.0), Quat::from_rotation_y(0.43), Vec3::ONE);
    editor.app.tick_edit_only();
    editor.state.cam_target = Vec3::new(-5.0, 4.0, 12.0);
    editor.state.cam_yaw = 0.26;
    editor.state.cam_pitch = 0.19;
    editor.select(Some(child));

    let (position, rotation) = editor.state.scene_camera_pose();
    editor.game_object("AlignWithViewBtn");
    editor.app.tick_edit_only();
    let transform = editor.app.world.get::<WorldTransform>(child).unwrap().to_mat4();
    near(transform.w_axis.truncate(), position);
    near(transform.z_axis.truncate(), rotation * Vec3::Z);
    editor.undo();
    assert_eq!(editor.app.world.get::<LocalTransform>(child), Some(&original));

    editor.game_object("MoveToViewBtn");
    editor.app.tick_edit_only();
    near(editor.app.world.get::<WorldTransform>(child).unwrap().translation(), editor.state.cam_target);
    editor.undo();
    assert_eq!(editor.app.world.get::<LocalTransform>(child), Some(&original));

    editor.game_object("ToggleActiveBtn");
    assert!(!EditorState::is_entity_active(&editor.app, child));
    assert!(EditorState::is_entity_active(&editor.app, parent));
    editor.undo();
    assert!(EditorState::is_entity_active(&editor.app, child));

    editor.game_object("UnparentBtn");
    assert_eq!(editor.parent(child), None);
    editor.undo();
    assert_eq!(editor.parent(child), Some(parent));
    assert_eq!(editor.app.world.get::<LocalTransform>(child), Some(&original));

    editor.state.locked_entities.insert(child.to_bits());
    let menu = editor.top(OpenMenu::GameObject, "Menu_GameObject");
    assert!(!has(&menu, "AlignWithViewBtn"));
    assert!(!has(&menu, "MoveToViewBtn"));
    editor.state.close_menus();
    editor.key(KeyCode::KeyF, Mods::CONTROL | Mods::SHIFT);
    editor.key(KeyCode::KeyF, Mods::CONTROL | Mods::ALT);
    assert_eq!(editor.history(), 0);
}

#[test]
fn game_object_entry_stale_detach_does_not_change_a_new_selection() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", None, 0);
    let first = editor.node("First", Some(parent), 0);
    let second = editor.node("Second", Some(parent), 1);
    editor.select(Some(first));
    let old = editor.top(OpenMenu::GameObject, "Menu_GameObject");
    editor.key(KeyCode::ArrowDown, Mods::CONTROL);
    assert_eq!(editor.state.selected, Some(second));
    assert_eq!(editor.state.open_menu, OpenMenu::None);
    editor.click(&old, "UnparentBtn", MouseButton::Left);
    assert_eq!(editor.parent(second), Some(parent));
    assert_eq!(editor.history(), 0);
    let current = editor.top(OpenMenu::GameObject, "Menu_GameObject");
    editor.click(&old, "UnparentBtn", MouseButton::Left);
    assert_eq!(editor.state.open_menu, OpenMenu::GameObject);
    assert_eq!(editor.parent(second), Some(parent));
    editor.click(&current, "UnparentBtn", MouseButton::Left);
    assert_eq!(editor.parent(second), None);
    assert_eq!(editor.parent(first), Some(parent));
}

#[test]
fn hierarchy_entry_properties_reactivates_inspector_with_existing_pin() {
    let mut editor = Editor::new();
    let first = editor.node("Inspector pinned", None, 0);
    let second = editor.node("Hierarchy selection", None, 1);
    editor.select(Some(first));
    let workspace = editor.tree();
    editor.click(&workspace, "InspLockBtn", MouseButton::Left);
    assert!(editor.state.inspector_locked);
    assert_eq!(editor.state.inspected_entity(), Some(first));
    editor.state.open_dock_panel("lighting", "Lighting", &["inspector"]);
    assert!(!editor.state.dock.is_tab_active("inspector"));

    let menu = editor.hierarchy(second);
    assert_eq!(editor.state.selected, Some(second));
    editor.click(&menu, "Win_Inspector", MouseButton::Left);
    assert!(editor.state.dock.is_tab_active("inspector"));
    assert_eq!(editor.state.inspected_entity(), Some(first));
    assert_eq!(editor.state.selected, Some(second));
    assert_eq!(editor.history(), 0);
}
