//! Shared parent-attaching, text-wrapping, and compact inspector UI builders re-exported from `kit`.

use super::{hline, row, text, text_btn, text_grow, measure};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

/// Spawns a horizontal row via [`row`] and attaches it to `parent`.
pub fn row_in(tree: &mut UiTree, parent: UiNodeId, name: impl Into<String>, h: f32, gap: f32, pad_lr: [f32; 2]) -> UiNodeId {
    let node = row(tree, name, h, gap, pad_lr);
    tree.add_child(parent, node);
    node
}

/// Spawns a single-line text label via [`text`] and attaches it to `parent`.
#[allow(clippy::too_many_arguments)]
pub fn text_in(tree: &mut UiTree, parent: UiNodeId, name: impl Into<String>, s: &str, size: f32, color: [f32; 4], font: FontKind, w: Option<f32>) -> UiNodeId {
    let node = text(tree, name, s, size, color, font, w);
    tree.add_child(parent, node);
    node
}

/// Spawns a growing single-line text label via [`text_grow`] and attaches it to `parent`.
pub fn text_grow_in(tree: &mut UiTree, parent: UiNodeId, name: impl Into<String>, s: &str, size: f32, color: [f32; 4], font: FontKind) -> UiNodeId {
    let node = text_grow(tree, name, s, size, color, font);
    tree.add_child(parent, node);
    node
}

/// Spawns a text button via [`text_btn`] and attaches it to `parent`.
#[allow(clippy::too_many_arguments)]
pub fn text_btn_in(
    tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, lead: Option<char>,
    label: &str, chevron: bool, h: f32, bordered: bool, active: bool, color: [f32; 4],
) -> UiNodeId {
    let node = text_btn(tree, state, id, lead, label, chevron, h, bordered, active, color);
    tree.add_child(parent, node);
    node
}

/// Spawns a 1px horizontal hairline via [`hline`] and attaches it to `parent`.
pub fn hline_in(tree: &mut UiTree, parent: UiNodeId, name: impl Into<String>) -> UiNodeId {
    let node = hline(tree, name);
    tree.add_child(parent, node);
    node
}

/// Spawns a panel with `style` and attaches it to `parent`.
pub fn panel_in(tree: &mut UiTree, parent: UiNodeId, id: impl Into<String>, style: UiStyle) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Panel, style);
    tree.add_child(parent, node);
    node
}

/// Spawns a non-shrinking column panel and attaches it to `parent`.
pub fn column_in(tree: &mut UiTree, parent: UiNodeId, id: impl Into<String>, width: Option<f32>, gap: f32) -> UiNodeId {
    panel_in(tree, parent, id, UiStyle { direction: FlexDir::Column, width, gap, flex_shrink: 0.0, ..Default::default() })
}

/// Spawns the `Track`, `Fill`, and `Handle` parts for a horizontal slider inside `parent`.
#[allow(clippy::too_many_arguments)]
pub fn bar_slider_parts(
    tree: &mut UiTree, parent: UiNodeId, id: &str, w: f32, t: f32,
    track_color: [f32; 4], show_fill: bool, transparent: bool,
) {
    let parts = [
        ("Track", [0.0, 7.0, w, 4.0], track_color, 0.0),
        ("Fill", [0.0, 7.0, w * t, 4.0], pk::PINK, 0.0),
        ("Handle", [(w - 12.0).max(0.0) * t, 3.0, 12.0, 12.0], pk::HI, 6.0),
    ];
    for (name, [x, y, width, height], fill_color, corner_radius) in parts {
        if !show_fill && name != "Track" { continue; }
        panel_in(tree, parent, format!("{id}::{name}"), UiStyle {
            absolute_pos: Some([x, y]), width: Some(width), height: Some(height),
            fill_color, corner_radius, hit_test_transparent: transparent, ..Default::default()
        });
    }
}

/// Wraps `value` into lines fitting within `width` at `(size, font)`.
/// Splits oversized words across character boundaries so every line stays bounded.
pub fn wrap_lines(value: &str, width: f32, size: f32, font: FontKind) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in value.split_whitespace() {
        if !line.is_empty() {
            let joined = format!("{line} {word}");
            if measure(&joined, size, font) <= width {
                line = joined;
                continue;
            }
            lines.push(std::mem::take(&mut line));
        }
        if measure(word, size, font) <= width {
            line.push_str(word);
            continue;
        }
        for ch in word.chars() {
            line.push(ch);
            if line.len() > ch.len_utf8() && measure(&line, size, font) > width {
                line.pop();
                lines.push(std::mem::take(&mut line));
                line.push(ch);
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Turns a node into a non-interactive `WidgetKind::Panel`.
pub fn disable_kind(tree: &mut UiTree, node: UiNodeId) {
    tree.get_mut(node).unwrap().kind = WidgetKind::Panel;
}

/// Turns a node into a hit-test-transparent `Panel`, optionally updating direct children.
pub fn set_disabled_panel(tree: &mut UiTree, node: UiNodeId, children_transparent: bool) {
    let n = tree.get_mut(node).unwrap();
    n.kind = WidgetKind::Panel;
    n.style.hit_test_transparent = true;
    if children_transparent {
        let children = n.children.clone();
        for child in children {
            if let Some(child) = tree.get_mut(child) {
                child.style.hit_test_transparent = true;
            }
        }
    }
}

/// Spawns a compact inspector section body and returns `(body, available_width)`.
pub fn compact_section(tree: &mut UiTree, parent: UiNodeId, id: &str) -> (UiNodeId, f32) {
    let body = crate::insp_widgets::section_body(tree, id);
    tree.add_child(parent, body);
    let width = crate::insp_widgets::inspector_available_width(tree, body);
    crate::insp_widgets::compact_inspector_section(tree, body, width);
    (body, width)
}

/// Maps `ArrowLeft`/`ArrowRight`/`Home`/`End` to the matching `TextMove` direction.
pub fn text_move_from_key(code: winit::keyboard::KeyCode) -> Option<me_ui::text_edit::TextMove> {
    use me_ui::text_edit::TextMove;
    use winit::keyboard::KeyCode;
    match code {
        KeyCode::ArrowLeft => Some(TextMove::Left),
        KeyCode::ArrowRight => Some(TextMove::Right),
        KeyCode::Home => Some(TextMove::Home),
        KeyCode::End => Some(TextMove::End),
        _ => None,
    }
}
