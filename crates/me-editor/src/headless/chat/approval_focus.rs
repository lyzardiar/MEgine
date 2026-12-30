use super::{Capture, Editor, PROMPT, Result, SCENE, empty_chat, find_named_rect, fs, require, type_text};
use crate::{code_editor::assistant::copilot_enabled, controls_ctx::hover_name, state::FocusedInput, theme_ext::pk};
use me_agent::{AgentMode, AgentRunState};
use winit::keyboard::{KeyCode, ModifiersState};

const CANCEL: &str = "AgentStopBtn";

pub(super) fn replay(editor: &mut Editor, capture: &mut Capture<'_>) -> Result {
    let previous = editor.state.agent.orchestrator.sessions.active_id.clone();
    editor.click("AgentNewChatBtn")?;
    require(empty_chat(editor) && editor.state.agent.orchestrator.sessions.active_id != previous
        && editor.state.agent.ui.approval.is_none() && !editor.state.agent_busy() && !copilot_enabled(&editor.state),
        "Approval replay needs a fresh chat with Local tools")?;

    let scene = editor.state.project_root.join(SCENE);
    let scene_file = fs::read(&scene)?;
    let snapshot = editor.snapshot();
    let history = editor.history();
    let prompt = "spawn red cube & ground snap";

    editor.click("AgentModeBtn")?;
    editor.click("AgentModeEdit")?;
    editor.click(PROMPT)?;
    type_text(editor, prompt);
    require(editor.state.focused_input == FocusedInput::AgentPrompt && editor.state.agent.draft == prompt
        && editor.state.agent.orchestrator.sessions.active().mode == AgentMode::Edit,
        "Approval replay did not enter the local Edit prompt")?;
    editor.key(KeyCode::Enter, ModifiersState::empty());

    let approval = editor.state.agent.ui.approval.as_ref().ok_or("Scene edits did not enter approval")?;
    require(approval.edits.len() == 2 && editor.state.agent.draft.is_empty(), "Expected a pending spawn and ground snap")?;
    let apply = format!("AgentApprove_{}", approval.id);
    require(editor.history() == history && editor.snapshot() == snapshot, "The scene changed before approval")?;

    frame(editor, capture, "25-scene-approval-pending", &apply, None)?;
    editor.key(KeyCode::Tab, ModifiersState::empty());
    frame(editor, capture, "26-scene-approval-tab-cancel", &apply, Some(CANCEL))?;
    editor.key(KeyCode::Tab, ModifiersState::SHIFT);
    frame(editor, capture, "27-scene-approval-shift-tab-apply", &apply, Some(&apply))?;

    editor.click(CANCEL)?;
    require(editor.state.agent.ui.approval.is_none() && editor.state.agent.orchestrator.run_state == AgentRunState::Cancelled
        && !editor.state.agent_busy(), "Cancel did not clear pending scene edits")?;
    require(editor.history() == history && editor.snapshot() == snapshot && fs::read(&scene)? == scene_file,
        "Cancelling approval changed the scene or transaction history")
}

fn frame(editor: &mut Editor, capture: &mut Capture<'_>, phase: &str, apply: &str, focused: Option<&str>) -> Result {
    let tree = editor.tree();
    let panel = find_named_rect(&tree, super::CHAT).ok_or("Chat panel is missing")?;
    for id in [apply, CANCEL] {
        let (_, node) = tree.iter().find(|(_, node)| node.name == id).ok_or_else(|| format!("{phase}: missing {id}"))?;
        let rect = node.computed_rect;
        let [left, top, right, bottom] = [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height];
        let [x, y] = [(left + right) * 0.5, (top + bottom) * 0.5];
        let ring = node.style.border_width >= 2.0 && node.style.border_color == pk::ACCENT;
        require(ring == (focused == Some(id)), format!("{phase}: unexpected focus outline on {id}"))?;
        require(rect.width > 4.0 && rect.height > 4.0 && left >= panel.x && top >= panel.y
            && right <= panel.x + panel.width && bottom <= panel.y + panel.height,
            format!("{phase}: {id} extends outside the Chat panel"))?;
        for [px, py] in [[x, y], [left + 2.0, y], [right - 2.0, y], [x, top + 2.0], [x, bottom - 2.0]] {
            require(hover_name(&tree, px, py) == id, format!("{phase}: {id} is not hittable at {px:.1}, {py:.1}"))?;
        }
    }
    capture.frame(editor, phase, &[apply, CANCEL])
}
