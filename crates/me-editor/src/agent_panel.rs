//! AI Chat keeps local tools, explicit model context and edit review in one dock.

use crate::kit;
use crate::state::{EditorState, FocusedInput};
use crate::theme_ext::pk;
use me_agent::{AgentMode, ToolCallStatus, TurnRole};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const SESSIONS_PER_PAGE: usize = 3;
const COMPOSER_HEIGHT: f32 = 72.0;

pub fn build_chat_panel(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let body = tree.spawn("AgentChatPanel", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true,
        pad: Some([6.0, 4.0, 6.0, 4.0]), gap: 3.0, flex_shrink: 0.0, ..Default::default()
    });
    let session = state.agent.sessions.active();
    let width = (w - 16.0).max(1.0);
    let busy = state.agent_busy();
    let code = &state.agent_ui.code;
    let reviewing = code.preview.is_some();
    let model = code.model.is_some();
    let mode_help = match session.mode {
        AgentMode::Edit | AgentMode::Agent if model || code.context.is_some() => "Review code edits",
        AgentMode::Ask | AgentMode::Plan => "Read-only diagnostics",
        AgentMode::Edit | AgentMode::Agent => "Approve scene edits",
    };
    let header = row(tree, body, "AgentPanelHeader");
    button(tree, state, header, "AgentPanelHistoryBtn", if state.show_sessions_drawer { "Back" } else { "Chats" }, true);
    button(tree, state, header, "AgentPanelNewChatBtn", "New", !busy);
    button(tree, state, header, "AgentProvider", if model { "Use local" } else if code.setup { "Hide setup" } else { "Use model" }, !busy && !reviewing && !state.show_sessions_drawer);

    if state.show_sessions_drawer {
        if let Some(choice) = state.agent_ui.pending_erase {
            // Place confirmation above the session list so it is reachable in a short drawer.
            let (question, detail, action, title) = match choice {
                crate::state::ChatErase::SavedCopy => (
                    "Erase saved copy?", "Keep open chats.",
                    "AgentStopSavingConfirm", "Erase copy",
                ),
                crate::state::ChatErase::Conversations => (
                    "Erase chats and drafts?", "Includes saved chats.",
                    "AgentClearConfirm", "Erase all",
                ),
            };
            label(tree, body, "AgentEraseQuestion", question, pk::WARN);
            label(tree, body, "AgentEraseScope", detail, pk::TEXT);
            let confirm = row(tree, body, "AgentClearActions");
            button(tree, state, confirm, "AgentClearCancel", "Keep", true);
            button(tree, state, confirm, action, title, !busy);
            return body;
        }
        let total = state.agent.sessions.sessions.len();
        let page = state.agent_ui.session_page.min(total.saturating_sub(1) / SESSIONS_PER_PAGE);
        let from = page * SESSIONS_PER_PAGE;
        let nav = row(tree, body, "AgentSessionsNav");
        button(tree, state, nav, "AgentNewerSessions", "Newer", page != 0);
        button(tree, state, nav, "AgentOlderSessions", "Older", from + SESSIONS_PER_PAGE < total);
        label(tree, nav, "AgentSessionPage", &format!("{}/{}", page + 1, total.div_ceil(SESSIONS_PER_PAGE).max(1)), pk::MUTED);
        for entry in state.agent.sessions.sessions.iter().skip(from).take(SESSIONS_PER_PAGE) {
            let name = if entry.title.is_empty() { "New chat" } else { entry.title.as_str() };
            let title = if entry.id == session.id { format!("Current · {name}") } else { name.into() };
            let id = format!("SessionSwitch_{}", entry.id);
            let line = row(tree, body, &format!("{id}Row"));
            let node = button(tree, state, line, &id, &title, !busy);
            if let Some(node) = tree.get_mut(node) { node.style.width = Some(width); }
        }
        let prefs = row(tree, body, "AgentHistoryPreferences");
        button(tree, state, prefs, "AgentToggleSave",
            if state.saves_chat_history() { "Stop saving…" } else { "Save locally" }, !busy && state.chat_history_available());
        button(tree, state, prefs, "AgentClearChats", "Clear…", !busy);
        if !state.agent_ui.history_error.is_empty() {
            label(tree, body, "AgentHistoryError", &state.agent_ui.history_error, pk::WARN);
        } else if !state.agent_ui.status.is_empty() {
            label(tree, body, "AgentStatus", &state.agent_ui.status, pk::INFO);
        }
        return body;
    }
    let mode = row(tree, body, "AgentModeRow");
    button(tree, state, mode, "AgentModeBtn", session.mode.label(), !busy && !reviewing);
    label(tree, mode, "AgentModePermissions", mode_help, pk::MUTED);

    let mut approval_rows = 0;
    if let Some(approval) = &state.agent_ui.approval {
        label(tree, body, "AgentApprovalHeading", "Review the planned scene edits", pk::WARN);
        for (index, edit) in approval.edits.iter().enumerate() {
            label(tree, body, &format!("AgentApprovalStep_{index}"), edit, pk::TEXT);
        }
        approval_rows = approval.edits.len() + 1;
    }

    let mut context_rows = 0;
    if let Some(config) = &code.model {
        label(tree, body, "AgentPlanner", &config.label(), pk::HI);
        label(tree, body, "AgentPrivacy", if code.context.is_some() { "Sends attached code and recent messages" } else { "Sends recent messages to this model" }, pk::WARN);
        context_rows += 2;
    } else if code.setup {
        for (i, text) in ["Set these before starting MEgine", "ME_COPILOT_BASE_URL (include /v1)", "ME_COPILOT_MODEL", "ME_COPILOT_API_KEY (optional)"].iter().enumerate() {
            label(tree, body, &format!("AgentSetup_{i}"), text, pk::TEXT);
        }
        context_rows += 4;
    }
    if !model && !session.attachments.is_empty() && code.context.is_none() {
        let page = state.agent_ui.attachment_page.min(session.attachments.len() - 1);
        let context = row(tree, body, "AgentContextRow");
        button(tree, state, context, "AgentContextPrevious", "‹", page > 0);
        button(tree, state, context, "AgentContextNext", "›", page + 1 < session.attachments.len());
        let attachment = &session.attachments[page];
        let chip = format!("{}/{} {}", page + 1, session.attachments.len(), attachment.chip_label());
        let name = kit::text_grow(tree, "AgentContextLabel", &chip, 12.0, pk::TEXT, FontKind::Sans);
        tree.add_child(context, name);
        button(tree, state, context, &chip_action_id(&session.id, page, attachment), "×", !busy);
        label(tree, body, "AgentContextHelp", "Local reference only", pk::MUTED);
        context_rows += 2;
    }
    if let Some(target) = &code.context {
        let line = row(tree, body, "AgentCodeRow");
        let title = kit::text_grow(tree, "AgentCodeScope", &target.label, 12.0, pk::HI, FontKind::Mono);
        tree.add_child(line, title);
        button(tree, state, line, "AgentCodeDetach", "Remove", !busy && !reviewing);
        context_rows += 1;
    }
    if !busy && !reviewing && h >= 285.0 && (code.context.is_some() || state.code.has_document()) {
        let tools = row(tree, body, "AgentCodeTools");
        for (name, title) in [("AgentExplain", "Explain"), ("AgentReview", "Review"), ("AgentFix", "Fix")] {
            button(tree, state, tools, name, title, true);
        }
        context_rows += 1;
    }

    let status = if !state.agent_ui.history_error.is_empty() { &state.agent_ui.history_error } else if state.is_playing { "Stop Play to use local AI Chat." } else { &state.agent_ui.status };
    if !status.is_empty() { label(tree, body, "AgentStatus", status, pk::INFO); }
    if reviewing {
        review(tree, state, body, width, h - 128.0 - context_rows as f32 * 25.0);
        return body;
    }
    let reserved = COMPOSER_HEIGHT + 110.0 + (approval_rows + context_rows) as f32 * 25.0;
    let rows = ((h - reserved) / 19.0).floor().max(1.0) as usize;
    let columns = (width / 8.5).floor().max(1.0) as usize;
    let (lines, has_older) = history_lines(&session.turns, rows, state.agent_ui.history_page, columns);
    let msgs = kit::grow_col(tree, "AgentMessages", pk::CLEAR);
    if session.turns.is_empty() && rows >= 4 {
        let tips = if code.context.is_some() {
            ["Work with this code", "Explain or review the attached scope.", "Fix opens a preview before applying.", "Ctrl+Z undoes an accepted edit."]
        } else if model {
            ["Ask the model", "Attach a file or select code with Ctrl+I.", "Edit mode lets you preview changes.", "Send shares the scope shown above."]
        } else {
            ["Local tools", "/perf    Inspect frame performance", "/schema    Explore components", "Ctrl+I    Ask about selected code"]
        };
        for (i, text) in tips.iter().enumerate() {
            label(tree, msgs, &format!("AgentHint_{i}"), text, if i == 0 { pk::HI } else { pk::TEXT });
        }
    }
    for (index, line) in lines.into_iter().enumerate() {
        let tint = match line.as_str() { "You" => pk::INFO, "Copilot" => pk::PINK, "System" => pk::WARN, _ => pk::TEXT };
        label(tree, msgs, &format!("AgentHistoryLine_{index}"), &line, tint);
    }
    tree.add_child(body, msgs);
    if !session.turns.is_empty() {
        let nav = row(tree, body, "AgentHistoryNav");
        if has_older || state.agent_ui.history_page > 0 {
            button(tree, state, nav, "AgentOlderTurns", "Older", has_older);
            button(tree, state, nav, "AgentNewerTurns", "Newer", state.agent_ui.history_page != 0);
        }
        if session.turns.iter().any(|turn| turn.role == TurnRole::Assistant) {
            button(tree, state, nav, "AgentCopyReply", "Copy reply", !busy);
        }
    }

    let focused = state.focused_input == FocusedInput::AgentPrompt;
    let input = tree.spawn("AgentPromptInput", WidgetKind::TextInput {
        value: state.agent_draft.clone(), placeholder: if model { "Ask Copilot…" } else if code.context.is_some() { "/explain, /review, /fix" } else { "/perf, /schema, /spawn cube" }.into(), focused,
        ime_preedit: if focused { state.ime_preedit.clone() } else { String::new() },
    }, UiStyle {
        height: Some(32.0), flex_shrink: 0.0, fill_color: if focused && code.select_draft { pk::HOVER } else { pk::COMPOSER },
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
        button(tree, state, bar, "AgentCodeAttach", if code.context.is_some() { "Reattach" } else { "Attach code" }, state.code.has_document());
        if !model && code.context.is_none() && width > 225.0 { button(tree, state, bar, "AgentAttachBtn", "Scene", true); }
        if model && code.context.is_some() { button(tree, state, bar, "AgentSuggest", "Suggest", true); }
        button(tree, state, bar, "AgentSendBtn", "Send", !state.is_playing && !state.agent_draft.trim().is_empty());
    }
    body
}

fn review(tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, height: f32) {
    let change = state.agent_ui.code.preview.as_ref().unwrap();
    let rows = ((height - 46.0) / 18.0).max(1.0) as usize;
    let columns = (width / 8.0).max(1.0) as usize;
    let mut wrapped = change.wrapped.borrow_mut();
    if wrapped.0 != columns {
        wrapped.0 = columns;
        let lines = &mut wrapped.1;
        lines.clear();
        for line in change.diff.lines() {
            let (sign, code) = line.split_at(2);
            let start = lines.len();
            let text = code.trim_end_matches([' ', '\t']);
            let mut visible = text.replace('\t', "→   ");
            visible.extend(code[text.len()..].chars().map(|ch| if ch == '\t' { '→' } else { '·' }));
            wrap_lines(lines, &visible, columns.saturating_sub(2).max(1));
            for fragment in &mut lines[start..] { fragment.insert_str(0, sign); }
        }
    }
    let lines = &wrapped.1;
    let pages = lines.len().div_ceil(rows).max(1);
    let page = state.agent_ui.history_page.min(pages - 1);
    let content = kit::grow_col(tree, "AgentDiff", pk::CLEAR);
    for (i, line) in lines.iter().skip(page * rows).take(rows).enumerate() {
        let color = if line.starts_with('+') { pk::OK } else { pk::PINK };
        let node = kit::text(tree, format!("AgentDiff_{i}"), line, 12.0, color, FontKind::Mono, None);
        tree.add_child(content, node);
    }
    tree.add_child(body, content);
    if pages > 1 {
        let nav = row(tree, body, "AgentReviewNav");
        button(tree, state, nav, "AgentNewerTurns", "Previous", page > 0);
        button(tree, state, nav, "AgentOlderTurns", "Next", page + 1 < pages);
        label(tree, nav, "AgentDiffPage", &format!("{}/{}", page + 1, pages), pk::TEXT);
    }
    let bar = row(tree, body, "AgentReviewActions");
    button(tree, state, bar, &format!("AgentCodeApply_{}", change.id), "Apply in Code", !state.is_playing);
    button(tree, state, bar, "AgentDiscardCode", "Discard", true);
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
    let primary = id == "AgentSendBtn" || id.starts_with("AgentCodeApply_");
    let node = kit::text_btn(tree, state, id, None, title, false, 22.0, primary, primary && enabled, if enabled { pk::HI } else { pk::DIM });
    if let Some(node) = tree.get_mut(node) {
        node.style.clip_children = true;
        if !enabled {
            node.kind = WidgetKind::Panel;
            node.style.hit_test_transparent = true;
        }
    }
    tree.add_child(parent, node);
    node
}

pub(crate) fn chip_action_id(session: &str, index: usize, item: &me_agent::ContextAttachment) -> String {
    let key = blake3::hash(format!("{item:?}").as_bytes());
    format!("AgentChip_{session}@{index}@{key}")
}

fn turn_lines(turn: &me_agent::ChatTurn, columns: usize) -> Vec<String> {
    let who = match turn.role {
        TurnRole::User => "You", TurnRole::Steer => "You · queued", TurnRole::Assistant => "Copilot", TurnRole::System => "System",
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
        let mut column = 0;
        for (offset, grapheme) in unicode_segmentation::UnicodeSegmentation::grapheme_indices(paragraph, true) {
            let cells = unicode_width::UnicodeWidthStr::width(grapheme);
            if column != 0 && column + cells > columns {
                lines.push(paragraph[start..offset].into());
                start = offset;
                column = 0;
            }
            column += cells;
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

    fn panel(state: &EditorState, width: f32, height: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = build_chat_panel(&mut tree, state, width, height);
        tree.set_root(root);
        tree.compute_layout(width, height);
        tree
    }

    fn click(tree: &UiTree, state: &mut EditorState, app: &mut me_app::App, action: &str, width: f32) {
        let rect = crate::controls_ctx::find_named_rect(tree, action).expect(action);
        assert!(rect.width > 0.0 && rect.height > 0.0 && rect.x >= 0.0 && rect.x + rect.width <= width + 0.5,
            "{action} has invalid bounds: {rect:?}");
        for x in [0.15, 0.5, 0.85] {
            let hit = crate::controls_ctx::hover_name(tree, rect.x + rect.width * x, rect.y + rect.height * 0.5);
            assert_eq!(hit, action);
        }
        crate::control_actions::route_dynamic_click(action, false, state, app, None);
    }

    #[test]
    fn native_chat_cancel_stop_saving_preserves_local_history_and_drafts() {
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/chat-tests");
        std::fs::create_dir_all(&scratch).unwrap();
        let project = me_project::StagingDir::new(&scratch).unwrap();
        let assets = project.path().join("assets");
        std::fs::create_dir(&assets).unwrap();
        let mut state = EditorState::for_project(project.path().into(), assets);
        state.bind_native_chat_history();
        state.agent_draft = "unsent".into();
        let mut app = me_app::App::new();
        let mut tap = |state: &mut EditorState, action: &str, height| {
            let tree = panel(state, 168.0, height);
            let rect = crate::controls_ctx::find_named_rect(&tree, action).expect(action);
            assert!(rect.y >= 0.0 && rect.y + rect.height <= height + 0.5, "{action}: {rect:?}");
            click(&tree, state, &mut app, action, 168.0);
        };
        tap(&mut state, "AgentPanelHistoryBtn", 300.0);
        tap(&mut state, "AgentToggleSave", 300.0);
        let file = project.path().join("Library/EditorChat/sessions-v1.json");
        let saved = std::fs::read(&file).unwrap();
        tap(&mut state, "AgentToggleSave", 300.0);
        tap(&mut state, "AgentClearCancel", 120.0);
        assert!(state.saves_chat_history());
        assert_eq!(std::fs::read(&file).unwrap(), saved);
        tap(&mut state, "AgentToggleSave", 300.0);
        tap(&mut state, "AgentStopSavingConfirm", 120.0);
        assert!(!state.saves_chat_history());
        assert_eq!(state.agent_draft, "unsent");
        tap(&mut state, "AgentClearChats", 300.0);
        tap(&mut state, "AgentClearConfirm", 120.0);
        assert!(state.agent_draft.is_empty());
    }

    #[test]
    fn eight_sessions_and_narrow_attachment_controls_hit_the_displayed_item() {
        let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/chat-tests");
        std::fs::create_dir_all(&scratch).unwrap();
        let project = me_project::StagingDir::new(&scratch).unwrap();
        let assets = project.path().join("assets");
        std::fs::create_dir(&assets).unwrap();
        let mut state = EditorState::for_project(project.path().into(), assets);
        let mut app = me_app::App::new();
        for _ in 1..8 { state.open_agent_session(None); }
        let ids: Vec<_> = state.agent.sessions.sessions.iter().map(|s| s.id.clone()).collect();
        let width = 168.0;
        let height = 300.0;
        for (i, id) in ids.iter().enumerate() {
            let tree = panel(&state, width, height);
            click(&tree, &mut state, &mut app, "AgentPanelHistoryBtn", width);
            for _ in state.agent_ui.session_page..i / SESSIONS_PER_PAGE {
                let tree = panel(&state, width, height);
                click(&tree, &mut state, &mut app, "AgentOlderSessions", width);
            }
            let tree = panel(&state, width, height);
            click(&tree, &mut state, &mut app, &format!("SessionSwitch_{id}"), width);
            assert_eq!(&state.agent.sessions.active_id, id);
            assert!(!state.show_sessions_drawer);
        }

        for label in ["甲".repeat(80), "乙".repeat(80), "丙".repeat(80)] {
            state.agent.sessions.active_mut().attach(me_agent::ContextAttachment::File { path: label });
        }
        for _ in 0..2 {
            let tree = panel(&state, width, height);
            click(&tree, &mut state, &mut app, "AgentContextNext", width);
        }
        let session = state.agent.sessions.active();
        let stale = chip_action_id(&session.id, 1, &session.attachments[1]);
        let current = chip_action_id(&session.id, 2, &session.attachments[2]);
        crate::control_actions::route_dynamic_click(&stale, false, &mut state, &mut app, None);
        assert_eq!(state.agent.sessions.active().attachments.len(), 3);
        let tree = panel(&state, width, height);
        click(&tree, &mut state, &mut app, &current, width);
        assert_eq!(state.agent_ui.attachment_page, 1);
        assert_eq!(state.agent.sessions.active().attachments.len(), 2);
        let tree = panel(&state, width, height);
        click(&tree, &mut state, &mut app, "AgentContextPrevious", width);
        assert_eq!(state.agent_ui.attachment_page, 0);
    }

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
