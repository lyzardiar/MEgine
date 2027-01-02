//! Popup builders use client-local anchor rectangles and viewport dimensions.
//! Only their top-level cards need translation back into the shared workspace.

use crate::state::EditorState;
use me_ui::{UiNodeId, UiRect, UiTree};

#[derive(Default)]
pub(super) struct Scroll {
    offset: f32,
    max: f32,
}

pub(super) fn fit_rows(
    tree: &mut UiTree,
    state: &EditorState,
    card: UiNodeId,
    depth: usize,
    width: f32,
    height: f32,
    content: f32,
) -> f32 {
    let mut levels = state.menu_navigation.scroll.borrow_mut();
    if levels.len() <= depth {
        levels.resize_with(depth + 1, Scroll::default);
    }
    let scroll = &mut levels[depth];
    scroll.max = (content - height).max(0.0);
    scroll.offset = scroll.offset.min(scroll.max);
    let node = tree.get_mut(card).unwrap();
    node.style.clip_children = true;
    if scroll.max == 0.0 {
        return 0.0;
    }
    let raw_children = node.children.clone();
    let children: Vec<_> = raw_children
        .into_iter()
        .filter(|&id| tree.get(id).is_some_and(|n| !n.name.ends_with("::scroll_thumb")))
        .collect();
    if let Some(focus) = state.menu_navigation.focus.as_deref() {
        let mut top = 4.0;
        for &child in &children {
            let row = tree.get(child).unwrap();
            let bottom = top + row.style.height.unwrap_or_default();
            if row.name == focus {
                scroll.offset = scroll
                    .offset
                    .max(bottom + 4.0 - height)
                    .min(top - 4.0)
                    .min(scroll.max);
                break;
            }
            top = bottom;
        }
    }
    let mut top = 4.0 - scroll.offset;
    let row_w = (width - 14.0).max(1.0);
    for child in children {
        let style = &mut tree.get_mut(child).unwrap().style;
        style.absolute_pos = Some([4.0, top]);
        style.width = Some(row_w);
        top += style.height.unwrap_or_default();
    }
    let track_h = (height - 8.0).max(12.0);
    let thumb_h = (track_h * (height / content.max(1.0))).clamp(18.0, track_h);
    let frac = (scroll.offset / scroll.max).clamp(0.0, 1.0);
    let thumb_y = 4.0 + (track_h - thumb_h) * frac;
    let card_name = tree.get(card).map(|n| n.name.clone()).unwrap_or_default();
    let thumb = tree.spawn(
        format!("{card_name}::scroll_thumb"),
        me_ui::WidgetKind::Panel,
        me_ui::UiStyle {
            width: Some(4.0),
            height: Some(thumb_h),
            corner_radius: 2.0,
            fill_color: crate::theme_ext::pk::MUTED,
            absolute_pos: Some([width - 6.0, thumb_y]),
            hit_test_transparent: true,
            ..Default::default()
        },
    );
    tree.add_child(card, thumb);
    scroll.offset
}

pub(crate) fn wheel(tree: &UiTree, state: &mut EditorState, [x, y]: [f32; 2], lines: f32) -> bool {
    if state.native_docks.popup_rect(tree.scale_factor).is_none()
        || crate::inspector_particle_2d::ring_menu_open(state)
    {
        return false;
    }
    let mut hit = tree.hit_test(x, y);
    while let Some(id) = hit {
        let Some(node) = tree.get(id) else { break };
        if let Some(depth) = super::navigation::card_depth(&node.name) {
            if let Some(scroll) = state.menu_navigation.scroll.get_mut().get_mut(depth)
                && scroll.max > 0.0
                && lines.is_finite()
                && lines != 0.0
            {
                scroll.offset = (scroll.offset - lines * 36.0).clamp(0.0, scroll.max);
                state.menu_navigation.focus = None;
                super::navigation::truncate(state, depth);
                return true;
            }
            return false;
        }
        hit = node.parent;
    }
    false
}

pub(crate) fn attach(
    tree: &mut UiTree,
    root: UiNodeId,
    host: UiRect,
    build: impl FnOnce(&mut UiTree),
) {
    let Some(root_node) = tree.get(root) else {
        return;
    };
    let first = root_node.children.len();
    let anchors: Vec<_> = tree
        .iter()
        .filter_map(|(id, node)| {
            let r = node.computed_rect;
            (r.x >= host.x && r.x <= host.x + host.width).then_some((id, r))
        })
        .collect();
    for &(id, rect) in &anchors {
        tree.get_mut(id).unwrap().computed_rect = UiRect {
            x: rect.x - host.x,
            y: rect.y - host.y,
            ..rect
        };
    }
    build(tree);
    for (id, rect) in anchors {
        tree.get_mut(id).unwrap().computed_rect = rect;
    }
    let cards = tree.get(root).unwrap().children[first..].to_vec();
    for card in cards {
        let style = &mut tree.get_mut(card).unwrap().style;
        let Some([x, y]) = style.absolute_pos else {
            continue;
        };
        let w = style.width.unwrap_or_default();
        let h = style.height.unwrap_or_default();
        style.absolute_pos = Some([
            host.x + x.clamp(0.0, (host.width - w).max(0.0)),
            host.y + y.clamp(0.0, (host.height - h).max(0.0)),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu_engine::{item, menu_popover, navigation, submenu};
    use crate::workspace::find_rect;
    use me_ui::{UiStyle, WidgetKind};

    #[test]
    fn native_menu_preserves_anchors_and_places_hit_testable_cascades_outside_main() {
        let mut state = EditorState::default();
        state.open_menu = crate::state::OpenMenu::Help;
        navigation::open(&mut state, 0, "one");
        navigation::open(&mut state, 1, "two");
        let mut tree = UiTree::new();
        let root = tree.spawn(
            "EditorRoot",
            WidgetKind::Panel,
            UiStyle {
                width: Some(720.0),
                height: Some(480.0),
                ..Default::default()
            },
        );
        tree.set_root(root);
        let host = UiRect {
            x: 32768.0,
            y: 0.0,
            width: 640.0,
            height: 240.0,
        };
        state.native_docks.test_region(1, host);
        let anchor = tree.spawn(
            "Anchor",
            WidgetKind::Panel,
            UiStyle {
                absolute_pos: Some([host.x + 600.0, 210.0]),
                width: Some(20.0),
                height: Some(20.0),
                overlay: true,
                ..Default::default()
            },
        );
        tree.add_child(root, anchor);
        tree.compute_layout(720.0, 480.0);
        let original = find_rect(&tree, "Anchor").unwrap();
        attach(&mut tree, root, host, |tree| {
            let r = find_rect(tree, "Anchor").unwrap();
            assert_eq!(r.x, 600.0);
            let nested = submenu("two", None, "Two", vec![item("Run", None, "Run", "")]);
            menu_popover(
                tree,
                &state,
                root,
                [r.x, r.y, r.width, r.height],
                [host.width, host.height],
                vec![submenu("one", None, "One", vec![nested])],
                None,
            );
        });
        assert_eq!(find_rect(&tree, "Anchor"), Some(original));
        tree.compute_layout(720.0, 480.0);
        let mut right = host.x + host.width;
        for name in [
            "ActivePopoverMenu",
            "ActiveSubPopoverMenu",
            "ActiveNestedPopoverMenu",
        ] {
            let card = find_rect(&tree, name).unwrap();
            assert!(card.x >= host.x && card.x + card.width <= right + 2.0);
            assert!(card.y >= 0.0 && card.y + card.height <= host.height);
            right = card.x;
        }
        let row = find_rect(&tree, "Run").unwrap();
        assert_eq!(
            crate::controls_ctx::hover_name(&tree, row.x + 3.0, row.y + 10.0),
            "Run"
        );
    }

    #[test]
    fn context_position_and_wheel_stay_in_the_originating_host() {
        let mut state = EditorState::default();
        state.open_menu = crate::state::OpenMenu::Help;
        let host = UiRect {
            x: 32768.0,
            y: 0.0,
            width: 450.0,
            height: 180.0,
        };
        state.native_docks.test_region(1, host);
        state.context_pos = [host.x + 60.0, 150.0];
        let build = |state: &EditorState| {
            let mut tree = UiTree::new();
            let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle::default());
            tree.set_root(root);
            attach(&mut tree, root, host, |tree| {
                let entries = (0..16)
                    .map(|i| item(format!("Row{i}"), None, "Run", ""))
                    .collect();
                let [x, y] = state.context_pos;
                menu_popover(
                    tree,
                    state,
                    root,
                    [x, y, 0.0, 0.0],
                    [host.width, host.height],
                    entries,
                    None,
                );
            });
            tree.compute_layout(720.0, 480.0);
            tree
        };
        let tree = build(&state);
        let card = find_rect(&tree, "ActivePopoverMenu").unwrap();
        assert_eq!(card.x, host.x + 60.0);
        assert!(card.y + card.height <= host.height);
        assert!(wheel(
            &tree,
            &mut state,
            [card.x + 10.0, card.y + 12.0],
            -12.0
        ));
        let tree = build(&state);
        let last = find_rect(&tree, "Row15").unwrap();
        assert!(last.y >= card.y && last.y + last.height <= card.y + card.height);
    }

    #[test]
    fn keyboard_focus_reveals_last_row_and_parent_redraw_preserves_child_scroll() {
        let mut state = EditorState::default();
        state.menu_navigation.focus = Some("Row9".into());
        let mut tree = UiTree::new();
        let card = tree.spawn(
            "ActiveSubPopoverMenu",
            WidgetKind::Panel,
            UiStyle::default(),
        );
        for index in 0..10 {
            let row = tree.spawn(
                format!("Row{index}"),
                WidgetKind::Panel,
                UiStyle {
                    height: Some(25.0),
                    ..Default::default()
                },
            );
            tree.add_child(card, row);
        }
        let offset = fit_rows(&mut tree, &state, card, 1, 188.0, 108.0, 258.0);
        assert_eq!(offset, 150.0);
        state.menu_navigation.focus = None;
        let parent = tree.spawn("ActivePopoverMenu", WidgetKind::Panel, UiStyle::default());
        fit_rows(&mut tree, &state, parent, 0, 188.0, 33.0, 33.0);
        assert_eq!(
            fit_rows(&mut tree, &state, card, 1, 188.0, 108.0, 258.0),
            offset
        );
    }
}
