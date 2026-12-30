use super::*;
use crate::{
    controls::EditorInputController,
    inspector_2d::text_edit::TEST_PASTE,
    inspector_panel::script_console::TEST_CLIPBOARD_WRITE,
    state::FocusPanel,
    theme_ext::build_ide_theme,
    workspace::{build_editor_ui_tree, find_rect},
};
use me_ecs::{LocalTransform, WorldTransform};
use me_scene::{SceneName, TransactionLog};
use winit::event::{ElementState, MouseButton};

struct Editor {
    state: EditorState,
    app: App,
    input: EditorInputController,
    entity: Entity,
    _stage: me_project::StagingDir,
}

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let parent = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711_name_edit");
        std::fs::create_dir_all(&parent).unwrap();
        let stage = me_project::StagingDir::new(&parent.canonicalize().unwrap()).unwrap();
        std::fs::create_dir(stage.path().join("assets")).unwrap();
        let mut state = EditorState::for_replay(stage.path());
        state.new_2d_scene(&mut app);
        let entity = app.world.spawn((SceneName("Start".into()), LocalTransform::default(), WorldTransform::IDENTITY)).id();
        state.select_entity(Some(entity), &app);
        Self { state, app, input: EditorInputController::default(), entity, _stage: stage }
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.input.modifiers = modifiers;
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        }
        self.input.modifiers = ModifiersState::empty();
    }

    fn text(&mut self, text: &str) {
        self.input.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) }, &mut self.state, &mut self.app, None);
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&build_ide_theme(), &mut self.app, &self.state, 1600.0, 1000.0)
    }

    fn cursor(&mut self, tree: &UiTree, point: [f32; 2]) {
        self.input.handle_cursor_moved(point[0], point[1], Some(tree), &mut self.state, &mut self.app);
    }

    fn button(&mut self, tree: &UiTree, edge: ElementState) {
        self.input.handle_mouse_button(MouseButton::Left, edge, tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let rect = find_rect(&tree, id).unwrap();
        let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(crate::controls::hover_name(&tree, point[0], point[1]), id);
        self.cursor(&tree, point);
        self.button(&tree, ElementState::Pressed);
        self.button(&tree, ElementState::Released);
    }

    fn name(&self) -> &str { &self.app.world.get::<SceneName>(self.entity).unwrap().0 }
    fn history_len(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
}

#[test]
fn hierarchy_keyboard_owns_text_clipboard_ime_and_history() {
    use KeyCode::*;
    let mut editor = Editor::new();
    let plain = ModifiersState::empty();
    let ctrl = ModifiersState::CONTROL;
    let cmd = ModifiersState::SUPER;
    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.state.clipboard_text = "scene clipboard".into();
    let baseline = editor.history_len();
    editor.key(F2, plain);
    assert_eq!(editor.state.focused_input, FocusedInput::HierarchyRename);
    assert_eq!(editor.state.name_edit.cursor.selection(), 0..5);

    editor.state.game_window_focus(&mut editor.app, true);
    editor.state.sync_replay_ime(&mut editor.app);
    editor.state.route_native_ime(&mut editor.app, winit::event::Ime::Preedit("灯塔".into(), Some((0, "灯".len()))));
    let composed = editor.tree();
    assert!(find_rect(&composed, "HierRenameInput::preedit").is_some());
    editor.key(Enter, plain);
    assert_eq!(editor.name(), "Start");
    editor.state.route_native_ime(&mut editor.app, winit::event::Ime::Commit("灯塔ui".into()));
    editor.key(ArrowLeft, plain);
    editor.key(KeyA, ctrl);
    assert_eq!(editor.state.name_edit.cursor.selection(), 0..4);
    editor.key(Home, plain);
    editor.key(ArrowRight, ModifiersState::SHIFT);
    assert_eq!(editor.state.name_edit.cursor.selection(), 0..1);

    TEST_CLIPBOARD_WRITE.set(Some(|text| text == "灯"));
    editor.key(KeyC, cmd);
    assert_eq!(editor.state.rename_draft, "灯塔ui");
    editor.key(KeyX, ctrl);
    TEST_CLIPBOARD_WRITE.set(None);
    assert_eq!(editor.state.rename_draft, "塔ui");
    assert!(editor.state.copied_entity.is_none());
    assert_eq!(editor.state.clipboard_text, "scene clipboard");
    TEST_PASTE.set(Some("山\r\n路"));
    editor.key(KeyV, cmd);
    TEST_PASTE.set(None);
    assert_eq!(editor.state.rename_draft, "山路塔ui");

    editor.key(End, plain);
    editor.key(Backspace, plain);
    editor.key(Home, plain);
    editor.key(Delete, plain);
    assert_eq!(editor.state.rename_draft, "路塔u");
    editor.key(KeyZ, ctrl);
    assert_eq!(editor.state.rename_draft, "山路塔u");
    editor.key(KeyZ, cmd | ModifiersState::SHIFT);
    assert_eq!(editor.state.rename_draft, "路塔u");
    assert_eq!(editor.history_len(), baseline);
    editor.key(Enter, plain);
    assert_eq!(editor.name(), "路塔u");
    assert_eq!(editor.history_len(), baseline + 1);
    editor.key(KeyZ, ctrl);
    assert_eq!(editor.name(), "Start");
    editor.key(KeyY, ctrl);
    assert_eq!(editor.name(), "路塔u");

    assert!(crate::control_actions::handle_unity_command("HierRenameBtn", &mut editor.state, &mut editor.app, None));
    assert_eq!(editor.state.name_edit.cursor.selection(), 0..3);
    editor.key(Escape, plain);
    assert_eq!(editor.name(), "路塔u");
}

#[test]
fn inspector_second_click_drag_escape_and_blur_reach_the_original_target() {
    let mut editor = Editor::new();
    editor.click(INSPECTOR);
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorName);
    assert_eq!(editor.state.name_edit.cursor.selection(), 0..5);

    let tree = editor.tree();
    let rect = find_rect(&tree, "InspEntityName::input").unwrap();
    let y = rect.y + rect.height * 0.5;
    let left = rect.x + 0.5;
    let right = rect.x + 80.0_f32.min(rect.width - 0.5);
    editor.cursor(&tree, [left, y]);
    editor.button(&tree, ElementState::Pressed);
    editor.button(&tree, ElementState::Released);
    assert_eq!(editor.state.name_edit.cursor.selection(), 0..0);
    editor.text("新");
    assert_eq!(editor.state.insp_name_draft, "新Start");

    let tree = editor.tree();
    editor.cursor(&tree, [right, y]);
    editor.button(&tree, ElementState::Pressed);
    editor.cursor(&tree, [left, y]);
    editor.button(&tree, ElementState::Released);
    assert_eq!(editor.state.name_edit.cursor.selection(), 0..6);
    editor.text("取消");
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.name(), "Start");
    assert_eq!(editor.state.focused_input, FocusedInput::None);

    editor.click(INSPECTOR);
    editor.text("确认");
    editor.click("HierarchySearchInput");
    assert_eq!(editor.name(), "确认");
    assert_eq!(editor.state.focused_input, FocusedInput::HierarchySearch);
}

#[test]
fn name_keys_move_select_and_delete_complete_graphemes() {
    use KeyCode::*;
    let mut editor = Editor::new();
    let plain = ModifiersState::empty();
    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.key(F2, plain);

    for cluster in ["👍🏽", "👨‍👩‍👧‍👦", "e\u{301}", "🇨🇳"] {
        let name = format!("A{cluster}");
        let end = name.chars().count();
        editor.key(KeyA, ModifiersState::CONTROL);
        editor.text(&name);
        editor.key(ArrowLeft, plain);
        assert_eq!(editor.state.name_edit.cursor.selection(), 1..1, "{name}");
        editor.key(ArrowRight, ModifiersState::SHIFT);
        assert_eq!(editor.state.name_edit.cursor.selection(), 1..end, "{name}");
        editor.key(ArrowLeft, plain);
        assert_eq!(editor.state.name_edit.cursor.selection(), 1..1, "{name}");
        editor.key(Delete, plain);
        assert_eq!(editor.state.rename_draft, "A");
        editor.key(KeyZ, ModifiersState::CONTROL);
        assert_eq!(editor.state.rename_draft, name);
        assert_eq!(editor.state.name_edit.cursor.selection(), 1..1);
        editor.key(KeyY, ModifiersState::CONTROL);
        assert_eq!(editor.state.rename_draft, "A");
        editor.key(KeyZ, ModifiersState::CONTROL);
        editor.key(ArrowRight, plain);
        assert_eq!(editor.state.name_edit.cursor.selection(), end..end, "{name}");
        editor.key(ArrowLeft, ModifiersState::SHIFT);
        assert_eq!(editor.state.name_edit.cursor.selection(), 1..end, "{name}");
        editor.key(ArrowRight, plain);
        editor.key(Backspace, plain);
        assert_eq!(editor.state.rename_draft, "A");
    }
}

#[test]
fn name_replacement_snaps_past_clusters_merged_across_the_caret() {
    use KeyCode::*;
    let mut editor = Editor::new();
    let plain = ModifiersState::empty();
    let ctrl = ModifiersState::CONTROL;
    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.key(F2, plain);
    editor.text("A👩👧");
    editor.key(ArrowLeft, plain);
    editor.text("\u{200d}");
    assert_eq!(editor.state.rename_draft, "A👩‍👧");
    assert_eq!(editor.state.name_edit.cursor.selection(), 4..4);
    editor.key(KeyZ, ctrl);
    assert_eq!(editor.state.name_edit.cursor.selection(), 2..2);
    editor.key(KeyY, ctrl);
    assert_eq!(editor.state.name_edit.cursor.selection(), 4..4);
    editor.key(Backspace, plain);
    assert_eq!(editor.state.rename_draft, "A");

    editor.key(KeyA, ctrl);
    editor.text("🇦x🇧");
    editor.key(Home, plain);
    editor.key(ArrowRight, plain);
    editor.key(Delete, plain);
    assert_eq!(editor.state.rename_draft, "🇦🇧");
    assert_eq!(editor.state.name_edit.cursor.selection(), 2..2);
    editor.key(Backspace, plain);
    assert!(editor.state.rename_draft.is_empty());

    editor.text("A");
    editor.text("\u{301}");
    assert_eq!(editor.state.name_edit.cursor.selection(), 2..2);
    editor.key(Backspace, plain);
    assert!(editor.state.rename_draft.is_empty());

    editor.text("A👍🏽");
    editor.key(Home, plain);
    editor.key(Delete, plain);
    assert_eq!(editor.state.rename_draft, "👍🏽");
    assert_eq!(editor.state.name_edit.cursor.selection(), 0..0);
}

#[test]
fn name_pointer_places_and_drags_across_whole_graphemes() {
    let mut editor = Editor::new();
    editor.click(INSPECTOR);
    editor.text("A👍🏽B");
    let tree = editor.tree();
    let rect = find_rect(&tree, "InspEntityName::input").unwrap();
    let left = kit::measure("A", 12.5, me_ui::FontKind::Sans);
    let right = kit::measure("A👍🏽", 12.5, me_ui::FontKind::Sans);
    assert!(right > left && right < rect.width);
    let at = |fraction| [rect.x + left + (right - left) * fraction, rect.y + rect.height * 0.5];
    editor.cursor(&tree, at(0.25));
    editor.button(&tree, ElementState::Pressed);
    assert_eq!(editor.state.name_edit.cursor.selection(), 1..1);
    editor.cursor(&tree, at(0.75));
    editor.button(&tree, ElementState::Released);
    assert_eq!(editor.state.name_edit.cursor.selection(), 1..3);
    editor.key(KeyCode::Backspace, ModifiersState::empty());
    assert_eq!(editor.state.insp_name_draft, "AB");
}

#[test]
fn scene_name_shortcuts_commit_once_and_leave_text_commands_local() {
    use KeyCode::*;
    let plain = ModifiersState::empty();
    let ctrl = ModifiersState::CONTROL;
    let mut editor = Editor::new();
    let baseline = editor.history_len();
    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.key(F2, plain);
    editor.text("SavedName");
    editor.key(KeyD, ctrl);
    editor.key(KeyN, ctrl);
    assert_eq!(editor.history_len(), baseline);
    assert_eq!(editor.state.selected, Some(editor.entity));
    assert_eq!(editor.state.rename_draft, "SavedName");
    editor.key(KeyS, ctrl);
    assert_eq!(editor.name(), "SavedName");
    assert_eq!(editor.history_len(), baseline + 1);
    let saved = editor.state.active_scene_path.as_ref().unwrap();
    assert!(saved.starts_with(editor._stage.path()));
    assert!(std::fs::read_to_string(saved).unwrap().contains("SavedName"));
    assert!(!editor.input.editor_shortcut_keys.contains(&KeyS));

    editor.click(INSPECTOR);
    editor.text("Inspector");
    editor.key(Digit4, ctrl);
    assert_eq!(editor.name(), "Inspector");
    assert_eq!(editor.state.focus_panel, FocusPanel::Hierarchy);
    assert_eq!(editor.history_len(), baseline + 2);
    editor.key(F2, plain);
    editor.text("Console");
    editor.key(KeyC, ctrl | ModifiersState::SHIFT);
    assert_eq!(editor.name(), "Console");
    assert_eq!(editor.state.focus_panel, FocusPanel::Console);
    editor.key(KeyZ, ctrl);
    assert_eq!(editor.name(), "Inspector");
    assert_eq!(editor.history_len(), baseline + 2);
}

#[test]
fn ime_and_key_repeat_cannot_commit_or_cancel_scene_names() {
    use KeyCode::*;
    let plain = ModifiersState::empty();
    let ctrl = ModifiersState::CONTROL;
    for inspector in [false, true] {
        let mut editor = Editor::new();
        editor.state.focus_panel = FocusPanel::Hierarchy;
        if inspector { editor.click(INSPECTOR); } else { editor.key(F2, plain); }
        let focus = editor.state.focused_input;
        let baseline = editor.history_len();
        editor.text("Draft");
        editor.state.game_window_focus(&mut editor.app, true);
        editor.state.sync_replay_ime(&mut editor.app);
        editor.state.route_native_ime(&mut editor.app, winit::event::Ime::Preedit("ming".into(), Some((4, 4))));
        for key in [KeyP, KeyS, Digit6] { editor.key(key, ctrl); }
        editor.key(Enter, plain);
        assert_eq!(editor.state.ime_preedit, "ming");
        assert!(!editor.state.is_playing && editor.state.active_scene_path.is_none());
        editor.key(Escape, plain);
        assert!(editor.state.ime_preedit.is_empty() && editor.state.name_edit.preedit_cursor.is_none());
        editor.input.modifiers = ctrl;
        editor.input.route_key(EditorKeyInput { code: Some(KeyP), pressed: true, repeat: true, text: None }, &mut editor.state, &mut editor.app, None);
        assert!(!editor.state.is_playing);
        assert_eq!(editor.state.focused_input, focus);
        assert_eq!(value(&editor.state), "Draft");
        editor.key(Escape, plain);
        assert_eq!(editor.state.focused_input, FocusedInput::None);
        assert_eq!(editor.name(), "Start");
        assert_eq!(editor.history_len(), baseline);
    }
}

#[test]
fn scene_name_play_and_auxiliary_panels_blur_but_multiple_selection_does_not_rename() {
    use KeyCode::*;
    let ctrl = ModifiersState::CONTROL;
    let mut editor = Editor::new();
    editor.state.focus_panel = FocusPanel::Hierarchy;
    let other = editor.app.world.spawn((SceneName("Other".into()), LocalTransform::IDENTITY, WorldTransform::IDENTITY)).id();
    editor.state.pick_object(&mut editor.app, Some(other), FocusPanel::Hierarchy, true, false);
    editor.key(F2, ModifiersState::empty());
    assert!(editor.state.rename_entity.is_none());
    assert_eq!(editor.state.focused_input, FocusedInput::None);

    editor.state.select_entity(Some(editor.entity), &editor.app);
    for (key, panel, text) in [(Digit6, FocusPanel::Timeline, "Timeline"), (Digit7, FocusPanel::Profiler, "Profiler"), (Digit9, FocusPanel::Animator, "Animator")] {
        editor.key(Digit4, ctrl);
        editor.key(F2, ModifiersState::empty());
        editor.text(text);
        editor.key(key, ctrl);
        assert_eq!(editor.state.focus_panel, panel);
        assert_eq!(editor.name(), text);
    }
    editor.key(Digit4, ctrl);
    editor.key(F2, ModifiersState::empty());
    editor.text("BeforePlay");
    editor.key(KeyP, ctrl);
    assert!(editor.state.is_playing);
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    assert!(!editor.input.editor_shortcut_keys.contains(&KeyP));
    editor.key(KeyP, ctrl);
    assert!(!editor.state.is_playing);
    assert!(editor.app.world.iter_entities().any(|row| row.get::<SceneName>().is_some_and(|name| name.0 == "BeforePlay")));
}

#[test]
fn nav_obstacle_number_owns_clipboard_undo_and_ime_until_commit() {
    use KeyCode::*;
    let mut editor = Editor::new();
    let plain = ModifiersState::empty();
    let ctrl = ModifiersState::CONTROL;
    let id = format!("NavObstacleSize_Z@{}", editor.entity.to_bits());
    editor.app.world.entity_mut(editor.entity).insert(me_scene::NavMeshObstacle3D::default());
    let baseline = editor.history_len();
    assert!(crate::nav_actions::command(&id, &mut editor.state, &mut editor.app, None));
    editor.text("12.75");
    editor.key(Home, plain);
    editor.key(ArrowRight, ModifiersState::SHIFT);
    TEST_CLIPBOARD_WRITE.set(Some(|text| text == "1"));
    editor.key(KeyX, ctrl);
    TEST_CLIPBOARD_WRITE.set(None);
    assert_eq!(editor.state.numeric_draft, "2.75");
    editor.key(KeyZ, ctrl);
    assert_eq!(editor.state.numeric_draft, "12.75");
    TEST_PASTE.set(Some("3"));
    editor.key(KeyV, ctrl);
    TEST_PASTE.set(None);
    assert_eq!(editor.state.numeric_draft, "32.75");
    editor.state.ime_preedit = "中".into();
    editor.key(Enter, plain);
    editor.key(Escape, plain);
    assert_eq!(editor.state.numeric_field.as_deref(), Some(id.as_str()));
    assert!(editor.state.ime_preedit.is_empty());
    assert_eq!(editor.history_len(), baseline);

    editor.key(Enter, plain);
    assert_eq!(editor.app.world.get::<me_scene::NavMeshObstacle3D>(editor.entity).unwrap().size[2], 32.75);
    assert_eq!(editor.history_len(), baseline + 1);
    assert!(crate::nav_actions::command(&id, &mut editor.state, &mut editor.app, None));
    editor.key(KeyZ, ctrl);
    assert_eq!(editor.state.numeric_draft, "32.75");
    editor.key(Escape, plain);
    assert_eq!(editor.history_len(), baseline + 1);
    assert!(editor.state.undo(&mut editor.app).is_some());
    assert_eq!(editor.app.world.get::<me_scene::NavMeshObstacle3D>(editor.entity).unwrap().size[2], 1.0);
}
