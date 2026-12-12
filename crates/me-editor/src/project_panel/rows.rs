use super::{DiskAssetEntry, EditorState};
use std::{
    cell::RefCell,
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Default)]
pub(crate) struct Cache(RefCell<Option<Layout>>);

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
    filtered: Option<Rc<[DiskAssetEntry]>>,
    expanded: HashSet<me_base::AssetGuid>,
    columns: usize,
    total_rows: usize,
    sheets: Vec<ExpandedSheet>,
    reveal: Option<(PathBuf, u32, Option<usize>)>,
    viewport_height: f32,
    asset_stride: f32,
    slice_stride: f32,
    top: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cursor {
    Asset(PathBuf),
    Slice { path: PathBuf, key: me_asset::SpriteKey },
}

impl Layout {
    fn new(state: &EditorState, filtered: Option<&Rc<[DiskAssetEntry]>>, columns: usize) -> Self {
        let items = filtered.map_or(state.disk_entries.as_slice(), |items| items.as_ref());
        let mut sheets = Vec::new();
        let mut slice_rows = 0;
        if !state.expanded_project_sprites.is_empty() {
            for (item, entry) in items.iter().enumerate() {
                let Some(source) = state.project_sprite_sources.get(&entry.path) else {
                    continue;
                };
                if !state.expanded_project_sprites.contains(&source.guid)
                    || source.slices.is_empty()
                {
                    continue;
                }
                let asset_rows_before = item / columns + 1;
                let first_row = asset_rows_before + slice_rows;
                let end_row = first_row + source.slices.len();
                sheets.push(ExpandedSheet {
                    item,
                    first_row,
                    end_row,
                    asset_rows_before,
                });
                slice_rows += source.slices.len();
            }
        }
        let asset_rows = items.len().div_ceil(columns);
        Self {
            revision: state.asset_index_revision,
            folder: state.current_dir.clone(),
            filtered: filtered.cloned(),
            expanded: state.expanded_project_sprites.clone(),
            columns,
            total_rows: asset_rows + slice_rows,
            sheets,
            reveal: None,
            viewport_height: 0.0,
            asset_stride: ROW_H,
            slice_stride: ROW_H,
            top: 0.0,
        }
    }

    fn matches(
        &self,
        state: &EditorState,
        filtered: Option<&Rc<[DiskAssetEntry]>>,
        columns: usize,
    ) -> bool {
        self.revision == state.asset_index_revision
            && self.folder == state.current_dir
            && self.columns == columns
            && self.expanded == state.expanded_project_sprites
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
        items: &[DiskAssetEntry],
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
                if slice_id != 0
                    && let Ok(index) = self.sheets.binary_search_by_key(&item, |sheet| sheet.item)
                    && let Some(source) = state.project_sprite_sources.get(path)
                    && let Some(slice) = source.slices.iter().position(|slice| slice.id == slice_id)
                {
                    return self.sheets[index].first_row + slice;
                }
                let group = item / self.columns;
                let before = self
                    .sheets
                    .partition_point(|sheet| sheet.asset_rows_before <= group);
                self.sheets[..before].last().map_or(group, |sheet| {
                    group + sheet.end_row - sheet.asset_rows_before
                })
            });
        self.reveal = Some((path.to_owned(), slice_id, row));
        row
    }
}

pub(super) fn build(
    tree: &mut me_ui::UiTree,
    state: &EditorState,
    grid: me_ui::UiNodeId,
    filtered: Option<&Rc<[DiskAssetEntry]>>,
    width: f32,
    height: f32,
    list: bool,
) {
    use super::{
        ROW_H, TreeRowSpec, UiStyle, WidgetKind, asset_icon, asset_list_row, asset_tile, kit, pk,
        row_icon, set_scroll_max, thumbnails,
    };
    use crate::state::FocusPanel;

    let items = filtered.map_or(state.disk_entries.as_slice(), |items| items.as_ref());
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

    let mut cache = state.project_rows.0.borrow_mut();
    if cache
        .as_ref()
        .is_none_or(|layout| !layout.matches(state, filtered, columns))
    {
        *cache = Some(Layout::new(state, filtered, columns));
    }
    let layout = cache.as_mut().unwrap();
    layout.viewport_height = height;
    layout.asset_stride = asset_stride;
    layout.slice_stride = slice_stride;
    layout.top = top;
    let total_height =
        top + layout.row_top(layout.total_rows, asset_stride, slice_stride) - gap + bottom;
    let maximum = (total_height - height).max(0.0);
    set_scroll_max(state, 2, maximum);

    let reveal_path = state.tile_palette.project_reveal();
    let script_reveal = state.script_ui.project_reveal.replace(false);
    let requested = if script_reveal {
        state.selected_asset.as_deref()
    } else {
        reveal_path.as_deref()
    };
    let mut scroll = state
        .script_ui
        .project_scroll
        .get()
        .unwrap_or(state.project_scroll)
        .clamp(0.0, maximum);
    if let Some(path) = requested
        && let Some(row) = layout.reveal(state, items, path, state.project_sprite_slice)
    {
        let row_top = layout.row_top(row, asset_stride, slice_stride);
        let ping = state
            .prefab_ui
            .ping
            .as_ref()
            .is_some_and(|(asset, time)| asset == path && time.elapsed().as_millis() < 600);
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
    }

    let first = layout.row_at((scroll - top).max(0.0), asset_stride, slice_stride);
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
                asset_list_row(tree, state, item, &items[item], focused_panel)
            }
            Row::Assets(first) => {
                let row = kit::row(
                    tree,
                    format!("ProjectGrid::row_{row_index}"),
                    tile_height,
                    gap,
                    [0.0; 2],
                );
                for (item, entry) in
                    (first..).zip(&items[first..(first + columns).min(items.len())])
                {
                    let tile = asset_tile(tree, state, item, entry, zoom, focused_panel);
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
                        selected: state.selected_asset.as_ref() == Some(&entry.path)
                            && state.project_sprite_slice == slice.id
                            || matches!(&state.project_keyboard_cursor, Some(Cursor::Slice { path, key }) if path == &entry.path && key.guid == source.guid && key.slice_id == slice.id),
                        focused_panel,
                    },
                );
                if let Some(icon) = row_icon(tree, row) {
                    let _ =
                        thumbnails::attach_slice(tree, icon, row_index, source.index, entry, slice);
                }
                row
            }
        };
        tree.add_child(visible, row);
    }
}

fn nav_rows(state: &EditorState, layout: &Layout) -> Vec<Vec<Cursor>> {
    let filtered = state.project_matches();
    let items = filtered.as_deref().unwrap_or(&state.disk_entries);
    (0..layout.total_rows).map(|index| match layout.row(index).0 {
        Row::Assets(first) => {
            let end = (first + layout.columns).min(items.len());
            Some(items[first..end].iter().map(|entry| Cursor::Asset(entry.path.clone())).collect())
        }
        Row::Slice { item, slice } => {
            let entry = items.get(item)?;
            let source = state.project_sprite_sources.get(&entry.path)?;
            let slice = source.slices.get(slice)?;
            Some(vec![Cursor::Slice { path: entry.path.clone(), key: me_asset::SpriteKey { guid: source.guid, slice_id: slice.id } }])
        }
    }).map(Option::unwrap_or_default).collect()
}

fn vertical_column(rows: &[Vec<Cursor>], current: &Cursor, target_row: usize, fallback: usize) -> usize {
    let same_asset = match current {
        Cursor::Asset(path) | Cursor::Slice { path, .. } => Some(path),
    };
    same_asset.and_then(|path| rows[target_row].iter().position(|candidate| match candidate {
        Cursor::Asset(candidate) => candidate == path,
        Cursor::Slice { path: candidate, .. } => candidate == path,
    })).unwrap_or_else(|| fallback.min(rows[target_row].len() - 1))
}

pub(crate) fn key(state: &mut EditorState, app: &mut me_app::App, code: winit::keyboard::KeyCode, _shift: bool) -> bool {
    use crate::state::{FocusPanel, OpenMenu};
    use winit::keyboard::KeyCode as K;
    if state.focus_panel != FocusPanel::Project || state.focused_input != crate::state::FocusedInput::None
        || state.open_menu != OpenMenu::None || state.submenu_id.is_some()
        || state.active_modal != crate::state::ActiveModal::None || state.is_playing || state.script_debug.paused.is_some()
    { return false; }
    let mut cache = state.project_rows.0.borrow_mut();
    let Some(layout) = cache.as_mut() else { return false; };
    let filtered = state.project_matches();
    if !layout.matches(state, filtered.as_ref(), layout.columns) { return false; }
    let rows = nav_rows(state, layout);
    if rows.is_empty() || rows.iter().any(Vec::is_empty) { return false; }
    let Some(first) = rows.iter().find_map(|row| row.first()).cloned() else { return false; };
    let selected = state.project_keyboard_cursor.clone().or_else(|| state.selected_asset.as_ref().map(|path| {
        if state.project_sprite_slice == 0 { Cursor::Asset(path.clone()) }
        else { state.project_sprite_sources.get(path).and_then(|source| source.slices.iter().any(|slice| slice.id == state.project_sprite_slice).then_some(me_asset::SpriteKey { guid: source.guid, slice_id: state.project_sprite_slice })).map(|key| Cursor::Slice { path: path.clone(), key }).unwrap_or_else(|| Cursor::Asset(path.clone())) }
    }));
    let current = selected.as_ref().and_then(|key| rows.iter().enumerate().find_map(|(r, row)| row.iter().position(|candidate| candidate == key).map(|c| (r, c)))).unwrap_or_else(|| {
        (0, rows[0].iter().position(|item| item == &first).unwrap_or(0))
    });
    let page_rows = ((layout.viewport_height / layout.slice_stride.max(1.0)).floor() as usize).saturating_sub(1).max(1);
    let next = match code {
        K::Home => (0, 0),
        K::End => { let r = rows.len() - 1; (r, rows[r].len() - 1) }
        K::ArrowLeft if current.1 > 0 => (current.0, current.1 - 1),
        K::ArrowRight if current.1 + 1 < rows[current.0].len() => (current.0, current.1 + 1),
        K::ArrowUp | K::PageUp if current.0 > 0 => {
            let delta = if code == K::PageUp { page_rows } else { 1 };
            let r = current.0.saturating_sub(delta);
            (r, vertical_column(&rows, &rows[current.0][current.1], r, current.1))
        }
        K::ArrowDown | K::PageDown if current.0 + 1 < rows.len() => {
            let delta = if code == K::PageDown { page_rows } else { 1 };
            let r = (current.0 + delta).min(rows.len() - 1);
            (r, vertical_column(&rows, &rows[current.0][current.1], r, current.1))
        }
        K::Enter => {
            let target = rows[current.0][current.1].clone();
            let context = match target {
                Cursor::Asset(path) => crate::project_panel::hit::Context::asset(path.clone(), path.is_dir(), [0.0, 0.0]),
                Cursor::Slice { path, key } => crate::project_panel::hit::Context::slice(path, key, [0.0, 0.0]),
            };
            context.select(state, app);
            return true;
        }
        _ => return false,
    };
    let target = rows[next.0][next.1].clone();
    let row_top = layout.top + layout.row_top(next.0, layout.asset_stride, layout.slice_stride);
    let row_height = layout.row_top(next.0 + 1, layout.asset_stride, layout.slice_stride) - layout.row_top(next.0, layout.asset_stride, layout.slice_stride);
    if row_top < state.project_scroll { state.project_scroll = (row_top - layout.top).max(0.0); }
    else if row_top + row_height > state.project_scroll + layout.viewport_height { state.project_scroll = (row_top + row_height - layout.viewport_height - layout.top).max(0.0); }
    state.script_ui.project_scroll.set(None);
    state.project_keyboard_cursor = Some(target);
    state.focus_panel = FocusPanel::Project;
    state.open_menu = OpenMenu::None;
    true
}

#[cfg(test)]
mod tests;
