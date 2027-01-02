//! Native Unity-style dark hover tooltip pass over `UiTree::tooltip(id)`.

use crate::kit;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::{hex, pk};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const TOOLTIP_BG: [f32; 4] = hex(0x1E1E1E);
const TOOLTIP_BORDER: [f32; 4] = hex(0x525252);
const MAX_TOOLTIP_W: f32 = 280.0;
const PAD_X: f32 = 8.0;
const PAD_Y: f32 = 5.0;
const FONT_SIZE: f32 = 11.0;

/// Attach a floating dark tooltip near the hovered widget if it carries `UiNode::tooltip` metadata.
pub(crate) fn attach_native_hover_tooltip(
    tree: &mut UiTree,
    root: UiNodeId,
    state: &EditorState,
    bounds: [f32; 2],
) -> bool {
    if state.open_menu != OpenMenu::None || state.hovered.is_empty() {
        return false;
    }
    let Some(hovered_id) = find_tooltip_node(tree, state) else {
        return false;
    };
    let Some(text) = tree.tooltip(hovered_id).filter(|s| !s.trim().is_empty()).map(str::to_owned) else {
        return false;
    };
    let Some(anchor) = tree.get(hovered_id).map(|n| n.computed_rect) else {
        return false;
    };
    let lines = wrap_lines(&text, MAX_TOOLTIP_W - PAD_X * 2.0);
    let content_w = lines
        .iter()
        .map(|l| kit::measure(l, FONT_SIZE, FontKind::Sans))
        .fold(0.0f32, f32::max);
    let box_w = (content_w + PAD_X * 2.0).clamp(48.0, MAX_TOOLTIP_W);
    let line_h = 15.0;
    let box_h = lines.len() as f32 * line_h + PAD_Y * 2.0;

    let mut x = anchor.x.min((bounds[0] - box_w - 6.0).max(4.0)).max(4.0);
    let mut y = anchor.y + anchor.height + 4.0;
    if y + box_h + 4.0 > bounds[1] {
        y = (anchor.y - box_h - 4.0).max(4.0);
    }
    if x + box_w > bounds[0] - 4.0 {
        x = (bounds[0] - box_w - 4.0).max(4.0);
    }

    let panel = tree.spawn(
        "NativeHoverTooltip",
        WidgetKind::Panel,
        UiStyle {
            direction: me_ui::FlexDir::Column,
            absolute_pos: Some([x, y]),
            width: Some(box_w),
            height: Some(box_h),
            pad: Some([PAD_X, PAD_Y, PAD_X, PAD_Y]),
            gap: 0.0,
            corner_radius: 3.0,
            border_width: 1.0,
            border_color: TOOLTIP_BORDER,
            fill_color: TOOLTIP_BG,
            shadow_blur: 8.0,
            popup: true,
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    for (idx, line) in lines.into_iter().enumerate() {
        let lbl = tree.spawn(
            format!("NativeHoverTooltip::l{idx}"),
            WidgetKind::Label { text: line, font_size: FONT_SIZE },
            UiStyle {
                height: Some(line_h),
                text_color: pk::HI,
                text_align: TextAlign::Left,
                hit_test_transparent: true,
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        tree.add_child(panel, lbl);
    }
    tree.add_child(root, panel);
    true
}

fn find_tooltip_node(tree: &UiTree, state: &EditorState) -> Option<UiNodeId> {
    let target = state.hovered.as_str();
    let active_tab = state.inspector_pro.active_tab.as_str();
    let preferred_outer = if !active_tab.is_empty() && active_tab != "inspector" {
        Some(format!("InspectorOuter_{active_tab}"))
    } else {
        Some("InspectorOuter".to_owned())
    };
    let mut fallback = None;
    let mut preferred_hit = None;
    for (id, node) in tree.iter() {
        if node.name != target {
            continue;
        }
        if fallback.is_none() {
            fallback = Some(id);
        }
        if let Some(ref outer_name) = preferred_outer {
            let mut cur = node.parent;
            while let Some(pid) = cur {
                let Some(pnode) = tree.get(pid) else { break };
                if &pnode.name == outer_name {
                    if tree.tooltip(id).is_some_and(|s| !s.trim().is_empty()) {
                        return Some(id);
                    }
                    preferred_hit = Some(id);
                    break;
                }
                cur = pnode.parent;
            }
        }
        if preferred_hit.is_none() && tree.tooltip(id).is_some_and(|s| !s.trim().is_empty()) {
            fallback = Some(id);
        }
    }
    preferred_hit.or(fallback)
}

fn wrap_lines(text: &str, max_w: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.lines() {
        let mut current = String::new();
        for word in para.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if !current.is_empty() && kit::measure(&candidate, FONT_SIZE, FontKind::Sans) > max_w {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
            } else {
                current = candidate;
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(text.to_owned());
    }
    lines
}
