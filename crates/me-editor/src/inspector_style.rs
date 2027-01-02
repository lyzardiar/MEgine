//! Unity Editor Dark Theme Inspector styling. Builders own geometry and interaction states.
use crate::theme_ext::{hex, pk};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) const HEADER_H: f32 = 28.0;
pub(crate) const GROUP_H: f32 = 24.0;
pub(crate) const SURFACE: [f32; 4] = hex(0x2B2D31);
pub(crate) const HEADER: [f32; 4] = hex(0x3D4047);
pub(crate) const HEADER_HOVER: [f32; 4] = hex(0x474B54);
pub(crate) const GROUP: [f32; 4] = hex(0x32353A);
pub(crate) const INPUT: [f32; 4] = hex(0x1F2125);
pub(crate) const PICKER: [f32; 4] = hex(0x3E424A);
pub(crate) const OUTLINE: [f32; 4] = hex(0x17191D);
pub(crate) const TRACK: [f32; 4] = hex(0x4E525B);
pub(crate) const EDGE: [f32; 4] = hex(0x1A1C20);

pub(crate) fn label_width_for(width: f32, ratio: f32) -> f32 {
    if width < 226.0 {
        62.0
    } else {
        (width * ratio.clamp(0.26, 0.62) - 10.0).clamp(72.0, (width - 110.0).max(72.0))
    }
}

pub(crate) fn label_width(width: f32) -> f32 {
    label_width_for(width, crate::inspector_pro::state_ext::DEFAULT_LABEL_SPLIT_RATIO)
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
    // marks are siblings of the track.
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

#[cfg(test)]
pub(crate) fn sections(tree: &mut UiTree, parent: UiNodeId, start: usize) {
    sections_with_ratio(tree, parent, start, crate::inspector_pro::state_ext::DEFAULT_LABEL_SPLIT_RATIO);
}

pub(crate) fn sections_with_ratio(tree: &mut UiTree, parent: UiNodeId, start: usize, ratio: f32) {
    let width = crate::insp_widgets::inspector_available_width(tree, parent);
    let end = tree.get(parent).unwrap().children.len();
    for i in start..end {
        let id = tree.get(parent).unwrap().children[i];
        let should_group = {
            let style = &tree.get(id).unwrap().style;
            style.direction == FlexDir::Column
                && (style.fill_color == pk::SIDE
                    || style.fill_color == SURFACE
                    || style.fill_color == GROUP)
        };
        if should_group {
            let mut st = tree.get(id).unwrap().style;
            st.fill_color = GROUP;
            tree.set_node_visual_style(id, st);
        }
        control(tree, id, width, ratio);
    }
}

fn control(tree: &mut UiTree, id: UiNodeId, width: f32, ratio: f32) {
    let (count, original, is_top, input, picker, caption) = {
        let node = tree.get(id).unwrap();
        let count = node.children.len();
        let row = node.style.direction == FlexDir::Row;
        let caption = node.children.first().copied().filter(|child| {
            let child = tree.get(*child).unwrap();
            row && matches!(node.kind, WidgetKind::Panel) && count >= 2 && matches!(child.kind, WidgetKind::Label { .. }) && child.style.width.is_some_and(|w| w >= 60.0) && child.style.flex_grow == 0.0 && child.style.flex_shrink > 0.0
                && (child.name.ends_with("::caption") || child.name.ends_with("::lbl") || child.name.ends_with("::Label"))
        });
        let is_top = node.style.height == Some(1.0) && node.name.ends_with("::top");
        // Do not recolor user data such as a color field's fill, sprite preview or gradient.
        let input = matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::TextInput { .. } | WidgetKind::Slider { .. })
            || matches!(node.kind, WidgetKind::Label { .. }) && node.name.ends_with("_Val");
        let picker = input && node.style.border_width == 1.0 && node.style.fill_color == pk::INPUT
            && row && node.children.last().and_then(|child| tree.get(*child)).is_some_and(|child| {
                child.name.ends_with("::chev") && matches!(child.kind, WidgetKind::Icon { glyph, .. } if glyph != me_ui::icons::lucide::CIRCLE)
            });
        (count, node.style, is_top, input, picker, caption)
    };
    let mut style = original;
    let mut layout_changed = false;
    if is_top && style.fill_color != EDGE {
        style.fill_color = EDGE;
    }
    if input && style.border_width == 1.0 {
        if style.fill_color == pk::INPUT {
            style.fill_color = if picker { PICKER } else { INPUT };
            style.corner_radius = 2.0;
        }
        if style.border_color == pk::INPUT_BORDER { style.border_color = OUTLINE; }
    }
    // Keep authored hit heights and focus borders for keyboard/drag targets.
    if let Some(label) = caption && width >= 260.0 {
        let target = label_width_for(width, ratio);
        let caption_update = tree.get(label).and_then(|cap| {
            if cap.style.width == Some(target) && style.gap == 4.0 {
                return None;
            }
            if let WidgetKind::Label { text, font_size } = &cap.kind {
                let measured = crate::kit::measure(text, *font_size, FontKind::Sans) + 1.0;
                if measured <= target {
                    return Some((cap.style.width != Some(target), UiStyle { width: Some(target), ..cap.style }));
                }
            }
            None
        });
        if let Some((update_caption, next_style)) = caption_update {
            if update_caption {
                tree.set_style(label, next_style);
            }
            if style.gap != 4.0 {
                style.gap = 4.0;
                layout_changed = true;
            }
        }
    }
    if layout_changed {
        tree.set_style(id, style);
    } else if style != original {
        tree.set_node_visual_style(id, style);
    }
    for i in 0..count {
        let child = tree.get(id).unwrap().children[i];
        control(tree, child, width, ratio);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn build_sample(width: f32) -> (UiTree, UiNodeId, UiNodeId, UiNodeId, UiNodeId, UiNodeId) {
        let mut tree = UiTree::new();
        let parent = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(width), ..Default::default() });
        let sec = tree.spawn("Sec", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, fill_color: pk::SIDE, ..Default::default() });
        let top = tree.spawn("Sec::top", WidgetKind::Panel, UiStyle { height: Some(1.0), fill_color: pk::SIDE, ..Default::default() });
        let row = tree.spawn("Row", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, gap: 2.0, ..Default::default() });
        let lbl = tree.spawn("Row::caption", WidgetKind::Label { text: "X".into(), font_size: 11.0 }, UiStyle { width: Some(64.0), flex_shrink: 1.0, ..Default::default() });
        let btn = tree.spawn("RowBtn", WidgetKind::Button { label: "OK".into(), hovered: false, pressed: false }, UiStyle { border_width: 1.0, fill_color: pk::INPUT, border_color: pk::INPUT_BORDER, ..Default::default() });
        tree.add_child(row, lbl);
        tree.add_child(row, btn);
        tree.add_child(sec, top);
        tree.add_child(sec, row);
        tree.add_child(parent, sec);
        tree.set_root(parent);
        (tree, parent, sec, top, lbl, btn)
    }

    #[test]
    fn sections_is_idempotent_and_preserves_visual_colors_and_caption_sizing() {
        let (mut tree, parent, sec, top, lbl, btn) = build_sample(320.0);
        sections(&mut tree, parent, 0);
        let expected_sec = tree.get(sec).unwrap().style;
        let expected_top = tree.get(top).unwrap().style;
        let expected_lbl = tree.get(lbl).unwrap().style;
        let expected_btn = tree.get(btn).unwrap().style;
        let expected_row = tree.get(tree.get(lbl).unwrap().parent.unwrap()).unwrap().style;

        assert_eq!(expected_sec.fill_color, GROUP);
        assert_eq!(expected_top.fill_color, EDGE);
        assert_eq!(expected_btn.fill_color, INPUT);
        assert_eq!(expected_btn.border_color, OUTLINE);
        assert_eq!(expected_btn.corner_radius, 2.0);
        assert_eq!(expected_lbl.width, Some(label_width(320.0)));
        assert_eq!(expected_row.gap, 4.0);

        // Second pass on already-styled nodes must preserve everything unchanged.
        sections(&mut tree, parent, 0);
        assert_eq!(tree.get(sec).unwrap().style, expected_sec);
        assert_eq!(tree.get(top).unwrap().style, expected_top);
        assert_eq!(tree.get(lbl).unwrap().style, expected_lbl);
        assert_eq!(tree.get(btn).unwrap().style, expected_btn);
        assert_eq!(tree.get(tree.get(lbl).unwrap().parent.unwrap()).unwrap().style, expected_row);
        assert_eq!(tree.find_by_name("RowBtn"), Some(btn));
    }

    #[test]
    fn sections_skips_caption_widening_on_narrow_inspector() {
        let (mut tree, parent, _, _, lbl, _) = build_sample(220.0);
        sections(&mut tree, parent, 0);
        assert_eq!(tree.get(lbl).unwrap().style.width, Some(64.0));
        assert_eq!(tree.get(tree.get(lbl).unwrap().parent.unwrap()).unwrap().style.gap, 2.0);
    }
}
