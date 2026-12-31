use std::path::Path;

use me_ui::{Align, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

use crate::{asset_db::file_actions::is_text, kit, panels, state::{DiskAssetEntry, EditorState}, theme_ext::pk};

use super::{ATTACH_FILE, ATTACH_OPEN, DIRECTORY, FILE, FILTER, FILTER_CLEAR, Layout, OPEN, OPEN_FILES, PROJECT, REVEAL, TOGGLE, asset_path};

const HEADER: f32 = 32.0;
const FILTER_H: f32 = 26.0;
const ROW: f32 = 23.0;

pub(super) fn rail(tree: &mut UiTree, state: &EditorState, layout: Layout, h: f32) -> UiNodeId {
    let rail = tree.spawn("CodeExplorerRail", WidgetKind::Panel, UiStyle {
        width: Some(layout.rail), height: Some(h), flex_shrink: 0.0, align_items: Some(Align::Center),
        pad: Some([0.0, 3.0, 0.0, 0.0]), fill_color: pk::TAB_BAR, corner_radius: 0.0, clip_children: true, ..Default::default()
    });
    let label = if layout.open { "Hide Explorer (Ctrl+B)" } else { "Show Explorer (Ctrl+B)" };
    let button = kit::icon_btn(tree, state, TOGGLE, ic::FILES, (layout.rail - 4.0).max(1.0), 15.0, layout.open, if layout.open { pk::ACCENT } else { pk::MUTED });
    tree.get_mut(button).unwrap().accessible_label = Some(label.into());
    tree.add_child(rail, button);
    rail
}

pub(super) fn build(tree: &mut UiTree, state: &EditorState, layout: Layout, h: f32) -> (UiNodeId, Option<UiNodeId>) {
    let overlay = layout.overlay();
    let pane = tree.spawn("CodeExplorer", WidgetKind::Panel, UiStyle {
        absolute_pos: overlay.then_some([layout.rail, 0.0]), width: Some(layout.sidebar), height: Some(h),
        flex_shrink: 0.0, gap: 0.0, fill_color: pk::ZEBRA, corner_radius: 0.0, clip_children: true,
        border_width: if overlay { 1.0 } else { 0.0 }, border_color: pk::INPUT_BORDER, popup: overlay, ..Default::default()
    });
    let header = kit::row(tree, "CodeExplorerHeader", HEADER, 4.0, [9.0, 6.0]);
    tree.get_mut(header).unwrap().style.fill_color = pk::TAB_BAR;
    let title = kit::text_grow(tree, "CodeExplorerHeader::title", "Explorer", 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(header, title);
    let code = &state.code;
    let active = code.docs.get(code.active);
    if active.is_some() && layout.sidebar >= 105.0 {
        let reveal = kit::icon_btn(tree, state, REVEAL, ic::LOCATE_FIXED, 22.0, 13.0, false, pk::MUTED);
        tree.get_mut(reveal).unwrap().accessible_label = Some("Reveal active file in Explorer".into());
        tree.add_child(header, reveal);
    }
    tree.add_child(pane, header);
    if !overlay { rule(tree, pane, "CodeExplorer::edge", [layout.sidebar - 1.0, 0.0], 1.0, h, pk::INPUT_BORDER); }

    let explorer = &code.explorer;
    let mut catalog = explorer.catalog.borrow_mut();
    let reveal = catalog.sync(state, active.map(|doc| doc.path.as_path()), explorer.reveal.get(), &explorer.filter);
    let mut content_h = (h - HEADER - if overlay { 2.0 } else { 0.0 }).max(0.0);
    let show_filter = content_h >= FILTER_H + ROW && layout.sidebar >= 60.0;
    if show_filter {
        let row = kit::row(tree, "CodeExplorerFilterBar", FILTER_H, 4.0, [6.0, 2.0]);
        tree.get_mut(row).unwrap().style.fill_color = pk::ZEBRA;
        let has_clear = !explorer.filter.is_empty() && layout.sidebar >= 90.0;
        let input_w = (layout.sidebar - if overlay { 2.0 } else { 0.0 } - 12.0 - if has_clear { 24.0 } else { 0.0 }).max(1.0);
        super::super::panel::search_input(tree, row, state, FILTER, super::super::Field::ExplorerFilter, &explorer.filter, "Filter files", input_w);
        if has_clear {
            let clear = kit::icon_btn(tree, state, FILTER_CLEAR, ic::X, 20.0, 12.0, false, pk::MUTED);
            tree.get_mut(clear).unwrap().accessible_label = Some("Clear Explorer filter".into());
            tree.add_child(row, clear);
        }
        tree.add_child(pane, row);
        content_h -= FILTER_H;
    }
    let show_open_files = !code.docs.is_empty() && content_h >= 2.0 * ROW;
    if show_open_files {
        let heading = open_files(tree, state, !explorer.open_files_collapsed, layout.sidebar);
        tree.add_child(pane, heading);
    }
    let body_h = content_h - if show_open_files { ROW } else { 0.0 };
    let visible = (body_h / ROW).floor() as usize;
    if visible == 0 {
        explorer.reveal.set(reveal);
        return (pane, None);
    }
    explorer.reveal.set(false);
    let open_rows = if show_open_files && !explorer.open_files_collapsed { code.docs.len() } else { 0 };
    let project = open_rows;
    let empty_text = if catalog.is_filtering() && catalog.rows.is_empty() {
        Some("No matching files")
    } else if !catalog.has_assets() && catalog.expanded_in_view(Path::new("")) {
        Some("No project assets")
    } else { None };
    let total = open_rows + 1 + catalog.rows.len() + usize::from(empty_text.is_some());
    let max = total.saturating_sub(visible) as f32;
    explorer.max_offset.set(max);
    let mut offset = explorer.offset.get().min(max);
    if reveal && let Some(doc) = active {
        let row = doc.path.strip_prefix(&state.project_root).ok()
            .and_then(|path| catalog.rows.iter().position(|entry| !entry.folder && entry.path == path))
            .map(|index| project + index + 1)
            .or_else(|| (open_rows > 0).then_some(code.active));
        if let Some(row) = row {
            if row < offset.floor() as usize { offset = row as f32; }
            else if row >= offset.floor() as usize + visible { offset = (row + 1 - visible) as f32; }
        }
    }
    explorer.offset.set(offset);
    let first = offset.floor() as usize;
    let list = tree.spawn("CodeExplorerRows", WidgetKind::Panel, UiStyle {
        height: Some(body_h), flex_shrink: 0.0, gap: 0.0, corner_radius: 0.0, clip_children: true, ..Default::default()
    });
    let mut hint = None;
    let can_attach = layout.sidebar >= 100.0 && !state.agent_busy() && !code.close && !code.reload;
    for i in first..(first + visible).min(total) {
        let row_bottom = HEADER + if show_filter { FILTER_H } else { 0.0 } + (i + 1 - first + usize::from(show_open_files)) as f32 * ROW + if overlay { 1.0 } else { 0.0 };
        let item = if i < open_rows {
            let doc = &code.docs[i];
            let id = format!("{OPEN}{i}");
            let duplicate = code.docs.iter().enumerate().any(|(other, open)| other != i && open.name == doc.name);
            let label = if duplicate {
                let parent = doc.relative.rsplit_once('/').map_or(".", |(parent, _)| parent);
                std::borrow::Cow::Owned(format!("{} · {parent}", doc.name))
            } else { std::borrow::Cow::Borrowed(doc.name.as_str()) };
            let selected = i == code.active;
            let attach = if can_attach && asset_path(&state.project_root, &state.assets_root, &doc.path).is_some() {
                attach_id(state, ATTACH_OPEN, &id, &doc.relative, selected)
            } else { None };
            if let Some(text) = file_hint(state, &id, &doc.relative, attach.as_deref()) { hint = path_hint(tree, layout, h, row_bottom, text); }
            file_row(tree, state, &id, &doc.relative, &label, 0, selected, doc.dirty(), layout.sidebar, None, attach.as_deref())
        } else if i == project {
            let name = &catalog.name;
            if state.hovered == PROJECT { hint = path_hint(tree, layout, h, row_bottom, name); }
            folder_row(tree, state, PROJECT, name, name, 0, catalog.expanded_in_view(Path::new("")), layout.sidebar)
        } else if let Some(message) = empty_text { section(tree, "CodeExplorerEmpty", message) }
        else {
            let entry = &catalog.rows[i - project - 1];
            let label = entry.path.file_name().and_then(|name| name.to_str()).unwrap_or("");
            let relative = entry.path.to_string_lossy().replace('\\', "/");
            let depth = entry.depth + 1;
            let prefix = if entry.folder { DIRECTORY } else { FILE };
            let id = format!("{prefix}{relative}");
            if entry.folder {
                if state.hovered == id { hint = path_hint(tree, layout, h, row_bottom, &relative); }
                folder_row(tree, state, &id, &relative, label, depth, catalog.expanded_in_view(&entry.path), layout.sidebar)
            } else {
                let asset = catalog.files.get(&entry.path).and_then(|index| state.asset_index.get(*index)).filter(|entry| !is_text(&entry.path));
                let doc = code.docs.iter().position(|doc| doc.relative == relative);
                let selected = asset.map_or(doc == Some(code.active), |entry| state.selected_asset.as_deref() == Some(entry.path.as_path()));
                let attach = if can_attach && is_text(&entry.path) { attach_id(state, ATTACH_FILE, &id, &relative, selected) } else { None };
                if let Some(text) = file_hint(state, &id, &relative, attach.as_deref()) { hint = path_hint(tree, layout, h, row_bottom, text); }
                file_row(tree, state, &id, &relative, label, depth, selected, doc.is_some_and(|index| code.docs[index].dirty()), layout.sidebar, asset, attach.as_deref())
            }
        };
        tree.add_child(list, item);
    }
    if max > 0.0 && layout.sidebar >= 15.0 {
        let height = (body_h * visible as f32 / total as f32).clamp(12.0, body_h);
        rule(tree, list, "CodeExplorerRows::thumb", [layout.sidebar - if overlay { 5.0 } else { 4.0 }, (body_h - height) * offset / max], 2.0, height, pk::MUTED);
    }
    tree.add_child(pane, list);
    (pane, hint)
}

fn path_hint(tree: &mut UiTree, layout: Layout, h: f32, row_bottom: f32, path: &str) -> Option<UiNodeId> {
    let max_width = layout.editor + if layout.docked() { layout.sidebar } else { 0.0 };
    if max_width < 60.0 || h < 23.0 { return None; }
    let size = 11.5;
    let x = layout.rail + 8.0;
    let w = (kit::measure(path, size, FontKind::Sans) + 20.0).clamp(44.0, (max_width - 16.0).min(520.0));
    let height = (kit::wrapped_text_height(path, size, FontKind::Sans, w - 18.0).ceil() + 10.0).min(h);
    let y = if row_bottom + height <= h { row_bottom } else { (row_bottom - ROW - height).max(0.0) };
    Some(tree.spawn("CodeExplorerPathHint", WidgetKind::Label { text: path.into(), font_size: size }, UiStyle {
        absolute_pos: Some([x, y]), width: Some(w), height: Some(height), pad: Some([8.0, 4.0, 8.0, 4.0]),
        fill_color: pk::POPOVER, border_color: pk::INPUT_BORDER, border_width: 1.0, text_color: pk::HI,
        text_align: me_ui::TextAlign::Left, popup: true, hit_test_transparent: true, ..Default::default()
    }))
}

fn section(tree: &mut UiTree, id: &str, title: &str) -> UiNodeId {
    let row = kit::row(tree, id, ROW, 0.0, [10.0, 6.0]);
    let label = kit::text_grow(tree, format!("{id}::label"), title, 11.0, pk::MUTED, FontKind::SansSemibold);
    tree.add_child(row, label);
    row
}

fn open_files(tree: &mut UiTree, state: &EditorState, expanded: bool, width: f32) -> UiNodeId {
    let row = button(tree, state, OPEN_FILES, 0, false, width);
    tree.get_mut(row).unwrap().accessible_label = Some(if expanded { "Open files (expanded)" } else { "Open files (collapsed)" }.into());
    let glyph = if expanded { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT };
    let chevron = kit::icon(tree, "CodeExplorerOpenFiles::chevron", glyph, 12.0, pk::MUTED);
    let title = kit::text_grow(tree, "CodeExplorerOpenFiles::label", "Open files", 11.0, pk::MUTED, FontKind::SansSemibold);
    tree.add_child(row, chevron);
    tree.add_child(row, title);
    row
}

fn attach_id(state: &EditorState, prefix: &str, row: &str, path: &str, active: bool) -> Option<String> {
    (active || state.hovered == row || state.hovered.strip_prefix(prefix) == Some(path)).then(|| format!("{prefix}{path}"))
}

const ATTACH_LABEL: &str = "Add to AI Chat";

fn file_hint<'a>(state: &EditorState, row: &str, path: &'a str, attach: Option<&str>) -> Option<&'a str> {
    if attach == Some(state.hovered.as_str()) { Some(ATTACH_LABEL) }
    else { (state.hovered == row).then_some(path) }
}

#[allow(clippy::too_many_arguments)]
fn folder_row(tree: &mut UiTree, state: &EditorState, id: &str, path: &str, label: &str, depth: usize, expanded: bool, width: f32) -> UiNodeId {
    let row = button(tree, state, id, depth, false, width);
    tree.get_mut(row).unwrap().accessible_label = Some(if id == PROJECT { path.to_owned() } else { format!("{path} ({})", if expanded { "expanded" } else { "collapsed" }) });
    let glyph = if expanded { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT };
    let chevron = kit::icon(tree, format!("{id}::chevron"), glyph, 12.0, pk::MUTED);
    tree.add_child(row, chevron);
    if id != PROJECT {
        let glyph = if expanded { ic::FOLDER_OPEN } else { ic::FOLDER };
        let icon = kit::icon(tree, format!("{id}::icon"), glyph, 13.0, pk::MUTED);
        tree.add_child(row, icon);
    }
    let label = kit::text_grow(tree, format!("{id}::label"), label, 12.0, pk::TEXT, if id == PROJECT { FontKind::SansSemibold } else { FontKind::Sans });
    tree.add_child(row, label);
    row
}

#[allow(clippy::too_many_arguments)]
fn file_row(tree: &mut UiTree, state: &EditorState, id: &str, path: &str, label: &str, depth: usize, active: bool, dirty: bool, width: f32, asset: Option<&DiskAssetEntry>, attach: Option<&str>) -> UiNodeId {
    let row = button(tree, state, id, depth, active, width);
    tree.get_mut(row).unwrap().accessible_label = Some(if asset.is_some() {
        format!("{path} (Project asset{})", if active { ", selected" } else { "" })
    } else {
        match (active, dirty) {
            (true, true) => format!("{path} (active, unsaved)"), (true, false) => format!("{path} (active)"),
            (false, true) => format!("{path} (unsaved)"), (false, false) => path.to_owned()
        }
    });
    let (glyph, color) = asset.map_or((ic::FILE_CODE_2, if active { pk::HI } else { pk::MUTED }), |entry| panels::asset_icon(entry, false));
    let icon = kit::icon(tree, format!("{id}::icon"), glyph, 13.0, color);
    tree.add_child(row, icon);
    let label = kit::text_grow(tree, format!("{id}::label"), label, 12.0, if active { pk::HI } else { pk::TEXT }, FontKind::Sans);
    tree.add_child(row, label);
    if active { rule(tree, row, format!("{id}::active"), [0.0, 0.0], 2.0, ROW, pk::ACCENT); }
    if dirty {
        let mark = tree.spawn(format!("{id}::dirty"), WidgetKind::Panel, UiStyle {
            width: Some(5.0), height: Some(5.0), flex_shrink: 0.0, corner_radius: 3.0, fill_color: pk::WARN, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(row, mark);
    }
    if let Some(id) = attach {
        let action = kit::icon_btn(tree, state, id, ic::PLUS, 22.0, 13.0, false, pk::MUTED);
        tree.get_mut(action).unwrap().accessible_label = Some(format!("{ATTACH_LABEL}: {path}"));
        tree.add_child(row, action);
    }
    row
}

fn button(tree: &mut UiTree, state: &EditorState, id: &str, depth: usize, active: bool, width: f32) -> UiNodeId {
    let indent = (depth as f32 * 12.0).min((width * 0.30).max(0.0));
    let row = kit::row(tree, id, ROW, 5.0, [9.0 + indent, 9.0]);
    let node = tree.get_mut(row).unwrap();
    node.kind = WidgetKind::Button { label: String::new(), hovered: false, pressed: false };
    node.style.clip_children = true;
    node.style.fill_color = if active { pk::SEL } else if state.hovered == id { pk::HOVER } else { pk::CLEAR };
    row
}

fn rule(tree: &mut UiTree, parent: UiNodeId, id: impl Into<String>, pos: [f32; 2], w: f32, h: f32, color: [f32; 4]) {
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle {
        absolute_pos: Some(pos), width: Some(w), height: Some(h),
        corner_radius: 0.0, fill_color: color, hit_test_transparent: true, ..Default::default()
    });
    tree.add_child(parent, node);
}
