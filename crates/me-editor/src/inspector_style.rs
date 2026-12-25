//! Unity Editor Dark Theme Inspector styling. Builders own geometry and interaction states.
use crate::theme_ext::{hex, pk};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const HEADER_H: f32 = 28.0;
pub(crate) const GROUP_H: f32 = 24.0;
pub(crate) const SURFACE: [f32; 4] = hex(0x383838);
pub(crate) const HEADER: [f32; 4] = hex(0x3E3E3E);
pub(crate) const HEADER_HOVER: [f32; 4] = hex(0x484848);
pub(crate) const GROUP: [f32; 4] = hex(0x333333);
pub(crate) const INPUT: [f32; 4] = hex(0x2A2A2A);
pub(crate) const PICKER: [f32; 4] = hex(0x515151);
pub(crate) const OUTLINE: [f32; 4] = hex(0x212121);
pub(crate) const TRACK: [f32; 4] = hex(0x585858);
pub(crate) const EDGE: [f32; 4] = hex(0x232323);

pub(crate) fn label_width(width: f32) -> f32 {
    if width < 226.0 { 62.0 } else { (width * 0.38 - 10.0).clamp(76.0, 166.0) }
}

pub(crate) fn slider_columns(width: f32, inner: f32, number: f32, overridden: bool) -> (f32, f32) {
    let available = inner - number - 4.0 - if overridden { crate::inspector_panel::prefab::FIELD_REVERT_WIDTH + 4.0 } else { 0.0 };
    if width < 260.0 { return (available.max(0.0), inner); }
    let label = label_width(width);
    (label, (available - label - 4.0).max(20.0))
}

// Custom pointer handlers own the hit box. Only the rail and thumb are shared.
pub(crate) fn slider_parts(tree: &mut UiTree, hit: UiNodeId, id: &str, fraction: f32, color: [f32; 4], enabled: bool) {
    let t = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
    let track = tree.spawn(format!("{id}::Track"), WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, gap: 0.0, height: Some(3.0), align_items: Some(Align::Center), corner_radius: 1.5, fill_color: TRACK, hit_test_transparent: true, ..Default::default()
    });
    let bar = UiStyle { width: Some(0.0), height: Some(3.0), hit_test_transparent: true, corner_radius: 0.0, ..Default::default() };
    let fill = tree.spawn(format!("{id}::Fill"), WidgetKind::Panel, UiStyle { flex_grow: t, fill_color: if enabled { color } else { pk::DIM }, ..bar });
    let thumb = tree.spawn(format!("{id}::Thumb"), WidgetKind::Panel, UiStyle {
        width: Some(12.0), height: Some(12.0), flex_shrink: 0.0, corner_radius: 6.0, fill_color: if enabled { pk::HI } else { pk::DIM }, ..bar
    });
    let space = tree.spawn(format!("{id}::Unfilled"), WidgetKind::Panel, UiStyle { flex_grow: 1.0 - t, ..bar });
    for child in [fill, thumb, space] { tree.add_child(track, child); }
    tree.add_child(hit, track);
}

// Only a rail press seeks immediately. Keep the exact authored value until
// the pointer moves horizontally, even when the thumb is at an endpoint.
pub(crate) fn slider_grab(tree: &UiTree, hit: UiNodeId, [x, y]: [f32; 2]) -> Option<f32> {
    let node = tree.get(hit)?;
    let node = if node.name.contains("::") { tree.get(node.parent?)? } else { node };
    let first = tree.get(*node.children.first()?)?;
    let owner = Some(node.name.as_str());
    // Flex rails nest the thumb in Track, image fill uses Content. Absolute
    // marks (including those added after layout) are siblings of the track.
    let thumb = if first.name.strip_suffix("::Track") == owner && first.children.len() == 3 {
        tree.get(first.children[1])?
    } else if first.name.strip_suffix("::Content") == owner {
        tree.get(*first.children.last()?)?
    } else {
        tree.get(*node.children.last()?)?
    };
    let handle = thumb.name == "SliderFill::thumb" || thumb.name.strip_suffix("::Handle") == owner || thumb.name.strip_suffix("::Thumb") == owner;
    (handle && thumb.computed_rect.contains(x, y)).then_some(x)
}

pub(crate) fn sections(tree: &mut UiTree, parent: UiNodeId, start: usize) {
    let width = crate::insp_widgets::inspector_available_width(tree, parent);
    let end = tree.get(parent).unwrap().children.len();
    for i in start..end {
        let id = tree.get(parent).unwrap().children[i];
        let style = &mut tree.get_mut(id).unwrap().style;
        if style.direction == FlexDir::Column && style.fill_color == pk::SIDE { style.fill_color = SURFACE; }
        control(tree, id, width);
    }
}

fn control(tree: &mut UiTree, id: UiNodeId, width: f32) {
    let node = tree.get(id).unwrap();
    let count = node.children.len();
    let row = node.style.direction == FlexDir::Row;
    let caption = node.children.first().copied().filter(|child| {
        let child = tree.get(*child).unwrap();
        row && matches!(node.kind, WidgetKind::Panel) && count >= 2 && matches!(child.kind, WidgetKind::Label { .. }) && child.style.width.is_some_and(|w| w >= 60.0) && child.style.flex_grow == 0.0 && child.style.flex_shrink > 0.0
            && (child.name.ends_with("::caption") || child.name.ends_with("::lbl") || child.name.ends_with("::Label"))
    });
    let mut style = node.style;
    let mut layout_changed = false;
    if style.height == Some(1.0) && node.name.ends_with("::top") {
        style.fill_color = EDGE;
    }
    // Do not recolor user data such as a color field's fill, sprite preview or gradient.
    let input = matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::TextInput { .. } | WidgetKind::Slider { .. })
        || matches!(node.kind, WidgetKind::Label { .. }) && node.name.ends_with("_Val");
    if input && style.border_width == 1.0 {
        if style.fill_color == pk::INPUT {
            let picker = row && node.children.last().and_then(|child| tree.get(*child)).is_some_and(|child| {
                child.name.ends_with("::chev") && matches!(child.kind, WidgetKind::Icon { glyph, .. } if glyph != me_ui::icons::lucide::CIRCLE)
            });
            style.fill_color = if picker { PICKER } else { INPUT };
            style.corner_radius = 2.0;
        }
        if style.border_color == pk::INPUT_BORDER { style.border_color = OUTLINE; }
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
        gap: 3.0, pad: Some([5.0, 4.0, 5.0, 5.0]), flex_shrink: 0.0, fill_color: GROUP,
        border_width: 1.0, border_color: EDGE, corner_radius: 2.0, ..Default::default()
    });
    let caption = crate::kit::text(tree, format!("{id}::eventTitle"), title, 12.0, pk::HI, FontKind::SansSemibold, None);
    tree.add_child(panel, caption);
    tree.add_child(parent, panel);
    panel
}
