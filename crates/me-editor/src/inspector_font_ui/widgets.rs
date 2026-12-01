use crate::{kit, state::EditorState, theme_ext::pk};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(crate) fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4]) {
    let node = if tree.get(parent).is_some_and(|node| node.style.direction == FlexDir::Row) {
        kit::text_grow(tree, id, text, 11.0, color, FontKind::Sans)
    } else {
        tree.spawn(id, WidgetKind::Label { text: text.into(), font_size: 11.0 },
            UiStyle { height: Some(17.0), text_color: color, text_align_left: true, ellipsis: true, flex_shrink: 0.0, ..Default::default() })
    };
    tree.add_child(parent, node);
}

pub(crate) fn row(tree: &mut UiTree, parent: UiNodeId, id: &str, height: f32, gap: f32) -> UiNodeId {
    let row = kit::row(tree, id, height, gap, [0.0, 0.0]);
    tree.add_child(parent, row);
    row
}

pub(crate) fn button(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, text: &str, width: Option<f32>, enabled: bool, primary: bool) {
    let color = if !enabled { pk::DIM } else if primary { pk::PINK } else { pk::HI };
    let button = tree.spawn(id, if enabled { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel },
        UiStyle { width: width.or(Some(0.0)), height: Some(24.0), flex_grow: if width.is_none() { 1.0 } else { 0.0 }, flex_shrink: 0.0,
            direction: FlexDir::Row, align_items: Some(Align::Center), pad: Some([4.0, 0.0, 4.0, 0.0]), clip_children: true,
            corner_radius: 3.0, fill_color: if enabled && state.hovered == id { pk::HOVER } else { pk::INPUT },
            border_color: if state.font_ui.focus.as_deref() == Some(id) { pk::PINK } else { pk::INPUT_BORDER },
            border_width: if state.font_ui.focus.as_deref() == Some(id) { 1.5 } else { 1.0 }, ..Default::default() });
    if matches!(text, "⌖" | "↺") {
        let icon = kit::icon(tree, format!("{id}::ic"), if text == "⌖" { ic::CROSSHAIR } else { ic::ROTATE_CCW }, 12.0, color);
        tree.add_child(button, icon);
    } else {
        label(tree, button, &format!("{id}::lbl"), text, color);
    }
    tree.add_child(parent, button);
}

pub(crate) fn font_title(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str) {
    let row = row(tree, parent, id, 23.0, 5.0);
    let icon = kit::icon(tree, format!("{id}::ic"), '\u{e197}', 14.0, pk::IC_FONT);
    tree.add_child(row, icon);
    label(tree, row, &format!("{id}::lbl"), text, pk::HI);
}

pub(crate) fn card(tree: &mut UiTree, parent: UiNodeId, id: &str, color: [f32; 4], background: [f32; 4]) -> UiNodeId {
    let card = tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 4.0, padding: 7.0,
        fill_color: background, border_width: 1.0, border_color: color, corner_radius: 3.0, flex_shrink: 0.0, ..Default::default() });
    let stripe = tree.spawn(format!("{id}::stripe"), WidgetKind::Panel, UiStyle { width: Some(3.0), height: Some(20.0),
        absolute_pos: Some([0.0, 1.0]), corner_radius: 0.0, fill_color: color, hit_test_transparent: true, ..Default::default() });
    tree.add_child(card, stripe);
    tree.add_child(parent, card);
    card
}

pub(crate) const WARN_BG: [f32; 4] = [0.165, 0.129, 0.082, 1.0];
pub(crate) const ERROR_BG: [f32; 4] = [0.165, 0.086, 0.098, 1.0];
