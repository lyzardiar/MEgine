//! AI Chat keeps local tools, explicit model context and edit review in one dock.

use crate::kit;
use crate::state::{EditorState, FocusedInput};
use crate::theme_ext::pk;
use me_agent::{AgentMode, ToolCallStatus, TurnRole};
use me_ui::{Align, icons::lucide as ic, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const SESSIONS_PER_PAGE: usize = 3;
const COMPOSER_HEIGHT: f32 = 72.0;

pub fn build_chat_panel(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let body = tree.spawn("AgentChatPanel", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), clip_children: true,
        pad: Some([6.0, 4.0, 6.0, 4.0]), gap: 3.0, flex_shrink: 0.0, ..Default::default()
    });
    let session = state.agent.orchestrator.sessions.active();
    let width = (w - 16.0).max(1.0);
    let busy = state.agent_busy();
    let code = &state.agent.ui.code;
    let reviewing = !code.changes.is_empty();
    let attached = !code.context.is_empty();
    let model = code.model.is_some();
    let mode_help = match session.mode {
        AgentMode::Edit | AgentMode::Agent if model || attached || reviewing => "Review code edits",
        AgentMode::Ask | AgentMode::Plan => "Read-only diagnostics",
        AgentMode::Edit | AgentMode::Agent => "Approve scene edits",
    };
    let header = row(tree, body, "AgentPanelHeader");
    button(tree, state, header, "AgentPanelHistoryBtn", if state.agent.show_sessions_drawer { "Back" } else { "Chats" }, true);
    button(tree, state, header, "AgentPanelNewChatBtn", "New", !busy);
    button(tree, state, header, "AgentProvider", if model { "Use local" } else if code.setup { "Hide setup" } else { "Use model" }, !busy && !reviewing && !state.agent.show_sessions_drawer);

    if state.agent.show_sessions_drawer {
        if let Some(choice) = state.agent.ui.pending_erase {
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
        let total = state.agent.orchestrator.sessions.sessions.len();
        let page = state.agent.ui.session_page.min(total.saturating_sub(1) / SESSIONS_PER_PAGE);
        let from = page * SESSIONS_PER_PAGE;
        let nav = row(tree, body, "AgentSessionsNav");
        button(tree, state, nav, "AgentNewerSessions", "Newer", page != 0);
        button(tree, state, nav, "AgentOlderSessions", "Older", from + SESSIONS_PER_PAGE < total);
        label(tree, nav, "AgentSessionPage", &format!("{}/{}", page + 1, total.div_ceil(SESSIONS_PER_PAGE).max(1)), pk::MUTED);
        for entry in state.agent.orchestrator.sessions.sessions.iter().skip(from).take(SESSIONS_PER_PAGE) {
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
        if !state.agent.ui.history_error.is_empty() {
            label(tree, body, "AgentHistoryError", &state.agent.ui.history_error, pk::WARN);
        } else if !state.agent.ui.status.is_empty() {
            label(tree, body, "AgentStatus", &state.agent.ui.status, pk::INFO);
        }
        return body;
    }
    let mode = row(tree, body, "AgentModeRow");
    button(tree, state, mode, "AgentModeBtn", session.mode.label(), !busy && !reviewing);
    label(tree, mode, "AgentModePermissions", mode_help, pk::MUTED);

    let mut approval_rows = 0;
    if let Some(approval) = &state.agent.ui.approval {
        label(tree, body, "AgentApprovalHeading", "Review the planned scene edits", pk::WARN);
        for (index, edit) in approval.edits.iter().enumerate() {
            label(tree, body, &format!("AgentApprovalStep_{index}"), edit, pk::TEXT);
        }
        approval_rows = approval.edits.len() + 1;
    }

    let mut context_rows = 0;
    if let Some(config) = &code.model {
        label(tree, body, "AgentPlanner", &config.label(), pk::HI);
        label(tree, body, "AgentPrivacy", if attached { "Sends attached code and recent messages" } else { "Sends recent messages to this model" }, pk::WARN);
        context_rows += 2;
    } else if code.setup {
        for (i, text) in ["Configure Copilot in Preferences, or set", "ME_COPILOT_BASE_URL (include /v1)", "ME_COPILOT_MODEL", "ME_COPILOT_API_KEY (optional)"].iter().enumerate() {
            label(tree, body, &format!("AgentSetup_{i}"), text, pk::TEXT);
        }
        context_rows += 4;
    }
    if !model && !session.attachments.is_empty() && !attached && !reviewing {
        let page = state.agent.ui.attachment_page.min(session.attachments.len() - 1);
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
    for (i, target) in code.context.iter().enumerate() {
        let line = row(tree, body, &format!("AgentCodeRow_{i}"));
        let title = kit::text_grow(tree, format!("AgentCodeScope_{i}"), &target.label, 12.0, pk::HI, FontKind::Mono);
        tree.get_mut(title).unwrap().accessible_label = Some(target.relative.clone());
        tree.add_child(line, title);
        button(tree, state, line, &format!("AgentCodeDetach_{i}"), "Remove", !busy);
        context_rows += 1;
    }
    if !busy && (!reviewing || attached) && h >= 285.0 && (attached || state.code.has_document()) {
        let tools = row(tree, body, "AgentCodeTools");
        for (name, title) in [("AgentExplain", "Explain"), ("AgentReview", "Review"), ("AgentFix", "Fix")] {
            button(tree, state, tools, name, title, true);
        }
        context_rows += 1;
    }

    let status = if !state.agent.ui.history_error.is_empty() { &state.agent.ui.history_error } else if state.is_playing { "Stop Play to use local AI Chat." } else { &state.agent.ui.status };
    if !status.is_empty() { label(tree, body, "AgentStatus", status, pk::INFO); }
    let base = COMPOSER_HEIGHT + 110.0 + (approval_rows + context_rows) as f32 * 25.0;
    let per_page = (((h - base - 65.0) / 25.0).floor() as usize).clamp(1, 6);
    let reserved = if reviewing { base + 25.0 * (1 + per_page.min(code.changes.len())) as f32 } else { base };
    let rows = ((h - reserved) / 19.0).floor().max(1.0) as usize;
    let columns = (width / 8.5).floor().max(1.0) as usize;
    let (lines, has_older) = history_lines(&session.turns, rows, state.agent.ui.history_page, columns);
    let msgs = kit::grow_col(tree, "AgentMessages", pk::CLEAR);
    if session.turns.is_empty() && rows >= 4 {
        let tips = if attached {
            ["Work with this code", "Explain or review the attached scope.", "Fix lists changes for review.", "Ctrl+Z undoes an accepted edit."]
        } else if model {
            ["Ask the model", "Attach a file or select code with Ctrl+I.", "Edit mode lets you preview changes.", "Agent mode · /scene add a cube"]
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
    if !session.turns.is_empty() {
        let nav = row(tree, msgs, "AgentHistoryNav");
        if has_older || state.agent.ui.history_page > 0 {
            button(tree, state, nav, "AgentOlderTurns", "Older", has_older);
            button(tree, state, nav, "AgentNewerTurns", "Newer", state.agent.ui.history_page != 0);
        }
        if session.turns.iter().any(|turn| turn.role == TurnRole::Assistant) {
            button(tree, state, nav, "AgentCopyReply", "Copy reply", !busy);
        }
    }

    tree.add_child(body, msgs);
    if reviewing { changed_files(tree, state, body, width, per_page); }
    let focused = state.focused_input == FocusedInput::AgentPrompt;
    let input = tree.spawn("AgentPromptInput", WidgetKind::TextInput {
        value: state.agent.draft.clone(), placeholder: if model { "Ask Copilot…" } else if attached { "/explain, /review, /fix" } else if reviewing { "Attach code for another edit" } else { "/perf, /schema, /spawn cube" }.into(), focused,
        ime_preedit: if focused { state.ime_preedit.clone() } else { String::new() },
    }, UiStyle {
        height: Some(32.0), flex_shrink: 0.0, fill_color: if focused && code.select_draft { pk::HOVER } else { pk::COMPOSER },
        border_color: if focused { pk::PINK } else { pk::INPUT_BORDER }, border_width: 1.0,
        text_color: pk::HI, font_size: 13.0, ..Default::default()
    });
    tree.add_child(body, input);
    let bar = row(tree, body, "AgentComposerBar");
    if let Some(approval) = &state.agent.ui.approval {
        button(tree, state, bar, &format!("AgentApprove_{}", approval.id), "Apply edits", !state.is_playing);
        button(tree, state, bar, "AgentStopBtn", "Cancel", true);
    } else if busy {
        button(tree, state, bar, "AgentStopBtn", "Stop", true);
    } else {
        button(tree, state, bar, "AgentCodeAttach", if attached { "Add / refresh" } else { "Attach code" }, state.code.has_document());
        if !model && !attached && !reviewing && width > 225.0 { button(tree, state, bar, "AgentAttachBtn", "Scene", true); }
        if model && code.context.len() == 1 { button(tree, state, bar, "AgentSuggest", "Suggest", true); }
        button(tree, state, bar, "AgentSendBtn", "Send", !state.is_playing && !state.agent.draft.trim().is_empty());
    }
    body
}

fn changed_files(tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, per_page: usize) {
    let code = &state.agent.ui.code;
    let count = code.changes.len();
    let pages = count.div_ceil(per_page);
    let page = code.changes_page.min(pages - 1);
    let header = row(tree, body, "AgentChanges");
    let title = if count == 1 { "1 file changed".into() } else { format!("{count} files changed") };
    let heading = kit::text_grow(tree, "AgentChangesHeading", &title, 12.0, pk::HI, FontKind::Sans);
    tree.add_child(header, heading);
    if pages > 1 {
        button(tree, state, header, "AgentChangesPrev", "‹", page > 0);
        label(tree, header, "AgentChangesPage", &format!("{}/{}", page + 1, pages), pk::TEXT);
        button(tree, state, header, "AgentChangesNext", "›", page + 1 < pages);
    }
    for change in code.changes.iter().skip(page * per_page).take(per_page) {
        let id = &change.id;
        let path = &change.target.relative;
        let name = path.rsplit('/').next().unwrap_or(path);
        let duplicate = code.changes.iter().any(|c| c.id != *id && c.target.relative.rsplit('/').next() == Some(name));
        let name = if duplicate { path.strip_prefix("assets/").unwrap_or(path) } else { name };
        let line = row(tree, body, &format!("AgentChangedFile_{id}"));
        let open = format!("AgentCodeOpen_{id}");
        let active = state.code.review.as_ref() == Some(id);
        let item = tree.spawn(&open, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
            direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(22.0), gap: 5.0, pad: Some([5.0, 0.0, 6.0, 0.0]),
            align_items: Some(Align::Center), clip_children: true, corner_radius: 3.0,
            fill_color: if active { pk::SEL_UNFOCUSED } else if state.hovered == open { pk::HOVER } else { pk::CLEAR }, ..Default::default()
        });
        tree.get_mut(item).unwrap().accessible_label = Some(format!("Review {path}, {} added, {} removed", change.diff.added, change.diff.removed));
        if width >= 195.0 {
            let icon = kit::icon(tree, format!("{open}::icon"), ic::FILE_CODE_2, 13.0, pk::ACCENT);
            tree.add_child(item, icon);
        }
        let file = kit::text_grow(tree, format!("{open}::file"), name, 12.0, pk::HI, FontKind::Sans);
        tree.add_child(item, file);
        for (sign, n, color) in [("+", change.diff.added, pk::OK), ("-", change.diff.removed, crate::theme_ext::hex(0xF48782))] {
            let stat = kit::text(tree, format!("{open}::{sign}"), &format!("{sign}{n}"), 11.5, color, FontKind::Mono, None);
            tree.add_child(item, stat);
        }
        tree.add_child(line, item);
        if !state.agent_busy() {
            for (action, glyph, tooltip) in [("Apply", ic::CHECK, "Accept"), ("Reject", ic::UNDO_2, "Reject")] {
                if action == "Apply" && (state.is_playing || width < 175.0) { continue; }
                let btn = kit::icon_btn(tree, state, &format!("AgentCode{action}_{id}"), glyph, 22.0, 14.0, false, pk::TEXT);
                tree.get_mut(btn).unwrap().accessible_label = Some(format!("{tooltip} {path}"));
                tree.add_child(line, btn);
            }
        }
    }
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
    let primary = id == "AgentSendBtn";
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
        let mut boundary = None;
        for (offset, grapheme) in unicode_segmentation::UnicodeSegmentation::grapheme_indices(paragraph, true) {
            let cells = unicode_width::UnicodeWidthStr::width(grapheme);
            if column != 0 && column + cells > columns {
                let (split, used) = boundary.take().filter(|&(_, used)| column - used + cells <= columns).unwrap_or((offset, column));
                lines.push(paragraph[start..split].into());
                start = split;
                column -= used;
            }
            column += cells;
            if matches!(grapheme, " " | "/" | "\t") { boundary = Some((offset + grapheme.len(), column)); }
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
        state.agent.draft = "unsent".into();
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
        assert_eq!(state.agent.draft, "unsent");
        tap(&mut state, "AgentClearChats", 300.0);
        tap(&mut state, "AgentClearConfirm", 120.0);
        assert!(state.agent.draft.is_empty());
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
        let ids: Vec<_> = state.agent.orchestrator.sessions.sessions.iter().map(|s| s.id.clone()).collect();
        let width = 168.0;
        let height = 300.0;
        for (i, id) in ids.iter().enumerate() {
            let tree = panel(&state, width, height);
            click(&tree, &mut state, &mut app, "AgentPanelHistoryBtn", width);
            for _ in state.agent.ui.session_page..i / SESSIONS_PER_PAGE {
                let tree = panel(&state, width, height);
                click(&tree, &mut state, &mut app, "AgentOlderSessions", width);
            }
            let tree = panel(&state, width, height);
            click(&tree, &mut state, &mut app, &format!("SessionSwitch_{id}"), width);
            assert_eq!(&state.agent.orchestrator.sessions.active_id, id);
            assert!(!state.agent.show_sessions_drawer);
        }

        for label in ["甲".repeat(80), "乙".repeat(80), "丙".repeat(80)] {
            state.agent.orchestrator.sessions.active_mut().attach(me_agent::ContextAttachment::File { path: label });
        }
        for _ in 0..2 {
            let tree = panel(&state, width, height);
            click(&tree, &mut state, &mut app, "AgentContextNext", width);
        }
        let session = state.agent.orchestrator.sessions.active();
        let stale = chip_action_id(&session.id, 1, &session.attachments[1]);
        let current = chip_action_id(&session.id, 2, &session.attachments[2]);
        crate::control_actions::route_dynamic_click(&stale, false, &mut state, &mut app, None);
        assert_eq!(state.agent.orchestrator.sessions.active().attachments.len(), 3);
        let tree = panel(&state, width, height);
        click(&tree, &mut state, &mut app, &current, width);
        assert_eq!(state.agent.ui.attachment_page, 1);
        assert_eq!(state.agent.orchestrator.sessions.active().attachments.len(), 2);
        let tree = panel(&state, width, height);
        click(&tree, &mut state, &mut app, "AgentContextPrevious", width);
        assert_eq!(state.agent.ui.attachment_page, 0);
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
