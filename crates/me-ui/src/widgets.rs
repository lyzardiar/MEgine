//! Theme design tokens, O(1) 100k-row `VirtualListState`, and interactive event routing (pointer/keyboard/IME).

use crate::tree::{UiNodeId, UiTree, WidgetKind};
use me_platform::{InputState, MouseButton};

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub bg_canvas: [f32; 4],
    pub bg_panel: [f32; 4],
    pub bg_surface: [f32; 4],
    pub border: [f32; 4],
    pub accent: [f32; 4],
    pub text_primary: [f32; 4],
    pub text_muted: [f32; 4],
    pub corner_radius: f32,
}

impl Default for Theme {
    fn default() -> Self {
        // Obsidian + Cobalt modern dark IDE theme
        Self {
            bg_canvas: [0.05, 0.055, 0.07, 1.0],
            bg_panel: [0.085, 0.095, 0.115, 1.0],
            bg_surface: [0.125, 0.14, 0.17, 1.0],
            border: [0.22, 0.25, 0.31, 1.0],
            accent: [0.28, 0.56, 0.98, 1.0],
            text_primary: [0.93, 0.95, 0.98, 1.0],
            text_muted: [0.58, 0.63, 0.72, 1.0],
            corner_radius: 8.0,
        }
    }
}

/// O(1) visible-window virtual list (renders only visible rows out of 100,000+ entries).
#[derive(Clone, Copy, Debug)]
pub struct VirtualListState {
    pub total_items: usize,
    pub row_height: f32,
    pub scroll_y: f32,
    pub viewport_height: f32,
}

impl VirtualListState {
    pub fn visible_range(&self) -> std::ops::Range<usize> {
        if self.total_items == 0 || self.row_height <= 1.0 {
            return 0..0;
        }
        let max_scroll = (self.total_items as f32 * self.row_height - self.viewport_height).max(0.0);
        let y = self.scroll_y.clamp(0.0, max_scroll);
        let start = (y / self.row_height).floor() as usize;
        let visible_count = (self.viewport_height / self.row_height).ceil() as usize + 2;
        let end = (start + visible_count).min(self.total_items);
        start..end
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum UiEvent {
    Clicked(UiNodeId),
    Toggled(UiNodeId, bool),
    TextChanged(UiNodeId, String),
    SliderChanged(UiNodeId, f32),
}

#[derive(Default)]
pub struct UiInputRouter {
    pub hovered: Option<UiNodeId>,
    pub focused: Option<UiNodeId>,
    pub active_press: Option<UiNodeId>,
}

impl UiInputRouter {
    pub fn process(&mut self, tree: &mut UiTree, input: &InputState) -> Vec<UiEvent> {
        let mut events = Vec::new();
        let hit = tree.hit_test(input.cursor_position.x, input.cursor_position.y);
        self.hovered = hit;

        if input.is_mouse_just_pressed(MouseButton::Left) {
            self.active_press = hit;
            self.focused = hit;
            if let Some(id) = hit
                && let Some(node) = tree.get_mut(id)
            {
                match &mut node.kind {
                    WidgetKind::Button { .. } => events.push(UiEvent::Clicked(id)),
                    WidgetKind::Toggle { checked, .. } => {
                        *checked = !*checked;
                        events.push(UiEvent::Toggled(id, *checked));
                    }
                    WidgetKind::TextInput { focused, .. } => {
                        *focused = true;
                    }
                    _ => {}
                }
            }
        }

        // Route typed characters and Windows IME composition/commit straight into focused TextInput.
        if let Some(fid) = self.focused
            && let Some(node) = tree.get_mut(fid)
            && let WidgetKind::TextInput {
                value, ime_preedit, ..
            } = &mut node.kind
        {
            *ime_preedit = input.ime.preedit.clone();
            let mut changed = false;
            if !input.ime.committed.is_empty() {
                value.push_str(&input.ime.committed);
                changed = true;
            }
            if !input.typed_chars.is_empty() {
                value.push_str(&input.typed_chars);
                changed = true;
            }
            if changed {
                events.push(UiEvent::TextChanged(fid, value.clone()));
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_list_100k_rows_slices_o1() {
        let vl = VirtualListState {
            total_items: 100_000,
            row_height: 24.0,
            scroll_y: 240_000.0,
            viewport_height: 480.0,
        };
        let range = vl.visible_range();
        assert_eq!(range.start, 10_000);
        assert!(range.len() <= 22);
    }
}
