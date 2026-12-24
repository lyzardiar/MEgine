//! Entity Inspector metrics and neutral dark controls. Applied before layout so paint,
//! scrolling, keyboard focus and pointer routing all use the same geometry.
use crate::theme_ext::{hex, pk};
use me_ui::{FlexDir, FontKind, UiNodeId, UiTree, WidgetKind};

pub(crate) const SURFACE: [f32; 4] = hex(0x383838);
pub(crate) const HEADER: [f32; 4] = hex(0x414141);
const INPUT: [f32; 4] = hex(0x242424);
pub(crate) const EDGE: [f32; 4] = hex(0x202020);
const CAPTION: [f32; 4] = hex(0xC9C9C9);

pub(crate) fn label_width(width: f32) -> f32 {
    if width < 226.0 { 62.0 } else { (width * 0.38 - 10.0).clamp(76.0, 166.0) }
}

pub(crate) fn slider_columns(width: f32, inner: f32, number: f32, overridden: bool) -> (f32, f32) {
    let available = inner - number - 4.0 - if overridden { crate::inspector_panel::prefab::FIELD_REVERT_WIDTH + 4.0 } else { 0.0 };
    if width < 260.0 { return (available.max(0.0), inner); }
    let label = label_width(width);
    (label, (available - label - 4.0).max(20.0))
}

pub(crate) fn sections(tree: &mut UiTree, parent: UiNodeId, start: usize) {
    let width = crate::insp_widgets::inspector_available_width(tree, parent);
    let end = tree.get(parent).unwrap().children.len();
    for i in start..end {
        let id = tree.get(parent).unwrap().children[i];
        let node = tree.get(id).unwrap();
        if node.style.direction == FlexDir::Column {
            let mut style = node.style;
            if style.fill_color == pk::SIDE { style.fill_color = SURFACE; }
            if style.gap == 5.0 {
                style.gap = 2.0;
                if let Some([left, _, right, _]) = style.pad { style.pad = Some([left, 4.0, right, 6.0]); }
                tree.set_style(id, style);
            } else { tree.get_mut(id).unwrap().style.fill_color = style.fill_color; }
        }
        control(tree, id, width);
    }
}

fn control(tree: &mut UiTree, id: UiNodeId, width: f32) {
    let node = tree.get(id).unwrap();
    let count = node.children.len();
    let row = node.style.direction == FlexDir::Row;
    let picker = row && node.children.last().and_then(|child| tree.get(*child)).is_some_and(|child| child.name.ends_with("::chev"));
    let caption = node.children.first().copied().filter(|child| {
        let child = tree.get(*child).unwrap();
        row && matches!(node.kind, WidgetKind::Panel) && count >= 2 && matches!(child.kind, WidgetKind::Label { .. }) && child.style.width.is_some_and(|w| w >= 60.0) && child.style.flex_grow == 0.0 && child.style.flex_shrink > 0.0
            && (child.name.ends_with("::caption") || child.name.ends_with("::lbl") || child.name.ends_with("::Label"))
    });
    let mut style = node.style;
    let mut layout_changed = false;
    let header = row && node.children.first().and_then(|child| tree.get(*child)).is_some_and(|child| child.name.ends_with("::chev"));
    if header {
        style.fill_color = if style.fill_color == pk::CLEAR || style.fill_color == pk::INPUT { HEADER } else if style.fill_color == pk::HOVER { hex(0x505050) } else { style.fill_color };
        if style.height == Some(28.0) { style.height = Some(23.0); }
        style.gap = 4.0;
        style.pad = Some([3.0, 0.0, 4.0, 0.0]);
        layout_changed = true;
    } else if style.height == Some(1.0) && node.name.ends_with("::top") {
        style.fill_color = EDGE;
    }
    // Do not recolor user data such as a color field's fill, sprite preview or gradient.
    let mark = node.name.ends_with("::mark");
    let input = matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::TextInput { .. } | WidgetKind::Slider { .. })
        || matches!(node.kind, WidgetKind::Label { .. }) && node.name.ends_with("_Val");
    if (input || mark) && style.border_width == 1.0 {
        if style.fill_color == pk::INPUT || mark && style.fill_color == pk::PINK {
            style.fill_color = if mark && style.border_color == pk::DIM { hex(0x353535) } else if picker { hex(0x505050) } else { INPUT };
            style.corner_radius = 2.0;
            if row && !mark {
                style.pad = Some([4.0, 0.0, 4.0, 0.0]);
                style.gap = 3.0;
                layout_changed = true;
            }
        }
        if style.border_color == pk::INPUT_BORDER || mark && style.border_color == pk::PINK { style.border_color = EDGE; }
    }
    // Keep authored hit heights and focus borders for keyboard/drag targets.
    if let Some(label) = caption {
        let caption = tree.get(label).unwrap();
        if let WidgetKind::Label { text, font_size } = &caption.kind {
            let target = label_width(width);
            let measured = crate::kit::measure(text, *font_size, FontKind::Sans) + 1.0;
            if measured <= target && width >= 260.0 {
                tree.set_style(label, me_ui::UiStyle { width: Some(target), ..caption.style });
                style.gap = 4.0;
                layout_changed = true;
            }
        }
    }
    if layout_changed { tree.set_style(id, style); }
    else { tree.get_mut(id).unwrap().style = style; }
    for i in 0..count {
        let child = tree.get(id).unwrap().children[i];
        control(tree, child, width);
    }
}

pub(crate) fn event(tree: &mut UiTree, parent: UiNodeId, id: &str, title: &str) -> UiNodeId {
    let panel = tree.spawn(format!("{id}::event"), WidgetKind::Panel, me_ui::UiStyle {
        gap: 3.0, pad: Some([5.0, 4.0, 5.0, 5.0]), flex_shrink: 0.0, fill_color: hex(0x303030),
        border_width: 1.0, border_color: EDGE, corner_radius: 2.0, ..Default::default()
    });
    let caption = crate::kit::text(tree, format!("{id}::eventTitle"), title, 12.0, CAPTION, FontKind::SansSemibold, None);
    tree.add_child(panel, caption);
    tree.add_child(parent, panel);
    panel
}
