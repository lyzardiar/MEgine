use super::{DiskAssetEntry, EditorState};
use crate::asset_db::ProjectItems;
use me_base::AssetGuid;
use std::{
    cell::RefCell,
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
};

mod anchor;
pub(crate) use anchor::wheel as anchor_wheel;

#[derive(Default)]
pub(crate) struct Cache(RefCell<Option<Layout>>);

/// Keep the layout's per-frame invalidation check independent of the number of
/// expanded sprite sheets.
#[derive(Default)]
pub(crate) struct SheetExpansion {
    guids: HashSet<AssetGuid>,
    revision: u64,
}

impl SheetExpansion {
    pub(crate) fn is_empty(&self) -> bool { self.guids.is_empty() }
    pub(crate) fn contains(&self, guid: &AssetGuid) -> bool { self.guids.contains(guid) }

    pub(crate) fn insert(&mut self, guid: AssetGuid) -> bool {
        let changed = self.guids.insert(guid);
        if changed { self.revision = self.revision.wrapping_add(1); }
        changed
    }

    pub(crate) fn remove(&mut self, guid: &AssetGuid) -> bool {
        let changed = self.guids.remove(guid);
        if changed { self.revision = self.revision.wrapping_add(1); }
        changed
    }

    pub(crate) fn retain(&mut self, keep: impl FnMut(&AssetGuid) -> bool) {
        let before = self.guids.len();
        self.guids.retain(keep);
        if before != self.guids.len() { self.revision = self.revision.wrapping_add(1); }
    }
}

struct ExpandedSheet {
    item: usize,
    first_row: usize,
    end_row: usize,
    asset_rows_before: usize,
}

#[derive(Debug, PartialEq, Eq)]
enum Row {
    Assets(usize),
    Slice { item: usize, slice: usize },
}

struct Layout {
    revision: u64,
    folder: PathBuf,
    filtered: Option<Rc<[usize]>>,
    expansion_revision: u64,
    columns: usize,
    total_rows: usize,
    sheets: Vec<ExpandedSheet>,
    reveal: Option<(PathBuf, u32, Option<usize>)>,
    keyboard_position: Option<Position>,
    viewport_height: f32,
    asset_stride: f32,
    slice_stride: f32,
    top: f32,
    first_visible: usize,
    past_visible: usize,
    previous_scroll: f32,
    backward: bool,
    reflow: anchor::Reflow,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Cursor {
    Asset(PathBuf),
    Slice { path: PathBuf, key: me_asset::SpriteKey },
}

impl Layout {
    fn new(state: &EditorState, filtered: Option<&Rc<[usize]>>, columns: usize) -> Self {
        let items = state.project_view(filtered.map(Rc::as_ref));
        let expanded = &state.expanded_project_sprites;
        let mut spans = Vec::new();
        if !expanded.is_empty() {
            // Both the query indices and the catalog's direct children are in
            // display order. Locate sheets without visiting ordinary assets.
            let indices = filtered.map(|indices| indices.as_ref()).or_else(|| {
                state.asset_children.get(&state.current_dir)
                    .filter(|children| children.len() == items.len())
                    .map(Vec::as_slice)
            });
            spans.extend(state.project_sprite_sources.iter().filter_map(|(path, source)| {
                if !expanded.contains(&source.guid) || source.slices.is_empty() { return None; }
                let item = match indices {
                    Some(indices) => indices.binary_search(&source.index).ok().filter(|&index| items[index].path == *path),
                    None => items.iter().position(|entry| entry.path == *path),
                }?;
                Some((item, source.slices.len()))
            }));
            spans.sort_unstable_by_key(|&(item, _)| item);
        }
        let mut slice_rows = 0;
        let sheets = spans.into_iter().map(|(item, slice_count)| {
            let asset_rows_before = item / columns + 1;
            let first_row = asset_rows_before + slice_rows;
            let end_row = first_row + slice_count;
            slice_rows += slice_count;
            ExpandedSheet { item, first_row, end_row, asset_rows_before }
        }).collect();
        let asset_rows = items.len().div_ceil(columns);
        Self {
            revision: state.asset_index_revision,
            folder: state.current_dir.clone(),
            filtered: filtered.cloned(),
            expansion_revision: state.expanded_project_sprites.revision,
            columns,
            total_rows: asset_rows + slice_rows,
            sheets,
            reveal: None,
            keyboard_position: None,
            viewport_height: 0.0,
            asset_stride: crate::kit::ROW_H,
            slice_stride: crate::kit::ROW_H,
            top: 0.0,
            first_visible: 0,
            past_visible: 0,
            previous_scroll: 0.0,
            backward: false,
            reflow: Default::default(),
        }
    }

    fn matches(
        &self,
        state: &EditorState,
        filtered: Option<&Rc<[usize]>>,
        columns: usize,
    ) -> bool {
        self.columns == columns && self.same_view(state, filtered)
    }

    fn same_view(&self, state: &EditorState, filtered: Option<&Rc<[usize]>>) -> bool {
        self.revision == state.asset_index_revision
            && self.folder == state.current_dir
            && self.expansion_revision == state.expanded_project_sprites.revision
            && match (self.filtered.as_ref(), filtered) {
                (Some(before), Some(after)) => Rc::ptr_eq(before, after),
                (None, None) => true,
                _ => false,
            }
    }

    // Each expanded sheet contributes one span, independent of its slice count.
    fn row(&self, index: usize) -> (Row, usize) {
        let preceding = self.sheets.partition_point(|sheet| sheet.end_row <= index);
        if let Some(sheet) = self
            .sheets
            .get(preceding)
            .filter(|sheet| sheet.first_row <= index)
        {
            return (
                Row::Slice {
                    item: sheet.item,
                    slice: index - sheet.first_row,
                },
                sheet.asset_rows_before,
            );
        }
        let skipped_slices = self.sheets[..preceding]
            .last()
            .map_or(0, |sheet| sheet.end_row - sheet.asset_rows_before);
        let asset_rows_before = index - skipped_slices;
        (
            Row::Assets(asset_rows_before * self.columns),
            asset_rows_before,
        )
    }

    fn row_for_item(&self, item: usize, slice: Option<usize>) -> usize {
        if let Some(slice) = slice
            && let Ok(at) = self.sheets.binary_search_by_key(&item, |sheet| sheet.item)
        {
            let sheet = &self.sheets[at];
            if slice < sheet.end_row - sheet.first_row { return sheet.first_row + slice; }
        }
        let group = item / self.columns;
        let before = self.sheets.partition_point(|sheet| sheet.asset_rows_before <= group);
        self.sheets[..before].last()
            .map_or(group, |sheet| group + sheet.end_row - sheet.asset_rows_before)
    }

    fn pixel_top(&self, row: usize) -> f32 {
        self.top + self.row_top(row, self.asset_stride, self.slice_stride)
    }

    fn row_top(&self, index: usize, asset_stride: f32, slice_stride: f32) -> f32 {
        let (_, assets_before) = self.row(index);
        assets_before as f32 * asset_stride + (index - assets_before) as f32 * slice_stride
    }

    fn row_at(&self, offset: f32, asset_stride: f32, slice_stride: f32) -> usize {
        if self.sheets.is_empty() {
            return ((offset / asset_stride) as usize).min(self.total_rows);
        }
        let mut first = 0;
        let mut end = self.total_rows;
        while first < end {
            let middle = first + (end - first) / 2;
            if self.row_top(middle + 1, asset_stride, slice_stride) <= offset {
                first = middle + 1;
            } else {
                end = middle;
            }
        }
        first
    }

    fn reveal(
        &mut self,
        state: &EditorState,
        items: ProjectItems<'_>,
        path: &Path,
        slice_id: u32,
    ) -> Option<usize> {
        if let Some((cached_path, cached_slice, row)) = &self.reveal
            && cached_path == path
            && *cached_slice == slice_id
        {
            return *row;
        }
        let row = items
            .iter()
            .position(|entry| entry.path == path)
            .map(|item| {
                let slice = (slice_id != 0 && self.sheets.binary_search_by_key(&item, |sheet| sheet.item).is_ok()).then(|| {
                    state.project_sprite_sources.get(path)?.slices.iter().position(|slice| slice.id == slice_id)
                }).flatten();
                self.row_for_item(item, slice)
            });
        self.reveal = Some((path.to_owned(), slice_id, row));
        row
    }
}

pub(super) fn build(
    tree: &mut me_ui::UiTree,
    state: &EditorState,
    grid: me_ui::UiNodeId,
    filtered: Option<&Rc<[usize]>>,
    width: f32,
    height: f32,
    list: bool,
) {
    use super::{
        ROW_H, TreeRowSpec, UiStyle, WidgetKind, asset_icon, asset_list_row, asset_tile, kit, pk,
        row_icon, set_scroll_max, thumbnails,
    };
    use crate::state::FocusPanel;

    let items = state.project_view(filtered.map(Rc::as_ref));
    let zoom = state.project_zoom;
    let tile_height = zoom + 28.0;
    let [left, top, bottom, gap] = if list {
        [4.0, 4.0, 4.0, 0.0]
    } else {
        [12.0, 10.0, 6.0, 6.0]
    };
    let columns = if list {
        1
    } else {
        ((width - 2.0 * left + gap) / (zoom + 22.0))
            .floor()
            .max(1.0) as usize
    };
    let asset_stride = if list { ROW_H } else { tile_height + gap };
    let slice_stride = ROW_H + gap;

    let reveal_path = state.tile_palette.project_reveal();
    let script_reveal = state.script_ui.project_reveal.replace(false);
    let requested = if script_reveal { state.selected_asset.as_deref() } else { reveal_path.as_deref() };
    let ping_target = state.inspector_pro.project_ping.as_ref().and_then(|ping| {
        (ping.pulse().is_some() && ping.pending_scroll.replace(false))
            .then(|| (ping.path.clone(), ping.slice_id.unwrap_or(0)))
    });
    let input = state.script_ui.project_scroll.get().unwrap_or(state.project_scroll);

    let mut cache = state.project_rows.0.borrow_mut();
    let previous = cache.as_ref().filter(|layout| {
        layout.same_view(state, filtered)
            && layout.reflow.input == input
            && requested.is_none()
            && ping_target.is_none()
    });
    let mut reflow = previous.map_or_else(anchor::Reflow::default, |layout| layout.reflow);
    reflow.input = input;
    let geometry_changed = previous.is_some_and(|layout| {
        layout.columns != columns || layout.top != top || layout.viewport_height != height
            || layout.asset_stride != asset_stride || layout.slice_stride != slice_stride
    });
    if geometry_changed && let Some(previous) = previous {
        reflow.capture(previous, state, items);
    }
    if cache.as_ref().is_none_or(|layout| !layout.matches(state, filtered, columns)) {
        *cache = Some(Layout::new(state, filtered, columns));
    }
    let layout = cache.as_mut().unwrap();
    layout.viewport_height = height;
    layout.asset_stride = asset_stride;
    layout.slice_stride = slice_stride;
    layout.top = top;
    let total_height = layout.pixel_top(layout.total_rows) - gap + bottom;
    let maximum = (total_height - height).max(0.0);
    set_scroll_max(state, 2, maximum);
    if geometry_changed { reflow.position(layout, maximum); }
    layout.reflow = reflow;
    let mut scroll = reflow.effective(input).clamp(0.0, maximum);
    if let Some(path) = requested
        && let Some(row) = layout.reveal(state, items, path, state.project_sprite_slice)
    {
        let row_top = layout.row_top(row, asset_stride, slice_stride);
        let ping = state
            .prefab_ui
            .ping
            .as_ref()
            .is_some_and(|(asset, time)| asset == path && time.elapsed().as_millis() < 600)
            || state
                .inspector_pro
                .project_ping
                .as_ref()
                .is_some_and(|p| p.path == path && p.pulse().is_some());
        let offset = if ping {
            let row_height = layout.row_top(row + 1, asset_stride, slice_stride) - row_top - gap;
            row_top - (height - row_height) * 0.5
        } else {
            row_top
        };
        scroll = offset.clamp(0.0, maximum);
        if script_reveal {
            state.script_ui.project_scroll.set(Some(scroll));
        } else {
            state.tile_palette.set_project_reveal_offset(scroll);
        }
    } else if let Some((path, slice_id)) = ping_target
        && let Some(row) = layout.reveal(state, items, &path, slice_id)
    {
        let row_top = layout.row_top(row, asset_stride, slice_stride);
        let row_height = layout.row_top(row + 1, asset_stride, slice_stride) - row_top - gap;
        scroll = (row_top - (height - row_height) * 0.5).clamp(0.0, maximum);
        state.script_ui.project_scroll.set(Some(scroll));
    }

    let first = layout.row_at((scroll - top).max(0.0), asset_stride, slice_stride);
    if scroll != layout.previous_scroll {
        layout.backward = scroll < layout.previous_scroll;
        layout.previous_scroll = scroll;
    }
    layout.first_visible = first;
    layout.past_visible = first;
    let visible_top = top + layout.row_top(first, asset_stride, slice_stride) - scroll;
    let visible = tree.spawn(
        "ProjectGrid::visible_rows",
        WidgetKind::Panel,
        UiStyle {
            width: Some((width - 2.0 * left).max(0.0)),
            height: Some(height - visible_top),
            absolute_pos: Some([left, visible_top]),
            gap,
            ..Default::default()
        },
    );
    tree.add_child(grid, visible);

    let focused_panel = state.focus_panel == FocusPanel::Project;
    for row_index in first..layout.total_rows {
        if top + layout.row_top(row_index, asset_stride, slice_stride) >= scroll + height {
            break;
        }
        let row = match layout.row(row_index).0 {
            Row::Assets(item) if list => {
                let row = asset_list_row(tree, state, item, &items[item], focused_panel, width - 2.0 * left);
                if row_index % 2 == 1 {
                    let style = tree.get(row).unwrap().style;
                    if style.fill_color == pk::CLEAR {
                        tree.set_style(row, UiStyle { fill_color: pk::ZEBRA, ..style });
                    }
                }
                row
            }
            Row::Assets(first) => {
                let row = kit::row(
                    tree,
                    format!("ProjectGrid::row_{row_index}"),
                    tile_height,
                    gap,
                    [0.0; 2],
                );
                for item in first..(first + columns).min(items.len()) {
                    let tile = asset_tile(tree, state, item, &items[item], zoom, focused_panel);
                    tree.add_child(row, tile);
                }
                row
            }
            Row::Slice { item, slice } => {
                let entry = &items[item];
                let source = &state.project_sprite_sources[&entry.path];
                let slice = &source.slices[slice];
                let (icon, icon_color) = asset_icon(entry, false);
                let label = format!("{} / {}", entry.name, slice.name);
                let row = kit::tree_row(
                    tree,
                    state,
                    TreeRowSpec {
                        id: format!("ProjSlice_{}-{}", source.index, slice.id),
                        depth: 1,
                        expanded: None,
                        fold_id: String::new(),
                        icon,
                        icon_color,
                        label: &label,
                        label_color: pk::TEXT,
                        suffix: None,
                        badge: Some((&format!("#{}", slice.id), pk::MUTED)),
                        selected: super::selection::highlighted(state, &Cursor::Slice { path: entry.path.clone(), key: me_asset::SpriteKey { guid: source.guid, slice_id: slice.id } }),
                        focused_panel,
                    },
                );
                if matches!(&state.project_keyboard_cursor, Some(Cursor::Slice { path, key }) if path == &entry.path && key.guid == source.guid && key.slice_id == slice.id) {
                    let style = tree.get(row).unwrap().style;
                    tree.set_style(row, UiStyle { border_width: 2.0, border_color: pk::HI, ..style });
                }
                if let Some(icon) = row_icon(tree, row) {
                    let _ =
                        thumbnails::attach_slice(tree, icon, row_index, source.index, entry, slice);
                }
                if list && row_index % 2 == 1 {
                    let style = tree.get(row).unwrap().style;
                    if style.fill_color == pk::CLEAR {
                        tree.set_style(row, UiStyle { fill_color: pk::ZEBRA, ..style });
                    }
                }
                super::apply_ping_highlight(tree, state, row, &entry.path, Some(slice.id));
                row
            }
        };
        tree.add_child(visible, row);
        layout.past_visible = row_index + 1;
    }
}

/// The layout can be offset by a zoom reflow or reveal even when the input
/// scroll value has not changed. Use the actual position of the painted rows.
pub(super) fn marquee_view(state: &EditorState) -> Option<(f32, f32, u64)> {
    let cache = state.project_rows.0.borrow();
    let layout = cache.as_ref()?;
    if !layout.same_view(state, state.project_matches().as_ref()) { return None; }
    Some((layout.previous_scroll, layout.pixel_top(layout.first_visible), layout.expansion_revision))
}

/// Each child of the row layer corresponds to one virtual row. Looking up
/// a slice by position avoids searching a large sheet by ID on every motion.
pub(super) fn marquee_cursor(state: &EditorState, row: usize, col: usize) -> Option<Cursor> {
    let cache = state.project_rows.0.borrow();
    let layout = cache.as_ref()?;
    let items = state.project_view(layout.filtered.as_deref());
    layout.cursor(state, items, (layout.first_visible + row, col))
}

/// Project an area in unscrolled row-layer coordinates. Only the displayed
/// page is requested during a drag. Resolve the full span once on release.
pub(super) fn marquee_items(
    state: &EditorState,
    area: me_ui::UiRect,
    width: f32,
) -> (HashSet<Cursor>, Option<Cursor>) {
    let mut hits = HashSet::new();
    let mut last = None;
    if area.width <= 0.0 || area.height <= 0.0 || area.x >= width || area.x + area.width <= 0.0 {
        return (hits, last);
    }
    let cache = state.project_rows.0.borrow();
    let Some(layout) = cache.as_ref() else { return (hits, last) };
    let items = state.project_view(layout.filtered.as_deref());
    let gap = layout.slice_stride - super::ROW_H;
    let tile_width = state.project_zoom + 16.0;
    let first = layout.row_at((area.y - layout.top).max(0.0), layout.asset_stride, layout.slice_stride);
    for row in first..layout.total_rows {
        if layout.pixel_top(row) >= area.y + area.height { break; }
        if layout.pixel_top(row + 1) - gap <= area.y { continue; }
        let slice = matches!(layout.row(row).0, Row::Slice { .. });
        for col in 0..layout.columns_at(items, row) {
            let x = col as f32 * (tile_width + gap);
            if x >= area.x + area.width { break; }
            if !slice && x + tile_width <= area.x { continue; }
            if let Some(cursor) = layout.cursor(state, items, (row, col)) {
                last = Some(cursor.clone());
                hits.insert(cursor);
            }
        }
    }
    (hits, last)
}

pub(crate) fn reset(state: &EditorState) {
    state.project_rows.0.borrow_mut().take();
}

pub(crate) fn scroll(state: &mut EditorState, step: f32) {
    let offset = take_scroll_offset(state);
    state.project_scroll = (offset - step).clamp(0.0, state.scroll_max.get()[2]);
}

pub(super) fn marquee_scroll(state: &mut EditorState, next: f32) {
    // Clear any pending reveal/reflow like wheel scroll, but the drag uses
    // the clamped offset of the painted page, even after a resize.
    take_scroll_offset(state);
    state.project_scroll = next;
}

fn take_scroll_offset(state: &mut EditorState) -> f32 {
    let tile_reveal = state.tile_palette.take_project_reveal_offset();
    let reveal = tile_reveal.or(state.script_ui.project_scroll.take());
    state.script_ui.project_reveal.set(false);
    let input = reveal.unwrap_or(state.project_scroll);
    let results = state.project_matches();
    let mut cache = state.project_rows.0.borrow_mut();
    if let Some(layout) = cache.as_mut().filter(|layout| layout.same_view(state, results.as_ref())) {
        let offset = reveal.unwrap_or_else(|| layout.reflow.effective(input));
        layout.reflow = Default::default();
        offset
    } else {
        input
    }
}

/// Capture just the displayed page when a native refresh is requested. Never
/// expand the search or walk a sheet's off-screen slices for this operation.
pub(crate) fn visible_image_paths(state: &EditorState) -> HashSet<PathBuf> {
    const LIMIT: usize = 2048;
    let mut paths = HashSet::new();
    let cache = state.project_rows.0.borrow();
    let Some(layout) = cache.as_ref() else { return paths };
    if layout.folder != state.current_dir || layout.revision != state.asset_index_revision {
        return paths;
    }
    let items = state.project_view(layout.filtered.as_deref());
    for row in layout.first_visible..layout.past_visible {
        let (first, count) = match layout.row(row).0 {
            Row::Assets(first) => (first, layout.columns),
            Row::Slice { item, .. } => (item, 1),
        };
        for index in first..first.saturating_add(count).min(items.len()) {
            let entry = &items[index];
            if !entry.is_dir && !paths.contains(&entry.path) && super::thumbnails::supports_image(&entry.path) {
                paths.insert(entry.path.clone());
                if paths.len() == LIMIT { return paths; }
            }
        }
    }
    paths
}

/// A second row lets idle workers continue when the nearest row is already warm.
/// Bound the candidate window independently of the cache's in-flight budget.
/// Keep the existing cap on very wide grids, and never cross an expanded sheet.
pub(crate) fn adjacent_assets(state: &EditorState, mut visit: impl FnMut(&DiskAssetEntry)) {
    if !state.external_projects.thumbnail_prefetch() { return; }
    let cache = state.project_rows.0.borrow();
    let Some(layout) = cache.as_ref() else { return };
    if layout.folder != state.current_dir || layout.revision != state.asset_index_revision
        || layout.first_visible == layout.past_visible { return; }
    let items = state.project_view(layout.filtered.as_deref());
    let rows = match layout.columns {
        1 => 4,
        2..=10 => 2,
        _ => 1,
    };
    let mut remaining = 16;
    for delta in 0..rows {
        let row = if layout.backward {
            let Some(index) = layout.first_visible.checked_sub(1 + delta) else { break };
            index
        } else {
            layout.past_visible + delta
        };
        if row >= layout.total_rows { break; }
        let Row::Assets(first) = layout.row(row).0 else { break };
        for item in first..(first + layout.columns.min(10).min(remaining)).min(items.len()) {
            visit(&items[item]);
            remaining -= 1;
        }
    }
}

// Keep one position hint. Moving one step does not need the rest of the directory
// or the other slices of a sheet, and scrolling still uses the virtual row spans.
type Position = (usize, usize);

impl Layout {
    fn columns_at(&self, items: ProjectItems<'_>, row: usize) -> usize {
        match self.row(row).0 {
            Row::Assets(first) => items.len().saturating_sub(first).min(self.columns),
            Row::Slice { .. } => 1,
        }
    }

    fn cursor(&self, state: &EditorState, items: ProjectItems<'_>, (row, column): Position) -> Option<Cursor> {
        if row >= self.total_rows || column >= self.columns_at(items, row) { return None; }
        match self.row(row).0 {
            Row::Assets(first) => Some(Cursor::Asset(items.get(first + column)?.path.clone())),
            Row::Slice { item, slice } => {
                let path = &items.get(item)?.path;
                let source = state.project_sprite_sources.get(path)?;
                let key = me_asset::SpriteKey { guid: source.guid, slice_id: source.slices.get(slice)?.id };
                Some(Cursor::Slice { path: path.clone(), key })
            }
        }
    }

    fn locate(&mut self, state: &EditorState, items: ProjectItems<'_>, target: &Cursor) -> Option<Position> {
        if let Some(at) = self.keyboard_position && self.cursor(state, items, at).as_ref() == Some(target) {
            return Some(at);
        }
        let (path, slice_id) = match target {
            Cursor::Asset(path) => (path, 0),
            Cursor::Slice { path, key } => (path, key.slice_id),
        };
        let row = self.reveal(state, items, path, slice_id)?;
        match self.row(row).0 {
            Row::Assets(first) => (0..self.columns_at(items, row))
                .find(|column| items[first + column].path == *path).map(|column| (row, column)),
            Row::Slice { .. } => (self.cursor(state, items, (row, 0)).as_ref() == Some(target)).then_some((row, 0)),
        }
    }

    fn vertical(&self, items: ProjectItems<'_>, (row, col): Position, next: usize) -> Position {
        // A slice takes the whole line. Return to its parent column on ArrowUp.
        let column = match (self.row(row).0, self.row(next).0) {
            (Row::Slice { item, .. }, Row::Assets(first)) if (first..first + self.columns).contains(&item) => item - first,
            _ => col.min(self.columns_at(items, next).saturating_sub(1)),
        };
        (next, column)
    }

    fn page(&self, row: usize, down: bool) -> usize {
        let top = self.row_top(row, self.asset_stride, self.slice_stride);
        let distance = self.viewport_height.max(1.0);
        let offset = if down { top + distance } else { (top - distance).max(0.0) };
        let next = self.row_at(offset, self.asset_stride, self.slice_stride);
        if down { next.max(row + 1).min(self.total_rows - 1) } else { next.min(row.saturating_sub(1)) }
    }
}

fn inspected(state: &EditorState) -> Option<Cursor> {
    let path = state.selected_asset.clone()?;
    if state.project_sprite_slice == 0 { return Some(Cursor::Asset(path)); }
    let key = me_asset::SpriteKey { guid: state.project_sprite_sources.get(&path)?.guid, slice_id: state.project_sprite_slice };
    Some(Cursor::Slice { path, key })
}

// A previous click in another folder or search cannot seed the range.
pub(super) fn visible_inspection(state: &EditorState) -> Option<Cursor> {
    let target = inspected(state)?;
    let filtered = state.project_matches();
    let mut cache = state.project_rows.0.borrow_mut();
    let layout = cache.as_mut()?;
    if !layout.matches(state, filtered.as_ref(), layout.columns) { return None; }
    let items = state.project_view(filtered.as_deref());
    layout.locate(state, items, &target)?;
    Some(target)
}

// Only range selection, select all and copying paths need display order.
pub(super) fn displayed(state: &EditorState) -> Vec<Cursor> {
    let filtered = state.project_matches();
    let cache = state.project_rows.0.borrow();
    let Some(layout) = cache.as_ref() else { return Vec::new(); };
    if !layout.matches(state, filtered.as_ref(), layout.columns) { return Vec::new(); }
    let items = state.project_view(filtered.as_deref());
    let mut order = Vec::with_capacity(items.len());
    for row in 0..layout.total_rows {
        for col in 0..layout.columns_at(items, row) {
            if let Some(cursor) = layout.cursor(state, items, (row, col)) { order.push(cursor); }
        }
    }
    order
}

pub(crate) fn key(state: &mut EditorState, app: &mut me_app::App, code: winit::keyboard::KeyCode, shift: bool, ctrl: bool, alt: bool, repeat: bool) -> bool {
    use winit::keyboard::KeyCode as K;
    if !super::selection::keyboard_active(state) { return false; }
    if ctrl && !alt && code == K::KeyA {
        if !super::selection::select_all(state) { return false; }
        super::selection::preview_single(state, app);
        return true;
    }
    if ctrl && alt && code == K::KeyC && (super::selection::count(state) > 0 || super::selection::has_foreign_target(state)) {
        return crate::control_actions::handle_unity_command("AssetCopyPathBtn", state, app, None);
    }
    if ctrl || alt { return false; }
    if !shift && super::batch::key(state, app, code, repeat) { return true; }
    if !matches!(code, K::Home | K::End | K::PageDown | K::PageUp | K::ArrowLeft | K::ArrowRight
        | K::ArrowUp | K::ArrowDown | K::Enter | K::NumpadEnter) { return false; }
    let mut cache = state.project_rows.0.borrow_mut();
    let Some(layout) = cache.as_mut() else { return false; };
    let filtered = state.project_matches();
    if layout.total_rows == 0 || !layout.matches(state, filtered.as_ref(), layout.columns) { return false; }
    let items = state.project_view(filtered.as_deref());
    let selected = state.project_keyboard_cursor.clone().or_else(|| inspected(state));
    let found = selected.as_ref().and_then(|cursor| layout.locate(state, items, cursor));
    let (row, col) = found.unwrap_or((0, 0));
    let last = layout.total_rows - 1;
    let next = match code {
        K::Home => (0, 0),
        K::End => (last, layout.columns_at(items, last).saturating_sub(1)),
        K::Enter | K::NumpadEnter => {
            if super::selection::is_multi(state) {
                state.status_message = "Choose a single Project item before opening it".into();
                return true;
            }
            let Some(target) = found.and_then(|at| layout.cursor(state, items, at)) else { return true; };
            if super::selection::has_foreign_target(state) && !super::selection::highlighted(state, &target) {
                state.status_message = "Select the focused Project item before opening it".into();
                return true;
            }
            drop(cache);
            super::hit::Context::select_cursor(state, app, target, true);
            return true;
        }
        _ if found.is_none() => (0, 0),
        K::ArrowLeft => (row, col.saturating_sub(1)),
        K::ArrowRight => (row, (col + 1).min(layout.columns_at(items, row).saturating_sub(1))),
        K::ArrowUp => layout.vertical(items, (row, col), row.saturating_sub(1)),
        K::ArrowDown => layout.vertical(items, (row, col), (row + 1).min(last)),
        K::PageUp | K::PageDown => layout.vertical(items, (row, col), layout.page(row, code == K::PageDown)),
        _ => return false,
    };
    let Some(target) = layout.cursor(state, items, next) else { return true; };
    layout.keyboard_position = Some(next);
    let top = layout.row_top(next.0, layout.asset_stride, layout.slice_stride);
    let bottom = layout.top + layout.row_top(next.0 + 1, layout.asset_stride, layout.slice_stride);
    let input = state.script_ui.project_scroll.get().unwrap_or(state.project_scroll);
    let scroll = layout.reflow.effective(input);
    layout.reflow = Default::default();
    let next_scroll = if top < scroll { top } else { scroll.max(bottom - layout.viewport_height).min(top) };
    drop(cache);
    state.project_scroll = next_scroll.clamp(0.0, state.scroll_max.get()[2].max(0.0));
    state.script_ui.project_scroll.set(None);
    state.tile_palette.take_project_reveal_offset();
    super::selection::keyboard_extend(state, target, shift);
    super::selection::after_key(state, app, code, repeat);
    true
}

#[cfg(test)]
mod tests;
