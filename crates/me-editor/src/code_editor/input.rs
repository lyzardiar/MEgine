use super::{Field, Workspace, assistant, close_tab, diagnostics, discard, explorer, focus, language, panel, request_close, save};
use crate::{controls_ctx::find_named_rect, inspector_panel::script_console, keyboard::EditorKeyInput, state::{EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_ui::UiTree;
use winit::keyboard::{KeyCode, ModifiersState};

fn focused(state: &EditorState) -> bool {
    state.focused_input == FocusedInput::CodeEditor
        && state.dock.is_tab_active("code_editor")
        && (!state.code.docs.is_empty() || state.code.field == Field::ExplorerFilter)
        && (state.code.field != Field::ExplorerFilter || state.code.explorer.is_open())
}

impl Workspace {
    fn field_text(&mut self) -> &mut String {
        match self.field { Field::Find => &mut self.find, Field::Replace => &mut self.replace, Field::Go => &mut self.go, Field::Rename => &mut self.rename, Field::ExplorerFilter => &mut self.explorer.filter, Field::Body => unreachable!() }
    }

    fn search_field(&mut self, field: Field) {
        self.items.clear();
        self.status.clear();
        self.field = field;
        self.search = field != Field::Body;
        self.replace_input = true;
    }

    fn cycle(&mut self, previous: bool) {
        let n = self.docs.len();
        if n > 0 { self.activate((self.active + if previous { n - 1 } else { 1 }) % n); }
    }

    fn paste(&mut self, value: &str, typed: bool) {
        if self.close || self.reload { return; }
        self.status.clear();
        if self.field != Field::Body {
            let go = self.field == Field::Go;
            let filter = self.field == Field::ExplorerFilter;
            if std::mem::take(&mut self.replace_input) { self.field_text().clear(); }
            self.field_text().extend(value.chars().filter(|c| !c.is_control() && (!go || c.is_ascii_digit())).take(if filter { 256 } else { 4096 }));
            if filter { self.explorer.reset_scroll(); }
        } else if let Some(doc) = self.current() {
            let normalized;
            let value = if !typed && value.contains('\n') {
                let text = value.replace("\r\n", "\n");
                normalized = if doc.buffer.text.split_once('\n').is_some_and(|(line, _)| line.ends_with('\r')) { text.replace('\n', "\r\n") } else { text };
                &normalized
            } else { value };
            if value.len() > doc.room() + doc.buffer.selection().len() {
                self.status = super::file::TOO_LARGE.into();
                return;
            }
            if typed { doc.buffer.type_text(value); } else { doc.buffer.insert(value); }
            self.items.clear();
            if typed && value.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '$')) { self.complete(false); }
            self.reveal();
        }
    }
}

pub(crate) fn insert(state: &mut EditorState, value: &str) {
    if focused(state) && (state.code.field == Field::ExplorerFilter || state.code.review.is_none()) && !value.is_empty() { state.code.paste(value, true); }
}

pub(crate) fn key(state: &mut EditorState, input: EditorKeyInput<'_>, modifiers: ModifiersState) -> bool {
    use KeyCode::*;
    if assistant::prompt_key(state, input.code, modifiers, input.repeat) { return true; }
    let ctrl = modifiers.control_key() || modifiers.super_key();
    let shift = modifiers.shift_key();
    let key = input.code;
    if state.focus_panel == FocusPanel::CodeEditor && state.dock.is_tab_active("code_editor")
        && !state.code.close && !state.code.reload && state.ime_preedit.is_empty() {
        // Keep panel navigation global. Save, selection and clipboard commands belong to Code.
        if modifiers == ModifiersState::CONTROL && matches!(key, Some(Digit1 | Digit2 | Digit3 | Digit4 | Digit5 | Digit6 | Digit7 | Digit8 | Digit9)) {
            return input.repeat;
        }
        if ctrl && !shift && !modifiers.alt_key() && key == Some(KeyB) {
            if !input.repeat {
                state.code.explorer.toggle();
                if !state.code.explorer.is_open() && state.code.field == Field::ExplorerFilter {
                    state.code.field = Field::Body;
                    focus(state);
                }
            }
            return true;
        }
        if key == Some(Escape) && (state.code.field != Field::ExplorerFilter || state.code.explorer.filter.is_empty()) && state.code.explorer.dismiss_overlay() {
            state.code.field = Field::Body;
            focus(state);
            return true;
        }
    }
    if !focused(state) {
        if state.focused_input == FocusedInput::CodeEditor {
            state.focused_input = FocusedInput::None;
            state.ime_preedit.clear();
        }
        return false;
    }
    if state.code.field == Field::ExplorerFilter {
        if !state.ime_preedit.is_empty() { return true; }
        let text = input.text.filter(|_| !ctrl && !modifiers.alt_key() || (modifiers.control_key() && modifiers.alt_key()))
            .filter(|text| !text.is_empty() && !text.chars().any(char::is_control));
        match key {
            Some(Escape) => {
                if !state.code.explorer.filter.is_empty() {
                    state.code.explorer.clear_filter();
                } else {
                    state.code.field = Field::Body;
                    focus(state);
                }
            }
            Some(Tab) => {
                state.code.field = Field::Body;
                focus(state);
            }
            Some(KeyA) if ctrl && !modifiers.alt_key() => state.code.replace_input = true,
            Some(KeyV) if ctrl && !modifiers.alt_key() => {
                if let Some(text) = script_console::read_clipboard(1024) { state.code.paste(&text, false); }
            }
            Some(Backspace | Delete) => {
                if std::mem::take(&mut state.code.replace_input) { state.code.explorer.filter.clear(); }
                else { state.code.explorer.filter.pop(); }
                state.code.explorer.reset_scroll();
            }
            Some(Enter | NumpadEnter) => {}
            _ => if let Some(text) = text { state.code.paste(text, true); },
        }
        return true;
    }
    if state.code.review.is_some() {
        let size = state.code.viewport.get();
        let page = size.0.max(1) as isize;
        if state.hovered.starts_with("CodeHunk") { state.hovered.clear(); }
        if key == Some(Escape) || ctrl && key == Some(KeyW) { state.code.review = None; }
        else if ctrl && key == Some(Tab) { state.code.cycle(shift); }
        else if let Some(change) = assistant::current_mut(state) {
            let (rows, cols) = match key {
                Some(ArrowDown) => (1, 0), Some(ArrowUp) => (-1, 0),
                Some(ArrowLeft) => (0, -4), Some(ArrowRight) => (0, 4),
                Some(PageDown) => (page, 0), Some(PageUp) => (-page, 0),
                Some(Home) => (isize::MIN, isize::MIN), Some(End) => (isize::MAX, 0),
                Some(F7) => { change.navigate(shift, size); return true; }
                _ => return true,
            };
            change.scroll(rows, cols, size);
        }
        return true;
    }
    let code = &mut state.code;
    if !state.ime_preedit.is_empty() { return true; }
    if code.close || code.reload {
        if key == Some(Escape) { code.activate(code.active); }
        else if ctrl && key == Some(KeyS) { save(state); }
        return true;
    }
    if ctrl && !modifiers.alt_key() {
        match key {
            Some(KeyS) => { if !input.repeat { save(state); } return true; }
            Some(KeyW) => { if !input.repeat { request_close(state, false); } return true; }
            Some(Tab) => { code.cycle(shift); return true; }
            Some(KeyI) => { assistant::attach(state); return true; }
            Some(KeyF | KeyH | KeyG) => {
                if key != Some(KeyG) && let Some(doc) = code.docs.get(code.active) {
                    let selected = doc.buffer.selected();
                    if !selected.is_empty() && !selected.contains('\n') { code.find = selected.to_owned(); }
                }
                code.search_field(match key { Some(KeyG) => Field::Go, Some(KeyH) => Field::Replace, _ => Field::Find });
                return true;
            }
            Some(KeyV) => {
                if let Some(text) = script_console::read_clipboard(super::file::MAX_BYTES) { code.paste(&text, false); }
                else { code.status = "Paste failed or clipboard too large".into(); }
                return true;
            }
            _ => {}
        }
    }
    let text = input.text.filter(|_| !ctrl && !modifiers.alt_key() || (modifiers.control_key() && modifiers.alt_key()))
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control));
    if code.field != Field::Body {
        match key {
            Some(Escape) => code.search_field(Field::Body),
            Some(Tab) if code.field == Field::Rename => code.replace_input = true,
            Some(Tab) => code.search_field(match (code.field, shift) {
                (Field::Find, false) | (Field::Go, true) => Field::Replace,
                (Field::Replace, false) | (Field::Find, true) => Field::Go,
                _ => Field::Find,
            }),
            Some(KeyA) if ctrl => code.replace_input = true,
            Some(Backspace | Delete) => {
                if std::mem::take(&mut code.replace_input) { code.field_text().clear(); } else { code.field_text().pop(); }
            }
            Some(Enter | NumpadEnter) => match code.field {
                Field::Rename => { if !input.repeat { diagnostics::command(state, "CodeRenamePreview"); } }
                Field::Go => code.go(), Field::Replace => code.replace(ctrl), _ => code.find(shift),
            },
            _ => if let Some(text) = text { code.paste(text, true); },
        }
        return true;
    }
    if !code.items.is_empty() && !ctrl {
        match key {
            Some(ArrowDown | ArrowUp) => {
                let n = code.items.len();
                code.choice = (code.choice + if key == Some(ArrowUp) { n - 1 } else { 1 }) % n;
                return true;
            }
            Some(Tab | Enter | NumpadEnter) if !shift && (!code.items[code.choice].model || key == Some(Tab)) => {
                if code.items[code.choice].model { state.agent.ui.code.context.clear(); }
                code.accept(code.choice);
                return true;
            }
            Some(Escape) => { code.items.clear(); return true; }
            _ => {}
        }
    }
    if matches!(key, Some(ShiftLeft | ShiftRight | ControlLeft | ControlRight | AltLeft | AltRight | SuperLeft | SuperRight)) { return true; }
    if !modifiers.alt_key() {
        let script = language::script(&code.docs[code.active].ext);
        let action = match key {
            Some(F12) if !ctrl && shift && script => Some("CodeReferences"),
            Some(F12) if !ctrl && !shift => Some("CodeDefinition"),
            Some(F2) if !ctrl && !shift && script => Some("CodeRename"),
            Some(KeyM) if ctrl && shift && script => Some("CodeTypeScriptCheck"),
            Some(Escape) if !code.search && code.diagnostics.get_mut().visible() => Some("CodeTsClose"),
            _ => None,
        };
        if let Some(action) = action {
            code.items.clear();
            if !input.repeat { diagnostics::command(state, action); }
            return true;
        }
    }
    code.status.clear();
    code.items.clear();
    let page = code.viewport.get().0.max(1) as isize;
    let doc = &mut code.docs[code.active];
    let buf = &mut doc.buffer;
    match key {
        Some(Space) if ctrl => code.complete(true),
        Some(KeyA) if ctrl => buf.select_all(),
        Some(KeyC | KeyX) if ctrl => {
            if !buf.selected().is_empty() {
                if !script_console::copy_clipboard(buf.selected()) { code.status = "Copy failed".into(); }
                else if key == Some(KeyX) { buf.insert(""); }
            }
        }
        Some(KeyZ) if ctrl && !shift => buf.undo(),
        Some(KeyY | KeyZ) if ctrl => buf.redo(),
        Some(Slash) if ctrl => buf.toggle_comment(),
        Some(ArrowLeft | ArrowRight) => buf.horizontal(key == Some(ArrowRight), ctrl, shift),
        Some(ArrowUp | ArrowDown) => buf.vertical(if key == Some(ArrowUp) { -1 } else { 1 }, shift),
        Some(PageUp | PageDown) => buf.vertical(if key == Some(PageUp) { -page } else { page }, shift),
        Some(Home | End) => buf.home_end(key == Some(End), ctrl, shift),
        Some(Enter | NumpadEnter) => buf.newline(),
        Some(Tab) => buf.indent(shift),
        Some(Backspace | Delete) => buf.delete(key == Some(Backspace), ctrl),
        Some(Escape) if code.search => code.search_field(Field::Body),
        Some(Escape) => buf.set(buf.caret, false),
        Some(F3) => code.find(shift),
        _ => if let Some(value) = text { code.paste(value, true); return true; },
    }
    code.reveal();
    true
}

pub(crate) fn press(state: &mut EditorState, app: &mut App, tree: &UiTree, name: &str, xy: [f32; 2], double: bool, extend: bool) -> bool {
    if name == "AgentPromptInput" && state.dock.is_tab_active("copilot") {
        state.focused_input = FocusedInput::AgentPrompt;
        if let Some(byte) = crate::agent_panel::prompt_hit(tree, state, xy) {
            assistant::place_prompt(state, byte, extend, double);
            state.agent.ui.code.dragging_prompt = !double;
        }
        return true;
    }
    if !name.starts_with("Code") || !state.dock.is_tab_active("code_editor") { return false; }
    if explorer::press(state, app, name) { return true; }
    if state.code.review.is_some() && !name.starts_with("CodeTab") {
        let size = state.code.viewport.get();
        if let Some(key) = name.strip_prefix("CodeHunkApply_").or_else(|| name.strip_prefix("CodeHunkReject_")) {
            if let Some((id, i)) = key.split_once('_') && let Ok(index) = i.parse() {
                assistant::decide_hunk(state, id, index, name.starts_with("CodeHunkApply_"));
            }
        } else if let Some(id) = name.strip_prefix("CodeReviewApply_").or_else(|| name.strip_prefix("CodeReviewReject_")) {
            if state.code.review.as_deref() == Some(id) { assistant::decide(state, id, name.starts_with("CodeReviewApply_")); }
        } else if name == "CodeReviewClose" { state.code.review = None; }
        else if name == "CodeScroll" {
            state.code.drag = Some(true);
            review_pointer(state, tree, xy[1]);
        } else if matches!(name, "CodeReviewPrev" | "CodeReviewNext") && let Some(change) = assistant::current_mut(state) {
            change.navigate(name == "CodeReviewPrev", size);
        }
        focus(state);
        return true;
    }
    if !state.code.close && !state.code.reload && (super::breakpoint_click(state, name) || diagnostics::command(state, name)) { return true; }
    let code = &mut state.code;
    if code.docs.is_empty() { return false; }
    if code.close || code.reload {
        match name {
            "CodeCancel" => code.activate(code.active),
            "CodeSave" => save(state),
            "CodeDiscard" => discard(state),
            _ => {}
        }
        focus(state);
        return true;
    }
    let index = |prefix| name.strip_prefix(prefix).and_then(|n| n.parse::<usize>().ok());
    if let Some(i) = index("CodeCompletion_") {
        if code.items.get(i).is_some_and(|item| item.model) { state.agent.ui.code.context.clear(); }
        code.accept(i);
    }
    else {
        code.items.clear();
        match name {
            "CodeBody" | "CodeScroll" => {
                code.field = Field::Body;
                let scroll = name == "CodeScroll";
                code.drag = Some(scroll);
                pointer(code, tree, xy, scroll, extend);
                if double && !scroll && let Some(doc) = code.current() { doc.buffer.select_word(); }
            }
            "CodeTabPrev" | "CodeTabNext" => code.cycle(name == "CodeTabPrev"),
            "CodeSave" => save(state),
            "CodeClose" | "CodeReload" => request_close(state, name == "CodeReload"),
            "CodeCopilot" => { assistant::attach(state); return true; }
            "CodeExternal" => {
                let path = code.docs[code.active].path.clone();
                let project = state.project_root.clone();
                crate::asset_db::file_actions::edit(state, &path, |file| crate::script_debug_ui::edit_project_text_file(&project, file));
            }
            "CodeFind" if code.search => code.search_field(Field::Body),
            "CodeFind" | "CodeFindInput" => code.search_field(Field::Find),
            "CodeReplaceInput" => code.search_field(Field::Replace),
            "CodeGoInput" => code.search_field(Field::Go),
            "CodeGo" => code.go(),
            "CodeNext" | "CodePrev" => code.find(name == "CodePrev"),
            "CodeReplaceOne" | "CodeReplaceAll" => code.replace(name == "CodeReplaceAll"),
            "CodeDismiss" => code.search_field(Field::Body),
            _ => {
                if let Some(i) = index("CodeTabClose_") { close_tab(state, i); }
                else if let Some(i) = index("CodeTab_") { code.activate(i); }
                else { return false; }
            },
        }
    }
    focus(state);
    true
}

fn pointer(code: &mut Workspace, tree: &UiTree, [x, y]: [f32; 2], scroll: bool, extend: bool) {
    let Some(rect) = find_named_rect(tree, if scroll { "CodeScroll" } else { "CodeBody" }) else { return };
    let rows = code.viewport.get().0.max(1);
    let Some(doc) = code.current() else { return };
    let count = doc.buffer.line_count();
    if scroll {
        doc.top = scroll_position(rect.height, y - rect.y, rows, count);
    } else {
        let row = doc.top.saturating_add_signed(((y - rect.y) / panel::LINE).floor() as isize).min(count - 1);
        let col = doc.left.saturating_add_signed(((x - rect.x) / panel::cell()).round() as isize);
        doc.buffer.set(doc.buffer.offset(row, col), extend);
        code.reveal();
    }
}

fn scroll_position(height: f32, y: f32, rows: usize, count: usize) -> usize {
    let thumb = (height * rows as f32 / count as f32).clamp(18.0_f32.min(height), height);
    let ratio = ((y - thumb * 0.5) / (height - thumb).max(1.0)).clamp(0.0, 1.0);
    (ratio * count.saturating_sub(rows) as f32).round() as usize
}

fn review_pointer(state: &mut EditorState, tree: &UiTree, y: f32) {
    let rows = state.code.viewport.get().0.max(1);
    if let Some(rect) = find_named_rect(tree, "CodeScroll") && let Some(change) = assistant::current_mut(state) {
        change.top = scroll_position(rect.height, y - rect.y, rows, change.diff.rows.len());
    }
}

pub(crate) fn motion(state: &mut EditorState, tree: Option<&UiTree>, xy: [f32; 2]) -> bool {
    if state.agent.ui.code.dragging_prompt {
        if state.focused_input == FocusedInput::AgentPrompt && state.dock.is_tab_active("copilot")
            && let Some(byte) = tree.and_then(|t| crate::agent_panel::prompt_hit(t, state, xy)) {
            assistant::place_prompt(state, byte, true, false);
            return true;
        }
        release(state);
    }
    let Some(scroll) = state.code.drag else { return false };
    if !focused(state) || tree.is_none() { release(state); return false; }
    if state.code.review.is_some() { review_pointer(state, tree.unwrap(), xy[1]); }
    else { pointer(&mut state.code, tree.unwrap(), xy, scroll, true); }
    true
}

pub(crate) fn release(state: &mut EditorState) { state.code.drag = None; state.agent.ui.code.dragging_prompt = false; }

pub(crate) fn wheel(state: &mut EditorState, tree: &UiTree, [x, y]: [f32; 2], dx: f32, dy: f32, shift: bool) -> bool {
    if state.open_menu != OpenMenu::None || !state.dock.is_tab_active("code_editor") { return false; }
    if find_named_rect(tree, "CodeExplorer").is_some_and(|rect| rect.contains(x, y)) {
        if !shift && !state.code.close && !state.code.reload { state.code.explorer.wheel(dy); }
        return true;
    }
    if state.code.docs.is_empty() { return false; }
    if state.code.review.is_some() {
        let Some(body) = find_named_rect(tree, "CodeReviewBody").filter(|r| r.contains(x, y)) else { return false };
        let size = state.code.viewport.get();
        if let Some(change) = assistant::current_mut(state) {
            change.scroll(if shift { 0 } else { (-dy * 3.0).round() as isize }, (-(dx + if shift { dy } else { 0.0 }) * 5.0).round() as isize, size);
            if !shift && dy != 0.0 && !find_named_rect(tree, "CodeScroll").is_some_and(|r| r.contains(x, y)) {
                let row = change.top + ((y - body.y) / panel::LINE) as usize;
                state.hovered = change.diff.hunk_at(row).map_or_else(|| "CodeReviewBody".into(), |i| format!("CodeHunk_{}_{i}", change.id));
            }
        }
        return true;
    }
    if !["CodeBody", "CodeScroll"].iter().any(|id| find_named_rect(tree, id).is_some_and(|rect| rect.contains(x, y))) { return false; }
    let code = &mut state.code;
    code.items.clear();
    let (rows, _) = code.viewport.get();
    let doc = &mut code.docs[code.active];
    if !shift { doc.top = doc.top.saturating_add_signed((-dy * 3.0).round() as isize).min(doc.buffer.line_count().saturating_sub(rows.max(1))); }
    if dx != 0.0 || shift {
        doc.left = doc.left.saturating_add_signed((-(dx + if shift { dy } else { 0.0 }) * 5.0).round() as isize).min(doc.buffer.text.len());
    }
    true
}
