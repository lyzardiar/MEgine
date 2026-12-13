use super::*;

#[test]
fn hierarchy_entry_edit_menu_clipboard_transactions_and_console_focus() {
    let mut editor = Editor::new();
    let source = editor.node("Source", None, 0);
    let child = editor.node("Child", Some(source), 0);
    editor.app.world.entity_mut(child).insert(MeshRenderer { mesh_id: 1, ..Default::default() });

    editor.select(Some(source));
    let menu = editor.top(OpenMenu::Edit, "Menu_Edit");
    assert!(!has(&menu, "HierPasteBtn"));
    editor.click(&menu, "HierCopyBtn", MouseButton::Left);
    assert_eq!(editor.history(), 0);
    assert!(editor.state.copied_entity.is_some());

    let menu = editor.top(OpenMenu::Edit, "Menu_Edit");
    editor.click(&menu, "HierPasteBtn", MouseButton::Left);
    let pasted = editor.selected();
    assert_ne!(pasted, source);
    assert_eq!(editor.parent(pasted), None);
    let children = editor.children(pasted);
    assert_eq!(children.len(), 1);
    assert_eq!(editor.app.world.get::<MeshRenderer>(children[0]).unwrap().mesh_id, 1);
    editor.undo();
    assert!(editor.app.world.get_entity(pasted).is_err());

    editor.select(Some(source));
    let menu = editor.top(OpenMenu::Edit, "Menu_Edit");
    editor.click(&menu, "HierDupBtn", MouseButton::Left);
    let duplicate = editor.selected();
    assert_eq!(editor.app.world.get::<SceneName>(duplicate).unwrap().0, "Source_Copy");
    assert_eq!(editor.children(duplicate).len(), 1);
    let menu = editor.top(OpenMenu::Edit, "Menu_Edit");
    editor.click(&menu, "HierDelBtn", MouseButton::Left);
    assert!(editor.app.world.get_entity(duplicate).is_err());
    editor.undo();
    assert!(editor.named("Source_Copy").is_some());

    editor.select(Some(source));
    let menu = editor.top(OpenMenu::Edit, "Menu_Edit");
    editor.click(&menu, "HierCutBtn", MouseButton::Left);
    assert!(editor.app.world.get_entity(source).is_err());
    assert!(editor.app.world.get_entity(child).is_err());
    editor.undo();
    let restored = editor.named("Source").unwrap();
    assert_eq!(editor.children(restored).len(), 1);

    editor.state.clear_console();
    editor.state.log("INFO", "console selection");
    editor.state.open_dock_panel("console", "Console", &["project"]);
    assert!(crate::console_panel::select_row(&mut editor.state, 0));
    let menu = editor.top(OpenMenu::Edit, "Menu_Edit");
    assert!(has(&menu, "ConsoleCopyMsgBtn"));
    assert!(!has(&menu, "HierCopyBtn"));
}

#[test]
fn hierarchy_entry_group_context_and_keyboard_preserve_both_objects() {
    let mut editor = Editor::new();
    let first = editor.node("First", None, 0);
    let second = editor.node("Second", None, 1);
    editor.select(Some(first));
    editor.state.toggle_entity_selection(second, &editor.app);

    let menu = editor.hierarchy(first);
    assert_eq!(editor.state.selected_entities(), &[first, second]);
    assert!(has_text(&menu, "2 GameObjects selected"));
    for id in ["HierCutBtn", "HierDelBtn", "HierRenameBtn", "HierMoveDownBtn", "UnparentBtn"] {
        assert!(!has(&menu, id));
    }
    editor.click(&menu, "HierKeepPrimary", MouseButton::Left);
    assert_eq!(editor.state.selected, Some(second));
    assert!(!editor.state.multi_selected());

    editor.state.toggle_entity_selection(first, &editor.app);
    let menu = editor.top(OpenMenu::Edit, "Menu_Edit");
    for id in ["HierCutBtn", "HierCopyBtn", "HierPasteBtn", "HierDupBtn", "HierDelBtn"] {
        assert!(!has(&menu, id), "{id}");
    }
    editor.state.close_menus();
    for (key, mods) in [
        (KeyCode::Delete, Mods::empty()),
        (KeyCode::KeyX, Mods::CONTROL),
        (KeyCode::KeyD, Mods::CONTROL),
        (KeyCode::F2, Mods::empty()),
    ] {
        editor.key(key, mods);
    }
    assert_eq!(editor.state.selected_entities(), &[second, first]);
    assert_eq!(editor.history(), 0);
    assert!(editor.app.world.get_entity(first).is_ok());
    assert!(editor.app.world.get_entity(second).is_ok());
    let menu = editor.hierarchy(second);
    editor.click(&menu, "HierClearSelection", MouseButton::Left);
    assert_eq!(editor.state.selected, None);
}

#[test]
fn hierarchy_entry_rename_uses_ime_and_commits_one_history_step() {
    let mut editor = Editor::new();
    let node = editor.node("Original", None, 0);
    let menu = editor.hierarchy(node);
    editor.click(&menu, "HierRenameBtn", MouseButton::Left);
    assert_eq!(editor.state.focused_input, FocusedInput::HierarchyRename);
    assert_eq!(editor.state.rename_entity, Some(node));
    assert_eq!(editor.state.rename_draft, "Original");
    editor.key(KeyCode::Escape, Mods::empty());

    editor.key(KeyCode::F2, Mods::empty());
    assert_eq!(editor.state.focused_input, FocusedInput::HierarchyRename);
    editor.state.rename_draft.clear();
    editor.input.handle_ime_commit("  极地 冰门  ", &mut editor.state);
    editor.key(KeyCode::Enter, Mods::empty());
    assert_eq!(editor.app.world.get::<SceneName>(node).unwrap().0, "极地 冰门");
    assert_eq!(editor.history(), 1);
    editor.undo();
    assert_eq!(editor.app.world.get::<SceneName>(node).unwrap().0, "Original");

    editor.key(KeyCode::F2, Mods::empty());
    editor.state.rename_draft.clear();
    editor.input.handle_ime_commit("   ", &mut editor.state);
    editor.key(KeyCode::Enter, Mods::empty());
    assert_eq!(editor.app.world.get::<SceneName>(node).unwrap().0, "Original");
    assert_eq!(editor.history(), 0);
}

#[test]
fn hierarchy_entry_visibility_and_picking_change_scene_hits_without_mutating_active() {
    let mut editor = Editor::new();
    let parent = editor.node("Parent", None, 0);
    let target = editor.node("Mesh child", Some(parent), 0);
    editor.app.world.entity_mut(target).insert(MeshRenderer::default());
    editor.app.tick_edit_only();
    editor.state.scene_is_2d = false;
    editor.state.scene_is_iso = false;
    editor.state.show_gizmos = false;
    editor.state.cam_target = Vec3::ZERO;
    editor.state.cam_distance = 8.0;
    editor.state.cam_yaw = 0.0;
    editor.state.cam_pitch = 0.0;

    let scene_hit = |editor: &mut Editor| {
        editor.state.close_menus();
        let tree = editor.tree();
        let at = center(find_rect(&tree, "scene_view").unwrap());
        editor.mouse(&tree, at, MouseButton::Right);
        assert_eq!(editor.state.open_menu, OpenMenu::SceneContext);
        editor.state.scene_ctx_hit.map(|(entity, _)| entity)
    };

    assert_eq!(scene_hit(&mut editor), Some(target));
    let menu = editor.hierarchy(target);
    assert!(has_text(&menu, "Hide in Scene"));
    editor.click(&menu, "HierToggleVisibility", MouseButton::Left);
    assert_eq!(scene_hit(&mut editor), None);
    assert!(EditorState::is_entity_active(&editor.app, target));
    let menu = editor.hierarchy(target);
    assert!(has_text(&menu, "Show in Scene"));
    editor.click(&menu, "HierToggleVisibility", MouseButton::Left);
    assert_eq!(scene_hit(&mut editor), Some(target));

    let menu = editor.hierarchy(target);
    assert!(has_text(&menu, "Lock Picking"));
    editor.click(&menu, "HierTogglePicking", MouseButton::Left);
    assert_eq!(scene_hit(&mut editor), None);
    let menu = editor.hierarchy(target);
    assert_eq!(editor.state.selected, Some(target));
    assert!(has_text(&menu, "Unlock Picking"));
    editor.click(&menu, "HierTogglePicking", MouseButton::Left);
    assert_eq!(scene_hit(&mut editor), Some(target));
    assert_eq!(editor.history(), 0);
    assert!(!editor.state.scene_dirty);
}

thread_local! {
    static WRITES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

struct ClipboardHook;

impl ClipboardHook {
    fn install(writer: fn(&str) -> bool) -> Self {
        crate::inspector_panel::script_console::TEST_CLIPBOARD_WRITE.set(Some(writer));
        Self
    }
}

impl Drop for ClipboardHook {
    fn drop(&mut self) {
        crate::inspector_panel::script_console::TEST_CLIPBOARD_WRITE.set(None);
        WRITES.with_borrow_mut(Vec::clear);
    }
}

#[test]
fn hierarchy_entry_copy_path_routes_unicode_and_preserves_last_success_on_failure() {
    let mut editor = Editor::new();
    let root = editor.node("世界", None, 0);
    let parent = editor.node("Ice Gate", Some(root), 0);
    let leaf = editor.node("入口", Some(parent), 0);
    editor.state.clipboard_text = "previous content".into();
    let _clipboard = ClipboardHook::install(|text| {
        WRITES.with_borrow_mut(|writes| writes.push(text.into()));
        true
    });
    let menu = editor.hierarchy(leaf);
    editor.click(&menu, "HierCopyPathBtn", MouseButton::Left);
    WRITES.with_borrow(|writes| assert_eq!(writes.as_slice(), ["世界/Ice Gate/入口"]));
    assert_eq!(editor.state.clipboard_text, "世界/Ice Gate/入口");
    assert!(editor.state.console_logs.back().unwrap().message.contains("世界/Ice Gate/入口"));
    crate::inspector_panel::script_console::TEST_CLIPBOARD_WRITE.set(Some(|_| false));
    let menu = editor.hierarchy(root);
    editor.click(&menu, "HierCopyPathBtn", MouseButton::Left);
    assert_eq!(editor.state.clipboard_text, "世界/Ice Gate/入口");
    assert_eq!(editor.state.console_logs.back().unwrap().level, "WARN");
    assert_eq!(editor.history(), 0);
}
