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
    assert_eq!(editor.app.world.get::<SceneName>(duplicate).unwrap().0, "Source (1)");
    assert_eq!(editor.children(duplicate).len(), 1);
    let menu = editor.top(OpenMenu::Edit, "Menu_Edit");
    editor.click(&menu, "HierDelBtn", MouseButton::Left);
    assert!(editor.app.world.get_entity(duplicate).is_err());
    editor.undo();
    assert!(editor.named("Source (1)").is_some());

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
fn hierarchy_entry_group_context_and_keyboard_operate_on_both_objects() {
    let mut editor = Editor::new();
    let first = editor.node("First", None, 0);
    let second = editor.node("Second", None, 1);
    let row = |entity: Entity| format!("EntityRow_{}", entity.to_bits());
    let toggle = |editor: &mut Editor, entity| {
        let tree = editor.tree();
        editor.input.modifiers = Mods::CONTROL;
        editor.click(&tree, &row(entity), MouseButton::Left);
        editor.input.modifiers = Mods::empty();
    };
    let tree = editor.tree();
    editor.click(&tree, &row(first), MouseButton::Left);
    toggle(&mut editor, second);

    let menu = editor.hierarchy(first);
    assert_eq!(editor.state.selected_entities(), &[first, second]);
    assert!(has_text(&menu, "2 GameObjects selected"));
    for id in ["HierCutBtn", "HierDelBtn", "HierRenameBtn", "HierMoveDownBtn", "UnparentBtn"] {
        assert!(!has(&menu, id));
    }
    editor.click(&menu, "HierKeepPrimary", MouseButton::Left);
    assert_eq!(editor.state.selected, Some(second));
    assert!(!editor.state.multi_selected());

    toggle(&mut editor, first);
    let menu = editor.top(OpenMenu::Edit, "Menu_Edit");
    for id in ["HierCutBtn", "HierCopyBtn", "HierPasteBtn", "HierDupBtn", "HierDelBtn"] {
        assert!(!has(&menu, id), "{id}");
    }
    editor.state.close_menus();
    editor.key(KeyCode::F2, Mods::empty());
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    editor.key(KeyCode::KeyN, Mods::ALT | Mods::SHIFT);
    assert_eq!(editor.state.selected_entities(), &[second, first]);
    assert!(editor.children(first).is_empty());
    assert!(editor.children(second).is_empty());
    assert_eq!(editor.history(), 0);

    editor.key(KeyCode::KeyD, Mods::CONTROL);
    let copies = [editor.named("First (1)").unwrap(), editor.named("Second (1)").unwrap()];
    assert_eq!(editor.state.selected_entities().len(), copies.len());
    assert!(copies.iter().all(|entity| editor.state.selected_entities().contains(entity)));
    assert!(editor.app.world.get_entity(first).is_ok());
    assert!(editor.app.world.get_entity(second).is_ok());
    assert_eq!(editor.history(), 1);
    editor.undo();
    assert!(copies.iter().all(|&entity| editor.app.world.get_entity(entity).is_err()));
    assert_eq!(editor.state.selected_entities(), &[second, first]);

    for (key, mods) in [(KeyCode::Delete, Mods::empty()), (KeyCode::KeyX, Mods::CONTROL)] {
        let selected = editor.state.selected_entities().to_vec();
        editor.key(key, mods);
        assert!(selected.iter().all(|&entity| editor.app.world.get_entity(entity).is_err()));
        assert!(editor.state.selected_entities().is_empty());
        assert_eq!(editor.history(), 1);
        if key == KeyCode::KeyX { assert_eq!(editor.state.copied_entity.as_ref().unwrap().root_indices().len(), 2); }
        editor.undo();
        let second = editor.named("Second").unwrap();
        let first = editor.named("First").unwrap();
        assert_eq!(editor.state.selected_entities(), &[second, first]);
    }
    let second = editor.named("Second").unwrap();
    let menu = editor.hierarchy(second);
    editor.click(&menu, "HierClearSelection", MouseButton::Left);
    assert_eq!(editor.state.selected, None);
    assert_eq!(editor.history(), 0);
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

#[test]
fn hierarchy_scene_root_tracks_dirty_name_count_and_clears_selection_without_editing() {
    fn assert_root(tree: &UiTree, title: &str, count: &str) {
        for (id, expected) in [("HierSceneRoot::lbl", title), ("HierSceneRoot::badge", count)] {
            let node = tree.iter().find(|(_, node)| node.name == id).unwrap().1;
            assert!(matches!(&node.kind, WidgetKind::Label { text, .. } if text == expected), "{id} should show {expected:?}");
        }
    }

    let mut editor = Editor::new();
    let path = editor.state.assets_root.join("雪原.mscene.ron");
    crate::scene_document::save_scene_document(&path, "assets/雪原.mscene.ron", &crate::canvas_ops::new_2d_template()).unwrap();
    editor.state.open_scene_document(&path, &mut editor.app).unwrap();
    editor.key(KeyCode::Digit4, Mods::CONTROL);
    assert!(!editor.state.scene_dirty);
    assert_root(&editor.tree(), "雪原", "1");

    let menu = editor.top(OpenMenu::Create, "Hier_Create");
    editor.click(&menu, "CreateEmptyBtn", MouseButton::Left);
    let parent = editor.selected();
    let parent_name = editor.app.world.get::<SceneName>(parent).unwrap().0.clone();
    let menu = editor.hierarchy(parent);
    editor.click(&menu, "CreateChildBtn", MouseButton::Left);
    let child = editor.selected();
    let child_name = editor.app.world.get::<SceneName>(child).unwrap().0.clone();
    assert_eq!(editor.parent(child), Some(parent));
    assert!(editor.state.scene_dirty);
    assert_root(&editor.tree(), "雪原*", "3");
    let history = editor.history();

    let tree = editor.tree();
    editor.input.modifiers = Mods::CONTROL;
    editor.click(&tree, &format!("EntityRow_{}", parent.to_bits()), MouseButton::Left);
    editor.input.modifiers = Mods::empty();
    assert_eq!(editor.state.selected_entities(), &[child, parent]);
    let tree = editor.tree();
    assert_root(&tree, "雪原*", "2 selected");
    editor.click(&tree, "HierSceneRoot", MouseButton::Left);
    assert!(editor.state.selected.is_none() && editor.state.selected_entities().is_empty());
    assert_eq!(editor.history(), history);
    assert!(editor.state.scene_dirty);
    assert_root(&editor.tree(), "雪原*", "3");

    editor.key(KeyCode::KeyS, Mods::CONTROL);
    assert!(!editor.state.scene_dirty);
    assert_eq!(editor.state.active_scene_path.as_deref(), Some(path.as_path()));
    assert_root(&editor.tree(), "雪原", "3");
    let saved = me_scene::load_scene_ron(&path).unwrap();
    assert_eq!(saved.entities.len(), 3);
    let parent_id = me_scene::scene_record_id(&editor.app.world, parent).unwrap();
    let child_id = me_scene::scene_record_id(&editor.app.world, child).unwrap();
    let parent_record = saved.entities.iter().find(|record| record.stable_id == parent_id).unwrap();
    let child_record = saved.entities.iter().find(|record| record.stable_id == child_id).unwrap();
    assert_eq!(parent_record.name, parent_name);
    assert_eq!(child_record.name, child_name);
    assert_eq!(parent_record.parent_id, None);
    assert_eq!(child_record.parent_id, Some(parent_record.stable_id));
}

#[test]
fn play_scene_titles_follow_committed_runtime_scene_and_restore_edit_document() {
    use me_asset::{AssetMeta, ImporterKind};
    use me_project::{ProjectManifest, ProjectSceneEntry};
    use me_script::SceneSwitchQueue;

    fn assert_titles(tree: &UiTree, root: &str, title: &str, runtime: Option<&str>) {
        for (id, expected) in [("HierSceneRoot::lbl", Some(root)), ("TitleDragArea", Some(title)), ("PlayRuntimeSceneBar", runtime)] {
            let text = tree.iter().find_map(|(_, node)| match &node.kind {
                WidgetKind::Label { text, .. } if node.name == id => Some(text.as_str()),
                _ => None,
            });
            assert_eq!(text, expected, "{id}");
        }
    }

    let mut editor = Editor::new();
    let root = editor.state.project_root.clone();
    let mut entries = Vec::new();
    for name in ["PairPage", "NewMainpage", "FireBreathTest"] {
        let relative = format!("assets/scenes/{name}.mscene.ron");
        let mut scene = crate::canvas_ops::new_2d_template();
        scene.name = name.into();
        scene.entities[0].name = format!("{name} Camera");
        crate::scene_document::save_scene_document(&root.join(&relative), &relative, &scene).unwrap();
        entries.push(ProjectSceneEntry { guid: AssetMeta::for_path(&relative, ImporterKind::Scene).guid, path: relative, enabled: true });
    }
    let edit_path = root.join(&entries[0].path);
    let saved = fs::read(&edit_path).unwrap();
    let sidecar = AssetMeta::sidecar_path(&edit_path);
    let saved_meta = fs::read(&sidecar).unwrap();
    let script = "scripts/runtime_titles.js";
    fs::create_dir_all(root.join("scripts")).unwrap();
    fs::write(root.join(script), r#"
globalThis.toMain = () => me.scene.load("NewMainpage");
globalThis.toFire = () => me.scene.load("FireBreathTest");
globalThis.toMissing = () => me.scene.load("MissingScene");
"#).unwrap();
    me_project::atomic_ron(&root.join(me_project::PROJECT_FILE), &ProjectManifest {
        schema_version: me_project::SCHEMA_VERSION, name: "Runtime titles".into(), engine_version: me_project::ENGINE_VERSION.into(),
        engine_build: None, template: None, startup_scene: entries[0].path.clone(), script_entry: script.into(), scenes: Some(entries),
    }, true).unwrap();

    editor.state.open_scene_document(&edit_path, &mut editor.app).unwrap();
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    let authored = me_scene::capture_scene_document(&mut editor.app.world, "Author");
    let edit_name = editor.state.active_scene_name.clone();
    let history = editor.history();
    assert!(editor.state.scene_dirty && history > 0);
    assert_titles(&editor.tree(), "PairPage*", "PairPage* — MEngine", None);
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.is_playing);
    assert_titles(&editor.tree(), "PairPage · Play", "PairPage · Play — MEngine", Some("PairPage"));

    for (from, to, callback) in [("PairPage", "NewMainpage", "toMain"), ("NewMainpage", "FireBreathTest", "toFire")] {
        let entity = editor.named(&format!("{from} Camera")).unwrap();
        me_script::call_canvas_global_callback(&mut editor.app.world, entity, callback, 1).unwrap();
        assert!(editor.app.world.resource::<SceneSwitchQueue>().pending().is_some());
        assert_titles(&editor.tree(), &format!("{from} · Play"), &format!("{from} · Play — MEngine"), Some(from));
        assert_eq!(crate::play_scene_switch::advance_with(&mut editor.app.world, |_, _| Ok(())), Some(me_scene::scene_switch::SceneChangeKind::Single));
        editor.state.reconcile_entity_selection(&editor.app);
        assert!(editor.named(&format!("{to} Camera")).is_some());
        assert_titles(&editor.tree(), &format!("{to} · Play"), &format!("{to} · Play — MEngine"), Some(to));
        assert_eq!(editor.state.active_scene_name, edit_name);
        assert_eq!(editor.state.active_scene_path.as_deref(), Some(edit_path.as_path()));
        assert!(editor.state.scene_dirty);
    }

    let entity = editor.named("FireBreathTest Camera").unwrap();
    me_script::call_canvas_global_callback(&mut editor.app.world, entity, "toMissing", 1).unwrap();
    assert_eq!(crate::play_scene_switch::advance_with(&mut editor.app.world, |_, _| Ok(())), None);
    assert!(editor.app.world.resource::<SceneSwitchQueue>().last_error.is_some());
    assert_titles(&editor.tree(), "FireBreathTest · Play", "FireBreathTest · Play — MEngine", Some("FireBreathTest"));

    editor.state.exit_play_mode(&mut editor.app);
    assert_titles(&editor.tree(), "PairPage*", "PairPage* — MEngine", None);
    assert!(!editor.state.is_playing && editor.state.scene_dirty);
    assert!(!editor.app.world.contains_resource::<SceneSwitchQueue>());
    assert_eq!(editor.state.active_scene_name, edit_name);
    assert_eq!(editor.state.active_scene_path.as_deref(), Some(edit_path.as_path()));
    assert_eq!(editor.history(), history);
    assert_eq!(me_scene::capture_scene_document(&mut editor.app.world, "Author"), authored);
    assert_eq!(fs::read(&edit_path).unwrap(), saved);
    assert_eq!(fs::read(&sidecar).unwrap(), saved_meta);
}
