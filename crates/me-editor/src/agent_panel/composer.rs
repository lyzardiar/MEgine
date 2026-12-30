//! Allocate fixed controls first. Only the transcript gives up space as the draft grows.
use super::*;
use super::prompt::Prompt;
use std::borrow::Cow;

const BAR: f32 = 24.0;
const ROW: f32 = 24.0;
const INSET: f32 = 6.0;

enum Context {
    Code(usize),
    Local,
    Offer(String),
    None,
}

pub(super) struct Layout {
    pub messages: f32,
    pub files: usize,
    pub bottom_bar: f32,
    width: f32,
    height: f32,
    footer: f32,
    prompt: Prompt,
    input: f32,
    context: Context,
    tools: bool,
    notice: Option<(String, f32, char)>,
}

fn local(state: &EditorState) -> bool {
    state.agent.ui.code.model.is_none() && !assistant::copilot_enabled(state)
}

pub(super) fn attachment_count(state: &EditorState) -> usize {
    let code = &state.agent.ui.code;
    code.context.len() + code.objects.len()
}

fn notice(state: &EditorState, height: f32, width: f32) -> Option<(String, char)> {
    let ui = &state.agent.ui;
    let code = &ui.code;
    let attachment = attachment_count(state) > 0;
    if !ui.history_error.is_empty() { return Some((ui.history_error.clone(), ic::TRIANGLE_ALERT)); }
    if state.is_playing { return Some(("Stop Play to use chat.".into(), ic::TRIANGLE_ALERT)); }
    if state.agent_busy() { return None; }
    if !ui.status.is_empty() { return Some((ui.status.clone(), ic::INFO)); }
    if code.setup { return Some(("Choose a model in Copilot settings.".into(), ic::SETTINGS)); }
    if !local(state) {
        let privacy = match (!code.context.is_empty(), !code.objects.is_empty()) {
            (true, true) => "Sends attached code, objects and recent messages.",
            (true, false) => "Sends attached code and recent messages.",
            (false, true) => "Sends attached scene objects and recent messages.",
            (false, false) => "Sends recent messages to this model.",
        };
        return Some((privacy.into(), ic::SHIELD_CHECK));
    }
    if height >= 335.0 && state.agent.orchestrator.sessions.active().turns.is_empty() && code.changes.is_empty() {
        let tip = if width >= 300.0 && !attachment { "Press Ctrl+I in Code to attach a selection." } else { "Shift+Enter adds a new line." };
        return Some((tip.into(), ic::LIGHTBULB));
    }
    None
}

impl Layout {
    pub(super) fn new(state: &EditorState, outer: f32, height: f32) -> Self {
        let width = (outer - INSET * 2.0).max(1.0);
        let ui = &state.agent.ui;
        let code = &ui.code;
        let session = state.agent.orchestrator.sessions.active();
        let prompt = Prompt::new(state, width);
        let footer = if height >= 208.0 { 24.0 } else if height > 72.0 { 4.0 } else { 0.0 };
        let bottom_bar = footer + 4.0 + BAR;
        let free = (height - bottom_bar - 4.0).max(0.0);
        let mut input = free.min(20.0);
        let busy = state.agent_busy();
        let attached = attachment_count(state);
        let local_reference = local(state) && !session.attachments.is_empty();
        let transcript = if busy || assistant::checks::report(state).is_some() { 54.0 } else if !session.turns.is_empty() { 36.0 } else { 0.0 };
        let needed = if !code.context.is_empty() && !busy { ROW * 2.0 } else if attached > 0 || local_reference { ROW } else { 0.0 };
        let mut space = free - input;
        // Always leave one reachable file and paginate the rest before shrinking the prompt.
        let files = if space >= 44.0 && !code.changes.is_empty() {
            let rows = ((space - transcript - needed) / 22.0).floor().clamp(2.0, 5.0) as usize;
            code.changes.len().min(rows - 1)
        } else { 0 };
        let review_height = if files > 0 { (files + 1) as f32 * 22.0 } else { 0.0 };
        space -= review_height;
        let mut context = if space < ROW { Context::None }
            else if attached > 0 { Context::Code(1) }
            else if local_reference { Context::Local }
            else if !busy && space >= ROW + transcript && let Some(label) = assistant::context_label(state) { Context::Offer(label) }
            else { Context::None };
        if !matches!(context, Context::None) { space -= ROW; }
        let tools = !busy && !code.context.is_empty() && space >= ROW;
        if tools { space -= ROW; }
        let reserved = space.min(transcript);
        space -= reserved;
        let notice = notice(state, height, width).and_then(|(text, glyph)| {
            if space < ROW { return None; }
            let h = (kit::wrapped_text_height(&text, 11.5, FontKind::Sans, width - 22.0).ceil() + 8.0).clamp(ROW, 56.0).min(space);
            space -= h;
            Some((text, h, glyph))
        });
        if let Context::Code(count) = &mut context {
            let extra = (attached - 1).min((space / ROW).floor() as usize);
            *count += extra;
            space -= extra as f32 * ROW;
        }
        let grow = (prompt.preferred_height() - input).min(space);
        input += grow;
        let messages = reserved + space - grow;
        let height = (height - footer - messages - review_height).max(0.0);
        Self { messages, files, bottom_bar, width, height, footer, prompt, input, context, tools, notice }
    }

    pub(super) fn build(self, tree: &mut UiTree, state: &EditorState, parent: UiNodeId) {
        let focused = state.focused_input == FocusedInput::AgentPrompt;
        let composer = tree.spawn("AgentComposer", WidgetKind::Panel, UiStyle {
            height: Some(self.height), flex_shrink: 0.0, fill_color: pk::MENU_BAR, border_width: 1.0,
            border_color: if focused { pk::ACCENT } else { pk::SIDE }, corner_radius: 7.0,
            pad: Some([INSET, 4.0, INSET, 4.0]), gap: 0.0, clip_children: true, ..Default::default()
        });
        tree.add_child(parent, composer);
        if let Some((text, h, glyph)) = self.notice {
            let line = row(tree, composer, "AgentNotice", h);
            let fg = if glyph == ic::TRIANGLE_ALERT { pk::WARN } else { pk::MUTED };
            let badge = kit::icon(tree, "AgentNotice::icon", glyph, 12.0, fg);
            tree.add_child(line, badge);
            let note = tree.spawn("AgentStatus", WidgetKind::Label { text, font_size: 11.5 }, UiStyle {
                width: Some(0.0), flex_grow: 1.0, height: Some(h - 4.0), text_align: TextAlign::Left, text_color: fg,
                clip_children: true, ..Default::default()
            });
            tree.add_child(line, note);
            let line = kit::hline(tree, "AgentNoticeLine");
            tree.get_mut(line).unwrap().style.absolute_pos = Some([INSET, h + 2.0]);
            tree.get_mut(line).unwrap().style.width = Some(self.width);
            tree.get_mut(line).unwrap().style.fill_color = pk::SIDE;
            tree.add_child(composer, line);
        }
        match self.context {
            Context::Code(rows) => code_chips(tree, state, composer, rows),
            Context::Local => reference(tree, state, composer),
            Context::Offer(label) => {
                let line = row(tree, composer, "AgentSuggestedContext", ROW);
                let item = kit::text_btn(tree, state, "AgentCodeAttach", Some(ic::PLUS), &label, false, 21.0, false, false, pk::MUTED);
                let style = &mut tree.get_mut(item).unwrap().style;
                style.width = Some(self.width.min(kit::text_btn_width(&label, true, false)));
                style.border_color = pk::SIDE;
                style.border_width = 1.0;
                enable(tree, item, &format!("Attach {label}"), true);
                tree.add_child(line, item);
            }
            Context::None => {}
        }
        if self.tools { tools(tree, state, composer, self.width); }
        self.prompt.build(tree, state, composer, self.input);
        toolbar(tree, state, composer, self.width);
        if self.footer >= 22.0 {
            let footer = row(tree, parent, "AgentFooter", self.footer);
            let glyph = kit::icon(tree, "AgentFooter::icon", BOT, 13.0, pk::MUTED);
            tree.add_child(footer, glyph);
            let name = if assistant::copilot_enabled(state) { "GitHub Copilot" }
                else if local(state) { "Local tools" } else { "Configured model" };
            let provider = kit::text_grow(tree, "AgentProviderName", name, 11.5, pk::MUTED, FontKind::Sans);
            tree.add_child(footer, provider);
            if state.agent_busy() && state.agent.ui.approval.is_none() { label(tree, footer, "AgentWorking", "Working…", pk::TEXT); }
            else if self.width >= 235.0 && !state.agent_busy() && state.agent.ui.panel.menu != Some(menu::Menu::More) {
                let open = kit::text_btn(tree, state, "AgentOpenVSCode", Some(ic::APP_WINDOW), "VS Code Chat", false, 21.0, false, false, pk::MUTED);
                enable(tree, open, "Open VS Code Chat in a new window with saved file attachments", true);
                tree.add_child(footer, open);
            }
        }
    }
}

fn reference(tree: &mut UiTree, state: &EditorState, parent: UiNodeId) {
    let session = state.agent.orchestrator.sessions.active();
    let total = session.attachments.len();
    let page = state.agent.ui.attachment_page.min(total - 1);
    let target = &session.attachments[page];
    let line = row(tree, parent, "AgentContextRow", ROW);
    if total > 1 {
        icon(tree, state, line, "AgentContextPrevious", LEFT, "Previous reference", page > 0);
        icon(tree, state, line, "AgentContextNext", ic::CHEVRON_RIGHT, "Next reference", page + 1 < total);
    }
    let text = format!("Local · {}", target.chip_label());
    let name = kit::text_grow(tree, "AgentContextLabel", &text, 12.0, pk::TEXT, FontKind::Sans);
    tree.get_mut(name).unwrap().accessible_label = Some(format!("{text}, {} of {total}", page + 1));
    tree.add_child(line, name);
    icon(tree, state, line, &chip_action_id(&session.id, page, target), ic::X, "Remove local reference", !state.agent_busy());
}

fn file_scope(context: &[assistant::Snapshot], index: usize) -> Cow<'_, str> {
    let target = &context[index];
    let scope = target.label.strip_prefix("file · ").unwrap_or(&target.label);
    let Some((parent, name)) = target.relative.rsplit_once('/') else { return Cow::Borrowed(scope); };
    // Put the shortest distinguishing directory suffix first so narrow rows retain it.
    let depth = context.iter().enumerate().filter_map(|(i, other)| {
        if i == index { return None; }
        let (other_parent, other_name) = other.relative.rsplit_once('/')?;
        if other_name != name { return None; }
        Some(parent.rsplit('/').zip(other_parent.rsplit('/')).take_while(|(a, b)| a == b).count() + 1)
    }).max();
    let Some(depth) = depth else { return Cow::Borrowed(scope); };
    let suffix = parent.rmatch_indices('/').nth(depth - 1).map_or(parent, |(i, _)| &parent[i + 1..]);
    Cow::Owned(format!("{suffix} · {scope}"))
}

fn code_chips(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, rows: usize) {
    let ui = &state.agent.ui;
    let file_count = ui.code.context.len();
    let total = attachment_count(state);
    let start = ui.panel.context_page.get().min(total - rows);
    ui.panel.context_page.set(start);
    for i in start..start + rows {
        let (scope, accessible, detach, glyph) = if let Some(target) = ui.code.context.get(i) {
            let scope = file_scope(&ui.code.context, i);
            (scope, format!("{} · {}", target.relative, target.label), format!("AgentCodeDetach_{i}"), ic::FILE_CODE_2)
        } else {
            let index = i - file_count;
            let target = &ui.code.objects[index];
            (Cow::Borrowed(target.label.as_str()), format!("Scene object · {}", target.label), format!("AgentObjectDetach_{index}"), ic::BOX)
        };
        let line = row(tree, parent, &format!("AgentCodeRow_{i}"), ROW);
        if i == start && total > rows {
            icon(tree, state, line, "AgentCodePrevious", LEFT, "Previous attachment", start > 0);
            let range = if rows == 1 { format!("{}/{total}", start + 1) } else { format!("{}–{}/{total}", start + 1, start + rows) };
            label(tree, line, "AgentCodePage", &range, pk::MUTED);
            icon(tree, state, line, "AgentCodeNext", ic::CHEVRON_RIGHT, "Next attachment", start + rows < total);
        } else {
            let glyph = kit::icon(tree, format!("AgentCodeScope_{i}::icon"), glyph, 13.0, pk::ACCENT);
            tree.add_child(line, glyph);
        }
        let title = kit::text_grow(tree, format!("AgentCodeScope_{i}"), scope.as_ref(), 12.0, pk::HI, FontKind::Sans);
        tree.get_mut(title).unwrap().accessible_label = Some(accessible);
        tree.add_child(line, title);
        icon(tree, state, line, &detach, ic::X, &format!("Remove {scope}"), !state.agent_busy());
    }
}

fn tools(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32) {
    let line = row(tree, parent, "AgentCodeTools", ROW);
    let suggest = !local(state) && state.agent.ui.code.context.len() == 1;
    let compact = width < if suggest { 235.0 } else { 172.0 };
    for (id, name, glyph) in [
        ("AgentExplain", "Explain", ic::LIGHTBULB), ("AgentReview", "Review", ic::SEARCH),
        ("AgentFix", "Fix", ic::PENCIL), ("AgentSuggest", "Suggest", ic::SPARKLES),
    ] {
        if id == "AgentSuggest" && !suggest { continue; }
        if compact { icon(tree, state, line, id, glyph, name, true); }
        else { button(tree, state, line, id, name, true); }
    }
}

fn toolbar(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, width: f32) {
    let ui = &state.agent.ui;
    let bar = row(tree, parent, "AgentComposerBar", BAR);
    let busy = state.agent_busy();
    // Keep the model name legible next to More when the dock gets narrow.
    let context = if width >= 356.0 && ui.approval.is_none() {
        let btn = kit::text_btn(tree, state, "AgentContextBtn", Some(ic::PLUS), "Add context", false, 22.0, true, false, if busy { pk::DIM } else { pk::HI });
        enable(tree, btn, "Add context", !busy);
        tree.add_child(bar, btn);
        btn
    } else {
        icon(tree, state, bar, "AgentContextBtn", ic::PLUS, "Add context", !busy)
    };
    let style = &mut tree.get_mut(context).unwrap().style;
    style.border_width = 1.0;
    style.border_color = if busy { pk::SIDE } else { pk::BTN_BORDER };
    if let Some(approval) = &ui.approval {
        let accept = button(tree, state, bar, &format!("AgentApprove_{}", approval.id), if width < 146.0 { "Apply" } else { "Apply edits" }, !state.is_playing);
        fill_row(tree, accept);
        let cancel = button(tree, state, bar, "AgentStopBtn", "Cancel", true);
        if let Some(button) = approval_keys::focused(state) {
            let style = &mut tree.get_mut(match button { approval_keys::Button::Cancel => cancel, approval_keys::Button::Apply => accept }).unwrap().style;
            style.border_width = 2.0;
            style.border_color = pk::ACCENT;
        }
        return;
    }
    let locked = busy || !ui.code.changes.is_empty();
    let mode = state.agent.orchestrator.sessions.active().mode;
    if width >= 192.0 {
        let btn = kit::text_btn(tree, state, "AgentModeBtn", (width >= 240.0).then_some(menu::mode_icon(mode)), mode.label(), true, 22.0, false, false,
            if locked { pk::MUTED } else { pk::TEXT });
        enable(tree, btn, mode.label(), !locked);
        tree.add_child(bar, btn);
    } else {
        icon(tree, state, bar, "AgentModeBtn", menu::mode_icon(mode), mode.label(), !locked);
    }
    let model = if assistant::copilot_enabled(state) { assistant::copilot_label(state).to_owned() }
        else { ui.code.model.as_ref().map_or_else(|| "Local tools".into(), |config| config.label()) };
    let short = model.split(" · ").next().unwrap_or("Models");
    if width >= 164.0 {
        let label = if local(state) { "Models" } else { short };
        let model_btn = kit::text_btn(tree, state, "AgentModelBtn", None, label, width >= 260.0, 22.0, false, false, if locked { pk::MUTED } else { pk::TEXT });
        enable(tree, model_btn, &model, !locked);
        fill_row(tree, model_btn);
        tree.add_child(bar, model_btn);
    } else {
        let model_btn = icon(tree, state, bar, "AgentModelBtn", ic::GLOBE, &model, !locked);
        fill_row(tree, model_btn);
    }
    if !busy { icon(tree, state, bar, "AgentMoreBtn", ic::ELLIPSIS, "More actions", true); }
    if busy { icon(tree, state, bar, "AgentStopBtn", ic::SQUARE, "Stop", true); }
    else {
        let ready = !state.is_playing && !state.agent.draft.trim().is_empty() && state.ime_preedit.is_empty();
        let title = if !local(state) && attachment_count(state) > 0 { "Send message and attachments" } else { "Send" };
        let send = icon(tree, state, bar, "AgentSendBtn", UP, title, ready);
        if ready {
            let style = &mut tree.get_mut(send).unwrap().style;
            style.fill_color = if state.hovered == "AgentSendBtn" { pk::ACCENT_FILL } else { pk::SEL };
            style.corner_radius = 5.0;
        }
    }
}
