//! Text editing for Mixer insert parameters.

use crate::keyboard::EditorKeyInput;
use winit::keyboard::KeyCode;

pub(super) struct Draft { text: String, cursor: usize, select_all: bool, pub invalid: bool }

impl Draft {
    pub fn new(text: String, select_all: bool) -> Self { Self { cursor: text.len(), text, select_all, invalid: false } }
    pub fn text(&self) -> &str { &self.text }
    pub fn display(&self) -> String {
        if self.select_all { self.text.clone() } else { format!("{}▏{}", &self.text[..self.cursor], &self.text[self.cursor..]) }
    }

    pub fn display_fitting(&self, fits: impl Fn(&str) -> bool) -> String {
        let caret = if self.select_all { "" } else { "▏" };
        let cursor = if self.select_all { 0 } else { self.cursor };
        let mut visible = caret.to_owned();
        let render_char = |ch: char| if ch.is_whitespace() { ' ' } else if ch.is_control() { '�' } else { ch };
        let mut right = self.text[cursor..].chars().map(render_char).peekable();
        // Keep the character immediately after the caret visible when there is room.
        if let Some(&ch) = right.peek() {
            visible.push(ch);
            if fits(&visible) { right.next(); } else { visible.pop(); }
        }
        for ch in self.text[..cursor].chars().rev().map(render_char) {
            visible.insert(0, ch);
            if !fits(&visible) { visible.remove(0); break; }
        }
        for ch in right {
            visible.push(ch);
            if !fits(&visible) { visible.pop(); break; }
        }
        visible
    }

    pub fn edit(&mut self, input: &EditorKeyInput<'_>) { self.edit_with_limit(input, Some(32)); }

    pub fn edit_unbounded(&mut self, input: &EditorKeyInput<'_>) { self.edit_with_limit(input, None); }

    fn edit_with_limit(&mut self, input: &EditorKeyInput<'_>, limit: Option<usize>) {
        match input.code {
            Some(KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End) => {
                self.cursor = match input.code {
                    Some(KeyCode::Home) => 0,
                    Some(KeyCode::End) => self.text.len(),
                    Some(KeyCode::ArrowLeft) => if self.select_all { 0 } else { self.previous_cursor() },
                    _ => if self.select_all { self.text.len() } else { self.cursor + self.text[self.cursor..].chars().next().map_or(0, char::len_utf8) },
                };
                self.select_all = false;
            }
            Some(KeyCode::Backspace | KeyCode::Delete) => {
                if self.select_all { self.clear_selection(); }
                else if input.code == Some(KeyCode::Backspace) && self.cursor > 0 { self.cursor = self.previous_cursor(); self.text.remove(self.cursor); }
                else if input.code == Some(KeyCode::Delete) && self.cursor < self.text.len() { self.text.remove(self.cursor); }
            }
            _ => if let Some(text) = input.text {
                let available = limit.map_or(usize::MAX, |limit| limit.saturating_sub(if self.select_all { 0 } else { self.text.len() }));
                let typed: String = text.chars().filter(|ch| limit.is_none() || ch.is_ascii() && !ch.is_ascii_control()).take(available).collect();
                if typed.is_empty() { return; }
                if self.select_all { self.clear_selection(); }
                self.text.insert_str(self.cursor, &typed);
                self.cursor += typed.len();
            },
        }
    }

    fn previous_cursor(&self) -> usize { self.text[..self.cursor].char_indices().next_back().map_or(0, |(index, _)| index) }

    fn clear_selection(&mut self) { self.text.clear(); self.cursor = 0; self.select_all = false; }
}
