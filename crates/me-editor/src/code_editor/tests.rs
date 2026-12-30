use super::{Document, Field, open};
use crate::{controls::EditorInputController, keyboard::EditorKeyInput, scene_leave, state::{ActiveModal, EditorState, FocusPanel, FocusedInput, WindowAction}};
use me_app::App;
use me_scene::TransactionLog;
use std::{fs, path::{Path, PathBuf}};
use winit::{event::{ElementState, Ime, MouseButton}, keyboard::{KeyCode, ModifiersState}};

const CTRL: ModifiersState = ModifiersState::CONTROL;
const PLAIN: ModifiersState = ModifiersState::empty();

struct Editor {
    state: EditorState,
    app: App,
    controls: EditorInputController,
    _stage: me_project::StagingDir,
}

impl Editor {
    fn new() -> Self {
        let parent = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/hub_32826711/editor-code/input-tests");
        fs::create_dir_all(&parent).unwrap();
        let stage = me_project::StagingDir::new(&parent).unwrap();
        let root = stage.path().canonicalize().unwrap();
        let assets = root.join("assets");
        fs::create_dir_all(assets.join("scenes")).unwrap();
        fs::create_dir_all(assets.join("scripts")).unwrap();
        let mut state = EditorState::for_project(root, assets);
        let mut app = crate::build_editor_app(true);
        state.new_2d_scene(&mut app);
        assert!(state.try_save_current_scene(&mut app));
        Self { state, app, controls: EditorInputController::default(), _stage: stage }
    }

    fn open(&mut self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.state.assets_root.join("scripts").join(name);
        fs::write(&path, text).unwrap();
        open(&mut self.state, &path);
        assert_eq!(self.document().path, path, "{}", self.state.code.status);
        path
    }

    fn document(&self) -> &Document {
        self.state.code.docs.get(self.state.code.active).unwrap_or_else(|| panic!("{}", self.state.code.status))
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.route(Some(code), modifiers, None);
    }

    fn text(&mut self, text: &str) {
        self.route(None, PLAIN, Some(text));
    }

    fn route(&mut self, code: Option<KeyCode>, modifiers: ModifiersState, text: Option<&str>) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code, pressed, repeat: false, text }, &mut self.state, &mut self.app, None);
        }
        self.controls.modifiers = PLAIN;
    }

    fn tree(&mut self) -> me_ui::UiTree {
        let theme = crate::theme_ext::build_ide_theme();
        crate::workspace::build_editor_ui_tree(&theme, &mut self.app, &self.state, 1280.0, 800.0)
    }

    fn click(&mut self, id: &str) {
        let tree = self.tree();
        let rect = crate::workspace::find_rect(&tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), id);
        self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for event in [ElementState::Pressed, ElementState::Released] {
            self.controls.handle_mouse_button(MouseButton::Left, event, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn ime(&mut self, event: Ime) {
        self.state.route_native_ime(&mut self.app, event);
    }

    fn exit(&mut self) {
        scene_leave::request(scene_leave::Action::Exit, &mut self.state, &mut self.app, None);
    }
}

fn model_reply(editor: &mut Editor, tool: &str, answer: &str) -> serde_json::Value {
    model_message(editor, Some(tool), serde_json::json!({"content": answer}))
}

fn model_message(editor: &mut Editor, tool: Option<&str>, message: serde_json::Value) -> serde_json::Value {
    use std::{io::{BufRead, BufReader, Read, Write}, net::TcpListener, time::{Duration, Instant}};
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let url = format!("http://{}/v1", server.local_addr().unwrap());
    editor.state.agent.ui.code.model = Some(me_agent::code_chat::Config::new(&url, "mock").unwrap());
    if let Some(tool) = tool {
        editor.click(tool);
        assert!(!editor.state.agent_busy());
        editor.click("AgentSendBtn");
    } else {
        editor.state.send_agent_draft(&mut editor.app, None);
    }
    assert!(editor.state.agent_busy(), "{}", editor.state.agent.ui.status);
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut stream = loop {
        if let Ok((stream, _)) = server.accept() { break stream; }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    };
    stream.set_nonblocking(false).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut reader = BufReader::new(&mut stream);
    let mut length = 0;
    for line in reader.by_ref().lines() {
        let line = line.unwrap().to_ascii_lowercase();
        if line.is_empty() { break; }
        assert!(!line.starts_with("authorization:"));
        if let Some(n) = line.strip_prefix("content-length:") { length = n.trim().parse().unwrap(); }
    }
    let mut request = vec![0; length];
    reader.read_exact(&mut request).unwrap();
    let body = serde_json::json!({"choices":[{"message":message}]}).to_string();
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    while editor.state.agent_busy() && editor.state.agent.ui.approval.is_none() {
        assert!(Instant::now() < deadline);
        editor.state.step_agent_if_running(&mut editor.app, None);
        std::thread::sleep(Duration::from_millis(5));
    }
    serde_json::from_slice(&request).unwrap()
}

#[test]
fn model_scene_edits_require_current_approval_and_never_send_local_history() {
    use me_agent::{AgentMode, TurnRole};
    use serde_json::json;
    let mut editor = Editor::new();
    let session = editor.state.agent.orchestrator.sessions.active_mut();
    session.mode = AgentMode::Agent;
    session.push_turn(TurnRole::User, "private local history", Vec::new(), None);
    let before = editor.app.world.resource::<TransactionLog>().undo_len();
    for action in ["cancel", "change scene", "accept"] {
        editor.state.agent.draft = "/scene create a cube".into();
        let request = model_message(&mut editor, None, json!({"tool_calls":[{"type":"function","function":{
            "name":"spawn_primitive","arguments":json!({"shape":"cube","name":"Block","position":[1,2,3]}).to_string()
        }}]}));
        assert_eq!(request["messages"].as_array().unwrap().len(), 2);
        assert_eq!(request["messages"][1]["content"], "create a cube");
        assert!(!request.to_string().contains("private local history"));
        let id = editor.state.agent.ui.approval.as_ref().expect("scene edit approval").id;
        assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), before);
        let path = editor.state.active_scene_path.clone();
        match action {
            "cancel" => editor.state.cancel_agent("Cancelled"),
            "change scene" => editor.state.active_scene_path = Some("different.mscene.ron".into()),
            _ => {}
        }
        editor.state.approve_agent(id, &mut editor.app, None);
        editor.state.active_scene_path = path;
        assert!(!editor.state.agent_busy());
        assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), before + usize::from(action == "accept"));
    }
    assert!(editor.state.scene_dirty);
}

#[test]
fn model_suggestion_uses_the_attached_cursor_and_needs_explicit_acceptance() {
    let mut editor = Editor::new();
    let path = editor.open("suggest.ts", "const speed = ");
    editor.key(KeyCode::End, CTRL);
    editor.key(KeyCode::KeyI, CTRL);
    let answer = "\x60\x60\x60ts\nctx.time.elapsed;\n\x60\x60\x60";
    let request = model_reply(&mut editor, "AgentSuggest", answer);
    let input: serde_json::Value = serde_json::from_str(request["messages"][1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(input["prefix"], "const speed = ");
    assert_eq!(input["suffix"], "");
    assert!(crate::workspace::find_rect(&editor.tree(), "CodeSuggestion").is_some(), "{}", editor.state.agent.ui.status);
    editor.key(KeyCode::Escape, PLAIN);
    assert!(editor.state.code.items.is_empty());
    assert!(!editor.document().dirty());
    model_reply(&mut editor, "AgentReview", answer);
    assert!(editor.state.agent.ui.code.changes.is_empty());
    assert!(editor.state.code.items.is_empty());
    model_reply(&mut editor, "AgentSuggest", answer);
    editor.key(KeyCode::Tab, PLAIN);
    assert_eq!(editor.document().buffer.text, "const speed = ctx.time.elapsed;");
    assert_eq!(fs::read_to_string(path).unwrap(), "const speed = ");
    editor.key(KeyCode::KeyZ, CTRL);
    assert!(!editor.document().dirty());
}

#[test]
fn copilot_keyboard_and_buttons_preview_then_apply_without_writing_the_file() {
    let mut editor = Editor::new();
    let before = "const n = 1;   \n";
    let path = editor.open("review.js", before);
    editor.key(KeyCode::KeyI, CTRL);
    assert_eq!(editor.state.focused_input, FocusedInput::AgentPrompt);
    assert!(editor.state.dock.is_tab_active("copilot"));
    editor.text("replace draft");
    editor.key(KeyCode::KeyA, CTRL);
    editor.text("检查空格");
    assert_eq!(editor.state.agent.draft, "检查空格");
    editor.click("AgentReview");
    editor.key(KeyCode::Enter, PLAIN);
    assert!(editor.state.agent.ui.code.changes.is_empty());
    assert!(editor.state.agent.orchestrator.sessions.active().turns.last().unwrap().content.contains("trailing"));
    editor.click("AgentFix");
    editor.click("AgentSendBtn");
    assert_eq!(editor.state.agent.ui.code.changes.len(), 1);
    let id = editor.state.agent.ui.code.changes[0].id.clone();
    assert_eq!(editor.document().buffer.text, before);
    assert!(crate::workspace::find_rect(&editor.tree(), "CodeReviewBody").is_none());
    editor.click(&format!("AgentCodeOpen_{id}"));
    assert!(crate::workspace::find_rect(&editor.tree(), "CodeReviewBody").is_some());
    editor.click(&format!("CodeReviewApply_{id}"));
    assert_eq!(editor.document().buffer.text, "const n = 1;\n");
    assert_eq!(fs::read_to_string(path).unwrap(), before);
    editor.key(KeyCode::KeyZ, CTRL);
    assert_eq!(editor.document().buffer.text, before);
    assert!(!editor.document().dirty());
}

#[test]
fn copilot_reviews_each_attached_file_in_code_and_applies_only_the_accepted_edit() {
    let mut editor = Editor::new();
    let before_a = "const alpha = 1;\n";
    let before_b = "const beta = 2;\n";
    let dirty_b = "/* unsaved */ const beta = 2;\n";
    let path_a = editor.open("alpha.ts", before_a);
    editor.key(KeyCode::KeyI, CTRL);
    let path_b = editor.open("beta.ts", before_b);
    editor.key(KeyCode::Home, CTRL);
    editor.text("/* unsaved */ ");
    assert_eq!(editor.document().buffer.text, dirty_b);
    editor.key(KeyCode::KeyI, CTRL);

    let answer = "```ts file=1\nconst alpha = 10;\n```\n\n```ts file=2\nconst beta = 20;\n```";
    let request = model_reply(&mut editor, "AgentFix", answer);
    let prompt = request["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap();
    assert!(prompt.contains("alpha.ts") && prompt.contains("beta.ts") && prompt.contains("/* unsaved */"));
    assert_eq!(editor.state.agent.ui.code.changes.len(), 2, "{}", editor.state.agent.ui.status);
    let id_a = editor.state.agent.ui.code.changes[0].id.clone();
    let id_b = editor.state.agent.ui.code.changes[1].id.clone();
    assert_ne!(id_a, id_b);
    assert!(crate::workspace::find_rect(&editor.tree(), "CodeReviewBody").is_none());

    editor.click(&format!("AgentCodeOpen_{id_a}"));
    assert_eq!(editor.document().path, path_a);
    assert!(editor.state.dock.is_tab_active("code_editor"));
    assert!(crate::workspace::find_rect(&editor.tree(), "CodeReviewBody").is_some());
    assert_eq!(editor.document().buffer.text, before_a);
    editor.click(&format!("AgentCodeOpen_{id_b}"));
    assert_eq!(editor.document().path, path_b);
    assert!(crate::workspace::find_rect(&editor.tree(), "CodeReviewBody").is_some());
    editor.text("typed");
    editor.ime(Ime::Commit("输入法".into()));
    editor.key(KeyCode::KeyS, CTRL);
    assert_eq!(editor.document().buffer.text, dirty_b);
    assert_eq!(fs::read_to_string(&path_b).unwrap(), before_b);
    editor.key(KeyCode::Escape, PLAIN);
    assert!(crate::workspace::find_rect(&editor.tree(), "CodeReviewBody").is_none());
    assert_eq!(editor.state.agent.ui.code.changes.len(), 2);
    assert_eq!(editor.document().path, path_b);

    editor.click(&format!("AgentCodeOpen_{id_b}"));
    editor.click(&format!("CodeReviewReject_{id_b}"));
    assert_eq!(editor.document().buffer.text, dirty_b);
    assert_eq!(editor.state.agent.ui.code.changes.len(), 1);
    assert_eq!(editor.state.agent.ui.code.changes[0].id, id_a);
    assert!(crate::workspace::find_rect(&editor.tree(), &format!("AgentCodeOpen_{id_b}")).is_none());

    editor.click(&format!("AgentCodeOpen_{id_a}"));
    editor.click(&format!("CodeReviewApply_{id_a}"));
    assert_eq!(editor.document().path, path_a);
    assert_eq!(editor.document().buffer.text, "const alpha = 10;\n");
    assert!(editor.state.agent.ui.code.changes.is_empty());
    assert_eq!(fs::read_to_string(&path_a).unwrap(), before_a);
    assert_eq!(fs::read_to_string(&path_b).unwrap(), before_b);
    editor.key(KeyCode::KeyZ, CTRL);
    assert_eq!(editor.document().buffer.text, before_a);
    assert!(!editor.document().dirty());
    editor.click("CodeTab_1");
    assert_eq!(editor.document().path, path_b);
    assert_eq!(editor.document().buffer.text, dirty_b);
    assert!(editor.document().dirty());
}

#[test]
fn copilot_hunk_controls_follow_hover_and_apply_only_the_chosen_change() {
    let mut editor = Editor::new();
    let before = "const first = 1;\nconst shared = 0;\nconst second = 2;\n";
    let partial = "const first = 1;\nconst shared = 0;\nconst second = 20;\n";
    let path = editor.open("hunks.ts", before);
    editor.key(KeyCode::KeyI, CTRL);
    let answer = "```ts\nconst first = 10;\nconst shared = 0;\nconst second = 20;\n```";
    model_reply(&mut editor, "AgentFix", answer);
    assert_eq!(editor.state.agent.ui.code.changes.len(), 1, "{}", editor.state.agent.ui.status);
    let id = editor.state.agent.ui.code.changes[0].id.clone();
    editor.click(&format!("AgentCodeOpen_{id}"));

    let second = format!("CodeHunk_{id}_1");
    let apply_second = format!("CodeHunkApply_{id}_1");
    let reject_second = format!("CodeHunkReject_{id}_1");
    let first_apply = format!("CodeHunkApply_{id}_0");
    let find = crate::workspace::find_rect;
    let move_cursor = |editor: &mut Editor, tree: &me_ui::UiTree, x, y| {
        let hovered = crate::controls_ctx::hover_name(tree, x, y);
        editor.controls.handle_cursor_moved_with_hover(x, y, Some(tree), Some(&hovered), &mut editor.state, &mut editor.app);
        editor.state.hovered = hovered;
    };
    let tree = editor.tree();
    assert!(find(&tree, &format!("CodeReviewApply_{id}")).is_some());
    assert!(find(&tree, &format!("CodeReviewReject_{id}")).is_some());
    assert!(find(&tree, &apply_second).is_none() && find(&tree, &reject_second).is_none());
    let hot_zone = find(&tree, &second).expect("missing second hunk");
    let x = hot_zone.x + hot_zone.width * 0.25;
    let row_center = |tree: &me_ui::UiTree, name: &str| {
        let rect = find(tree, name).unwrap_or_else(|| panic!("missing {name}"));
        rect.y + rect.height * 0.5
    };
    let unchanged_y = row_center(&tree, "CodeReviewNumber_2_0");
    for line in ["CodeReviewNumber_3_0", "CodeReviewNumber_4_1"] {
        let tree = editor.tree();
        move_cursor(&mut editor, &tree, x, row_center(&tree, line));
        assert_eq!(editor.state.hovered, second);
        let tree = editor.tree();
        assert!(find(&tree, &apply_second).is_some() && find(&tree, &reject_second).is_some());
        assert!(find(&tree, &first_apply).is_none());
    }
    let tree = editor.tree();
    let button = find(&tree, &apply_second).unwrap();
    move_cursor(&mut editor, &tree, button.x + button.width * 0.5, button.y + button.height * 0.5);
    assert_eq!(editor.state.hovered, apply_second);
    let tree = editor.tree();
    assert!(find(&tree, &apply_second).is_some() && find(&tree, &reject_second).is_some());
    move_cursor(&mut editor, &tree, x, unchanged_y);
    let tree = editor.tree();
    assert!(find(&tree, &apply_second).is_none() && find(&tree, &reject_second).is_none());

    move_cursor(&mut editor, &tree, x, row_center(&tree, "CodeReviewNumber_4_1"));
    editor.click(&apply_second);
    assert_eq!(editor.document().buffer.text, partial);
    assert_eq!(editor.state.agent.ui.code.changes.len(), 1);
    let remaining = editor.state.agent.ui.code.changes[0].id.clone();
    assert_ne!(remaining, id);
    assert_eq!(editor.state.agent.ui.code.changes[0].diff.hunks.len(), 1);
    let tree = editor.tree();
    let hot_zone = find(&tree, &format!("CodeHunk_{remaining}_0")).expect("missing remaining hunk");
    move_cursor(&mut editor, &tree, hot_zone.x + hot_zone.width * 0.25, hot_zone.y + hot_zone.height * 0.5);
    editor.click(&format!("CodeHunkReject_{remaining}_0"));
    assert!(editor.state.agent.ui.code.changes.is_empty());
    assert_eq!(editor.document().buffer.text, partial);
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    editor.key(KeyCode::KeyZ, CTRL);
    assert_eq!(editor.document().buffer.text, before);
    assert!(!editor.document().dirty());
    assert_eq!(fs::read_to_string(path).unwrap(), before);
}

#[test]
fn snippet_and_paste_respect_crlf_and_the_size_limit() {
    let mut editor = Editor::new();
    editor.open("hooks.ts", "export default {\r\n  onUp\r\n};");
    editor.key(KeyCode::ArrowDown, PLAIN);
    editor.key(KeyCode::End, PLAIN);
    editor.key(KeyCode::Space, CTRL);
    editor.key(KeyCode::Tab, PLAIN);
    let text = &editor.document().buffer.text;
    assert!(text.contains("onUpdate(ctx, dt) {\r\n    \r\n  }"));
    assert_eq!(editor.document().buffer.position(), (2, 4));
    let before = text.clone();
    super::insert(&mut editor.state, &"x".repeat(super::file::MAX_BYTES));
    assert_eq!(editor.document().buffer.text, before);
    assert_eq!(editor.state.code.status, super::file::TOO_LARGE);
}

#[test]
fn focused_keyboard_and_ime_save_the_script_and_keep_scene_dirty() {
    let mut editor = Editor::new();
    let scene = editor.state.active_scene_path.clone().unwrap();
    let scene_bytes = fs::read(&scene).unwrap();
    editor.state.spawn_gameobject("empty", None, &mut editor.app);
    let history = editor.app.world.resource::<TransactionLog>().undo_len();
    let path = editor.open("input.js", b"\xef\xbb\xbf// text\r\n");

    editor.click("CodeBody");
    assert_eq!(editor.state.focus_panel, FocusPanel::CodeEditor);
    assert_eq!(editor.state.focused_input, FocusedInput::CodeEditor);
    editor.key(KeyCode::End, CTRL);
    editor.route(Some(KeyCode::KeyX), PLAIN, Some("x"));
    editor.state.game_window_focus(&mut editor.app, true);
    editor.state.sync_replay_ime(&mut editor.app);
    editor.ime(Ime::Preedit("zhong".into(), Some((0, 5))));
    assert_eq!(editor.state.ime_preedit, "zhong");
    assert_eq!(editor.document().buffer.text, "// text\r\nx");
    editor.ime(Ime::Commit("中🙂".into()));
    assert!(editor.state.ime_preedit.is_empty());
    assert_eq!(editor.document().buffer.text, "// text\r\nx中🙂");

    editor.key(KeyCode::KeyS, CTRL);
    assert_eq!(fs::read(&path).unwrap(), "\u{feff}// text\r\nx中🙂".as_bytes(), "{}", editor.state.code.status);
    assert!(!editor.document().dirty());
    assert!(editor.state.scene_dirty);
    assert_eq!(editor.app.world.resource::<TransactionLog>().undo_len(), history);
    assert_eq!(fs::read(scene).unwrap(), scene_bytes);
}

#[test]
fn code_panel_shortcuts_preserve_the_draft_and_respect_ime_and_confirmation() {
    let mut editor = Editor::new();
    let path = editor.open("input.ts", "original");
    editor.text("draft ");
    editor.key(KeyCode::KeyA, CTRL);
    let selected = editor.document().buffer.selection();
    editor.key(KeyCode::KeyI, CTRL);
    editor.state.agent.draft = "explain this".into();
    editor.click("CodeExplorerOpenFiles");
    assert_eq!(editor.state.focused_input, FocusedInput::CodeEditor);
    assert!(editor.state.dock.is_tab_active("copilot"));

    editor.state.ime_preedit = "zhong".into();
    editor.key(KeyCode::Digit3, CTRL);
    assert_eq!(editor.state.ime_preedit, "zhong");
    assert!(editor.state.dock.is_tab_active("copilot"));
    editor.state.ime_preedit.clear();
    editor.key(KeyCode::KeyW, CTRL);
    assert!(editor.state.code.close);
    editor.key(KeyCode::Digit3, CTRL);
    assert!(editor.state.code.close && editor.state.dock.is_tab_active("copilot"));
    editor.key(KeyCode::Escape, PLAIN);

    editor.key(KeyCode::Digit3, CTRL);
    assert!(editor.state.dock.is_tab_active("inspector"));
    assert_eq!(editor.state.focus_panel, FocusPanel::Inspector);
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    assert_eq!(editor.document().buffer.selection(), selected);
    assert_eq!(editor.document().buffer.text, "draft original");
    assert_eq!(editor.state.agent.draft, "explain this");
    assert_eq!(editor.state.agent.ui.code.context.len(), 1);
    assert!(editor.state.agent.orchestrator.sessions.active().turns.is_empty());
    assert_eq!(fs::read_to_string(path).unwrap(), "original");

    super::show(&mut editor.state);
    editor.key(KeyCode::Digit7, CTRL);
    assert_eq!(editor.state.focus_panel, FocusPanel::Profiler);
    assert!(editor.state.dock.is_tab_active("profiler"));
}

#[test]
fn code_chat_play_restores_the_editor_and_respects_layout_changes() {
    use crate::state::EditorLayout;

    let mut editor = Editor::new();
    editor.open("draft.ts", "// original");
    editor.text("draft");
    let state = &mut editor.state;
    state.apply_layout(EditorLayout::CodeChat);
    for maximize in [false, true] {
        state.game_maximize_on_play = maximize;
        state.enter_play_mode(&mut editor.app);
        assert!(state.is_playing && state.dock.is_tab_active("game_view"));
        assert_ne!(state.focused_input, FocusedInput::CodeEditor);
        state.exit_play_mode(&mut editor.app);
        assert!(state.dock.is_tab_active("code_editor") && state.dock.is_tab_active("copilot"));
        assert_eq!(state.focused_input, FocusedInput::CodeEditor);
        assert!(state.code.pending(&Default::default()).is_some());
    }

    state.enter_play_mode(&mut editor.app);
    state.apply_layout(EditorLayout::Default);
    state.exit_play_mode(&mut editor.app);
    assert!(state.dock.is_tab_active("scene_view") && !state.dock.is_tab_active("code_editor"));
    state.enter_play_mode(&mut editor.app);
    state.apply_layout(EditorLayout::CodeChat);
    state.exit_play_mode(&mut editor.app);
    assert!(state.dock.is_tab_active("code_editor") && state.dock.is_tab_active("copilot"));
}

#[test]
fn code_chat_stop_and_saved_layout_restore_the_underlying_code_tab() {
    use crate::state::EditorLayout;

    let mut editor = Editor::new();
    editor.open("play.ts", "// play");
    let state = &mut editor.state;
    state.apply_layout(EditorLayout::CodeChat);
    state.game_maximize_on_play = false;
    state.toggle_maximize_focused_panel();
    state.enter_play_mode(&mut editor.app);
    assert!(state.dock.is_tab_active("game_view"));
    state.exit_play_mode(&mut editor.app);
    assert_eq!(state.dock.maximized.as_ref().unwrap().id, "code_editor");
    state.toggle_maximize_focused_panel();
    assert!(state.dock.is_tab_active("code_editor") && state.dock.is_tab_active("copilot"));

    let (path, index) = state.dock.tab_location("game_view").unwrap();
    state.dock.close_tab(&path, index).unwrap();
    assert!(state.dock.is_tab_active("code_editor"));
    state.enter_play_mode(&mut editor.app);
    assert!(state.dock.is_tab_active("game_view"));
    state.save_custom_layout();
    assert!(state.dock.is_tab_active("game_view"));
    state.exit_play_mode(&mut editor.app);
    assert!(state.dock.is_tab_active("code_editor"));
    state.apply_layout(EditorLayout::Default);
    state.restore_custom_layout(&mut editor.app);
    assert!(state.dock.is_tab_active("code_editor") && state.dock.is_tab_active("copilot"));
}

#[test]
fn code_chat_stop_keeps_the_layout_loaded_during_play() {
    use crate::state::{EditorLayout, ViewportTab};

    let mut editor = Editor::new();
    let state = &mut editor.state;
    state.apply_layout(EditorLayout::CodeChat);
    state.open_dock_panel("game_view", "Game", &["scene_view"]);
    state.save_custom_layout();
    state.apply_layout(EditorLayout::Default);
    state.apply_layout(EditorLayout::CodeChat);
    state.game_maximize_on_play = true;
    state.enter_play_mode(&mut editor.app);
    state.restore_custom_layout(&mut editor.app);
    assert!(state.dock.is_tab_active("game_view") && state.dock.maximized.is_none());
    state.exit_play_mode(&mut editor.app);
    assert_eq!(state.viewport_tab, ViewportTab::Game);
    assert!(state.dock.is_tab_active("game_view") && state.dock.is_tab_active("copilot"));
}

#[test]
fn explorer_preserves_maximized_code_and_reveals_it_from_another_maximized_panel() {
    let mut editor = Editor::new();
    let first = editor.open("first.ts", "let one = 1;");
    let second = editor.open("second.ts", "let two = 2;");
    editor.state.refresh_assets();
    editor.state.toggle_maximize_focused_panel();
    editor.click("CodeExplorerFile_assets/scripts/first.ts");
    assert_eq!(editor.document().path, first);
    assert_eq!(editor.state.dock.maximized.as_ref().unwrap().id, "code_editor");

    editor.state.focus_panel = FocusPanel::Project;
    editor.state.toggle_maximize_focused_panel();
    assert!(!editor.state.dock.is_tab_active("code_editor"));
    open(&mut editor.state, &second);
    assert!(editor.state.dock.is_tab_active("code_editor"));
    assert_eq!(editor.document().path, second);
}

#[test]
fn tab_clicks_and_shortcuts_route_completion_and_definition_to_active_document() {
    let mut editor = Editor::new();
    let first = editor.open("first.ts", "ctx.input.isActionP");
    let second = editor.open("second.ts", "const speed = 2;\nspeed;\nctx.time.el");

    editor.click("CodeTab_0");
    assert_eq!(editor.document().path, first);
    editor.key(KeyCode::End, CTRL);
    editor.key(KeyCode::Space, CTRL);
    assert_eq!(editor.state.code.items.first().unwrap().label, "isActionPressed");
    editor.key(KeyCode::Tab, PLAIN);
    assert_eq!(editor.document().buffer.text, "ctx.input.isActionPressed()");
    assert_eq!(editor.document().buffer.caret, "ctx.input.isActionPressed(".len());

    editor.key(KeyCode::Tab, CTRL);
    assert_eq!(editor.document().path, second);
    editor.key(KeyCode::End, CTRL);
    editor.key(KeyCode::Space, CTRL);
    assert_eq!(editor.state.code.items.first().unwrap().label, "elapsed");
    editor.key(KeyCode::Enter, PLAIN);
    assert_eq!(editor.document().buffer.text, "const speed = 2;\nspeed;\nctx.time.elapsed");
    editor.key(KeyCode::Home, CTRL);
    editor.key(KeyCode::ArrowDown, PLAIN);
    editor.key(KeyCode::ArrowRight, PLAIN);
    editor.key(KeyCode::F12, PLAIN);
    assert_eq!(editor.document().buffer.position(), (0, "const ".len()));
}

#[test]
fn closing_the_last_document_keeps_project_debugger_state() {
    let mut editor = Editor::new();
    editor.open("close.js", "let value = 1;\n");
    editor.state.code.debugger.action = Some(crate::script_debug_ui::DebugAction::Continue);

    super::request_close(&mut editor.state, false);

    assert!(!editor.state.code.has_document());
    assert!(matches!(editor.state.code.debugger.action, Some(crate::script_debug_ui::DebugAction::Continue)));
}

#[test]
fn replace_undo_and_close_keep_unpublished_changes_until_discard_is_confirmed() {
    let mut editor = Editor::new();
    let path = editor.open("replace.js", "let value = 1;\nvalue;\n");
    editor.key(KeyCode::KeyH, CTRL);
    assert!(matches!(editor.state.code.field, Field::Replace));
    editor.text("speed");
    editor.click("CodeFindInput");
    editor.text("value");
    editor.key(KeyCode::Enter, PLAIN);
    assert_eq!(editor.document().buffer.selected(), "value");
    editor.click("CodeReplaceAll");
    assert_eq!(editor.document().buffer.text, "let speed = 1;\nspeed;\n");
    assert_eq!(editor.state.code.status, "2 replaced");

    editor.click("CodeBody");
    editor.key(KeyCode::KeyZ, CTRL);
    assert_eq!(editor.document().buffer.text, "let value = 1;\nvalue;\n");
    assert!(!editor.document().dirty());
    editor.key(KeyCode::KeyY, CTRL);
    assert!(editor.document().dirty());
    editor.key(KeyCode::KeyW, CTRL);
    assert!(editor.state.code.close && editor.state.code.docs.len() == 1);
    editor.key(KeyCode::Escape, PLAIN);
    assert!(!editor.state.code.close && editor.document().dirty());

    editor.exit();
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
    assert_eq!(scene_leave::title(&editor.state), "Unsaved Code");
    assert!(editor.state.window_action.is_none());
    editor.key(KeyCode::Escape, PLAIN);
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert!(editor.document().dirty());
    assert!(editor.state.window_action.is_none());

    editor.exit();
    editor.click("SceneLeaveDiscard");
    assert_eq!(editor.state.window_action.take(), Some(WindowAction::CloseConfirmed));
    assert_eq!(fs::read_to_string(path).unwrap(), "let value = 1;\nvalue;\n");
}

#[test]
fn copilot_composer_ime_multiline_undo_and_send_use_the_native_keyboard_route() {
    let mut editor = Editor::new();
    editor.open("draft.js", "const n = 1;\n");
    editor.key(KeyCode::KeyI, CTRL);
    editor.text("/explain");
    editor.route(Some(KeyCode::Enter), ModifiersState::SHIFT, Some("\r"));
    editor.state.game_window_focus(&mut editor.app, true);
    editor.state.sync_replay_ime(&mut editor.app);
    editor.ime(Ime::Preedit("pin".into(), Some((0, 3))));
    assert_eq!(editor.state.ime_preedit, "pin");
    editor.key(KeyCode::Enter, PLAIN);
    assert!(editor.state.agent.orchestrator.sessions.active().turns.is_empty());
    assert_eq!(editor.state.agent.draft, "/explain\n");
    editor.ime(Ime::Commit("中文".into()));
    assert_eq!(editor.state.agent.draft, "/explain\n中文");
    editor.key(KeyCode::Backspace, PLAIN);
    assert_eq!(editor.state.agent.draft, "/explain\n中");
    editor.key(KeyCode::KeyZ, CTRL);
    assert_eq!(editor.state.agent.draft, "/explain\n中文");
    editor.key(KeyCode::KeyY, CTRL);
    assert_eq!(editor.state.agent.draft, "/explain\n中");
    editor.controls.route_key(EditorKeyInput { code: Some(KeyCode::Enter), pressed: true, repeat: true, text: Some("\r") }, &mut editor.state, &mut editor.app, None);
    assert!(editor.state.agent.orchestrator.sessions.active().turns.is_empty());
    editor.key(KeyCode::Enter, PLAIN);
    assert_eq!(editor.state.agent.orchestrator.sessions.active().turns[0].content, "/explain\n中");
    assert!(editor.state.agent.draft.is_empty());
    editor.key(KeyCode::KeyZ, CTRL);
    assert!(editor.state.agent.draft.is_empty());
    assert!(!editor.document().dirty());
}

#[test]
fn copilot_menu_opens_provider_preferences_and_escape_retains_the_draft() {
    let mut editor = Editor::new();
    editor.open("draft.js", "const n = 1;\n");
    editor.key(KeyCode::KeyI, CTRL);
    editor.text("keep this");
    editor.click("AgentModelBtn");
    editor.key(KeyCode::Escape, PLAIN);
    assert!(crate::workspace::find_rect(&editor.tree(), "AgentUseLocal").is_none());
    editor.click("AgentModelBtn");
    editor.click("AgentModelSettings");
    assert!(crate::workspace::find_rect(&editor.tree(), "PrefCopilotSave").is_some());
    assert_eq!(editor.state.agent.draft, "keep this");
}
