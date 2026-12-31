//! Native Code Explorer and scene-name replay in a temporary project.

use crate::{controls_ctx::{find_named_rect, hover_name}, headless_lighting_2d::Editor, keyboard::EditorKeyInput, state::FocusedInput};
use me_ecs::{Entity, LocalTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_project::{PROJECT_FILE, ProjectManifest, StagingDir};
use me_scene::SceneName;
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, path::{Path, PathBuf}, thread};
use winit::{event::{ElementState, Ime, MouseButton, MouseScrollDelta}, keyboard::{KeyCode, ModifiersState}};

mod language;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FLAG: &str = "--verify-code-workspace";
const LANGUAGE_FLAG: &str = "--verify-code-workspace-language";
const WIDE: [u32; 2] = [1440, 900];
const NARROW: [u32; 2] = [800, 640];
const PROJECT_NAME: &str = "Code Workspace Replay";
const LAST_SCRIPT: &str = "assets/scripts/wheel-47.js";
const LAST_SOURCE: &str = "// wheel 47\n";
const SCENE: &str = "assets/Replay.mscene.ron";
const ALPHA: &str = "assets/scripts/alpha.js";
const BETA: &str = "assets/scripts/beta.js";
const ALPHA_SOURCE: &str = "// alpha on disk\n";
const BETA_SOURCE: &str = "// beta on disk\n";
const UNSAVED: &str = "// alpha unsaved";
const CODE: &str = "CodeBody";
const EXPLORER: &str = "CodeExplorer";
const TOGGLE: &str = "CodeExplorerToggle";
const PROJECT: &str = "CodeExplorerProject";
const OPEN_FILES: &str = "CodeExplorerOpenFiles";
const ROWS: &str = "CodeExplorerRows";
const THUMB: &str = "CodeExplorerRows::thumb";
const HIERARCHY_NAME: &str = "HierRenameInput";
const INSPECTOR_NAME: &str = "InspEntityName";

pub(super) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    if !args.iter().any(|arg| arg == FLAG || arg == LANGUAGE_FLAG) { return None; }
    Some((|| {
        let (output, compiler) = match args {
            [flag, output] if flag == FLAG && is_path_arg(output) => (output, None),
            [flag, output, compiler] if flag == LANGUAGE_FLAG && is_path_arg(output) && is_path_arg(compiler) => (output, Some(PathBuf::from(compiler))),
            _ => return Err("Expected --verify-code-workspace <new output directory> or --verify-code-workspace-language <new output directory> <trusted TypeScript lib directory>".into()),
        };
        let output = PathBuf::from(output);
        thread::Builder::new().name("code-workspace-replay".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output, compiler.as_deref()).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Code workspace replay thread panicked")??;
        Ok(())
    })())
}

fn is_path_arg(arg: &OsString) -> bool { !arg.is_empty() && !arg.as_encoded_bytes().starts_with(b"--") }

fn verify(output: &Path, compiler: Option<&Path>) -> Result {
    let requested = std::path::absolute(output)?;
    let parent = requested.parent().ok_or("Expected a new replay directory")?.canonicalize()?;
    let output = parent.join(requested.file_name().ok_or("Expected a new replay directory")?);
    let _parent = me_project::pin_plain_directory(&parent)?;
    fs::create_dir(&output)?;
    let _output = me_project::pin_plain_directory(&output)?;
    let flag = if compiler.is_some() { LANGUAGE_FLAG } else { FLAG };
    let mut replay = Replay { output: &output, size: WIDE, report: json!({"test": flag, "passed": false, "frames": []}) };
    let result = replay.run(compiler);
    replay.report["passed"] = json!(result.is_ok());
    if let Err(error) = &result { replay.report["error"] = json!(error.to_string()); }
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&replay.report)?)?;
    result?;
    println!("Code workspace replay passed ({})", output.display());
    Ok(())
}

struct Replay<'a> {
    output: &'a Path,
    size: [u32; 2],
    report: Value,
}

impl Replay<'_> {
    fn run(&mut self, compiler: Option<&Path>) -> Result {
        let project = StagingDir::new(self.output)?;
        let root = project.path();
        fs::create_dir_all(root.join("assets/scripts"))?;
        me_project::atomic_ron(&root.join(PROJECT_FILE), &ProjectManifest {
            schema_version: 1, name: PROJECT_NAME.into(), engine_version: env!("CARGO_PKG_VERSION").into(),
            engine_build: None, template: None, startup_scene: SCENE.into(), script_entry: String::new(), scenes: None,
        }, false)?;
        if let Some(compiler) = compiler { language::prepare(root, compiler)?; }
        else {
            fs::write(root.join(ALPHA), ALPHA_SOURCE)?;
            fs::write(root.join(BETA), BETA_SOURCE)?;
            for i in 0..48 { fs::write(root.join(format!("assets/scripts/wheel-{i:02}.js")), format!("// wheel {i:02}\n"))?; }
        }

        let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
        self.report["adapter"] = json!(crate::gpu_label(&gpu));
        let mut editor = Editor::new_isolated(root, gpu);
        editor.app.world.spawn((SceneName("RockNode".into()), LocalTransform::IDENTITY));
        let scene = root.join(SCENE);
        me_scene::save_scene_ron(&scene, &editor.snapshot())?;
        editor.state.open_scene_document(&scene, &mut editor.app)?;
        editor.state.game_window_focus(&mut editor.app, true);
        editor.layout(WIDE, 300.0);

        if compiler.is_some() { return self.language(&mut editor, root); }
        self.code(&mut editor, root)?;
        self.code_chat_layout(&mut editor)?;
        self.names(&mut editor)?;
        Ok(())
    }

    fn code(&mut self, editor: &mut Editor, root: &Path) -> Result {
        let alpha_row = format!("CodeExplorerFile_{ALPHA}");
        let beta_row = format!("CodeExplorerFile_{BETA}");
        editor.click("Menu_Window")?;
        self.frame(editor, "00a-window-menu", &["Menu_Window", "Win_Code"])?;
        editor.click("Win_Code")?;
        require(editor.state.dock.is_tab_active("code_editor") && !editor.state.code.has_document(),
            "Window > Code Editor did not open the empty Code workspace")?;
        let tree = editor.tree();
        require(label(&tree, "CodeExplorerProject::label") == Some(PROJECT_NAME), "Explorer did not show the project manifest name")?;
        self.frame(editor, "00b-empty-code", &[EXPLORER, "CodeEmpty", "CodeExplorerProject::label"])?;
        editor.key(KeyCode::KeyB, ModifiersState::CONTROL);
        require(!has_rect(&editor.tree(), EXPLORER), "Ctrl+B did not hide Explorer with no document open")?;
        editor.key(KeyCode::KeyB, ModifiersState::CONTROL);
        require(has_rect(&editor.tree(), EXPLORER), "Ctrl+B did not show Explorer with no document open")?;
        editor.click("CodeExplorerDir_assets")?;
        require(!has_rect(&editor.tree(), "CodeExplorerDir_assets/scripts"), "Collapsing assets left its child folder visible")?;
        editor.click("CodeExplorerDir_assets")?;
        editor.click("CodeExplorerDir_assets/scripts")?;
        self.frame(editor, "01-project-tree", &[PROJECT, &alpha_row, &beta_row])?;

        // Filter isolates alpha without opening files, then clears cleanly.
        editor.click("CodeExplorerFilter")?;
        editor.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some("alpha") });
        let filtered = editor.tree();
        require(has_rect(&filtered, &alpha_row) && !has_rect(&filtered, &beta_row),
            "Explorer filter did not narrow the project tree to alpha")?;
        self.frame(editor, "01b-explorer-filtered", &["CodeExplorerFilter", "CodeExplorerFilterClear", &alpha_row])?;
        editor.click("CodeExplorerFilterClear")?;
        require(has_rect(&editor.tree(), &beta_row), "Clearing Explorer filter did not restore beta")?;

        editor.click(&alpha_row)?;
        first_line(editor, "CodeTab_0", ALPHA_SOURCE.trim_end())?;
        editor.click(CODE)?;
        editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
        editor.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(UNSAVED) });
        first_line(editor, "CodeTab_0", UNSAVED)?;
        require(editor.state.code.pending(&Default::default()).as_ref().is_some_and(|(_, path)| path == ALPHA),
            "The alpha buffer did not register an unsaved edit")?;
        self.frame(editor, "02-unsaved-alpha", &[CODE, "CodeTab_0::dirty"])?;
        editor.key(KeyCode::ArrowLeft, ModifiersState::SHIFT);
        self.attach(editor, "CodeExplorerOpen_0", "Open", ALPHA, UNSAVED, "02a-unsaved-attached")?;
        editor.click(OPEN_FILES)?;
        require(!has_rect(&editor.tree(), "CodeExplorerOpen_0"), "Collapsing Open files left a document visible")?;
        self.frame(editor, "02b-open-files-collapsed", &[OPEN_FILES, PROJECT, &beta_row])?;
        self.attach(editor, &beta_row, "File", BETA, BETA_SOURCE, "02c-unopened-attached")?;
        editor.click(OPEN_FILES)?;
        require(has_rect(&editor.tree(), "CodeExplorerOpen_0") && !has_rect(&editor.tree(), "CodeExplorerOpen_1"),
            "Adding a closed file to Chat opened an extra document")?;
        editor.key(KeyCode::Digit3, ModifiersState::CONTROL);
        require(editor.state.dock.is_tab_active("inspector"), "Ctrl+3 did not return to the Inspector after attaching files")?;

        editor.click(&beta_row)?;
        first_line(editor, "CodeTab_1", BETA_SOURCE.trim_end())?;
        self.frame(editor, "03-beta", &[EXPLORER, CODE, "CodeTab_1::active"])?;
        editor.click(&alpha_row)?;
        first_line(editor, "CodeTab_0", UNSAVED)?;

        self.size = NARROW;
        editor.resize(NARROW);
        let narrow = editor.tree();
        require(!has_rect(&narrow, EXPLORER) && has_rect(&narrow, CODE), "The compact layout did not collapse Explorer")?;
        self.frame(editor, "04-narrow-collapsed", &[TOGGLE, CODE])?;
        self.narrow_explorer(editor, &alpha_row, &beta_row, required_rect(&narrow, CODE)?.width)?;
        self.size = WIDE;
        editor.resize(WIDE);
        require(has_rect(&editor.tree(), EXPLORER), "Returning to the wide layout did not restore Explorer")?;
        first_line(editor, "CodeTab_0", UNSAVED)?;
        self.frame(editor, "06-wide-restored", &[EXPLORER, &alpha_row, CODE, "CodeTab_0::dirty"])?;

        require(fs::read_to_string(root.join(ALPHA))? == ALPHA_SOURCE && fs::read_to_string(root.join(BETA))? == BETA_SOURCE
            && fs::read_to_string(root.join(LAST_SCRIPT))? == LAST_SOURCE,
            "Switching files or resizing wrote to a fixture file")
    }

    fn attach(&mut self, editor: &mut Editor, row: &str, section: &str, file: &str, source: &str, phase: &str) -> Result {
        let action = format!("CodeExplorerAttach{section}_{file}");
        for id in [row, &action] {
            let tree = editor.tree();
            let rect = required_rect(&tree, id)?;
            let (x, y) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
            let hit = hover_name(&tree, x, y);
            require(hit == id, format!("Hovering {id} hit {hit}"))?;
            editor.controls.handle_cursor_moved_with_hover(x, y, Some(&tree), Some(&hit), &mut editor.state, &mut editor.app);
            editor.state.flush_game_pointer(&mut editor.app);
            editor.state.hovered = hit;
        }
        editor.click(&action)?;
        editor.state.hovered.clear();
        let state = &editor.state;
        let context = &state.agent.ui.code.context;
        require(context.len() == 1 && context[0].matches_file(file, source), format!("Wrong Explorer attachment for {file}"))?;
        require(state.focused_input == FocusedInput::AgentPrompt && state.dock.is_tab_active("copilot")
            && state.agent.orchestrator.sessions.active().turns.is_empty() && !state.agent_busy(), "Add to AI Chat must only prepare the draft")?;
        first_line(editor, "CodeTab_0", UNSAVED)?;
        self.frame(editor, phase, &["CodeTab_0::dirty", "AgentCodeDetach_0", "AgentPromptInput"])?;
        editor.click("AgentCodeDetach_0")?;
        require(editor.state.agent.ui.code.context.is_empty(), "An Explorer attachment survived removal")
    }

    fn narrow_explorer(&mut self, editor: &mut Editor, alpha_row: &str, beta_row: &str, code_width: f32) -> Result {
        let last_row = format!("CodeExplorerFile_{LAST_SCRIPT}");
        editor.key(KeyCode::KeyB, ModifiersState::CONTROL);
        let opened = editor.tree();
        require((required_rect(&opened, CODE)?.width - code_width).abs() < 1.0, "The Explorer overlay resized the Code editor")?;
        require(!has_rect(&opened, &last_row), "The last file should start out of view")?;
        scroll_explorer(editor, 1000.0)?;
        scroll_edge(&editor.tree(), false)?;
        self.frame(editor, "05a-narrow-scroll-top", &[EXPLORER, alpha_row, beta_row, THUMB])?;

        scroll_explorer(editor, -1000.0)?;
        let bottom = editor.tree();
        scroll_edge(&bottom, true)?;
        require(!has_rect(&bottom, PROJECT) && has_rect(&bottom, &last_row), "Scrolling did not reveal the last file")?;
        scroll_explorer(editor, -1000.0)?;
        scroll_edge(&editor.tree(), true)?;
        self.frame(editor, "05b-narrow-scroll-bottom", &[EXPLORER, &last_row, THUMB, OPEN_FILES])?;
        editor.click(OPEN_FILES)?;
        require(has_rect(&editor.tree(), &last_row), "Folding Open files lost the current project row")?;
        self.frame(editor, "05b-narrow-folded", &[OPEN_FILES, &last_row, THUMB])?;
        editor.click(&last_row)?;
        require(!has_rect(&editor.tree(), EXPLORER), "Opening the last file did not close the Explorer overlay")?;
        first_line(editor, "CodeTab_2", LAST_SOURCE.trim_end())?;
        self.frame(editor, "05c-narrow-file-open", &[TOGGLE, CODE, "CodeTab_2::active"])?;

        editor.click(TOGGLE)?;
        editor.click(OPEN_FILES)?;
        scroll_explorer(editor, 1000.0)?;
        scroll_edge(&editor.tree(), false)?;
        editor.click(alpha_row)?;
        require(!has_rect(&editor.tree(), EXPLORER), "Selecting alpha did not close the Explorer overlay")?;
        first_line(editor, "CodeTab_0", UNSAVED)?;
        self.frame(editor, "05d-narrow-alpha-restored", &[TOGGLE, CODE, "CodeTab_0::dirty"])?;
        // Per-tab close removes the clean extra tab while preserving alpha's unsaved edit.
        editor.click("CodeTabClose_2")?;
        let after_close = editor.tree();
        require(!has_rect(&after_close, "CodeTab_2") && has_rect(&after_close, "CodeTab_1"),
            "Closing the third tab did not remove it")?;
        first_line(editor, "CodeTab_0", UNSAVED)
    }

    fn code_chat_layout(&mut self, editor: &mut Editor) -> Result {
        let prompt = "AgentPromptInput";
        let draft = "解释这个脚本";
        editor.click("LayoutMenuBtn")?;
        editor.click("Layout_CodeChat")?;
        first_line(editor, "CodeTab_0", UNSAVED)?;
        let tree = editor.tree();
        let explorer = required_rect(&tree, EXPLORER)?;
        let code = required_rect(&tree, CODE)?;
        let chat = required_rect(&tree, prompt)?;
        require(explorer.x + explorer.width <= code.x + 1.0 && code.x + code.width <= chat.x + 1.0,
            "Explorer, Code and Chat must occupy separate columns")?;
        editor.click(prompt)?;
        ime(editor, Ime::Commit(draft.into()));
        self.frame(editor, "06a-code-chat", &[EXPLORER, CODE, "CodeTab_0::dirty", prompt])?;

        self.size = NARROW;
        editor.resize(NARROW);
        require(!has_rect(&editor.tree(), EXPLORER), "Compact Code + Chat should use the Explorer overlay")?;
        self.frame(editor, "06b-code-chat-compact", &[TOGGLE, CODE, prompt])?;
        editor.click(TOGGLE)?;
        let tree = editor.tree();
        let overlay = required_rect(&tree, EXPLORER)?;
        let filter = required_rect(&tree, "CodeExplorerFilter")?;
        let close_tab = required_rect(&tree, "CodeTabClose_0")?;
        let tabs = required_rect(&tree, "CodeTabs")?;
        require(overlay.x + overlay.width <= required_rect(&tree, prompt)?.x, "Explorer covered the Chat prompt")?;
        require(filter.x + filter.width <= overlay.x + overlay.width, "Explorer filter clipped in narrow overlay")?;
        require(close_tab.x + close_tab.width <= tabs.x + tabs.width + 0.5, "Tab close button clipped in narrow panel")?;
        self.frame(editor, "06c-code-chat-overlay", &[EXPLORER, "CodeExplorerFilter", OPEN_FILES, prompt])?;
        editor.click(TOGGLE)?;
        editor.click(prompt)?;
        require(editor.state.focused_input == FocusedInput::AgentPrompt, "Compact Chat could not receive input")?;

        self.size = WIDE;
        editor.resize(WIDE);
        first_line(editor, "CodeTab_0", UNSAVED)?;
        editor.click("LayoutMenuBtn")?;
        editor.click("Layout_Default")?;
        require(editor.state.dock.is_tab_active("scene_view") && editor.state.focused_input == FocusedInput::None
            && editor.state.agent.draft == draft && editor.state.agent.orchestrator.sessions.active().turns.is_empty()
            && editor.state.code.pending(&Default::default()).as_ref().is_some_and(|(_, path)| path == ALPHA),
            "Changing layouts lost a draft, left a hidden input focused or sent Chat")
    }

    fn names(&mut self, editor: &mut Editor) -> Result {
        let entity = editor.entity("RockNode")?;
        let row = format!("EntityRow_{}", entity.to_bits());
        editor.click(&row)?;
        require(editor.state.selected == Some(entity), "The hierarchy click did not select the fixture object")?;
        let initial_history = editor.history();
        editor.key(KeyCode::F2, ModifiersState::empty());
        require(editor.state.focused_input == FocusedInput::HierarchyRename, "F2 did not start the hierarchy rename")?;
        editor.key(KeyCode::Home, ModifiersState::empty());
        for _ in 0..4 { editor.key(KeyCode::ArrowRight, ModifiersState::SHIFT); }
        self.frame(editor, "07-hierarchy-selection", &[HIERARCHY_NAME, "HierRenameInput::selection", "HierRenameInput::caret"])?;
        ime(editor, Ime::Preedit("shan".into(), Some((4, 4))));
        self.frame(editor, "08-hierarchy-preedit", &[HIERARCHY_NAME, "HierRenameInput::preedit"])?;
        editor.key(KeyCode::Enter, ModifiersState::empty());
        require(editor.state.focused_input == FocusedInput::HierarchyRename, "Enter committed the name during IME composition")?;
        model_name(editor, entity, "RockNode", initial_history)?;
        ime(editor, Ime::Commit("山石".into()));
        require(editor.state.rename_draft == "山石Node", "Hierarchy IME did not replace the selected prefix")?;
        model_name(editor, entity, "RockNode", initial_history)?;
        editor.key(KeyCode::Enter, ModifiersState::empty());
        let after_hierarchy = (initial_history.0 + 1, 0);
        model_name(editor, entity, "山石Node", after_hierarchy)?;
        self.frame(editor, "09-hierarchy-committed", &[&row, INSPECTOR_NAME])?;

        editor.click(INSPECTOR_NAME)?;
        require(editor.state.focused_input == FocusedInput::InspectorName, "The Inspector name click did not start editing")?;
        let tree = editor.tree();
        let field = required_rect(&tree, "InspEntityName::input")?;
        let y = field.y + field.height / 2.0;
        let prefix = crate::kit::measure("山石", 12.5, me_ui::FontKind::Sans);
        require(prefix + 2.0 < field.width, "Inspector name field is too narrow for the fixture")?;
        drag(editor, [field.x + 1.0, y], [field.x + prefix, y], INSPECTOR_NAME)?;
        self.frame(editor, "10-inspector-selection", &[INSPECTOR_NAME, "InspEntityName::selection", "InspEntityName::caret"])?;
        ime(editor, Ime::Preedit("shan".into(), Some((4, 4))));
        self.frame(editor, "11-inspector-preedit", &[INSPECTOR_NAME, "InspEntityName::preedit"])?;
        ime(editor, Ime::Commit("山峰".into()));
        require(editor.state.insp_name_draft == "山峰Node", "Inspector drag and IME did not replace the selected prefix")?;
        model_name(editor, entity, "山石Node", after_hierarchy)?;
        editor.key(KeyCode::Enter, ModifiersState::empty());
        let after_inspector = (after_hierarchy.0 + 1, 0);
        model_name(editor, entity, "山峰Node", after_inspector)?;
        self.frame(editor, "12-inspector-committed", &[&row, INSPECTOR_NAME])?;

        editor.click(INSPECTOR_NAME)?;
        editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
        ime(editor, Ime::Commit("取消".into()));
        require(editor.state.insp_name_draft == "取消", "The Inspector cancel case has no edited draft")?;
        ime(editor, Ime::Preedit("qu".into(), Some((2, 2))));
        editor.key(KeyCode::Escape, ModifiersState::empty());
        require(editor.state.ime_preedit.is_empty() && editor.state.focused_input == FocusedInput::InspectorName
            && editor.state.insp_name_draft == "取消", "Cancelling IME also cancelled the draft")?;
        self.frame(editor, "12a-inspector-preedit-cancelled", &[INSPECTOR_NAME, "InspEntityName::caret"])?;
        editor.key(KeyCode::Escape, ModifiersState::empty());
        require(editor.state.focused_input != FocusedInput::InspectorName, "Escape kept the Inspector name editor open")?;
        model_name(editor, entity, "山峰Node", after_inspector)?;
        self.frame(editor, "13-inspector-cancelled", &[&row, INSPECTOR_NAME])?;

        editor.click(&row)?;
        editor.key(KeyCode::F2, ModifiersState::empty());
        editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
        ime(editor, Ime::Commit("取消".into()));
        require(editor.state.rename_draft == "取消", "The hierarchy cancel case has no edited draft")?;
        editor.key(KeyCode::Escape, ModifiersState::empty());
        require(editor.state.focused_input != FocusedInput::HierarchyRename, "Escape kept the hierarchy name editor open")?;
        model_name(editor, entity, "山峰Node", after_inspector)?;
        self.frame(editor, "14-hierarchy-cancelled", &[&row, INSPECTOR_NAME])
    }

    fn frame(&mut self, editor: &mut Editor, phase: &str, ids: &[&str]) -> Result {
        let tree = editor.tree();
        let controls = ids.iter().map(|id| {
            let rect = required_rect(&tree, id)?;
            Ok(json!({"id": id, "rect": [rect.x, rect.y, rect.width, rect.height]}))
        }).collect::<Result<Vec<_>>>()?;
        let image = format!("{phase}.png");
        editor.render(&tree, self.size)?.save(self.output.join(&image))?;
        self.report["frames"].as_array_mut().unwrap().push(json!({"phase": phase, "size": self.size, "image": image, "controls": controls}));
        Ok(())
    }
}

fn first_line(editor: &mut Editor, tab: &str, expected: &str) -> Result {
    let tree = editor.tree();
    required_rect(&tree, &format!("{tab}::active"))?;
    let actual = label(&tree, "CodeBody::row_0_0");
    require(actual == Some(expected), format!("The active Code buffer shows {actual:?}, expected {expected:?}"))
}

fn label<'a>(tree: &'a UiTree, id: &str) -> Option<&'a str> {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == id => Some(text.as_str()),
        _ => None,
    })
}

fn scroll_explorer(editor: &mut Editor, delta: f32) -> Result {
    let tree = editor.tree();
    let rows = required_rect(&tree, ROWS)?;
    editor.controls.handle_cursor_moved(rows.x + rows.width / 2.0, rows.y + rows.height / 2.0, Some(&tree), &mut editor.state, &mut editor.app);
    editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, delta), Some(&tree), &mut editor.state, &mut editor.app);
    Ok(())
}

fn scroll_edge(tree: &UiTree, bottom: bool) -> Result {
    let rows = required_rect(tree, ROWS)?;
    let thumb = required_rect(tree, THUMB)?;
    let difference = if bottom { rows.y + rows.height - thumb.y - thumb.height } else { thumb.y - rows.y };
    require(difference.abs() <= 1.0, format!("Explorer overscroll did not clamp to the {} edge", if bottom { "bottom" } else { "top" }))
}

fn model_name(editor: &Editor, entity: Entity, expected: &str, history: (usize, usize)) -> Result {
    let actual = editor.app.world.get::<SceneName>(entity).map(|name| name.0.as_str());
    require(actual == Some(expected) && editor.history() == history,
        format!("Expected scene name {expected:?} and transaction history {history:?}, got {actual:?} and {:?}", editor.history()))
}

fn ime(editor: &mut Editor, event: Ime) {
    editor.state.sync_replay_ime(&mut editor.app);
    editor.state.route_native_ime(&mut editor.app, event);
}

fn drag(editor: &mut Editor, from: [f32; 2], to: [f32; 2], owner: &str) -> Result {
    require(hover_name(&editor.tree(), from[0], from[1]) == owner, "The name selection drag missed its field")?;
    for ([x, y], edge) in [(from, ElementState::Pressed), (to, ElementState::Released)] {
        let tree = editor.tree();
        editor.controls.handle_cursor_moved(x, y, Some(&tree), &mut editor.state, &mut editor.app);
        let tree = editor.tree();
        editor.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
        editor.state.flush_game_input(&mut editor.app);
    }
    editor.app.tick_edit_only();
    Ok(())
}

fn has_rect(tree: &UiTree, id: &str) -> bool {
    find_named_rect(tree, id).is_some_and(|rect| rect.width > 0.0 && rect.height > 0.0)
}

fn required_rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    find_named_rect(tree, id).filter(|rect| rect.width > 0.0 && rect.height > 0.0).ok_or_else(|| format!("Missing or empty control {id}").into())
}

fn require(ok: bool, message: impl Into<String>) -> Result {
    if ok { Ok(()) } else { Err(message.into().into()) }
}
