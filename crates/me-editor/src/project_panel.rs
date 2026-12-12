//! Unity-aligned `Project` dockable panel (one/two-column asset browser):
//! - Left pane: Favorites + `assets` directory tree
//! - Toolbar: `+` Create cascading menu, Breadcrumbs, Type Filter, Refresh, Scoped Search
//! - Grid / List view with decorative `ProjectGrid::row_{r}` rows (100% zero-blind-spot right-click!)
//!   and inline `F2` asset rename (`ProjRenameInput`).

use crate::kit::{self, TreeRowSpec, ROW_H};
use crate::panels::{asset_icon, push_dir, set_scroll_max, split_ext};
use crate::state::{
    AssetFavorite, AssetTypeFilter, DiskAssetEntry, EditorState, FocusPanel, FocusedInput, OpenMenu,
};
use crate::theme_ext::pk;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

mod asset_previews;
mod audio_previews;
mod material_previews;
mod model_previews;
pub(crate) mod split;
pub(crate) mod thumbnails;
#[cfg(test)]
mod tests;

const BAR_H: f32 = 32.0;
const FOOT_H: f32 = 26.0;
pub const ZOOM_MIN: f32 = 32.0;
pub const ZOOM_MAX: f32 = 112.0;
pub const LIST_MODE_ZOOM: f32 = 40.0;

// A displayed tree can outlive the asset indices it was built with.
pub(crate) fn project_grid_id(state: &EditorState) -> String {
    format!("ProjectGrid_{}", state.asset_index_revision)
}

pub fn build_project_body(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let body = tree.spawn(
        "ProjectBody",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, fill_color: pk::EDITOR, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    if state.project_two_column && w >= split::MIN_WIDTH {
        let width = state.project_split.width(w);
        let pane = build_folder_pane(tree, state, width, h);
        tree.add_child(body, pane);
        let line = split::divider(tree, state, h);
        tree.add_child(body, line);
        let main_w = w - width - split::GRIP;
        let main = build_project_main(tree, state, main_w, h);
        tree.add_child(body, main);
    } else {
        let main = build_project_main(tree, state, w, h);
        tree.add_child(body, main);
    }
    body
}

fn build_folder_pane(tree: &mut UiTree, state: &EditorState, width: f32, h: f32) -> UiNodeId {
    let pane = tree.spawn(
        "ProjectFolders",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(width), height: Some(h), gap: 0.0, pad: Some([0.0, 2.0, 0.0, 0.0]), corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let focused_panel = state.focus_panel == FocusPanel::Project;
    let favorites = [
        ("Fav_Models", "All Models", AssetFavorite::AllModels),
        ("Fav_Textures", "All Textures", AssetFavorite::AllTextures),
        ("Fav_Scenes", "All Scenes", AssetFavorite::AllScenes),
        ("Fav_Materials", "All Materials", AssetFavorite::AllMaterials),
        ("Fav_Fonts", "All Fonts", AssetFavorite::AllFonts),
        ("Fav_Scripts", "All Scripts", AssetFavorite::AllScripts),
        ("Fav_Audio", "All Audio", AssetFavorite::AllAudio),
    ];
    let mut flat: Vec<(Option<usize>, usize)> = vec![(None, 0)];
    if state.expanded_dirs.contains(&state.assets_root) {
        push_dir(state, &state.assets_root, 1, &mut flat, false);
    }
    // Scroll the whole column. Pinning favorites hid the directory tree in short docks.
    let header_rows = favorites.len() + 1;
    let height = (h - 2.0).max(ROW_H);
    let whole_rows = (height / ROW_H).floor() as usize;
    let max_start = (flat.len() + header_rows).saturating_sub(whole_rows);
    set_scroll_max(state, 1, max_start as f32 * ROW_H);
    let start = ((state.assets_scroll / ROW_H).floor() as usize).min(max_start);
    let end = start + (height / ROW_H).ceil() as usize;
    if start == 0 {
        let fav_hdr = kit::row(tree, "ProjFavHeader", ROW_H, 4.0, [8.0, 6.0]);
        let i = kit::icon(tree, "ProjFavHeader::ic", ic::STAR, 12.5, pk::IC_DB);
        tree.add_child(fav_hdr, i);
        let t = kit::text_grow(tree, "ProjFavHeader::lbl", "Favorites", 12.0, pk::HI, FontKind::SansSemibold);
        tree.add_child(fav_hdr, t);
        tree.add_child(pane, fav_hdr);
    }
    for (id, label, fav) in favorites.into_iter().take(end - 1).skip(start.saturating_sub(1)) {
        let r = kit::tree_row(
            tree,
            state,
            TreeRowSpec {
                id: id.into(),
                depth: 0,
                expanded: None,
                fold_id: String::new(),
                icon: ic::SEARCH,
                icon_color: pk::MUTED,
                label,
                label_color: pk::TEXT,
                suffix: None,
                badge: None,
                selected: state.project_favorite == Some(fav),
                focused_panel,
            },
        );
        tree.add_child(pane, r);
    }
    let root_label = state
        .assets_root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "assets".into());

    for (idx, depth) in flat.into_iter().take(end.saturating_sub(header_rows)).skip(start.saturating_sub(header_rows)) {
        let row = match idx {
            None => kit::tree_row(
                tree,
                state,
                TreeRowSpec {
                    id: "ProjDir_Root".into(),
                    depth: 0,
                    expanded: Some(state.expanded_dirs.contains(&state.assets_root)),
                    fold_id: "AssetFold_Root".into(),
                    icon: ic::DATABASE,
                    icon_color: pk::IC_DB,
                    label: &root_label,
                    label_color: pk::HI,
                    suffix: None,
                    badge: None,
                    selected: state.project_favorite.is_none() && state.current_dir == state.assets_root && state.selected_asset.is_none(),
                    focused_panel,
                },
            ),
            Some(i) => {
                let e = &state.asset_index[i];
                let expanded = e.is_dir && state.expanded_dirs.contains(&e.path);
                let has_children = e.is_dir
                    && state
                        .asset_children
                        .get(&e.path)
                        .is_some_and(|k| !k.is_empty());
                let (glyph, color) = asset_icon(e, expanded);
                let is_selected = if e.is_dir {
                    state.project_favorite.is_none() && state.current_dir == e.path && state.selected_asset.is_none()
                } else {
                    state.selected_asset.as_ref() == Some(&e.path)
                };
                kit::tree_row(
                    tree,
                    state,
                    TreeRowSpec {
                        id: format!("ProjDir_{i}"),
                        depth,
                        expanded: has_children.then_some(expanded),
                        fold_id: format!("AssetFold_{i}"),
                        icon: glyph,
                        icon_color: color,
                        label: &e.name,
                        label_color: if e.is_dir { pk::HI } else { pk::TEXT },
                        suffix: None,
                        badge: None,
                        selected: is_selected,
                        focused_panel,
                    },
                )
            }
        };
        tree.add_child(pane, row);
    }
    pane
}

fn build_project_main(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let main = tree.spawn(
        "ProjectMain",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    let compact = w < 420.0;
    let bar = kit::row(tree, "ProjectBar", BAR_H, 5.0, [8.0, 8.0]);
    let add = kit::icon_btn(tree, state, "ProjCreateBtn", ic::PLUS, 24.0, 15.0, state.open_menu == OpenMenu::ProjectCreate, pk::TEXT);
    tree.add_child(bar, add);
    let crumbs = kit::row(tree, "ProjectBreadcrumbs", 24.0, 4.0, [0.0, 0.0]);
    tree.set_style(crumbs, UiStyle { flex_grow: 1.0, width: Some(0.0), clip_children: true, ..tree.get(crumbs).unwrap().style });

    match state.project_favorite {
        Some(f) => {
            let label = match f {
                AssetFavorite::AllModels => "All Models",
                AssetFavorite::AllTextures => "All Textures",
                AssetFavorite::AllScenes => "All Scenes",
                AssetFavorite::AllMaterials => "All Materials",
                AssetFavorite::AllFonts => "All Fonts",
                AssetFavorite::AllScripts => "All Scripts",
                AssetFavorite::AllAudio => "All Audio",
            };
            let i = kit::icon(tree, "ProjectBar::fav", ic::SEARCH, 13.0, pk::MUTED);
            let t = kit::text_grow(tree, "ProjectBar::favlbl", label, 12.5, pk::HI, FontKind::SansSemibold);
            tree.add_child(crumbs, i);
            tree.add_child(crumbs, t);
        }
        None => {
            let rel = state.asset_rel(&state.current_dir);
            let segs: Vec<&str> = rel.split('/').collect();
            for (i, s) in segs.iter().enumerate() {
                let last = i + 1 == segs.len();
                if compact && i + 2 < segs.len() { continue; }
                if i > 0 && (!compact || last) {
                    let c = kit::icon(tree, format!("ProjectBar::sep{i}"), ic::CHEVRON_RIGHT, 12.0, pk::MUTED);
                    tree.add_child(crumbs, c);
                }
                let label = if compact && !last { "…" } else { s };
                let id = format!("Crumb_{i}");
                let tw = kit::measure(label, 12.0, if last { FontKind::SansSemibold } else { FontKind::Sans }) + 10.0;
                let b = tree.spawn(
                    id.clone(),
                    WidgetKind::Button { label: label.into(), hovered: false, pressed: false },
                    UiStyle {
                        width: Some(if last { 0.0 } else { tw }),
                        flex_grow: if last { 1.0 } else { 0.0 },
                        height: Some(22.0),
                        corner_radius: 4.0,
                        fill_color: if state.hovered == id { pk::HOVER } else { pk::CLEAR },
                        text_color: if last { pk::HI } else { pk::TEXT },
                        font: if last { FontKind::SansSemibold } else { FontKind::Sans },
                        font_size: 12.0,
                        text_align: if last { TextAlign::Left } else { TextAlign::Center },
                        ellipsis: true,
                        pad: if last { Some([2.0, 0.0, 2.0, 0.0]) } else { None },
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                );
                tree.add_child(crumbs, b);
            }
        }
    }
    tree.add_child(bar, crumbs);

    let filt_active = state.project_type_filter != AssetTypeFilter::All;
    let filt_lbl = if filt_active { state.project_type_filter.label() } else { "Type" };
    let filt_selected = state.open_menu == OpenMenu::ProjectTypeFilter || filt_active;
    let filt_color = if filt_active { pk::PINK } else { pk::TEXT };
    let filt = if compact { kit::icon_btn(tree, state, "ProjTypeFilterBtn", ic::FILTER, 24.0, 13.0, filt_selected, filt_color) } else { kit::text_btn(
        tree,
        state,
        "ProjTypeFilterBtn",
        Some(ic::FILTER),
        filt_lbl,
        true,
        24.0,
        true,
        filt_selected,
        filt_color,
    ) };
    tree.add_child(bar, filt);
    let ref_btn = kit::icon_btn(tree, state, "AssetRefreshBtn", ic::REFRESH_CW, 24.0, 13.0, false, pk::TEXT);
    if !compact { tree.add_child(bar, ref_btn); }

    let sbox = tree.spawn(
        "ProjectSearchWrap",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row, width: (!compact).then_some((w * 0.28).clamp(140.0, 220.0)),
            height: Some(if compact { BAR_H } else { 24.0 }), pad: compact.then_some([8.0, 0.0, 8.0, 0.0]),
            align_items: Some(Align::Center), flex_shrink: 0.0, ..Default::default()
        },
    );
    let focused = state.focused_input == FocusedInput::ProjectSearch;
    let scope = if state.project_favorite.is_some() {
        "results".to_owned()
    } else {
        state.current_dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "assets".into())
    };
    let placeholder = if w < 230.0 { "Search assets".into() } else { format!("Search in {scope}") };
    let search = kit::search_box(tree, "ProjectSearchInput", &state.project_search, &placeholder, focused, &state.ime_preedit);
    tree.add_child(sbox, search);
    if compact { tree.add_child(sbox, ref_btn); }
    if !compact { tree.add_child(bar, sbox); }
    tree.add_child(main, bar);
    if compact { tree.add_child(main, sbox); }
    let l = kit::hline(tree, "ProjectBar::line");
    tree.add_child(main, l);

    // Unfiltered browsing can borrow the directory directly, even for very large folders.
    let filtered = !state.project_search.trim().is_empty() || filt_active;
    let results = state.project_matches();
    let items = results.as_deref().unwrap_or(&state.disk_entries);
    let toolbar_h = if compact { 2.0 * BAR_H } else { BAR_H };
    let config_h = crate::state::input_actions_editor::project_row(tree, main, state, w);
    let grid_h = (h - toolbar_h - 1.0 - FOOT_H - 1.0 - config_h).max(20.0);
    let grid = tree.spawn(
        project_grid_id(state),
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, height: Some(grid_h), gap: 6.0, pad: Some([12.0, 10.0, 12.0, 0.0]), corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    if items.is_empty() {
        let t = kit::text(
            tree,
            "ProjectGrid::empty",
            if filtered { "No matching assets" } else { "This folder is empty" },
            12.0,
            pk::MUTED,
            FontKind::Sans,
            Some((w - 24.0).max(1.0)),
        );
        tree.add_child(grid, t);
        let recover = if filtered {
            kit::text_btn(tree, state, "ProjectClearFilterBtn", None, "Clear Filter", false, 24.0, true, false, pk::TEXT)
        } else {
            kit::text(tree, "ProjectGrid::create_help", "Use + to create an asset", 11.0, pk::MUTED, FontKind::Sans, Some((w - 24.0).max(1.0)))
        };
        tree.add_child(grid, recover);
        set_scroll_max(state, 2, 0.0);
    } else {
        let list = w < split::MIN_ASSETS || state.project_zoom < LIST_MODE_ZOOM || !state.project_two_column;
        build_project_rows(tree, state, grid, items, w, grid_h, list);
    }
    tree.add_child(main, grid);

    let l2 = kit::hline(tree, "ProjectFoot::line");
    tree.add_child(main, l2);
    let foot = kit::row(tree, "ProjectFoot", FOOT_H, 6.0, [12.0, 10.0]);
    if let Some(p) = &state.selected_asset {
        let e = state.asset_index.iter().find(|e| &e.path == p);
        let (g, c) = e.map(|e| asset_icon(e, false)).unwrap_or((ic::FILE, pk::MUTED));
        let i = kit::icon(tree, "ProjectFoot::ic", g, 13.0, c);
        let t = kit::text_grow(tree, "ProjectFoot::path", &state.asset_rel(p), 12.0, pk::TEXT, FontKind::Sans);
        tree.add_child(foot, i);
        tree.add_child(foot, t);
    } else {
        let t = kit::text_grow(tree, "ProjectFoot::path", &format!("{} items", items.len()), 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(foot, t);
    }
    if w >= split::MIN_ASSETS && state.project_two_column {
        build_zoom_controls(tree, state, foot);
    }
    tree.add_child(main, foot);
    main
}

fn build_zoom_controls(tree: &mut UiTree, state: &EditorState, foot: UiNodeId) {
    let lb = kit::icon_btn(tree, state, "ProjZoomList", ic::LIST, 20.0, 13.0, state.project_zoom < LIST_MODE_ZOOM, pk::MUTED);
    tree.add_child(foot, lb);
    let t = ((state.project_zoom - ZOOM_MIN) / (ZOOM_MAX - ZOOM_MIN)).clamp(0.0, 1.0);
    let slider = tree.spawn("Slider_ProjZoom", WidgetKind::Panel, UiStyle { width: Some(96.0), height: Some(16.0), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() });
    let track = tree.spawn("Slider_ProjZoom::track", WidgetKind::Panel, UiStyle { width: Some(96.0), height: Some(2.0), corner_radius: 1.0, fill_color: pk::INPUT_BORDER, absolute_pos: Some([0.0, 7.0]), ..Default::default() });
    let thumb = tree.spawn("Slider_ProjZoom::thumb", WidgetKind::Panel, UiStyle { width: Some(12.0), height: Some(12.0), corner_radius: 6.0, fill_color: pk::HI, absolute_pos: Some([t * 84.0, 2.0]), ..Default::default() });
    tree.add_child(slider, track);
    tree.add_child(slider, thumb);
    tree.add_child(foot, slider);
    let gb = kit::icon_btn(tree, state, "ProjZoomGrid", ic::LAYOUT_GRID, 20.0, 13.0, false, pk::MUTED);
    tree.add_child(foot, gb);
}

fn spawn_asset_rename_input(tree: &mut UiTree, state: &EditorState, fixed_w: Option<f32>) -> UiNodeId {
    tree.spawn(
        "ProjRenameInput",
        WidgetKind::TextInput {
            value: state.asset_rename_draft.clone(),
            placeholder: "AssetName".into(),
            focused: true,
            ime_preedit: state.ime_preedit.clone(),
        },
        UiStyle {
            flex_grow: if fixed_w.is_none() { 1.0 } else { 0.0 },
            width: Some(fixed_w.unwrap_or(0.0)),
            height: Some(18.0),
            corner_radius: 3.0,
            border_width: 1.0,
            border_color: pk::PINK,
            fill_color: pk::INPUT,
            text_color: pk::WHITE,
            text_align: if fixed_w.is_some() { TextAlign::Center } else { TextAlign::Left },
            font_size: 11.5,
            pad: Some([4.0, 0.0, 4.0, 0.0]),
            ..Default::default()
        },
    )
}

enum ProjectRow<'a> {
    Assets(usize, &'a [DiskAssetEntry]),
    Slice(&'a DiskAssetEntry, usize, &'a me_asset::SpriteSlice),
}

fn build_project_rows(tree: &mut UiTree, state: &EditorState, grid: UiNodeId, items: &[DiskAssetEntry], w: f32, h: f32, list: bool) {
    let z = state.project_zoom;
    let tile_h = z + 28.0;
    let cols = if list { 1 } else { (((w - 24.0) + 6.0) / (z + 22.0)).floor().max(1.0) as usize };
    let gap = if list { 0.0 } else { 6.0 };
    if list {
        tree.set_style(grid, UiStyle { gap, pad: Some([4.0, 4.0, 4.0, 0.0]), ..tree.get(grid).unwrap().style });
    }
    let focused_panel = state.focus_panel == FocusPanel::Project;
    let draw_assets = |tree: &mut UiTree, r: usize, i: usize, entries: &[DiskAssetEntry]| {
        let row = if list {
            asset_list_row(tree, state, i, &entries[0], focused_panel)
        } else {
            let row = kit::row(tree, format!("ProjectGrid::row_{r}"), tile_h, gap, [0.0; 2]);
            for (i, entry) in (i..).zip(entries) {
                let tile = asset_tile(tree, state, i, entry, z, focused_panel);
                tree.add_child(row, tile);
            }
            row
        };
        tree.add_child(grid, row);
    };
    let requested = state.tile_palette.project_reveal();
    let script_reveal = state.script_ui.project_reveal.replace(false);
    let padding = if list { 8.0 } else { 10.0 };
    if state.expanded_project_sprites.is_empty() && requested.is_none() && !script_reveal {
        // Uniform rows are directly addressable. Only materialize the visible range.
        let count = items.len().div_ceil(cols);
        let stride = if list { ROW_H } else { tile_h + gap };
        let max = (count as f32 * stride - h + padding).max(0.0);
        set_scroll_max(state, 2, max);
        let scroll = state.script_ui.project_scroll.get().unwrap_or(state.project_scroll).clamp(0.0, max);
        let first = if scroll >= max { (scroll / stride).ceil() } else { (scroll / stride).floor() };
        let start = (first as usize).min(count.saturating_sub(1));
        let end = (start + (h / stride).ceil() as usize).min(count);
        for r in start..end {
            let i = r * cols;
            draw_assets(tree, r, i, &items[i..(i + cols).min(items.len())]);
        }
        return;
    }
    let mut rows = Vec::new();
    for (r, entries) in items.chunks(cols).enumerate() {
        rows.push(ProjectRow::Assets(r * cols, entries));
        if state.expanded_project_sprites.is_empty() { continue; }
        for entry in entries {
            if let Some(source) = state.project_sprite_sources.get(&entry.path)
                && state.expanded_project_sprites.contains(&source.guid)
            {
                rows.extend(source.slices.iter().map(|slice| ProjectRow::Slice(entry, source.index, slice)));
            }
        }
    }
    let stride = |row: &ProjectRow<'_>| gap + match row { ProjectRow::Assets(..) if !list => tile_h, _ => ROW_H };
    let scroll_max = (rows.iter().map(stride).sum::<f32>() - h + padding).max(0.0);
    set_scroll_max(state, 2, scroll_max);
    let requested = if script_reveal { state.selected_asset.as_ref() } else { requested.as_ref() };
    let prefab_ping = requested.is_some_and(|path| state.prefab_ui.ping.as_ref().is_some_and(|(asset, time)| asset == path && time.elapsed().as_millis() < 600));
    let mut offset = 0.0;
    let initial_scroll = if let Some(path) = requested {
        let selected_slice = state.project_sprite_slice;
        let slice_row = |row: &ProjectRow<'_>| matches!(row, ProjectRow::Slice(entry, _, slice) if &entry.path == path && slice.id == selected_slice);
        let reveal_slice = selected_slice != 0 && rows.iter().any(slice_row);
        let row = rows.iter().find(|row| {
            let contains = if reveal_slice { slice_row(row) } else { matches!(row, ProjectRow::Assets(_, entries) if entries.iter().any(|entry| &entry.path == path)) };
            if !contains { offset += stride(row); }
            contains
        });
        let offset = if let Some(row) = row { (offset - if prefab_ping { (h - stride(row)) * 0.5 } else { 0.0 }).clamp(0.0, scroll_max) } else { state.script_ui.project_scroll.get().unwrap_or(state.project_scroll) };
        if script_reveal { state.script_ui.project_scroll.set(Some(offset)); }
        else { state.tile_palette.set_project_reveal_offset(offset); }
        offset
    } else { state.script_ui.project_scroll.get().unwrap_or(state.project_scroll) };
    let mut scroll = initial_scroll.clamp(0.0, scroll_max);
    let mut visible = h;
    let row_count = rows.len();
    for (r, row) in rows.into_iter().enumerate() {
        let height = stride(&row);
        if r + 1 < row_count && (scroll >= height || (scroll > 0.0 && initial_scroll >= scroll_max)) {
            scroll -= height;
            continue;
        }
        if visible <= 0.0 { break; }
        visible -= height;
        match row {
            ProjectRow::Assets(i, entries) => draw_assets(tree, r, i, entries),
            ProjectRow::Slice(entry, index, slice) => {
                let (icon, icon_color) = asset_icon(entry, false);
                let label = format!("{} / {}", entry.name, slice.name);
                let row = kit::tree_row(tree, state, TreeRowSpec {
                    id: format!("ProjSlice_{index}-{}", slice.id),
                    depth: 1,
                    expanded: None,
                    fold_id: String::new(),
                    icon,
                    icon_color,
                    label: &label,
                    label_color: pk::TEXT,
                    suffix: None,
                    badge: Some((&format!("#{}", slice.id), pk::MUTED)),
                    selected: state.selected_asset.as_ref() == Some(&entry.path) && state.project_sprite_slice == slice.id,
                    focused_panel,
                });
                if let Some(icon) = row_icon(tree, row) {
                    let _ = thumbnails::attach_slice(tree, icon, r, index, entry, slice);
                }
                tree.add_child(grid, row);
            }
        }
    }
}

fn row_icon(tree: &UiTree, row: UiNodeId) -> Option<UiNodeId> {
    tree.get(row)?.children.iter().copied()
        .find(|id| tree.get(*id).is_some_and(|node| matches!(node.kind, WidgetKind::Icon { .. })))
}

fn asset_list_row(tree: &mut UiTree, state: &EditorState, i: usize, entry: &DiskAssetEntry, focused_panel: bool) -> UiNodeId {
    let id = format!("ProjItem_{i}");
    let (glyph, color) = asset_icon(entry, false);
    if state.focused_input == FocusedInput::ProjectRename && state.rename_asset_path.as_ref() == Some(&entry.path) {
        let row = kit::row(tree, &id, ROW_H, 6.0, [24.0, 10.0]);
        let icon = kit::icon(tree, format!("{id}::ic"), glyph, 14.0, color);
        let _ = thumbnails::attach(tree, icon, i, entry, 18.0, 0.0);
        let input = spawn_asset_rename_input(tree, state, None);
        tree.add_child(row, icon);
        tree.add_child(row, input);
        return row;
    }
    let (stem, ext) = if entry.is_dir { (entry.name.as_str(), "") } else { split_ext(&entry.name) };
    let source = state.project_sprite_sources.get(&entry.path);
    let row = kit::tree_row(tree, state, TreeRowSpec {
        id,
        depth: 0,
        expanded: source.map(|source| state.expanded_project_sprites.contains(&source.guid)),
        fold_id: source.map_or_else(String::new, |source| format!("ProjSliceFold_{}", source.index)),
        icon: glyph,
        icon_color: color,
        label: stem,
        label_color: pk::TEXT,
        suffix: (!ext.is_empty()).then_some(ext),
        badge: None,
        selected: project_asset_highlight(state, &entry.path),
        focused_panel,
    });
    if let Some(icon) = row_icon(tree, row) {
        let _ = thumbnails::attach(tree, icon, i, entry, 18.0, 0.0);
    }
    prefab_ping_border(tree, state, row, &entry.path);
    row
}

fn prefab_ping_border(tree: &mut UiTree, state: &EditorState, id: UiNodeId, path: &std::path::Path) {
    if state.selected_asset.as_deref() == Some(path) && state.prefab_ui.ping.as_ref().is_some_and(|(asset, time)| asset == path && time.elapsed().as_millis() < 600) {
        let style = tree.get(id).unwrap().style;
        tree.set_style(id, UiStyle { border_width: 1.5, border_color: pk::PREFAB_BLUE, ..style });
    }
}

fn project_asset_highlight(state: &EditorState, path: &std::path::Path) -> bool {
    state.tile_palette.project_reveal().as_deref() == Some(path)
        || (state.selected_asset.as_deref() == Some(path) && state.project_sprite_slice == 0)
}

fn asset_tile(tree: &mut UiTree, state: &EditorState, i: usize, e: &DiskAssetEntry, z: f32, focused_panel: bool) -> UiNodeId {
    let id = format!("ProjItem_{i}");
    let selected = project_asset_highlight(state, &e.path);
    let renaming = state.focused_input == FocusedInput::ProjectRename && state.rename_asset_path.as_ref() == Some(&e.path);
    let fill = if selected {
        if focused_panel { pk::SEL } else { pk::SEL_UNFOCUSED }
    } else if state.hovered == id {
        pk::HOVER
    } else {
        pk::CLEAR
    };
    let tile = tree.spawn(
        id.clone(),
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Column,
            width: Some(z + 16.0),
            height: Some(z + 28.0),
            gap: 4.0,
            pad: Some([2.0, 4.0, 2.0, 4.0]),
            corner_radius: 5.0,
            border_width: if selected && focused_panel { 1.0 } else { 0.0 },
            border_color: pk::SEL_BORDER,
            fill_color: fill,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    prefab_ping_border(tree, state, tile, &e.path);
    let thumb = tree.spawn(
        format!("{id}::thumb"),
        WidgetKind::Panel,
        UiStyle { width: Some(z), height: Some(z), corner_radius: 4.0, align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default() },
    );
    let (glyph, color) = asset_icon(e, false);
    let inset = if state.project_sprite_sources.contains_key(&e.path) { 20.0 } else { 0.0 };
    let preview = thumbnails::attach(tree, thumb, i, e, z, inset);
    let scale = if e.is_dir { 0.74 } else { 0.58 };
    // The preview is opaque, so this placeholder only shows while loading or on failure.
    let ic_node = kit::icon(tree, format!("{id}::ic"), glyph, ((z - inset) * scale).round(), color);
    tree.add_child(preview.unwrap_or(thumb), ic_node);
    if preview.is_none() && !e.is_dir && !e.ext.is_empty() && z >= 56.0 {
        let tag = if crate::localization_actions::is_table(&e.path) { "LOC".into() } else { e.ext.to_ascii_uppercase() };
        let tw = kit::measure(&tag, 9.0, FontKind::SansSemibold) + 8.0;
        let badge = tree.spawn(
            format!("{id}::tag"),
            WidgetKind::Label { text: tag, font_size: 9.0 },
            UiStyle {
                width: Some(tw),
                height: Some(14.0),
                corner_radius: 3.0,
                fill_color: [color[0] * 0.35, color[1] * 0.35, color[2] * 0.35, 1.0],
                text_color: [0.85 + color[0] * 0.15, 0.85 + color[1] * 0.15, 0.85 + color[2] * 0.15, 1.0],
                font: FontKind::SansSemibold,
                text_align: TextAlign::Center,
                absolute_pos: Some([z - tw, z - 16.0]),
                ..Default::default()
            },
        );
        tree.add_child(thumb, badge);
    }
    if let Some(source) = state.project_sprite_sources.get(&e.path) {
        let id = format!("ProjSliceFold_{}", source.index);
        let open = state.expanded_project_sprites.contains(&source.guid);
        let glyph = if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT };
        let fold = kit::icon_btn(tree, state, &id, glyph, 20.0, 13.0, open, pk::TEXT);
        tree.set_style(fold, UiStyle { absolute_pos: Some([0.0, 0.0]), ..tree.get(fold).unwrap().style });
        tree.add_child(thumb, fold);
    }
    tree.add_child(tile, thumb);
    if renaming {
        let inp = spawn_asset_rename_input(tree, state, Some(z + 12.0));
        tree.add_child(tile, inp);
    } else {
        let label = tree.spawn(
            format!("{id}::lbl"),
            WidgetKind::Label { text: e.name.clone(), font_size: 12.0 },
            UiStyle {
                width: Some(z + 12.0),
                height: Some(16.0),
                text_color: if selected && focused_panel { pk::WHITE } else { pk::TEXT },
                text_align: TextAlign::Center,
                ellipsis: true,
                ..Default::default()
            },
        );
        tree.add_child(tile, label);
    }
    tile
}
