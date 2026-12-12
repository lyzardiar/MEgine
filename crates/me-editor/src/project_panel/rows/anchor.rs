use super::{EditorState, Layout, ProjectItems, Row};
use crate::controls_ctx::{find_named_rect, region_at};
use me_ui::UiTree;

#[cfg(test)]
mod tests;

/// The underlying catalog row numbers stay stable for a single display snapshot,
/// even when their positions in the grid and sprite row spans change.
#[derive(Clone, Copy)]
struct Anchor {
    item: usize,
    slice: Option<usize>,
    row_fraction: f32,
    viewport_y: f32,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Reflow {
    pub(super) input: f32,
    offset: Option<f32>,
    browsing: Option<Anchor>,
    pointer: Option<([f32; 2], Anchor)>,
}

impl Reflow {
    pub(super) fn effective(&self, input: f32) -> f32 {
        if self.input == input {
            self.offset.unwrap_or(input)
        } else {
            input
        }
    }

    pub(super) fn capture(
        &mut self,
        layout: &Layout,
        state: &EditorState,
        items: ProjectItems<'_>,
    ) {
        self.browsing = self
            .pointer
            .take()
            .map(|(_, anchor)| anchor)
            .or_else(|| visible_selection(layout, state, items))
            .or(self.browsing)
            .or_else(|| first_visible(layout));
    }

    pub(super) fn position(&mut self, layout: &Layout, maximum: f32) {
        self.offset = self.browsing.map(|anchor| {
            let row = layout.row_for_item(anchor.item, anchor.slice);
            let top = layout.pixel_top(row);
            let height = layout.pixel_top(row + 1) - top;
            let y = anchor
                .viewport_y
                .clamp(0.0, (layout.viewport_height - 1.0).max(0.0));
            (top + height * anchor.row_fraction - y).clamp(0.0, maximum)
        });
    }

    fn end_gesture(&mut self) {
        self.pointer = None;
        self.browsing = None;
    }
}

fn capture_at(layout: &Layout, row: usize, item: usize, viewport_y: f32) -> Anchor {
    let top = layout.pixel_top(row);
    let height = layout.pixel_top(row + 1) - top;
    let fraction = (layout.previous_scroll + viewport_y - top) / height.max(1.0);
    let slice = match layout.row(row).0 {
        Row::Slice { slice, .. } => Some(slice),
        Row::Assets(_) => None,
    };
    Anchor {
        item,
        slice,
        row_fraction: fraction.clamp(0.0, 1.0),
        viewport_y,
    }
}

fn visible_selection(
    layout: &Layout,
    state: &EditorState,
    items: ProjectItems<'_>,
) -> Option<Anchor> {
    if layout.first_visible == layout.past_visible {
        return None;
    }
    let keyboard = (state.focus_panel == crate::state::FocusPanel::Project)
        .then_some(state.project_keyboard_cursor.as_ref())
        .flatten();
    let inspected = super::inspected(state);
    for selected in [keyboard, inspected.as_ref()].into_iter().flatten() {
        for row in layout.first_visible..layout.past_visible {
            for column in 0..layout.columns_at(items, row) {
                if layout.cursor(state, items, (row, column)).as_ref() != Some(selected) {
                    continue;
                }
                let item = match layout.row(row).0 {
                    Row::Assets(first) => first + column,
                    Row::Slice { item, .. } => item,
                };
                let y = ((layout.pixel_top(row) + layout.pixel_top(row + 1)) * 0.5
                    - layout.previous_scroll)
                    .clamp(0.0, (layout.viewport_height - 1.0).max(0.0));
                return Some(capture_at(layout, row, item, y));
            }
        }
    }
    None
}

fn first_visible(layout: &Layout) -> Option<Anchor> {
    if layout.first_visible == layout.past_visible {
        return None;
    }
    let row = layout.first_visible;
    let item = match layout.row(row).0 {
        Row::Assets(first) => first,
        Row::Slice { item, .. } => item,
    };
    Some(capture_at(
        layout,
        row,
        item,
        (layout.pixel_top(row) - layout.previous_scroll).max(0.0),
    ))
}

pub(crate) fn wheel(tree: &UiTree, state: &EditorState, point: [f32; 2]) {
    let [x, y] = point;
    let results = state.project_matches();
    let mut cache = state.project_rows.0.borrow_mut();
    let Some(layout) = cache
        .as_mut()
        .filter(|layout| layout.matches(state, results.as_ref(), layout.columns))
    else {
        return;
    };
    if layout.reflow.pointer.is_some_and(|(old, _)| old == point) {
        return;
    }
    layout.reflow.end_gesture();
    let grid = super::super::project_grid_id(state);
    if region_at(tree, x, y, &[&grid]).is_none() {
        return;
    }
    let Some(rect) = find_named_rect(tree, &grid) else {
        return;
    };
    let row_layer = find_named_rect(tree, "ProjectGrid::visible_rows").unwrap_or(rect);
    let painted_inset =
        row_layer.y - rect.y - (layout.pixel_top(layout.first_visible) - layout.previous_scroll);
    let viewport_y = y - rect.y - painted_inset;
    let row = layout.row_at(
        (layout.previous_scroll + viewport_y - layout.top).max(0.0),
        layout.asset_stride,
        layout.slice_stride,
    );
    if !(layout.first_visible..layout.past_visible).contains(&row) {
        return;
    }
    let mut hit = tree.hit_test(x, y);
    while let Some(node) = hit.and_then(|id| tree.get(id)) {
        let item = match layout.row(row).0 {
            Row::Assets(first) => node
                .name
                .strip_prefix("ProjItem_")
                .and_then(|index| index.parse::<usize>().ok())
                .filter(|item| (first..first + layout.columns).contains(item)),
            Row::Slice { item, slice } => {
                let items = state.project_view(results.as_deref());
                let source = items
                    .get(item)
                    .and_then(|entry| state.project_sprite_sources.get(&entry.path));
                source.and_then(|source| {
                    let id = source.slices.get(slice)?.id;
                    (node.name == format!("ProjSlice_{}-{id}", source.index)).then_some(item)
                })
            }
        };
        if let Some(item) = item {
            layout.reflow.pointer = Some((point, capture_at(layout, row, item, viewport_y)));
            return;
        }
        if node.name == grid {
            break;
        }
        hit = node.parent;
    }
}
