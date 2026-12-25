use super::*;

fn linked_prefab(editor: &mut Editor) -> (Entity, [Entity; 2], std::path::PathBuf) {
    let root = editor.node("Unit", None, 0);
    let first = editor.node("First", Some(root), 0);
    let second = editor.node("Second", Some(root), 1);
    editor.app.world.get_mut::<LocalTransform>(root).unwrap().translation = [12.0, 3.0, -4.0];
    for (entity, metallic) in [(first, 0.1), (second, 0.2)] {
        editor.app.world.entity_mut(entity).insert(MeshRenderer { metallic, ..Default::default() });
    }
    let menu = editor.hierarchy(root);
    editor.click(&menu, "SavePrefabBtn", MouseButton::Left);
    let source = editor.state.assets_root.join("Prefabs/Unit.prefab.ron");
    assert!(source.is_file(), "{source:?}");
    for entity in [root, first, second] {
        assert_eq!(editor.app.world.get::<PrefabInstanceNode>(entity).unwrap().instance_root, root);
    }
    (root, [first, second], source)
}

#[test]
fn hierarchy_entry_prefab_topology_notice_and_shortcuts_guard_locked_members() {
    let mut editor = Editor::new();
    let (root, [first, second], _) = linked_prefab(&mut editor);
    let history = editor.history();

    let root_menu = editor.hierarchy(root);
    assert!(!has_text(&root_menu, "Child structure locked by Prefab"));
    assert!(has(&root_menu, "HierDelBtn"));
    let child_menu = editor.hierarchy(first);
    assert!(has_text(&child_menu, "Child structure locked by Prefab"));
    assert!(!has(&child_menu, "HierPrefabTopologyNotice"));
    for id in [
        "HierCutBtn", "HierDelBtn", "HierDupBtn", "HierMoveUpBtn", "HierMoveDownBtn",
        "CreateParentBtn", "CreateChildBtn", "UnparentBtn",
    ] {
        assert!(!has(&child_menu, id), "{id}");
    }
    assert!(has(&child_menu, "HierCopyBtn"));

    let top = editor.top(OpenMenu::GameObject, "Menu_GameObject");
    for id in ["CreateParentBtn", "CreateChildBtn", "UnparentBtn"] {
        assert!(!has(&top, id), "{id}");
    }
    let edit = editor.top(OpenMenu::Edit, "Menu_Edit");
    assert!(!has(&edit, "HierDelBtn"));
    editor.state.close_menus();

    for (key, mods) in [
        (KeyCode::Delete, Mods::empty()),
        (KeyCode::KeyD, Mods::CONTROL),
        (KeyCode::KeyX, Mods::CONTROL),
        (KeyCode::KeyN, Mods::ALT | Mods::SHIFT),
        (KeyCode::ArrowDown, Mods::ALT),
    ] {
        editor.key(key, mods);
        assert_eq!(editor.history(), history, "{key:?}");
    }
    assert_eq!(editor.children(root), [first, second]);
    assert!(editor.state.copied_entity.is_none());
}

#[test]
fn hierarchy_entry_prefab_asset_locates_source_from_root_member_and_nested_instance() {
    let mut editor = Editor::new();
    let (root, [member, _], source) = linked_prefab(&mut editor);
    let history = editor.history();

    for entity in [root, member] {
        editor.state.selected_asset = None;
        let menu = editor.hierarchy(entity);
        let submenu = editor.branch(&menu, "prefab");
        editor.click(&submenu, "HierPrefabSelectAsset", MouseButton::Left);
        assert_eq!(editor.state.selected_asset.as_deref(), Some(source.as_path()));
        assert_eq!(editor.state.current_dir, source.parent().unwrap());
        assert_eq!(editor.state.selected, Some(entity));
    }
    assert_eq!(editor.history(), history);

    const FIXTURE: &str = "assets/prefab-nested-instances";
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let staged_fixture = editor.state.project_root.join(FIXTURE);
    crate::headless_canvas::copy_fixture(&repo.join(FIXTURE), &staged_fixture).unwrap();
    editor.state.open_scene_document(&staged_fixture.join("scenes/TwoInstances.mscene.ron"), &mut editor.app).unwrap();
    let nested_member = editor.app.world.query::<Entity>().iter(&editor.app.world)
        .find(|&entity| me_scene::scene_record_id(&editor.app.world, entity) == Some(121)).unwrap();
    let expected = staged_fixture.join("Prefabs/P.prefab.ron");
    let menu = editor.hierarchy(nested_member);
    let submenu = editor.branch(&menu, "prefab");
    editor.click(&submenu, "HierPrefabSelectAsset", MouseButton::Left);
    assert_eq!(editor.state.selected_asset.as_deref(), Some(expected.as_path()));

    editor.app.world.get_mut::<PrefabInstanceNode>(nested_member).unwrap().source_state =
        me_scene::PrefabSourceState::MissingAsset;
    editor.state.selected_asset = None;
    let menu = editor.hierarchy(nested_member);
    let submenu = editor.branch(&menu, "prefab");
    assert!(!has(&submenu, "HierPrefabSelectAsset"));
    assert_eq!(editor.state.selected_asset, None);
}

#[test]
fn hierarchy_entry_prefab_revert_and_unpack_from_members_preserve_source_and_support_undo() {
    let mut editor = Editor::new();
    let (root, members, source) = linked_prefab(&mut editor);
    let source_bytes = fs::read(&source).unwrap();
    let sidecar = me_asset::AssetMeta::sidecar_path(&source);
    let sidecar_bytes = fs::read(&sidecar).unwrap();
    let root_position = editor.app.world.get::<LocalTransform>(root).unwrap().translation;

    for (entity, value) in members.into_iter().zip([0.6_f32, 0.7]) {
        assert!(crate::prefab_input::edit(&mut editor.state, &mut editor.app, entity, "mesh.metallic", &value));
    }
    let history = editor.history();
    let metallic = |editor: &Editor, entity| editor.app.world.get::<MeshRenderer>(entity).unwrap().metallic;
    assert_eq!(members.map(|entity| metallic(&editor, entity)), [0.6, 0.7]);

    editor.state.locked_entities.insert(members[1].to_bits());
    let menu = editor.hierarchy(members[0]);
    let submenu = editor.branch(&menu, "prefab");
    assert!(!has(&submenu, "HierPrefabRevertAll"));
    assert!(!has(&submenu, "HierPrefabUnpack"));
    assert_eq!(editor.history(), history);
    editor.state.locked_entities.clear();

    let menu = editor.hierarchy(members[0]);
    let submenu = editor.branch(&menu, "prefab");
    editor.click(&submenu, "HierPrefabRevertAll", MouseButton::Left);
    assert_eq!(members.map(|entity| metallic(&editor, entity)), [0.1, 0.2]);
    assert_eq!(editor.app.world.get::<LocalTransform>(root).unwrap().translation, root_position);
    assert_eq!(editor.history(), history + 1);
    editor.undo();
    assert_eq!(members.map(|entity| metallic(&editor, entity)), [0.6, 0.7]);

    let menu = editor.hierarchy(members[1]);
    let submenu = editor.branch(&menu, "prefab");
    editor.click(&submenu, "HierPrefabUnpack", MouseButton::Left);
    assert_eq!(editor.children(root), members);
    for entity in std::iter::once(root).chain(members) {
        assert!(editor.app.world.get::<PrefabInstanceNode>(entity).is_none());
    }
    assert_eq!(fs::read(&source).unwrap(), source_bytes);
    assert_eq!(fs::read(&sidecar).unwrap(), sidecar_bytes);
    assert_eq!(editor.history(), history + 1);
    editor.undo();
    for entity in std::iter::once(root).chain(members) {
        assert_eq!(editor.app.world.get::<PrefabInstanceNode>(entity).unwrap().instance_root, root);
    }
    assert_eq!(members.map(|entity| metallic(&editor, entity)), [0.6, 0.7]);
}

fn drag_row_to(editor: &mut Editor, source: Entity, target: &str) -> UiTree {
    let tree = editor.tree();
    let from = center(find_rect(&tree, &format!("EntityRow_{}::lbl", source.to_bits())).unwrap());
    editor.input.handle_cursor_moved(from[0], from[1], Some(&tree), &mut editor.state, &mut editor.app);
    editor.input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut editor.state, &mut editor.app, None);
    let tree = editor.tree();
    let to = center(find_rect(&tree, target).unwrap_or_else(|| panic!("Missing {target}")));
    editor.input.handle_cursor_moved(to[0], to[1], Some(&tree), &mut editor.state, &mut editor.app);
    assert_eq!(editor.state.hier_drag_entity, Some(source));
    editor.tree()
}

fn release_row(editor: &mut Editor, tree: &UiTree) {
    editor.input.handle_mouse_button(MouseButton::Left, ElementState::Released, tree, &mut editor.state, &mut editor.app, None);
    assert!(editor.state.hier_drag_entity.is_none());
    assert!(!editor.state.hier_drop_invalid);
}

#[test]
fn hierarchy_drag_rejects_play_mode_in_the_preview_and_on_release() {
    let mut editor = Editor::new();
    editor.node("Moving node", None, 0);
    editor.node("Destination", None, 1);
    editor.state.enter_play_mode(&mut editor.app);
    editor.key(KeyCode::Digit4, Mods::CONTROL);
    let moving = editor.named("Moving node").unwrap();
    let destination = editor.named("Destination").unwrap();
    let history = editor.history();
    let tree = drag_row_to(&mut editor, moving, &format!("EntityRow_{}", destination.to_bits()));
    assert!(editor.state.hier_drop_invalid && editor.state.hier_drop_target.is_none());
    assert!(has_text(&tree, "Stop playback before moving GameObjects"));
    release_row(&mut editor, &tree);
    assert_eq!(editor.parent(moving), None);
    assert_eq!(editor.history(), history);
    assert!(editor.state.is_playing);
    editor.select(Some(moving));
    editor.key(KeyCode::KeyA, Mods::ALT | Mods::SHIFT);
    assert!(EditorState::is_entity_active(&editor.app, moving));
    assert_eq!(editor.history(), history);
}

#[test]
fn hierarchy_drag_locked_prefab_member_rejects_detach_but_can_bind_canvas_camera() {
    use me_scene::{CanvasRenderMode, UiCanvas};

    let mut editor = Editor::new();
    let (root, [camera, _], _) = linked_prefab(&mut editor);
    editor.app.world.entity_mut(camera).insert(Camera3D::default());
    let history = editor.history();
    let tree = drag_row_to(&mut editor, camera, "HierSceneRoot");
    assert!(editor.state.hier_drop_invalid && editor.state.hier_drop_target.is_none());
    assert!(has_text(&tree, "Unpack the prefab before changing its children"));
    assert!(editor.state.prefab_ui.lock_notice.is_none());
    release_row(&mut editor, &tree);
    assert_eq!(editor.parent(camera), Some(root));
    assert_eq!(editor.history(), history);
    assert!(editor.state.prefab_ui.lock_notice.is_some_and(|(entity, _)| entity == camera));

    editor.state.create_canvas_object(&mut editor.app, "Canvas", None, None, None);
    let canvas = editor.selected();
    editor.app.world.get_mut::<UiCanvas>(canvas).unwrap().render_mode = CanvasRenderMode::ScreenSpaceCamera;
    editor.state.prefab_ui.lock_notice = None;
    let history = editor.history();
    let tree = drag_row_to(&mut editor, camera, "CanvasCameraPickBtn");
    assert!(!editor.state.hier_drop_invalid);
    assert!(!has(&tree, "HierDragOverlay"));
    release_row(&mut editor, &tree);
    assert_eq!(editor.app.world.get::<UiCanvas>(canvas).unwrap().camera_binding.target(), Some(camera));
    assert_eq!(editor.parent(camera), Some(root));
    assert!(editor.state.prefab_ui.lock_notice.is_none());
    assert_eq!(editor.history(), history + 1);
    editor.undo();
    assert!(editor.app.world.get::<UiCanvas>(canvas).unwrap().camera_binding.target().is_none());
}
