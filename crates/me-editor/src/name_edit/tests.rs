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
