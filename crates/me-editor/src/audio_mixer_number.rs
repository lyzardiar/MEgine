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

    pub fn edit(&mut self, input: &EditorKeyInput<'_>) {
        match input.code {
            Some(KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End) => {
                self.cursor = match input.code {
                    Some(KeyCode::Home) => 0,
                    Some(KeyCode::End) => self.text.len(),
                    Some(KeyCode::ArrowLeft) => if self.select_all { 0 } else { self.cursor.saturating_sub(1) },
                    _ => if self.select_all { self.text.len() } else { (self.cursor + 1).min(self.text.len()) },
                };
                self.select_all = false;
            }
            Some(KeyCode::Backspace | KeyCode::Delete) => {
                if self.select_all { self.clear_selection(); }
                else if input.code == Some(KeyCode::Backspace) && self.cursor > 0 { self.cursor -= 1; self.text.remove(self.cursor); }
                else if input.code == Some(KeyCode::Delete) && self.cursor < self.text.len() { self.text.remove(self.cursor); }
            }
            _ => if let Some(text) = input.text {
                if self.select_all { self.clear_selection(); }
                for ch in text.chars().filter(|ch| ch.is_ascii() && !ch.is_ascii_control()).take(32usize.saturating_sub(self.text.len())) {
                    self.text.insert(self.cursor, ch); self.cursor += 1;
                }
            },
        }
    }

    fn clear_selection(&mut self) { self.text.clear(); self.cursor = 0; self.select_all = false; }
}
