//! Local AI Chat with separate send, approval and stop controls.

use crate::kit;
use crate::state::{EditorState, FocusedInput};
use crate::theme_ext::pk;
use me_agent::{AgentMode, ToolCallStatus, TurnRole};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

const SESSIONS_PER_PAGE: usize = 3;
const COMPOSER_HEIGHT: f32 = 72.0;

pub fn build_chat_panel(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let body = tree.spawn("AgentChatPanel", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true,
        pad: Some([6.0, 4.0, 6.0, 4.0]), gap: 3.0, flex_shrink: 0.0, ..Default::default()
    });
    let session = state.agent.sessions.active();
    let width = (w - 16.0).max(1.0);
    let busy = state.agent_busy();
    let mode_help = match session.mode {
        AgentMode::Ask | AgentMode::Plan => "Read-only diagnostics",
        AgentMode::Edit | AgentMode::Agent => "Approve scene edits",
    };
    label(tree, body, "AgentPlanner", "Local built-in planner", pk::HI);
    let mode = row(tree, body, "AgentModeRow");
    button(tree, state, mode, "AgentModeBtn", session.mode.label(), !busy);
    label(tree, mode, "AgentModePermissions", mode_help, pk::MUTED);

    let drawer_rows = if state.show_sessions_drawer {
        let total = state.agent.sessions.sessions.len();
        let page = state.agent_ui.session_page.min(total.saturating_sub(1) / SESSIONS_PER_PAGE);
        let from = page * SESSIONS_PER_PAGE;
        let nav = row(tree, body, "AgentSessionsNav");
        button(tree, state, nav, "AgentNewerSessions", "Newer", page != 0);
        button(tree, state, nav, "AgentOlderSessions", "Older", from + SESSIONS_PER_PAGE < total);
        label(tree, nav, "AgentSessionPage", &format!("{}/{}", page + 1, total.div_ceil(SESSIONS_PER_PAGE).max(1)), pk::MUTED);
        let mut count = 1;
        for entry in state.agent.sessions.sessions.iter().skip(from).take(SESSIONS_PER_PAGE) {
            let name = if entry.title.is_empty() { "New chat" } else { entry.title.as_str() };
            let title = if entry.id == session.id { format!("Current · {name}") } else { name.into() };
            let id = format!("SessionSwitch_{}", entry.id);
            let line = row(tree, body, &format!("{id}Row"));
            let node = button(tree, state, line, &id, &title, !busy);
            if let Some(node) = tree.get_mut(node) { node.style.width = Some(width); }
            count += 1;
        }
        count
    } else { 0 };

    let mut approval_rows = 0;
    if let Some(approval) = &state.agent_ui.approval {
        label(tree, body, "AgentApprovalHeading", "Review the planned scene edits", pk::WARN);
        for (index, edit) in approval.edits.iter().enumerate() {
            label(tree, body, &format!("AgentApprovalStep_{index}"), edit, pk::TEXT);
        }
        approval_rows = approval.edits.len() + 1;
    }

    let mut context_rows = 0;
    if !session.attachments.is_empty() {
        let page = state.agent_ui.attachment_page.min(session.attachments.len() - 1);
        let context = row(tree, body, "AgentContextRow");
        button(tree, state, context, "AgentContextPrevious", "‹", page > 0);
        button(tree, state, context, "AgentContextNext", "›", page + 1 < session.attachments.len());
        let attachment = &session.attachments[page];
        let node = button(tree, state, context, &format!("AgentChip_{page}"), &format!("{} ×", attachment.chip_label()), !busy);
        if let Some(node) = tree.get_mut(node) { node.style.width = Some((width - 70.0).max(1.0)); }
        label(tree, body, "AgentContextHelp", "Attachments label the turn. Local commands read the active scene.", pk::MUTED);
        context_rows = 2;
    }

    let status = if state.is_playing { "Stop Play to use local AI Chat." } else { &state.agent_ui.status };
    if !status.is_empty() { label(tree, body, "AgentStatus", status, pk::INFO); }
    let reserved = COMPOSER_HEIGHT + 92.0 + (drawer_rows + approval_rows + context_rows) as f32 * 27.0;
    let rows = ((h - reserved) / 19.0).floor().max(1.0) as usize;
    let columns = (width / 13.0).floor().max(1.0) as usize;
    let (lines, has_older) = history_lines(&session.turns, rows, state.agent_ui.history_page, columns);
    let msgs = kit::grow_col(tree, "AgentMessages", pk::CLEAR);
    for (index, line) in lines.into_iter().enumerate() {
        label(tree, msgs, &format!("AgentHistoryLine_{index}"), &line, pk::TEXT);
    }
    tree.add_child(body, msgs);
    let nav = row(tree, body, "AgentHistoryNav");
    button(tree, state, nav, "AgentOlderTurns", "Older", has_older);
    button(tree, state, nav, "AgentNewerTurns", "Newer", state.agent_ui.history_page != 0);
    label(tree, nav, "AgentHistoryPage", &format!("Page {}", state.agent_ui.history_page + 1), pk::MUTED);

    let focused = state.focused_input == FocusedInput::AgentPrompt;
    let input = tree.spawn("AgentPromptInput", WidgetKind::TextInput {
        value: state.agent_draft.clone(), placeholder: "/perf, /schema, /spawn cube".into(), focused,
        ime_preedit: if focused { state.ime_preedit.clone() } else { String::new() },
    }, UiStyle {
        height: Some(32.0), flex_shrink: 0.0, fill_color: pk::COMPOSER,
        border_color: if focused { pk::PINK } else { pk::INPUT_BORDER }, border_width: 1.0,
        text_color: pk::HI, font_size: 13.0, ..Default::default()
    });
    tree.add_child(body, input);
    let bar = row(tree, body, "AgentComposerBar");
    if let Some(approval) = &state.agent_ui.approval {
        button(tree, state, bar, &format!("AgentApprove_{}", approval.id), "Apply edits", !state.is_playing);
        button(tree, state, bar, "AgentStopBtn", "Cancel", true);
    } else if busy {
        button(tree, state, bar, "AgentStopBtn", "Stop", true);
    } else {
        button(tree, state, bar, "AgentAttachBtn", "Attach scene", true);
        button(tree, state, bar, "AgentSendBtn", "Send", !state.is_playing && !state.agent_draft.trim().is_empty());
    }
    body
}

fn row(tree: &mut UiTree, parent: UiNodeId, id: &str) -> UiNodeId {
    let node = kit::row(tree, id, 22.0, 5.0, [0.0; 2]);
    tree.add_child(parent, node);
    node
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4]) {
    let node = kit::text(tree, id, value, 11.5, color, FontKind::Sans, None);
    if let Some(node) = tree.get_mut(node) {
        node.style.height = Some(17.0);
        node.style.flex_shrink = 1.0;
    }
    tree.add_child(parent, node);
}

fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, enabled: bool) -> UiNodeId {
    let node = kit::text_btn(tree, state, id, None, title, false, 22.0, false, false, if enabled { pk::TEXT } else { pk::DIM });
    if !enabled && let Some(node) = tree.get_mut(node) { node.kind = WidgetKind::Panel; }
    tree.add_child(parent, node);
    node
}

fn turn_lines(turn: &me_agent::ChatTurn, columns: usize) -> Vec<String> {
    let who = match turn.role {
        TurnRole::User => "You", TurnRole::Steer => "You · queued", TurnRole::Assistant => "Planner", TurnRole::System => "System",
    };
    let mut lines = vec![who.into()];
    wrap_lines(&mut lines, &turn.content, columns);
    for attachment in &turn.attachments { wrap_lines(&mut lines, &format!("Context · {}", attachment.chip_label()), columns); }
    for tool in &turn.tool_calls {
        let status = match tool.status {
            ToolCallStatus::Pending => "Pending", ToolCallStatus::Running => "Running", ToolCallStatus::Succeeded => "Succeeded",
            ToolCallStatus::Failed => "Failed", ToolCallStatus::Denied => "Denied",
        };
        wrap_lines(&mut lines, &format!("{} · {}", tool.tool_name, status), columns);
        wrap_lines(&mut lines, &tool.result_summary, columns);
    }
    lines
}

fn wrap_lines(lines: &mut Vec<String>, text: &str, columns: usize) {
    for paragraph in text.split('\n') {
        let mut start = 0;
        for (column, (offset, _)) in paragraph.char_indices().enumerate() {
            if column != 0 && column % columns == 0 {
                lines.push(paragraph[start..offset].into());
                start = offset;
            }
        }
        lines.push(paragraph[start..].into());
    }
}

fn history_lines(turns: &[me_agent::ChatTurn], rows: usize, page: usize, columns: usize) -> (Vec<String>, bool) {
    let mut lines = turns.iter().rev().flat_map(|turn| turn_lines(turn, columns).into_iter().rev()).skip(page.saturating_mul(rows));
    let page = lines.by_ref().take(rows).collect::<Vec<_>>();
    (page.into_iter().rev().collect(), lines.next().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_pages_reveal_older_turns_and_every_unicode_character() {
        let mut session = me_agent::AgentSessionStore::default();
        let text = "甲乙🌋丁".repeat(40);
        let id = session.active_mut().push_turn(TurnRole::User, &text, vec![], None);
        for _ in 0..12 { session.active_mut().push_turn(TurnRole::Assistant, "response", vec![], None); }
        let mut pages = Vec::new();
        for page in 0..100 {
            let (lines, older) = history_lines(&session.active().turns, 5, page, 7);
            pages.push(lines);
            if !older { break; }
        }
        let all = pages.into_iter().rev().flatten().collect::<Vec<_>>();
        assert_eq!(all, session.active().turns.iter().flat_map(|turn| turn_lines(turn, 7)).collect::<Vec<_>>());
        let turn = session.active().turn(id).unwrap();
        assert_eq!(turn_lines(turn, 7)[1..].concat(), text);
    }
}
