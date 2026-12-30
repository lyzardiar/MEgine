//! The host edits UTF-8 byte offsets. me_ui lays out Unicode scalar positions.
use super::*;
use me_ui::{TextEditLayout, text_edit::{InputContentType, TextEdit, TextEditDisplay, TextEditOptions}};

const SIZE: f32 = 13.0;
const LINE: f32 = SIZE * 1.35;

fn layout(text: &str, width: f32) -> TextEditLayout {
    kit::edit_layout(text, SIZE, UiRect { x: 0.0, y: 0.0, width: width.max(16.0), height: LINE }, true)
}

pub(crate) fn prompt_layout(state: &EditorState) -> TextEditLayout {
    layout(&state.agent.draft, state.agent.ui.panel.prompt_width.get())
}

pub(crate) fn prompt_hit(tree: &UiTree, state: &EditorState, point: [f32; 2]) -> Option<usize> {
    if !point.into_iter().all(f32::is_finite) || !state.ime_preedit.is_empty() { return None; }
    let view = crate::controls_ctx::find_named_rect(tree, "AgentPromptInput")?;
    if state.agent.draft.is_empty() { return Some(0); }
    let y = point[1] - view.y + state.agent.ui.panel.prompt_scroll.get();
    let index = prompt_layout(state).hit_test([point[0] - view.x, y])?;
    let text = &state.agent.draft;
    Some(text.char_indices().nth(index).map_or(text.len(), |(byte, _)| byte))
}

fn display(state: &EditorState) -> TextEditDisplay {
    let text = &state.agent.draft;
    let (caret, anchor) = assistant::prompt_selection(state);
    let index = |byte: usize| text[..text.floor_char_boundary(byte.min(text.len()))].chars().count();
    let mut edit = TextEdit::new(index(anchor));
    edit.move_to(text, index(caret), true);
    if state.focused_input == FocusedInput::AgentPrompt && !state.ime_preedit.is_empty() {
        edit.set_preedit(&state.ime_preedit, None, TextEditOptions::default());
    }
    edit.display(text, InputContentType::Standard, true)
}

pub(super) struct Prompt {
    display: TextEditDisplay,
    layout: TextEditLayout,
    width: f32,
    content: f32,
}

impl Prompt {
    pub(super) fn new(state: &EditorState, width: f32) -> Self {
        state.agent.ui.panel.prompt_width.set(width);
        let display = display(state);
        let layout = layout(&display.text, width);
        let content = layout.lines().last().map_or(LINE, |line| line.top + line.height).ceil();
        Self { display, layout, width, content }
    }

    pub(super) fn preferred_height(&self) -> f32 { (self.content + 2.0).clamp(36.0, (LINE * 5.0).ceil()) }

    pub(super) fn build(self, tree: &mut UiTree, state: &EditorState, parent: UiNodeId, height: f32) {
        let focused = state.focused_input == FocusedInput::AgentPrompt;
        let view = UiRect { x: 0.0, y: 0.0, width: self.width, height };
        let scroll = &state.agent.ui.panel.prompt_scroll;
        let top = self.layout.vertical_scroll(self.display.caret, scroll.get(), view);
        scroll.set(top);
        let input = tree.spawn("AgentPromptInput", WidgetKind::Panel, UiStyle {
            height: Some(height), flex_shrink: 0.0, clip_children: true, ..Default::default()
        });
        let hint = if assistant::copilot_enabled(state) { "Chat with Copilot" }
            else if state.agent.ui.code.model.is_some() { "Type a message" } else { "Local command" };
        tree.get_mut(input).unwrap().accessible_label = Some(hint.into());
        tree.add_child(parent, input);
        let mark = |tree: &mut UiTree, id: &str, rect: UiRect, color| {
            if rect.y + rect.height <= top || rect.y >= top + height { return; }
            let mark = tree.spawn(format!("AgentPromptInput::{id}"), WidgetKind::Panel, UiStyle {
                absolute_pos: Some([rect.x.min(self.width - rect.width).max(0.0), rect.y - top]),
                width: Some(rect.width), height: Some(rect.height), corner_radius: 0.0,
                fill_color: color, hit_test_transparent: true, ..Default::default()
            });
            tree.add_child(input, mark);
        };
        if focused && !self.display.selection.is_empty() {
            for rect in self.layout.selection_rects(self.display.selection) { mark(tree, "selection", rect, pk::SEL); }
        }
        // The host supplies the caret and IME run, so suppress the widget’s built-in caret.
        let empty = self.display.text.is_empty();
        let draft = tree.spawn("AgentPromptInput::draft", WidgetKind::TextInput {
            value: self.display.text, placeholder: String::new(), focused: false, ime_preedit: String::new(),
        }, UiStyle {
            absolute_pos: Some([0.0, -top]), width: Some(self.width), height: Some(self.content), font_size: SIZE,
            text_color: pk::HI, text_align: TextAlign::Left, hit_test_transparent: true, ..Default::default()
        });
        tree.get_mut(draft).unwrap().accessible_label = Some(hint.into());
        tree.add_child(input, draft);
        if empty {
            let placeholder = kit::text(tree, "AgentPromptInput::hint", hint, SIZE, pk::MUTED, FontKind::Sans, Some(self.width));
            let style = &mut tree.get_mut(placeholder).unwrap().style;
            style.absolute_pos = Some([2.0, 0.0]);
            style.hit_test_transparent = true;
            tree.add_child(input, placeholder);
        }
        if focused {
            if !self.display.preedit.is_empty() {
                for rect in self.layout.preedit_underlines(self.display.preedit) { mark(tree, "preedit", rect, pk::ACCENT); }
            }
            let caret = self.layout.caret_rect(self.display.caret).unwrap_or(UiRect { x: 0.0, y: top, width: 1.0, height: LINE });
            mark(tree, "caret", caret, pk::HI);
        }
    }
}
