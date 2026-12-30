//! Offline AI Chat replay through the Editor input controller and compositor.

use crate::{controls_ctx::find_named_rect, headless_lighting_2d::Editor, keyboard::EditorKeyInput, state::FocusedInput};
use me_agent::{AgentMode, TurnRole};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_project::{PROJECT_FILE, ProjectManifest, StagingDir};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, path::{Path, PathBuf}, sync::Arc, thread};
use winit::keyboard::{KeyCode, ModifiersState};

mod approval_focus;
mod drop_context;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FLAG: &str = "--verify-chat-replay";
pub(super) const APPROVAL: &str = "--verify-chat-approval";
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
const FRAMES_PER_WINDOW: usize = 30;
const WINDOWS: [([u32; 2], f32); 2] = [([1280, 800], 420.0), ([880, 640], 310.0)];

pub(super) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    if args.iter().any(|arg| arg == APPROVAL) {
        return Some((|| {
            require(args.len() == 1, "Expected --verify-chat-approval without arguments")?;
            let report = thread::Builder::new().name("chat-approval".into()).stack_size(8 * 1024 * 1024)
                .spawn(|| super::replay_chat_approval(None, &Default::default()))?
                .join().map_err(|_| "CPU approval replay stopped unexpectedly")??;
            println!("{report}");
            Ok(())
        })());
    }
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

pub(super) fn require(condition: bool, message: impl Into<String>) -> Result {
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
            window["frame_count"] = json!(frame_count(&window));
            window["passed"] = json!(result.is_ok());
            if let Err(error) = result {
                window["error"] = json!(error.to_string());
                failures.push(format!("{width}x{height}: {error}"));
            }
            report["windows"].as_array_mut().unwrap().push(window);
        }
        require(failures.is_empty(), failures.join("\n"))
    })();
    report["frame_count"] = json!(report["windows"].as_array().unwrap().iter().map(frame_count).sum::<usize>());
    report["passed"] = json!(result.is_ok());
    if let Err(error) = &result { report["error"] = json!(error.to_string()); }
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    result?;
    println!("AI Chat Editor replay passed ({})", output.display());
    Ok(())
}

fn frame_count(window: &Value) -> usize { window["frames"].as_array().unwrap().len() }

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
    let mut editor = Editor::new_isolated(root, gpu);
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
    replay_context(&mut editor, &mut capture, &script)?;
    replay_model_settings(&mut editor, &mut capture)?;
    approval_focus::replay(&mut editor, &mut capture)?;
    require(frame_count(capture.report) == FRAMES_PER_WINDOW, format!("Expected {FRAMES_PER_WINDOW} replay frames per window"))?;
    require(fs::read_to_string(&script)? == SOURCE && editor.state.code.pending(&Default::default()).is_none(),
        "Chat replay changed the fixture source")
}

fn replay_context(editor: &mut Editor, capture: &mut Capture<'_>, script: &Path) -> Result {
    editor.click("AgentNewChatBtn")?;
    require(empty_chat(editor), "Context replay needs an empty local chat")?;
    crate::code_editor::open(&mut editor.state, script);
    editor.click("CodeClose")?;
    require(!editor.state.code.has_document(), "CodeClose did not close the fixture script")?;
    capture.frame(editor, "13-no-open-code", &["AgentContextBtn", MODEL])?;

    let object_name = "同名中文场景物件".repeat(10);
    let mut spawn_object = || editor.app.world.spawn((me_ecs::LocalTransform::default(), me_scene::SceneName(object_name.clone()))).id();
    let other = spawn_object();
    let entity = spawn_object();
    let other_label = format!("#{} {object_name}", other.index());
    let object_label = format!("#{} {object_name}", entity.index());
    editor.click("AgentContextBtn")?;
    require(find_named_rect(&editor.tree(), "AgentAttachCurrent").is_none(), "Context menu offered an unopened document")?;
    capture.frame(editor, "14-context-menu", &["AgentPickObjects", "AgentPickScripts"])?;
    editor.click("AgentPickObjects")?;
    let other_entry = picker_entry(editor, &other_label)?;
    let object = picker_entry(editor, &object_label)?;
    let tree = editor.tree();
    require(other_entry != object, "Same-name scene objects shared a picker entry")?;
    require_clipped_object_caption(&tree, &format!("{other_entry}::lbl"), &other_label)?;
    require_clipped_object_caption(&tree, &format!("{object}::lbl"), &object_label)?;
    capture.frame(editor, "15-object-picker", &[&other_entry, &object])?;
    editor.click(&object)?;
    let object_attached = |editor: &Editor| {
        let objects = &editor.state.agent.ui.code.objects;
        objects.len() == 1 && objects[0].entity == entity && objects[0].label == object_label
    };
    let script_attached = |editor: &Editor| {
        let context = &editor.state.agent.ui.code.context;
        context.len() == 1 && context[0].relative == SCRIPT
    };
    require(object_attached(editor) && editor.state.agent.ui.code.context.is_empty(), "Object picker did not attach exactly the selected scene object")?;
    require_clipped_object_caption(&editor.tree(), "AgentCodeScope_0", &object_label)?;
    capture.frame(editor, "16-object-attached", &["AgentCodeScope_0", "AgentObjectDetach_0"])?;

    editor.click("AgentContextBtn")?;
    editor.click("AgentPickScripts")?;
    let entry = picker_entry(editor, "chat-replay.js")?;
    capture.frame(editor, "17-script-picker", &[&entry])?;
    editor.click(&entry)?;
    require(object_attached(editor) && script_attached(editor) && !editor.state.code.has_document(),
        "Script picker did not keep both attachments with Code closed")?;
    capture.frame(editor, "18-mixed-context", &["AgentObjectDetach_0", DETACH])?;
    editor.click("AgentObjectDetach_0")?;
    require(editor.state.agent.ui.code.objects.is_empty() && script_attached(editor) &&
        find_named_rect(&editor.tree(), "AgentObjectDetach_0").is_none(), "Removing the scene object did not preserve the script")?;
    capture.frame(editor, "19-object-removed", &[DETACH])?;
    editor.click(DETACH)?;
    require(empty_chat(editor) && !editor.state.agent_busy() && !editor.state.code.has_document() &&
        find_named_rect(&editor.tree(), DETACH).is_none(), "Explicit context did not clear without sending a Chat turn")?;
    capture.frame(editor, "20-context-cleared", &["AgentContextBtn", MODEL])?;
    drop_context::replay(editor, capture, entity, script)
}

fn require_clipped_object_caption(tree: &me_ui::UiTree, id: &str, label: &str) -> Result {
    let (_, node) = tree.iter().find(|(_, node)| node.name == id).ok_or_else(|| format!("Missing object caption {id}"))?;
    let me_ui::WidgetKind::Label { text, font_size } = &node.kind else { return Err(format!("{id} is not a text label").into()); };
    let (prefix, name) = label.split_once(' ').ok_or("Object label is missing the index prefix")?;
    let initial = name.chars().next().ok_or("Object label is missing the name")?;
    let measure = |text: &str| crate::kit::measure(text, *font_size, node.style.font);
    let width = node.computed_rect.width;
    require(text.as_str() == label && node.style.ellipsis && node.style.text_align == me_ui::TextAlign::Left &&
        measure(&format!("{prefix} {initial}…")) < width && width < measure(text),
        format!("{id} did not fit the index and leading name while truncating the full label"))
}

fn picker_entry(editor: &mut Editor, label: &str) -> Result<String> {
    let index = editor.state.agent.ui.code.picker.iter().position(|item| item.contains(label))
        .ok_or_else(|| format!("Picker did not list {label}"))?;
    let entry = format!("AgentPickEntry_{index}");
    for _ in 0..=index {
        if find_named_rect(&editor.tree(), &entry).is_some() { return Ok(entry); }
        editor.click("AgentNextContext")?;
    }
    Err(format!("Picker did not reveal {label}").into())
}

fn replay_model_settings(editor: &mut Editor, capture: &mut Capture<'_>) -> Result {
    editor.click(MODEL)?;
    editor.click("AgentModelSettings")?;
    capture.frame(editor, "21-model-settings", &["PrefEndpoint", "PrefModel", "PrefCopilotNew", "PrefCopilotTest"])?;

    let profiles = [("replay-a", "http://127.0.0.1:9", "replay-a · 127.0.0.1:9"), ("replay-b", "http://127.0.0.1:10", "replay-b · 127.0.0.1:10")];
    for (model, endpoint, _) in profiles {
        editor.click("PrefCopilotNew")?;
        editor.click("PrefEndpoint")?;
        type_text(editor, endpoint);
        editor.click("PrefModel")?;
        type_text(editor, model);
        editor.click("PrefCopilotSave")?;
    }
    require(editor.state.copilot_profile_labels() == profiles.map(|(_, _, label)| label.to_owned()).to_vec(),
        "Settings did not save the two fixture profiles in order")?;
    editor.click("ExternalCancel")?;

    let profile_buttons = ["AgentSelectProfile_0", "AgentSelectProfile_1"];
    editor.click(MODEL)?;
    capture.frame(editor, "22-saved-models", &profile_buttons)?;
    for (index, (button, (_, _, label))) in profile_buttons.into_iter().zip(profiles).enumerate() {
        if index != 0 { editor.click(MODEL)?; }
        editor.click(button)?;
        let model = editor.state.agent.ui.code.model.as_ref();
        require(model.is_some_and(|config| config.label() == label) && !editor.state.agent_busy(),
            format!("Choosing {label} did not switch the idle chat to that profile"))?;
    }
    capture.frame(editor, "23-saved-model-selected", &[MODEL])?;
    editor.click(MODEL)?;
    editor.click(LOCAL)?;
    require(empty_chat(editor) && !editor.state.agent_busy(), "Returning to Local did not leave an idle chat with no turns")?;
    capture.frame(editor, "24-offline-local-restored", &[MODEL])
}

fn empty_chat(editor: &Editor) -> bool {
    let agent = &editor.state.agent;
    agent.orchestrator.sessions.active().turns.is_empty() && agent.draft.is_empty() &&
        agent.ui.code.context.is_empty() && agent.ui.code.objects.is_empty() && agent.ui.code.changes.is_empty() && agent.ui.code.model.is_none()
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
