//! Offline AI Chat replay through the Editor input controller and compositor.

use crate::{controls_ctx::find_named_rect, headless_lighting_2d::Editor, keyboard::EditorKeyInput, state::FocusedInput};
use me_agent::{AgentMode, TurnRole};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_project::{PROJECT_FILE, ProjectManifest, StagingDir};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, path::{Path, PathBuf}, sync::Arc, thread};
use winit::keyboard::{KeyCode, ModifiersState};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FLAG: &str = "--verify-chat-replay";
const CHAT: &str = "AgentChatPanel";
const PROMPT: &str = "AgentPromptInput";
const HISTORY: &str = "AgentHistoryBtn";
const MODEL: &str = "AgentModelBtn";
const LOCAL: &str = "AgentUseLocal";
const ATTACH: &str = "AgentCodeAttach";
const DETACH: &str = "AgentCodeDetach_0";
const SEND: &str = "AgentSendBtn";
const SCENE: &str = "assets/Replay.mscene.ron";
const SCRIPT: &str = "assets/chat-replay.js";
const SOURCE: &str = "export default {\n    onStart() {},\x20\x20\n};\n";
const EXPLAIN: &str = "/explain\nDescribe the startup hook.";
const FIX: &str = "/fix";
const WINDOWS: [([u32; 2], f32); 2] = [([1280, 800], 420.0), ([880, 640], 310.0)];

pub(super) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    if !args.iter().any(|arg| arg == FLAG) { return None; }
    Some((|| {
        let [flag, output] = args else { return Err("Expected --verify-chat-replay <new output directory>".into()); };
        require(flag == FLAG && !output.is_empty() && !output.as_encoded_bytes().starts_with(b"--"),
            "Expected --verify-chat-replay <new output directory>")?;
        let output = PathBuf::from(output);
        thread::Builder::new().name("chat-replay".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output).map_err(|error| error.to_string()))?
            .join().map_err(|_| "AI Chat replay thread panicked")??;
        Ok(())
    })())
}

fn require(condition: bool, message: impl Into<String>) -> Result {
    if condition { Ok(()) } else { Err(message.into().into()) }
}

fn verify(output: &Path) -> Result {
    let requested = std::path::absolute(output)?;
    let parent = requested.parent().ok_or("Expected a new replay directory")?.canonicalize()?;
    let output = parent.join(requested.file_name().ok_or("Expected a new replay directory")?);
    let _parent = me_project::pin_plain_directory(&parent)?;
    fs::create_dir(&output)?;
    let _output = me_project::pin_plain_directory(&output)?;
    let mut report = json!({"test": FLAG, "passed": false, "windows": []});
    let result = (|| -> Result {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
        report["adapter"] = json!(crate::gpu_label(&gpu));
        let mut failures = Vec::new();
        for (size, chat_width) in WINDOWS {
            let [width, height] = size;
            let directory = output.join(format!("{width}x{height}"));
            let mut window = json!({"size": size, "requested_chat_width": chat_width, "frames": [], "passed": false});
            let result = (|| -> Result {
                fs::create_dir(&directory)?;
                let _directory = me_project::pin_plain_directory(&directory)?;
                replay(&directory, size, chat_width, gpu.clone(), &mut window)
            })();
            window["passed"] = json!(result.is_ok());
            if let Err(error) = result {
                window["error"] = json!(error.to_string());
                failures.push(format!("{width}x{height}: {error}"));
            }
            report["windows"].as_array_mut().unwrap().push(window);
        }
        require(failures.is_empty(), failures.join("\n"))
    })();
    report["passed"] = json!(result.is_ok());
    if let Err(error) = &result { report["error"] = json!(error.to_string()); }
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    result?;
    println!("AI Chat Editor replay passed ({})", output.display());
    Ok(())
}

fn replay(output: &Path, size: [u32; 2], chat_width: f32, gpu: Arc<GpuDevice>, report: &mut Value) -> Result {
    let project = StagingDir::new(output)?;
    let root = project.path();
    let assets = root.join("assets");
    fs::create_dir(&assets)?;
    let manifest = ProjectManifest { schema_version: 1, name: "AI Chat Replay".into(), engine_version: env!("CARGO_PKG_VERSION").into(),
        engine_build: None, template: None, startup_scene: SCENE.into(), script_entry: String::new(), scenes: None };
    me_project::atomic_ron(&root.join(PROJECT_FILE), &manifest, false)?;
    let script = root.join(SCRIPT);
    fs::write(&script, SOURCE)?;
    let mut editor = Editor::new(root, gpu);
    let scene = root.join(SCENE);
    me_scene::save_scene_ron(&scene, &editor.snapshot())?;
    editor.state.open_scene_document(&scene, &mut editor.app)?;
    editor.layout(size, chat_width);
    editor.state.bind_native_chat_history();
    crate::code_editor::open(&mut editor.state, &script);
    require(editor.state.code.has_document(), "Fixture script did not open in Code")?;
    editor.state.open_dock_panel("copilot", "AI Chat", &["inspector", "lighting"]);
    let mut capture = Capture { output, size, report };

    require(empty_chat(&editor), "The fixture must start with empty local Chat")?;
    capture.frame(&mut editor, "01-empty", &[PROMPT, "AgentOpenVSCode"])?;
    let original = editor.state.agent.orchestrator.sessions.active_id.clone();

    editor.click(ATTACH)?;
    require(editor.state.agent.ui.code.context.len() == 1 && editor.state.agent.ui.code.context[0].relative == SCRIPT,
        "Attach did not capture the fixture script")?;
    capture.frame(&mut editor, "02-attached", &[DETACH])?;
    editor.click(DETACH)?;
    require(editor.state.agent.ui.code.context.is_empty() && find_named_rect(&editor.tree(), DETACH).is_none(), "Remove left code attached")?;
    capture.frame(&mut editor, "03-removed", &[PROMPT])?;
    editor.click(ATTACH)?;

    editor.click(PROMPT)?;
    require(editor.state.focused_input == FocusedInput::AgentPrompt, "Clicking the prompt did not focus it")?;
    type_text(&mut editor, "/explain");
    editor.key(KeyCode::Enter, ModifiersState::SHIFT);
    type_text(&mut editor, "Describe the startup hook.");
    require(editor.state.agent.draft == EXPLAIN && editor.state.agent.orchestrator.sessions.active().turns.is_empty(),
        "Shift+Enter did not preserve a multiline draft before Send")?;
    capture.frame(&mut editor, "04-multiline-draft", &[PROMPT, SEND])?;
    send_local(&mut editor)?;
    verify_history(&editor, &[(TurnRole::User, EXPLAIN), (TurnRole::Assistant, "onStart")])?;
    require(editor.state.agent.ui.code.changes.is_empty(), "/explain proposed an edit")?;
    capture.frame(&mut editor, "05-local-explain", &[PROMPT])?;

    editor.click("AgentFix")?;
    require(editor.state.agent.orchestrator.sessions.active().mode == AgentMode::Edit, "Fix did not enter Edit mode")?;
    require(editor.state.agent.draft.trim() == FIX, "Fix did not prepare the local /fix command")?;
    send_local(&mut editor)?;
    let changes = &editor.state.agent.ui.code.changes;
    require(changes.len() == 1 && changes[0].target.relative == SCRIPT, "/fix did not retain a pending change for the fixture script")?;
    let change = changes[0].id.clone();
    let review = format!("AgentCodeOpen_{change}");
    capture.frame(&mut editor, "06-local-fix-pending", &[&review])?;
    editor.click(&review)?;
    require(editor.state.code.review.as_deref() == Some(change.as_str()), "Opening pending edits did not show Code review")?;
    capture.frame(&mut editor, "07-code-review", &["CodeReviewBody"])?;
    require(fs::read_to_string(&script)? == SOURCE && editor.state.code.pending(&Default::default()).is_none(),
        "Previewing a pending change modified the script on disk or in Code")?;

    editor.click(HISTORY)?;
    require(editor.state.agent.show_sessions_drawer, "History did not open")?;
    let original_entry = format!("SessionSwitch_{original}");
    capture.frame(&mut editor, "08-history", &[&original_entry])?;
    editor.click(&original_entry)?;
    require(!editor.state.agent.show_sessions_drawer && editor.state.agent.ui.code.changes.iter().any(|item| item.id == change),
        "Returning to the current conversation discarded the pending review")?;
    editor.click("AgentNewChatBtn")?;
    require(editor.state.agent.orchestrator.sessions.active_id != original && empty_chat(&editor), "New Chat did not open an empty local session")?;
    capture.frame(&mut editor, "09-new-chat", &[PROMPT])?;
    editor.click(HISTORY)?;
    editor.click(&original_entry)?;
    require(editor.state.agent.orchestrator.sessions.active_id == original && !editor.state.agent.show_sessions_drawer,
        "History did not restore the original conversation")?;
    verify_history(&editor, &[(TurnRole::User, EXPLAIN), (TurnRole::Assistant, "onStart"),
        (TurnRole::User, FIX), (TurnRole::Assistant, "trailing whitespace")])?;
    capture.frame(&mut editor, "10-restored-history", &[PROMPT])?;

    editor.click(MODEL)?;
    capture.frame(&mut editor, "11-model-menu", &[LOCAL])?;
    editor.click(LOCAL)?;
    require(editor.state.agent.ui.code.model.is_none() && !editor.state.agent_busy() && find_named_rect(&editor.tree(), LOCAL).is_none(),
        "Choosing local did not close the menu and leave Chat offline")?;
    capture.frame(&mut editor, "12-local-selected", &[MODEL])?;
    require(fs::read_to_string(&script)? == SOURCE && editor.state.code.pending(&Default::default()).is_none(),
        "Chat replay changed the fixture source")
}

fn empty_chat(editor: &Editor) -> bool {
    let agent = &editor.state.agent;
    agent.orchestrator.sessions.active().turns.is_empty() && agent.draft.is_empty() &&
        agent.ui.code.context.is_empty() && agent.ui.code.changes.is_empty() && agent.ui.code.model.is_none()
}

fn type_text(editor: &mut Editor, text: &str) {
    editor.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(text) });
}

fn send_local(editor: &mut Editor) -> Result {
    require(editor.state.agent.ui.code.model.is_none() && !editor.state.agent_busy(), "Replay only permits local Chat submissions")?;
    editor.click(SEND)?;
    require(editor.state.agent.ui.code.model.is_none() && !editor.state.agent_busy() && editor.state.agent.draft.is_empty(),
        format!("Local Send did not complete: {}", editor.state.agent.ui.status))
}

fn verify_history(editor: &Editor, expected: &[(TurnRole, &str)]) -> Result {
    let turns = &editor.state.agent.orchestrator.sessions.active().turns;
    require(turns.len() == expected.len(), format!("Expected {} history turns, got {}", expected.len(), turns.len()))?;
    for (index, (turn, (role, text))) in turns.iter().zip(expected).enumerate() {
        let matches = match role { TurnRole::User => turn.content.trim() == *text, _ => turn.content.contains(*text) };
        require(turn.role == *role && matches, format!("Unexpected Chat history turn {}", index + 1))?;
    }
    Ok(())
}

struct Capture<'a> { output: &'a Path, size: [u32; 2], report: &'a mut Value }

impl Capture<'_> {
    fn frame(&mut self, editor: &mut Editor, phase: &str, controls: &[&str]) -> Result {
        let tree = editor.tree();
        let panel = find_named_rect(&tree, CHAT).ok_or("Chat panel was not laid out")?;
        let mut rects = Vec::new();
        for &id in controls {
            let rect = find_named_rect(&tree, id).ok_or_else(|| format!("{phase}: missing control {id}"))?;
            require(rect.width > 0.0 && rect.height > 0.0, format!("{phase}: control {id} has no bounds"))?;
            rects.push(json!({"id": id, "rect": [rect.x, rect.y, rect.width, rect.height]}));
        }
        let image = format!("{phase}.png");
        editor.render(&tree, self.size)?.save(self.output.join(&image))?;
        self.report["frames"].as_array_mut().unwrap().push(json!({"phase": phase, "image": image,
            "chat": [panel.x, panel.y, panel.width, panel.height], "controls": rects}));
        Ok(())
    }
}
