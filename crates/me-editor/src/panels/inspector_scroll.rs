//! Visible, draggable right-edge overlay scrollbar and O(1) cached scroll patching for Inspector tabs.
use crate::controls_ctx::find_named_rect;
use crate::panels::set_scroll_max;
use crate::state::EditorState;
use crate::theme_ext::{pk, with_alpha};
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(crate) const WIDTH: f32 = 8.0;
pub(crate) const LABEL_SPLIT_ID: &str = "InspLabelSplit";

const TRACK_COLOR: [f32; 4] = [0.09, 0.10, 0.12, 0.42];
const THUMB_REST: [f32; 4] = [0.46, 0.49, 0.56, 0.82];
const THUMB_HOVER: [f32; 4] = [0.62, 0.66, 0.74, 0.94];

pub(crate) fn is_primary(tab_id: &str) -> bool {
    tab_id.is_empty() || tab_id == "inspector"
}

pub(crate) fn outer_name(tab_id: &str) -> String {
    if is_primary(tab_id) { "InspectorOuter".to_owned() } else { format!("InspectorOuter_{tab_id}") }
}

pub(crate) fn body_name(tab_id: &str) -> String {
    if is_primary(tab_id) { "InspectorBody".to_owned() } else { format!("InspectorBody_{tab_id}") }
}

pub(crate) fn content_name(tab_id: &str) -> String {
    if is_primary(tab_id) { "InspectorContent".to_owned() } else { format!("InspectorContent_{tab_id}") }
}

pub(crate) fn track_name(tab_id: &str) -> String {
    if is_primary(tab_id) { "InspectorScrollbar".to_owned() } else { format!("InspectorScrollbar_{tab_id}") }
}

pub(crate) fn thumb_name(tab_id: &str) -> String {
    if is_primary(tab_id) { "InspectorScrollThumb".to_owned() } else { format!("InspectorScrollThumb_{tab_id}") }
}

/// Match an Inspector scrollbar track or thumb node name, returning `Some((tab_id, is_thumb))`.
pub(crate) fn is_scrollbar_node(name: &str) -> Option<(&str, bool)> {
    if name == "InspectorScrollbar" {
        return Some(("inspector", false));
    }
    if name == "InspectorScrollThumb" {
        return Some(("inspector", true));
    }
    if let Some(tab) = name.strip_prefix("InspectorScrollbar_") {
        return (!tab.is_empty()).then_some((tab, false));
    }
    if let Some(tab) = name.strip_prefix("InspectorScrollThumb_") {
        return (!tab.is_empty()).then_some((tab, true));
    }
    None
}

pub(crate) fn current_scroll_max(state: &EditorState, tab_id: &str) -> f32 {
    if is_primary(tab_id) {
        state.scroll_max.get()[3].max(0.0)
    } else {
        state.inspector_pro.secondary_scroll_max(tab_id).max(0.0)
    }
}

fn current_scroll(state: &EditorState, tab_id: &str) -> f32 {
    if is_primary(tab_id) {
        state.prefab_ui.reveal_scroll.get()
            .or(state.script_ui.reveal_scroll.get())
            .unwrap_or(state.insp_scroll)
            .max(0.0)
    } else {
        state.inspector_pro.with_secondary(tab_id, |t| t.scroll).unwrap_or(0.0).max(0.0)
    }
}

/// Overlay scrollbar never shrinks content width, avoiding layout jitter and narrow-dock overflow.
pub(crate) fn content_width(panel_w: f32, _scroll_max: f32) -> f32 {
    panel_w
}

fn thumb_metrics(viewport_h: f32, scroll: f32, scroll_max: f32) -> (f32, f32) {
    let min_thumb = 24.0_f32.min(viewport_h * 0.5);
    let max_thumb = (viewport_h - 4.0).max(min_thumb);
    let thumb_h = (viewport_h * viewport_h / (viewport_h + scroll_max.max(0.0)))
        .round()
        .clamp(min_thumb, max_thumb);
    let ratio = if scroll_max > 0.0 { (scroll / scroll_max).clamp(0.0, 1.0) } else { 0.0 };
    let top = (viewport_h - thumb_h - 2.0).max(0.0) * ratio + 1.0;
    (thumb_h, top)
}

fn thumb_style_visual(state: &EditorState, thumb_id_name: &str) -> ([f32; 4], f32, f32) {
    let pressed = state.inspector_pro.pressed_node.as_deref() == Some(thumb_id_name);
    let hovered = state.hovered == thumb_id_name;
    if pressed {
        (with_alpha(pk::ACCENT, 0.96), WIDTH - 2.0, 1.0)
    } else if hovered {
        (THUMB_HOVER, WIDTH - 2.0, 1.0)
    } else {
        (THUMB_REST, WIDTH - 3.0, 1.5)
    }
}

pub(crate) fn attach(
    tree: &mut UiTree,
    state: &EditorState,
    outer: UiNodeId,
    body: UiNodeId,
    tab_id: &str,
    panel_w: f32,
    viewport_h: f32,
    scroll: f32,
    scroll_max: f32,
) {
    let show = scroll_max > 0.5 && viewport_h >= 24.0 && panel_w > WIDTH + 24.0;
    let track_id_name = track_name(tab_id);
    let thumb_id_name = thumb_name(tab_id);
    let (thumb_h, top) = if show { thumb_metrics(viewport_h, scroll, scroll_max) } else { (0.0, 0.0) };
    let (fill_color, thumb_w, inset_x) = thumb_style_visual(state, &thumb_id_name);
    let track = tree.spawn(
        track_id_name,
        WidgetKind::Panel,
        UiStyle {
            absolute_pos: Some([(panel_w - WIDTH).max(0.0), 0.0]),
            width: Some(if show { WIDTH } else { 0.0 }),
            height: Some(if show { viewport_h } else { 0.0 }),
            flex_shrink: 0.0,
            fill_color: if show { TRACK_COLOR } else { pk::CLEAR },
            corner_radius: 0.0,
            clip_children: true,
            hit_test_transparent: !show,
            ..Default::default()
        },
    );
    let thumb = tree.spawn(
        thumb_id_name,
        WidgetKind::Panel,
        UiStyle {
            absolute_pos: Some([inset_x, top]),
            width: Some(if show { thumb_w } else { 0.0 }),
            height: Some(if show { thumb_h } else { 0.0 }),
            fill_color: if show { fill_color } else { pk::CLEAR },
            corner_radius: 3.0,
            hit_test_transparent: !show,
            ..Default::default()
        },
    );
    if show {
        let pct = ((scroll / scroll_max).clamp(0.0, 1.0) * 100.0).round() as u32;
        tree.get_mut(track).unwrap().accessible_label = Some(format!("Inspector scrollbar ({pct}%)"));
    }
    tree.add_child(track, thumb);
    tree.add_child(body, track);
    tree.add_child(outer, body);
}

/// Synchronize exact scrollbar track & thumb geometry immediately after `UiTree::compute_layout`
/// so frame 1 and cached frames always display accurate scrollbars with zero pop-in.
pub(crate) fn sync_after_layout(
    tree: &mut UiTree,
    state: &EditorState,
    tab_id: &str,
    body_rect: UiRect,
    scroll_max: f32,
) {
    let track_id_name = track_name(tab_id);
    let thumb_id_name = thumb_name(tab_id);
    let Some(track_id) = tree.find_by_name(&track_id_name) else { return; };
    let Some(thumb_id) = tree.find_by_name(&thumb_id_name) else { return; };
    let show = scroll_max > 0.5 && body_rect.height >= 24.0 && body_rect.width > WIDTH + 24.0;
    if !show {
        let zero = UiRect { x: body_rect.x + body_rect.width, y: body_rect.y, width: 0.0, height: 0.0 };
        if let Some(track) = tree.get_mut(track_id) {
            track.computed_rect = zero;
            track.style.width = Some(0.0);
            track.style.height = Some(0.0);
            track.style.fill_color = pk::CLEAR;
            track.style.hit_test_transparent = true;
        }
        if let Some(thumb) = tree.get_mut(thumb_id) {
            thumb.computed_rect = zero;
            thumb.style.width = Some(0.0);
            thumb.style.height = Some(0.0);
            thumb.style.fill_color = pk::CLEAR;
            thumb.style.hit_test_transparent = true;
        }
        return;
    }
    let scroll = current_scroll(state, tab_id);
    let (thumb_h, top) = thumb_metrics(body_rect.height, scroll, scroll_max);
    let (fill_color, thumb_w, inset_x) = thumb_style_visual(state, &thumb_id_name);
    let track_x = body_rect.x + body_rect.width - WIDTH;
    let pct = ((scroll / scroll_max).clamp(0.0, 1.0) * 100.0).round() as u32;
    if let Some(track) = tree.get_mut(track_id) {
        track.computed_rect = UiRect { x: track_x, y: body_rect.y, width: WIDTH, height: body_rect.height };
        track.style.absolute_pos = Some([(body_rect.width - WIDTH).max(0.0), 0.0]);
        track.style.width = Some(WIDTH);
        track.style.height = Some(body_rect.height);
        track.style.fill_color = TRACK_COLOR;
        track.style.hit_test_transparent = false;
        track.accessible_label = Some(format!("Inspector scrollbar ({pct}%)"));
    }
    if let Some(thumb) = tree.get_mut(thumb_id) {
        thumb.computed_rect = UiRect { x: track_x + inset_x, y: body_rect.y + top, width: thumb_w, height: thumb_h };
        thumb.style.absolute_pos = Some([inset_x, top]);
        thumb.style.width = Some(thumb_w);
        thumb.style.height = Some(thumb_h);
        thumb.style.fill_color = fill_color;
        thumb.style.hit_test_transparent = false;
    }
}

/// Patch the cached `InspectorContent` vertical offset in O(1) without rebuilding the subtree cache.
/// Never clamps to `0.0` when `scroll_max` has not been populated yet; `sync_after_layout` updates the thumb.
pub(crate) fn update_cached_scroll(tree: &mut UiTree, tab_id: &str, scroll: f32) {
    let offset = scroll.max(0.0);
    let content_id_name = content_name(tab_id);
    if let Some(cid) = tree.find_by_name(&content_id_name)
        && let Some(style) = tree.get(cid).map(|n| n.style)
    {
        let x = style.absolute_pos.map_or(0.0, |p| p[0]);
        tree.set_style(cid, UiStyle { absolute_pos: Some([x, -offset]), ..style });
    }
}

fn geometry(tree: &UiTree, tab_id: &str) -> Option<(UiRect, UiRect)> {
    let track = find_named_rect(tree, &track_name(tab_id))?;
    let thumb = find_named_rect(tree, &thumb_name(tab_id))?;
    (thumb.height > 0.0 && track.height > thumb.height).then_some((track, thumb))
}

fn set_scroll(state: &mut EditorState, tab_id: &str, scroll: f32, scroll_max: f32) {
    let clamped = scroll.clamp(0.0, scroll_max.max(0.0));
    if is_primary(tab_id) {
        state.prefab_ui.reveal_scroll.set(None);
        state.script_ui.reveal_scroll.set(None);
        state.insp_scroll = clamped;
    } else {
        state.inspector_pro.secondary_mut(tab_id).scroll = clamped;
    }
}

/// Handle a left mouse press on an Inspector scrollbar track or thumb.
/// Returns `Some((tab_id, grab_offset))` to start a thumb drag.
pub(crate) fn press(tree: &UiTree, state: &mut EditorState, name: &str, cursor_y: f32) -> Option<(String, f32)> {
    let (tab_id, is_thumb) = is_scrollbar_node(name)?;
    let (track, thumb) = geometry(tree, tab_id)?;
    let scroll_max = current_scroll_max(state, tab_id);
    if is_thumb && cursor_y >= thumb.y && cursor_y <= thumb.y + thumb.height {
        return Some((tab_id.to_owned(), cursor_y - thumb.y));
    }
    let span = (track.height - thumb.height).max(1.0);
    let ratio = ((cursor_y - track.y - thumb.height * 0.5) / span).clamp(0.0, 1.0);
    set_scroll(state, tab_id, ratio * scroll_max, scroll_max);
    Some((tab_id.to_owned(), thumb.height * 0.5))
}

/// Update Inspector scroll offset during an active scrollbar thumb drag.
pub(crate) fn drag(tree: &UiTree, state: &mut EditorState, tab_id: &str, cursor_y: f32, grab_offset: f32) {
    let Some((track, thumb)) = geometry(tree, tab_id) else { return; };
    let scroll_max = current_scroll_max(state, tab_id);
    let span = (track.height - thumb.height).max(1.0);
    let ratio = ((cursor_y - track.y - grab_offset) / span).clamp(0.0, 1.0);
    set_scroll(state, tab_id, ratio * scroll_max, scroll_max);
}

#[allow(dead_code)]
pub(crate) fn set_tab_scroll_max(state: &EditorState, tab_id: &str, max: f32) {
    if is_primary(tab_id) {
        set_scroll_max(state, 3, max);
    } else {
        state.inspector_pro.set_secondary_scroll_max(tab_id, max);
    }
}
