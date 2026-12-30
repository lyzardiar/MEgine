//! Native code chat. The dock supplies its own title bar, the standalone panel does not.
pub(crate) mod approval_keys;
mod composer;
mod history;
mod markdown;
mod menu;
mod messages;
mod prompt;
#[cfg(test)]
mod tests;

use crate::code_editor::assistant;
use crate::kit;
use crate::state::{EditorState, FocusedInput};
use crate::theme_ext::pk;
use me_agent::{AgentMode, ToolCallStatus, TurnRole};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, icons::lucide as ic};
use std::cell::Cell;

pub(crate) use prompt::{prompt_hit, prompt_layout};
pub(crate) use menu::{action, dismiss, show_context_picker};
pub(crate) const SESSIONS_PER_PAGE: usize = 3;

// Additional glyphs from the same embedded Lucide font as me_ui::icons.
const MESSAGE: char = '\u{e11a}';
const BOT: char = '\u{e1ba}';
const UP: char = '\u{e04e}';
const DOWN: char = '\u{e046}';
const LEFT: char = '\u{e072}';

#[derive(Default)]
pub(crate) struct PanelState {
    menu: Option<menu::Menu>,
    approval_focus: Option<(u64, approval_keys::Button)>,
    scroll_limit: Cell<usize>,
    prompt_width: Cell<f32>,
    prompt_scroll: Cell<f32>,
    context_page: Cell<usize>,
}

impl PanelState {
    pub(crate) fn dismiss(&mut self) -> bool { self.menu.take().is_some() }
}

pub(crate) fn scroll(state: &mut EditorState, delta_y: f32) -> bool {
    if !delta_y.is_finite() || delta_y == 0.0 || state.agent.show_sessions_drawer { return false; }
    let ui = &mut state.agent.ui;
    if ui.panel.menu.is_some() { return true; }
    let limit = ui.panel.scroll_limit.get();
    let delta = delta_y.abs().round().max(1.0) as usize;
    let current = ui.history_page.checked_sub(1).unwrap_or(limit).min(limit);
    let top = if delta_y > 0.0 { current.saturating_sub(delta) } else { current.saturating_add(delta).min(limit) };
    ui.history_page = if top == limit { 0 } else { top + 1 };
    true
}

#[cfg(test)]
pub fn build_chat_panel(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    build(tree, state, w, h, true)
}

pub(crate) fn build_docked_chat_panel(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    build(tree, state, w, h, false)
}

fn build(tree: &mut UiTree, state: &EditorState, w: f32, h: f32, standalone: bool) -> UiNodeId {
    let side = if w < 210.0 { 4.0 } else { 9.0 };
    let width = (w - side * 2.0).floor().max(1.0);
    let body = tree.spawn("AgentChatPanel", WidgetKind::Panel, UiStyle {
        width: Some(w), height: Some(h), clip_children: true, fill_color: pk::TITLE, corner_radius: 0.0,
        pad: Some([side, 0.0, side, 0.0]), gap: 0.0, flex_shrink: 0.0, ..Default::default()
    });
    let ui = &state.agent.ui;
    ui.panel.scroll_limit.set(0);
    let header = if standalone {
        let header = row(tree, body, "AgentPanelHeader", 28.0);
        let title = kit::text_grow(tree, "AgentPanelTitle", "Chat", 12.5, pk::HI, FontKind::SansSemibold);
        tree.add_child(header, title);
        icon(tree, state, header, "AgentPanelNewChatBtn", ic::PLUS, "New chat", !state.agent_busy());
        icon(tree, state, header, "AgentPanelHistoryBtn", if state.agent.show_sessions_drawer { ic::ARROW_LEFT } else { ic::HISTORY },
            if state.agent.show_sessions_drawer { "Back to chat" } else { "Chat history" }, true);
        28.0
    } else { 0.0 };
    let height = (h - header).floor().max(0.0);
    if state.agent.show_sessions_drawer {
        history::drawer(tree, state, body, width, height);
        return body;
    }
    let layout = composer::Layout::new(state, width, height);
    messages::build(tree, state, body, width, layout.messages);
    if layout.files > 0 { history::changed_files(tree, state, body, width, layout.files); }
    let bottom = h - layout.bottom_bar;
    layout.build(tree, state, body);
    if let Some(menu) = ui.panel.menu { menu.build(tree, state, body, side, width, bottom); }
    body
}

fn row(tree: &mut UiTree, parent: UiNodeId, id: &str, height: f32) -> UiNodeId {
    let node = kit::row(tree, id, height, 2.0, [0.0; 2]);
    tree.add_child(parent, node);
    node
}

fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, value: &str, color: [f32; 4]) {
    let node = kit::text(tree, id, value, 12.0, color, FontKind::Sans, None);
    tree.add_child(parent, node);
}

fn enable(tree: &mut UiTree, node: UiNodeId, title: &str, enabled: bool) {
    let node = tree.get_mut(node).unwrap();
    node.accessible_label = Some(title.into());
    node.style.clip_children = true;
    if !enabled {
        node.kind = WidgetKind::Panel;
        node.style.fill_color = pk::CLEAR;
        node.style.hit_test_transparent = true;
    }
}

fn icon(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, glyph: char, title: &str, enabled: bool) -> UiNodeId {
    let node = kit::icon_btn(tree, state, id, glyph, 22.0, 14.0, false, if enabled { pk::TEXT } else { pk::DIM });
    enable(tree, node, title, enabled);
    tree.add_child(parent, node);
    node
}

fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, title: &str, enabled: bool) -> UiNodeId {
    let node = kit::text_btn(tree, state, id, None, title, false, 22.0, false, false, if enabled { pk::HI } else { pk::DIM });
    enable(tree, node, title, enabled);
    tree.add_child(parent, node);
    node
}

fn fill_row(tree: &mut UiTree, id: UiNodeId) {
    let style = &mut tree.get_mut(id).unwrap().style;
    style.flex_grow = 1.0;
    style.flex_shrink = 2.0;
    style.width = Some(0.0);
}

pub(crate) fn chip_action_id(session: &str, index: usize, item: &me_agent::ContextAttachment) -> String {
    let key = blake3::hash(format!("{item:?}").as_bytes());
    format!("AgentChip_{session}@{index}@{key}")
}
