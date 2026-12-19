//! Row-based scrolling shared by Hierarchy virtualization, keyboard reveal and the thumb.
use super::{EditorState, ROW_H, hierarchy_order::Row, kit, pk, set_scroll_max};
use crate::controls_ctx::find_named_rect;
use me_ui::{UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(crate) const TRACK: &str = "HierarchyScrollbar";
pub(crate) const THUMB: &str = "HierarchyScrollThumb";
const WIDTH: f32 = 12.0;

pub(super) struct Viewport {
    pub start: usize,
    pub visible: usize,
    pub row_width: f32,
    height: f32,
    page: usize,
    max_start: usize,
    show_bar: bool,
}

impl Viewport {
    pub(super) fn new(state: &EditorState, rows: &[Row], width: f32, height: f32) -> Self {
        let page = ((height / ROW_H).floor() as usize).max(1);
        let max_start = rows.len().saturating_sub(page);
        let maximum = max_start as f32 * ROW_H;
        set_scroll_max(state, 0, maximum);
        let requested = state
            .script_ui
            .hierarchy_scroll
            .get()
            .unwrap_or(state.hier_scroll);
        let bounded = requested.clamp(0.0, maximum);
        if requested != bounded {
            state.script_ui.hierarchy_scroll.set(Some(bounded));
        }
        let mut start = ((bounded / ROW_H).floor() as usize).min(max_start);
        if let Some(index) = state
            .script_ui
            .reveal_hierarchy
            .take()
            .and_then(|entity| rows.iter().position(|row| row.entity == Some(entity)))
        {
            // Move just enough to keep the selected row fully on screen.
            start = start.clamp((index + 1).saturating_sub(page), index);
            state
                .script_ui
                .hierarchy_scroll
                .set(Some(start as f32 * ROW_H));
        }
        let show_bar = max_start > 0 && height >= 2.0 && width > WIDTH;
        Self {
            start,
            visible: (height / ROW_H).ceil() as usize + 1,
            row_width: if show_bar { width - WIDTH } else { width },
            height,
            page,
            max_start,
            show_bar,
        }
    }

    pub(super) fn attach(
        &self,
        tree: &mut UiTree,
        state: &EditorState,
        section: UiNodeId,
        body: UiNodeId,
    ) {
        if !self.show_bar {
            tree.add_child(section, body);
            return;
        }
        // Reserve a separate hit area. A press on the scrollbar must never select
        // or reparent the row under it, even on a narrow dock.
        let viewport = kit::row(tree, "HierarchyViewport", self.height, 0.0, [0.0; 2]);
        let style = &mut tree.get_mut(body).unwrap().style;
        style.width = Some(self.row_width);
        style.height = Some(self.height);
        tree.add_child(viewport, body);
        let track = tree.spawn(
            TRACK,
            WidgetKind::Panel,
            UiStyle {
                width: Some(WIDTH),
                height: Some(self.height),
                flex_shrink: 0.0,
                fill_color: pk::LINE,
                corner_radius: 0.0,
                clip_children: true,
                ..Default::default()
            },
        );
        let total = self.max_start + self.page;
        let height = (self.height * self.page as f32 / total as f32)
            .round()
            .clamp(24.0_f32.min(self.height * 0.5), self.height - 1.0);
        let top = (self.height - height) * (self.start as f32 / self.max_start as f32);
        let thumb = tree.spawn(
            THUMB,
            WidgetKind::Panel,
            UiStyle {
                absolute_pos: Some([2.0, top]),
                width: Some(WIDTH - 4.0),
                height: Some(height),
                fill_color: if state.hovered == THUMB {
                    pk::TEXT
                } else {
                    pk::MUTED
                },
                corner_radius: 4.0,
                ..Default::default()
            },
        );
        tree.get_mut(track).unwrap().accessible_label = Some(format!(
            "Hierarchy rows {} to {} of {total}",
            self.start + 1,
            self.start + self.page
        ));
        tree.add_child(track, thumb);
        tree.add_child(viewport, track);
        tree.add_child(section, viewport);
    }
}

fn geometry(tree: &UiTree) -> Option<(UiRect, UiRect)> {
    let track = find_named_rect(tree, TRACK)?;
    let thumb = find_named_rect(tree, THUMB)?;
    (thumb.height > 0.0 && track.height > thumb.height).then_some((track, thumb))
}

fn set_offset(state: &mut EditorState, offset: f32) {
    state.script_ui.reveal_hierarchy.set(None);
    state.script_ui.hierarchy_scroll.set(None);
    state.hier_scroll = offset.clamp(0.0, state.scroll_max.get()[0]);
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Drag {
    grab_fraction: f32,
    origin_y: f32,
    original_offset: f32,
}

pub(crate) fn press(tree: &UiTree, state: &mut EditorState, y: f32) -> Option<Drag> {
    let (track, thumb) = geometry(tree)?;
    let current = state
        .script_ui
        .hierarchy_scroll
        .get()
        .unwrap_or(state.hier_scroll);
    let offset = (current / ROW_H).floor() * ROW_H;
    if y < thumb.y || y > thumb.y + thumb.height {
        let page = (track.height / ROW_H).floor().max(1.0) * ROW_H;
        set_offset(
            state,
            if y < thumb.y {
                offset - page
            } else {
                offset + page
            },
        );
        return None;
    }
    set_offset(state, current);
    Some(Drag {
        grab_fraction: (y - thumb.y) / thumb.height,
        origin_y: y,
        original_offset: current,
    })
}

impl Drag {
    pub(crate) fn motion(self, tree: Option<&UiTree>, state: &mut EditorState, y: f32) -> bool {
        let Some((track, thumb)) = tree.and_then(geometry) else {
            return false;
        };
        if y == self.origin_y {
            // Rounding the thumb to physical pixels must not move a long list on click.
            set_offset(state, self.original_offset);
        } else {
            let top = y - track.y - self.grab_fraction * thumb.height;
            let ratio = (top / (track.height - thumb.height)).clamp(0.0, 1.0);
            let row = (ratio * state.scroll_max.get()[0] / ROW_H).round();
            set_offset(state, row * ROW_H);
        }
        true
    }

    pub(crate) fn cancel(self, state: &mut EditorState) {
        set_offset(state, self.original_offset);
    }
}
