//! Theme design tokens, O(1) 100k-row `VirtualListState`, and interactive event routing (pointer/keyboard/IME).

use crate::tree::{UiNodeId, UiTree, WidgetKind};
use me_platform::{InputState, KeyCode, MouseButton};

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
    FocusGained(UiNodeId),
    FocusLost(UiNodeId),
}

#[derive(Default)]
pub struct UiInputRouter {
    pub hovered: Option<UiNodeId>,
    pub focused: Option<UiNodeId>,
    pub active_press: Option<UiNodeId>,
}

fn slider_value_at_x(cursor_x: f32, rect_x: f32, rect_w: f32, min: f32, max: f32) -> f32 {
    if rect_w <= 0.0 || !min.is_finite() || !max.is_finite() || max <= min {
        return min;
    }
    let t = ((cursor_x - rect_x) / rect_w).clamp(0.0, 1.0);
    min + t * (max - min)
}

impl UiInputRouter {
    pub fn process(&mut self, tree: &mut UiTree, input: &InputState) -> Vec<UiEvent> {
        let mut events = Vec::new();
        let prev_hovered = self.hovered;
        let hit = tree.hit_test(input.cursor_position.x, input.cursor_position.y);
        self.hovered = hit;

        if prev_hovered != hit {
            if let Some(old) = prev_hovered
                && matches!(tree.get(old).map(|n| &n.kind), Some(WidgetKind::Button { .. }))
                && let Some(node) = tree.get_mut(old)
                && let WidgetKind::Button { hovered, pressed, .. } = &mut node.kind
            {
                *hovered = false;
                *pressed = false;
            }
            if let Some(new_id) = hit
                && matches!(tree.get(new_id).map(|n| &n.kind), Some(WidgetKind::Button { .. }))
                && let Some(node) = tree.get_mut(new_id)
                && let WidgetKind::Button { hovered, pressed, .. } = &mut node.kind
            {
                *hovered = true;
                *pressed = self.active_press == Some(new_id) && input.is_mouse_down(MouseButton::Left);
            }
        }

        if input.is_mouse_just_pressed(MouseButton::Left) {
            if self.focused != hit {
                if let Some(old) = self.focused.take() {
                    if matches!(tree.get(old).map(|n| &n.kind), Some(WidgetKind::TextInput { .. }))
                        && let Some(node) = tree.get_mut(old)
                        && let WidgetKind::TextInput { focused, ime_preedit, .. } = &mut node.kind
                    {
                        *focused = false;
                        ime_preedit.clear();
                    }
                    events.push(UiEvent::FocusLost(old));
                }
                self.focused = hit;
                if let Some(new_id) = hit {
                    if matches!(tree.get(new_id).map(|n| &n.kind), Some(WidgetKind::TextInput { .. }))
                        && let Some(node) = tree.get_mut(new_id)
                        && let WidgetKind::TextInput { focused, .. } = &mut node.kind
                    {
                        *focused = true;
                    }
                    events.push(UiEvent::FocusGained(new_id));
                }
            }
            self.active_press = hit;
            if let Some(id) = hit {
                match tree.get(id).map(|n| &n.kind) {
                    Some(WidgetKind::Button { .. }) => {
                        if let Some(node) = tree.get_mut(id)
                            && let WidgetKind::Button { pressed, .. } = &mut node.kind
                        {
                            *pressed = true;
                        }
                    }
                    Some(WidgetKind::Toggle { .. }) => {
                        if let Some(node) = tree.get_mut(id)
                            && let WidgetKind::Toggle { checked, .. } = &mut node.kind
                        {
                            *checked = !*checked;
                            events.push(UiEvent::Toggled(id, *checked));
                        }
                    }
                    Some(WidgetKind::Slider { .. }) => {
                        if let Some(node) = tree.get_mut(id) {
                            let rect = node.computed_rect;
                            if let WidgetKind::Slider { value, min, max, .. } = &mut node.kind {
                                let next = slider_value_at_x(input.cursor_position.x, rect.x, rect.width, *min, *max);
                                if (next - *value).abs() > f32::EPSILON {
                                    *value = next;
                                    events.push(UiEvent::SliderChanged(id, next));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        } else if input.is_mouse_down(MouseButton::Left)
            && let Some(active) = self.active_press
            && matches!(tree.get(active).map(|n| &n.kind), Some(WidgetKind::Slider { .. }))
            && let Some(node) = tree.get_mut(active)
        {
            let rect = node.computed_rect;
            if let WidgetKind::Slider { value, min, max, .. } = &mut node.kind {
                let next = slider_value_at_x(input.cursor_position.x, rect.x, rect.width, *min, *max);
                if (next - *value).abs() > f32::EPSILON {
                    *value = next;
                    events.push(UiEvent::SliderChanged(active, next));
                }
            }
        }

        if input.is_mouse_just_released(MouseButton::Left)
            && let Some(pressed_id) = self.active_press.take()
            && matches!(tree.get(pressed_id).map(|n| &n.kind), Some(WidgetKind::Button { .. }))
        {
            if let Some(node) = tree.get_mut(pressed_id)
                && let WidgetKind::Button { pressed, .. } = &mut node.kind
            {
                *pressed = false;
            }
            if hit == Some(pressed_id) {
                events.push(UiEvent::Clicked(pressed_id));
            }
        } else if !input.is_mouse_down(MouseButton::Left)
            && let Some(stale_id) = self.active_press.take()
            && let Some(node) = tree.get_mut(stale_id)
            && let WidgetKind::Button { pressed, .. } = &mut node.kind
        {
            *pressed = false;
        }

        // Route typed characters, Backspace, and IME composition/commit straight into focused TextInput.
        if let Some(fid) = self.focused
            && let Some(WidgetKind::TextInput { ime_preedit, .. }) = tree.get(fid).map(|n| &n.kind)
        {
            let backspace = input.is_key_just_pressed(KeyCode::Backspace) && input.ime.preedit.is_empty();
            let needs_mut = *ime_preedit != input.ime.preedit
                || !input.ime.committed.is_empty()
                || !input.typed_chars.is_empty()
                || backspace;
            if needs_mut
                && let Some(node) = tree.get_mut(fid)
                && let WidgetKind::TextInput { value, ime_preedit, .. } = &mut node.kind
            {
                if *ime_preedit != input.ime.preedit {
                    ime_preedit.clone_from(&input.ime.preedit);
                }
                let mut changed = false;
                if backspace && value.pop().is_some() {
                    changed = true;
                }
                if !input.ime.committed.is_empty() {
                    value.push_str(&input.ime.committed);
                    changed = true;
                }
                for ch in input.typed_chars.chars() {
                    if !ch.is_control() {
                        value.push(ch);
                        changed = true;
                    }
                }
                if changed {
                    events.push(UiEvent::TextChanged(fid, value.clone()));
                }
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{FlexDir, UiStyle};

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

    #[test]
    fn router_handles_single_focus_button_click_slider_drag_and_backspace() {
        let mut tree = UiTree::new();
        let root = tree.spawn("root", WidgetKind::Panel, UiStyle {
            direction: FlexDir::Column, width: Some(200.0), height: Some(200.0), gap: 0.0,
            ..Default::default()
        });
        let btn = tree.spawn("btn", WidgetKind::Button { label: "OK".into(), hovered: false, pressed: false }, UiStyle {
            width: Some(100.0), height: Some(30.0), ..Default::default()
        });
        let slider = tree.spawn("slider", WidgetKind::Slider { label: "S".into(), value: 0.0, min: 0.0, max: 10.0 }, UiStyle {
            width: Some(100.0), height: Some(20.0), ..Default::default()
        });
        let in1 = tree.spawn("in1", WidgetKind::TextInput { value: "hi".into(), placeholder: "".into(), focused: false, ime_preedit: "".into() }, UiStyle {
            width: Some(100.0), height: Some(24.0), ..Default::default()
        });
        let in2 = tree.spawn("in2", WidgetKind::TextInput { value: "".into(), placeholder: "".into(), focused: false, ime_preedit: "".into() }, UiStyle {
            width: Some(100.0), height: Some(24.0), ..Default::default()
        });
        for c in [btn, slider, in1, in2] { tree.add_child(root, c); }
        tree.set_root(root);
        tree.compute_layout(200.0, 200.0);

        let mut router = UiInputRouter::default();
        let mut input = InputState::default();

        // Hover and click button (fires on release inside button).
        input.cursor_position = me_base::Vec2::new(10.0, 10.0);
        router.process(&mut tree, &input);
        assert!(matches!(tree.get(btn).unwrap().kind, WidgetKind::Button { hovered: true, pressed: false, .. }));
        input.set_mouse_button(MouseButton::Left, true);
        let ev = router.process(&mut tree, &input);
        assert!(!ev.iter().any(|e| matches!(e, UiEvent::Clicked(_))));
        assert!(matches!(tree.get(btn).unwrap().kind, WidgetKind::Button { pressed: true, .. }));
        input.begin_frame();
        input.set_mouse_button(MouseButton::Left, false);
        let ev = router.process(&mut tree, &input);
        assert!(ev.contains(&UiEvent::Clicked(btn)));

        // Slider press and drag.
        input.begin_frame();
        input.cursor_position = me_base::Vec2::new(50.0, 40.0);
        input.set_mouse_button(MouseButton::Left, true);
        let ev = router.process(&mut tree, &input);
        assert!(ev.contains(&UiEvent::SliderChanged(slider, 5.0)));
        input.begin_frame();
        input.cursor_position = me_base::Vec2::new(80.0, 40.0);
        let ev = router.process(&mut tree, &input);
        assert!(ev.contains(&UiEvent::SliderChanged(slider, 8.0)));
        input.begin_frame();
        input.set_mouse_button(MouseButton::Left, false);
        router.process(&mut tree, &input);

        // Single-focus switch between TextInputs and Backspace handling.
        input.begin_frame();
        input.cursor_position = me_base::Vec2::new(10.0, 60.0);
        input.set_mouse_button(MouseButton::Left, true);
        let ev = router.process(&mut tree, &input);
        assert!(ev.contains(&UiEvent::FocusGained(in1)));
        assert!(matches!(tree.get(in1).unwrap().kind, WidgetKind::TextInput { focused: true, .. }));
        input.begin_frame();
        input.set_mouse_button(MouseButton::Left, false);
        input.set_key(KeyCode::Backspace, true);
        let ev = router.process(&mut tree, &input);
        assert!(ev.contains(&UiEvent::TextChanged(in1, "h".into())));

        input.begin_frame();
        input.cursor_position = me_base::Vec2::new(10.0, 84.0);
        input.set_mouse_button(MouseButton::Left, true);
        let ev = router.process(&mut tree, &input);
        assert!(ev.contains(&UiEvent::FocusLost(in1)));
        assert!(ev.contains(&UiEvent::FocusGained(in2)));
        assert!(matches!(tree.get(in1).unwrap().kind, WidgetKind::TextInput { focused: false, .. }));
        assert!(matches!(tree.get(in2).unwrap().kind, WidgetKind::TextInput { focused: true, .. }));
    }
}
