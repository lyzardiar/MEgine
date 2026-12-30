use super::*;
use crate::state::ChatErase;

pub(super) fn drawer(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, height: f32) {
    let ui = &state.agent.ui;
    let busy = state.agent_busy();
    if let Some(choice) = ui.pending_erase {
        let (question, detail, action, title) = match choice {
            ChatErase::SavedCopy => ("Erase saved copy?", "Keep open chats.", "AgentStopSavingConfirm", "Erase copy"),
            ChatErase::Conversations => ("Erase chats and drafts?", "Includes saved chats.", "AgentClearConfirm", "Erase all"),
        };
        label(tree, parent, "AgentEraseQuestion", question, pk::WARN);
        if height >= 64.0 { label(tree, parent, "AgentEraseScope", detail, pk::TEXT); }
        let actions = row(tree, parent, "AgentClearActions", 26.0);
        button(tree, state, actions, "AgentClearCancel", "Keep", true);
        button(tree, state, actions, action, title, !busy);
        return;
    }
    let store = &state.agent.orchestrator.sessions;
    let total = store.sessions.len();
    let pages = total.div_ceil(SESSIONS_PER_PAGE).max(1);
    let page = ui.session_page.min(pages - 1);
    let bar = if height < 124.0 { 22.0 } else { 28.0 };
    let nav = row(tree, parent, "AgentSessionsNav", bar);
    let heading = kit::text_grow(tree, "AgentHistoryTitle", if width < 200.0 { "History" } else { "Chat history" }, 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(nav, heading);
    if pages > 1 {
        icon(tree, state, nav, "AgentNewerSessions", LEFT, "Newer chats", page != 0);
        label(tree, nav, "AgentSessionPage", &format!("{}/{}", page + 1, pages), pk::MUTED);
        icon(tree, state, nav, "AgentOlderSessions", ic::CHEVRON_RIGHT, "Older chats", page + 1 < pages);
    }
    let entries = store.sessions.iter().skip(page * SESSIONS_PER_PAGE).take(SESSIONS_PER_PAGE);
    let line_height = ((height - bar * 2.0 - 1.0) / entries.len().max(1) as f32).floor().clamp(15.0, 30.0);
    for entry in entries {
        let current = entry.id == store.active_id;
        let name = entry.title.lines().find(|line| !line.trim().is_empty()).unwrap_or("New chat");
        let id = format!("SessionSwitch_{}", entry.id);
        let line = row(tree, parent, &format!("{id}Row"), line_height);
        let item = kit::text_btn(tree, state, &id, Some(if current { ic::CHECK } else { MESSAGE }), name, false, line_height - 2.0, false, current, pk::HI);
        fill_row(tree, item);
        enable(tree, item, &format!("{}{}, {} messages", if current { "Current chat, " } else { "" }, name, entry.turns.len()), !busy);
        if width >= 260.0 {
            let count = kit::text(tree, format!("{id}::count"), &entry.turns.len().to_string(), 11.5, pk::MUTED, FontKind::Mono, None);
            tree.add_child(item, count);
        }
        tree.add_child(line, item);
    }
    let rule = kit::hline(tree, "AgentHistoryRule");
    tree.add_child(parent, rule);
    let prefs = row(tree, parent, "AgentHistoryPreferences", bar);
    if state.chat_history_available() {
        let save = button(tree, state, prefs, "AgentToggleSave", if state.saves_chat_history() { "Stop saving…" } else { "Save locally" }, !busy);
        if width < 200.0 { fill_row(tree, save); }
    }
    if width < 200.0 { icon(tree, state, prefs, "AgentClearChats", ic::TRASH_2, "Clear chats and drafts", !busy); }
    else { button(tree, state, prefs, "AgentClearChats", "Clear…", !busy); }
    let (status, color) = if ui.history_error.is_empty() { (&ui.status, pk::TEXT) } else { (&ui.history_error, pk::WARN) };
    if !status.is_empty() {
        let node = tree.spawn("AgentHistoryStatus", WidgetKind::Label { text: status.clone(), font_size: 12.0 }, UiStyle {
            height: Some(kit::wrapped_text_height(status, 12.0, FontKind::Sans, width).ceil()), text_align: TextAlign::Left,
            text_color: color, flex_shrink: 2.0, clip_children: true, ..Default::default()
        });
        tree.add_child(parent, node);
    }
}

pub(super) fn changed_files(tree: &mut UiTree, state: &EditorState, body: UiNodeId, width: f32, per_page: usize) {
    let code = &state.agent.ui.code;
    let count = code.changes.len();
    let pages = count.div_ceil(per_page);
    let page = code.changes_page.min(pages - 1);
    let header = row(tree, body, "AgentChanges", 22.0);
    let title = if count == 1 { "1 file changed".into() } else { format!("{count} files changed") };
    let heading = kit::text_grow(tree, "AgentChangesHeading", &title, 12.0, pk::HI, FontKind::Sans);
    tree.add_child(header, heading);
    if pages > 1 {
        icon(tree, state, header, "AgentChangesPrev", LEFT, "Previous files", page > 0);
        label(tree, header, "AgentChangesPage", &format!("{}/{}", page + 1, pages), pk::TEXT);
        icon(tree, state, header, "AgentChangesNext", ic::CHEVRON_RIGHT, "Next files", page + 1 < pages);
    }
    for change in code.changes.iter().skip(page * per_page).take(per_page) {
        let id = &change.id;
        let path = &change.target.relative;
        let name = path.rsplit('/').next().unwrap_or(path);
        let duplicate = code.changes.iter().any(|c| c.id != *id && c.target.relative.rsplit('/').next() == Some(name));
        let name = if duplicate { path.strip_prefix("assets/").unwrap_or(path) } else { name };
        let line = row(tree, body, &format!("AgentChangedFile_{id}"), 22.0);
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
        if state.agent_busy() { enable(tree, item, path, false); }
        tree.add_child(line, item);
        if !state.agent_busy() {
            for (action, glyph, tooltip) in [("Apply", ic::CHECK, "Accept"), ("Reject", ic::UNDO_2, "Reject")] {
                if action == "Apply" && (state.is_playing || width < 132.0) { continue; }
                let btn = kit::icon_btn(tree, state, &format!("AgentCode{action}_{id}"), glyph, 22.0, 14.0, false, pk::TEXT);
                tree.get_mut(btn).unwrap().accessible_label = Some(format!("{tooltip} {path}"));
                tree.add_child(line, btn);
            }
        }
    }
}
