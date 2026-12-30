use super::*;
use super::markdown::{Block, Blocks};
use std::borrow::Cow;

pub(super) fn copy(state: &mut EditorState, name: &str) {
    let session = state.agent.orchestrator.sessions.active();
    let reply = name.strip_prefix("AgentCopyTurn_");
    let Some(rest) = reply.or_else(|| name.strip_prefix("AgentCopyCode_"))
        .and_then(|id| id.strip_prefix(&session.id)).and_then(|id| id.strip_prefix('_')) else { return; };
    let (turn, block) = rest.split_once('_').unwrap_or((rest, ""));
    let Some(turn) = turn.parse().ok().and_then(|id| session.turn(id)) else { return; };
    let text = if reply.is_some() {
        if turn.role != TurnRole::Assistant || !block.is_empty() { return; }
        turn.content.as_str()
    } else {
        let Ok(index) = block.parse::<usize>() else { return; };
        let Some(Block::Code { source, .. }) = Blocks(&turn.content).nth(index) else { return; };
        source
    };
    state.agent.ui.status = if crate::inspector_panel::script_console::copy_clipboard(text) {
        if reply.is_some() { "Copied reply." } else { "Copied code." }
    } else { "Copy failed." }.into();
}

fn empty(tree: &mut UiTree, state: &EditorState, view: UiNodeId, width: f32, height: f32) {
    if height < 42.0 { return; }
    let ui = &state.agent.ui;
    let local = ui.code.model.is_none() && !assistant::copilot_enabled(state);
    let attached = composer::attachment_count(state) > 0;
    let review = !ui.code.changes.is_empty();
    let mode = state.agent.orchestrator.sessions.active().mode;
    let title = if review { "Review changes" } else if local { "Run local commands" } else { match mode {
        AgentMode::Agent => "Build with Agent", AgentMode::Edit => "Edit code",
        AgentMode::Plan => "Plan your changes", AgentMode::Ask => if assistant::copilot_enabled(state) { "Ask Copilot" } else if width < 160.0 { "Ask a question" } else { "Ask about your project" },
    }};
    let style = &mut tree.get_mut(view).unwrap().style;
    style.align_items = Some(Align::Center);
    style.justify = Some(Align::Center);
    style.gap = 4.0;
    if height >= 130.0 {
        let mark = kit::fixed(tree, "AgentWelcomeIcon", 42.0, 54.0);
        let bubble = kit::icon(tree, "AgentWelcomeIcon::bubble", MESSAGE, 33.0, pk::MUTED);
        let stars = kit::icon(tree, "AgentWelcomeIcon::stars", ic::SPARKLES, 15.0, pk::MUTED);
        let star = tree.get_mut(stars).unwrap();
        star.style.absolute_pos = Some([24.0, 0.0]);
        star.style.fill_color = pk::TITLE;
        tree.add_child(mark, bubble);
        tree.add_child(mark, stars);
        tree.add_child(view, mark);
    }
    let heading = kit::text(tree, "AgentWelcomeTitle", title, 13.0, pk::HI, FontKind::SansSemibold, Some(width));
    tree.get_mut(heading).unwrap().style.text_align = TextAlign::Center;
    tree.add_child(view, heading);
    if height >= 80.0 {
        let help = if review { "Open a file to review each change." }
            else if local && !ui.code.context.is_empty() { "Try /explain, /review or /fix." }
            else if local && attached { "Choose a model to send objects." }
            else if local { "/check · Project\n/replay · CPU approvals" }
            else if attached { "Review attachments before sending." }
            else { "AI responses may be inaccurate." };
        let note = kit::text(tree, "AgentWelcomeHint", help, 12.0, pk::MUTED, FontKind::Sans, Some(width));
        let style = &mut tree.get_mut(note).unwrap().style;
        style.ellipsis = false;
        style.text_align = TextAlign::Center;
        style.height = Some(kit::wrapped_text_height(help, 12.0, FontKind::Sans, width).ceil() + 1.0);
        tree.add_child(view, note);
    }
    if !review && ((90.0..130.0).contains(&height) || height >= 155.0) {
        let (id, caption) = if local { ("AgentChooseModel", "Choose a model") }
            else if state.code.has_document() && !attached { ("AgentWelcomeAttach", "Attach current code") }
            else { return; };
        let link = kit::text_btn(tree, state, id, None, caption, false, 22.0, false, false, pk::ACCENT);
        enable(tree, link, caption, true);
        tree.add_child(view, link);
    }
}

type Color = [f32; 4];
enum Kind {
    Heading { glyph: char, copy: Option<String>, code: bool },
    Text { mono: bool },
}

struct Part<'a> {
    text: Cow<'a, str>,
    kind: Kind,
    color: Color,
    y: f32,
    height: f32,
}

struct Flow<'a> {
    width: f32,
    height: f32,
    parts: Vec<Part<'a>>,
}

impl<'a> Flow<'a> {
    fn heading(&mut self, text: &'a str, glyph: char, color: Color, copy: Option<String>, code: bool) {
        self.height += if code { 4.0 } else { 9.0 };
        self.parts.push(Part { text: text.into(), kind: Kind::Heading { glyph, copy, code }, color, y: self.height, height: 25.0 });
        self.height += 25.0;
    }

    fn text(&mut self, text: impl Into<Cow<'a, str>>, color: Color, mono: bool) {
        let text = text.into();
        if text.is_empty() { return; }
        let (font, size) = text_style(mono);
        let mut push = |text: Cow<'a, str>, padding: f32| {
            let height = kit::wrapped_text_height(&text, size, font, self.width - 14.0).ceil() + padding;
            self.parts.push(Part { text, kind: Kind::Text { mono }, color, y: self.height, height });
            self.height += height;
        };
        // The text painter shapes a whole label even when most of it is clipped.
        // Cut only at real line breaks. Copy actions still address the original turn.
        let mut tail = text;
        while let Cow::Borrowed(body) = tail {
            let Some((end, _)) = body.match_indices('\n').nth(15) else { break; };
            if end + 1 == body.len() { break; }
            push(trim_newline(&body[..=end]).into(), 1.0);
            tail = body[end + 1..].into();
        }
        push(tail, if mono { 9.0 } else { 3.0 });
    }

    fn content(&mut self, text: &'a str, key: Option<&str>) {
        for (i, block) in Blocks(text).enumerate() {
            match block {
                Block::Text(body) => self.text(trim_newline(body), pk::TEXT, false),
                Block::Code { language, source } => {
                    let copy = key.filter(|_| !source.is_empty()).map(|key| format!("AgentCopyCode_{key}_{i}"));
                    self.heading(if language.is_empty() { "Code" } else { language }, ic::FILE_CODE_2, pk::TEXT, copy, true);
                    self.text(trim_newline(source), pk::HI, true);
                    self.height += 4.0;
                }
            }
        }
    }
}

fn trim_newline(text: &str) -> &str {
    text.strip_suffix("\r\n").or_else(|| text.strip_suffix('\n')).unwrap_or(text)
}

fn text_style(mono: bool) -> (FontKind, f32) {
    if mono { (FontKind::Mono, 12.0) } else { (FontKind::Sans, 12.5) }
}

fn transcript(state: &EditorState, width: f32) -> Flow<'_> {
    let mut flow = Flow { width, height: 0.0, parts: Vec::new() };
    let session = state.agent.orchestrator.sessions.active();
    let latest = session.turns.iter().rev().find(|turn| turn.role == TurnRole::Assistant).map(|t| t.id);
    for turn in &session.turns {
        let (who, glyph, color) = match turn.role {
            TurnRole::User => ("You", ic::CIRCLE_USER, pk::HI), TurnRole::Steer => ("You · queued", ic::CIRCLE_USER, pk::TEXT),
            TurnRole::Assistant => ("Assistant", BOT, pk::HI), TurnRole::System => ("System", ic::TRIANGLE_ALERT, pk::WARN),
        };
        let key = format!("{}_{}", session.id, turn.id);
        let copy = (turn.role == TurnRole::Assistant).then(|| {
            if Some(turn.id) == latest && !state.agent_busy() { "AgentCopyReply".into() } else { format!("AgentCopyTurn_{key}") }
        });
        flow.heading(who, glyph, color, copy, false);
        flow.content(&turn.content, Some(&key));
        for attachment in &turn.attachments {
            flow.text(format!("Context · {}", attachment.chip_label()), pk::MUTED, false);
        }
        for tool in &turn.tool_calls {
            let (status, color) = match tool.status {
                ToolCallStatus::Pending => ("Pending", pk::MUTED), ToolCallStatus::Running => ("Running", pk::ACCENT),
                ToolCallStatus::Succeeded => ("Succeeded", pk::OK), ToolCallStatus::Failed => ("Failed", pk::WARN),
                ToolCallStatus::Denied => ("Denied", pk::WARN),
            };
            flow.text(format!("{} · {status}", tool.tool_name), color, false);
            flow.text(&tool.result_summary, pk::TEXT, false);
        }
    }
    let ui = &state.agent.ui;
    if let Some(approval) = &ui.approval {
        flow.heading("Review scene edits", ic::SHIELD_CHECK, pk::WARN, None, false);
        for edit in &approval.edits { flow.text(edit, pk::TEXT, false); }
    } else if state.agent_busy() {
        let name = if assistant::copilot_enabled(state) { "GitHub Copilot" } else if ui.code.request.is_some() { "Assistant" } else { "Local tools" };
        flow.heading(name, BOT, pk::HI, None, false);
        let partial = ui.code.request.as_ref().filter(|r| r.current(state)).map(|r| r.partial()).unwrap_or_default();
        if !partial.is_empty() { flow.content(partial, None); }
        else { flow.text(if ui.status.is_empty() { "Waiting for response…" } else { &ui.status }, pk::MUTED, false); }
    } else if let Some(report) = assistant::checks::report(state) {
        let (title, color, message) = match report {
            Ok(text) => ("Local check complete", pk::OK, text),
            Err(text) => ("Local check failed", pk::WARN, text),
        };
        flow.heading(title, ic::SHIELD_CHECK, color, None, false);
        flow.text(message.as_str(), pk::TEXT, false);
    }
    flow.height += 10.0;
    flow
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32, height: f32) {
    let view = tree.spawn("AgentMessages", WidgetKind::Panel, UiStyle {
        height: Some(height), clip_children: true, flex_shrink: 0.0, gap: 0.0, ..Default::default()
    });
    tree.add_child(parent, view);
    if height < 1.0 { return; }
    if state.agent.orchestrator.sessions.active().turns.is_empty() && !state.agent_busy() && assistant::checks::report(state).is_none() {
        return empty(tree, state, view, width, height);
    }
    let ui = &state.agent.ui;
    let flow = transcript(state, (width - 5.0).max(16.0));
    let limit = (flow.height - height).max(0.0).ceil() as usize;
    ui.panel.scroll_limit.set(limit);
    let top = ui.history_page.checked_sub(1).unwrap_or(limit).min(limit);
    for (i, part) in flow.parts.into_iter().enumerate() {
        let y = part.y - top as f32;
        if y >= height { break; }
        if y + part.height <= 0.0 { continue; }
        let id = format!("AgentHistoryLine_{i}");
        let mut style = UiStyle {
            width: Some(flow.width), height: Some(part.height), absolute_pos: Some([0.0, y]), clip_children: true,
            corner_radius: 0.0, text_color: part.color, ..Default::default()
        };
        match part.kind {
            Kind::Heading { glyph, copy, code } => {
                style.direction = FlexDir::Row;
                style.align_items = Some(Align::Center);
                style.pad = Some([5.0, 0.0, 3.0, 0.0]);
                if code { style.fill_color = pk::COMPOSER; }
                let line = tree.spawn(&id, WidgetKind::Panel, style);
                let badge = kit::icon(tree, format!("{id}::icon"), glyph, 14.0, part.color);
                let title = kit::text_grow(tree, format!("{id}::title"), &part.text, 12.0, part.color, FontKind::SansSemibold);
                tree.add_child(line, badge);
                tree.add_child(line, title);
                if let Some(copy) = copy { icon(tree, state, line, &copy, ic::COPY, if code { "Copy code" } else { "Copy reply" }, true); }
                tree.add_child(view, line);
            }
            Kind::Text { mono } => {
                let (font, font_size) = text_style(mono);
                style.font = font;
                style.text_align = TextAlign::Left;
                style.pad = Some([7.0, 0.0, 7.0, 0.0]);
                if mono { style.fill_color = pk::INPUT; }
                let text = tree.spawn(id, WidgetKind::Label { text: part.text.into_owned(), font_size }, style);
                tree.add_child(view, text);
            }
        }
    }
    if limit > 0 {
        let thumb = (height * height / flow.height).max(14.0).min(height);
        let bar = tree.spawn("AgentScrollPosition", WidgetKind::Panel, UiStyle {
            absolute_pos: Some([width - 3.0, (height - thumb) * top as f32 / limit as f32]),
            width: Some(3.0), height: Some(thumb), corner_radius: 1.5, fill_color: pk::BTN_HOVER, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(view, bar);
    }
    if top < limit && height >= 26.0 {
        let latest = icon(tree, state, view, "AgentLatestBtn", DOWN, "Jump to latest", true);
        let style = &mut tree.get_mut(latest).unwrap().style;
        style.absolute_pos = Some([(width - 22.0) * 0.5, height - 24.0]);
        style.fill_color = if state.hovered == "AgentLatestBtn" { pk::BTN } else { pk::SIDE };
        style.corner_radius = 11.0;
    }
}
