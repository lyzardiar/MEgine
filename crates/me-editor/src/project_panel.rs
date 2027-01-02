//! Unity-aligned `Project` dockable panel (one/two-column asset browser):
//! - Left pane: Favorites + `assets` directory tree
//! - Toolbar: `+` Create cascading menu, Breadcrumbs, Type Filter, Refresh, Scoped Search
//! - Grid / List view with decorative `ProjectGrid::row_{r}` rows (100% zero-blind-spot right-click!)
//!   and inline `F2` asset rename (`ProjRenameInput`).

use crate::kit::{self, TreeRowSpec, ROW_H};
use crate::panels::{asset_icon, set_scroll_max, split_ext};
use crate::state::{
    AssetFavorite, AssetTypeFilter, DiskAssetEntry, EditorState, FocusPanel, FocusedInput, OpenMenu,
};
use crate::theme_ext::{hex, pk, with_alpha};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

mod asset_previews;
pub(crate) mod batch;
mod grid_caption;
mod document_previews;
mod audio_previews;
pub(crate) mod favorites;
pub(crate) mod folders;
pub(crate) mod material_previews;
#[cfg(not(test))]
mod model_previews;
#[cfg(test)]
pub(crate) mod model_previews;
pub(crate) mod pathnav;
pub(crate) mod preview_stamp;
pub(crate) mod rows;
mod footer;
pub(crate) use footer::Selection as FooterSelection;
pub(crate) mod hit;
pub(crate) mod marquee;
pub(crate) mod selection;
pub(crate) mod split;
pub(crate) mod thumbnails;
#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "project_panel/menu_entry_replay_tests.rs"]
mod menu_entry_replay_tests;

const BAR_H: f32 = 28.0;
const FOOT_H: f32 = 22.0;
pub const ZOOM_MIN: f32 = 32.0;
pub const ZOOM_MAX: f32 = 112.0;
pub const LIST_MODE_ZOOM: f32 = 40.0;

// A displayed tree can outlive the asset indices it was built with.
pub(crate) fn project_grid_id(state: &EditorState) -> String {
    format!("ProjectGrid_{}", state.project_display_revision.generation(state))
}

fn grid_mode(state: &EditorState, width: f32) -> bool {
    width >= split::MIN_ASSETS && state.project_zoom >= LIST_MODE_ZOOM
}

pub fn build_project_body(tree: &mut UiTree, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let _profile = crate::profiler_cpu::scope(crate::profiler_cpu::Scope::ProjectPanel);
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
        let main = build_project_main(tree, state, main_w, h, state.project_split.dragging().then_some(width));
        tree.add_child(body, main);
    } else {
        let main = build_project_main(tree, state, w, h, None);
        tree.add_child(body, main);
    }
    body
}

const FOLDER_FAVORITES: [(&str, &str, AssetFavorite); 7] = [
    ("Fav_Models", "All Models", AssetFavorite::AllModels),
    ("Fav_Textures", "All Textures", AssetFavorite::AllTextures),
    ("Fav_Scenes", "All Scenes", AssetFavorite::AllScenes),
    ("Fav_Materials", "All Materials", AssetFavorite::AllMaterials),
    ("Fav_Fonts", "All Fonts", AssetFavorite::AllFonts),
    ("Fav_Scripts", "All Scripts", AssetFavorite::AllScripts),
    ("Fav_Audio", "All Audio", AssetFavorite::AllAudio),
];

fn build_folder_pane(tree: &mut UiTree, state: &EditorState, width: f32, h: f32) -> UiNodeId {
    let pane = tree.spawn(
        "ProjectFolders",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(width), height: Some(h), gap: 0.0, pad: Some([0.0, 2.0, 0.0, 0.0]), corner_radius: 0.0, fill_color: pk::ZEBRA, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    let focused_panel = state.focus_panel == FocusPanel::Project;
    let favorites = FOLDER_FAVORITES;
    let flat = state.project_folders.rows(state);
    // Scroll the whole column. Pinning favorites hid the directory tree in short docks.
    let fixed_rows = favorites.len() + 1;
    let header_rows = fixed_rows + state.project_bookmarks.entries.len();
    let height = (h - 2.0).max(ROW_H);
    let whole_rows = (height / ROW_H).floor() as usize;
    let max_start = (flat.len() + header_rows).saturating_sub(whole_rows);
    let maximum = max_start as f32 * ROW_H;
    state.project_folders.scroll_max.set(maximum);
    state.project_folders.apply_reveal(state, &flat, header_rows, whole_rows);
    let offset = state.project_folders.scroll.get().clamp(0.0, maximum);
    state.project_folders.scroll.set(offset);
    let start = ((offset / ROW_H).floor() as usize).min(max_start);
    let end = start + (height / ROW_H).ceil() as usize;
    if start == 0 {
        let fav_hdr = kit::row(tree, "ProjFavHeader", ROW_H, 4.0, [8.0, 6.0]);
        let i = kit::icon(tree, "ProjFavHeader::ic", ic::STAR, 12.0, pk::MUTED);
        tree.add_child(fav_hdr, i);
        let t = kit::text_grow(tree, "ProjFavHeader::lbl", "Favorites", 11.5, pk::TEXT, FontKind::SansSemibold);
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
    for entry in state.project_bookmarks.entries.iter().take(end.saturating_sub(fixed_rows)).skip(start.saturating_sub(fixed_rows)) {
        let row = kit::tree_row(tree, state, TreeRowSpec {
            id: entry.command(), depth: 0, expanded: None, fold_id: String::new(), icon: entry.icon(), icon_color: pk::MUTED,
            label: &entry.label(&state.assets_root), label_color: pk::TEXT, suffix: None, badge: None,
            selected: entry.selected(state), focused_panel,
        });
        tree.add_child(pane, row);
    }
    let root_label = state
        .assets_root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "assets".into());

    let first_folder = start.saturating_sub(header_rows).min(flat.len());
    let last_folder = end.saturating_sub(header_rows).min(flat.len());
    let folder_focused = focused_panel && state.selected_asset.is_none();
    let browsing_folders = state.project_favorite.is_none();
    // Each level takes 16px. Reserve room for the arrow, icon, padding and folder name.
    let max_depth = ((width - 96.0).max(0.0) / 16.0) as usize;
    for &(idx, depth) in &flat[first_folder..last_folder] {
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
                    selected: browsing_folders && state.current_dir == state.assets_root,
                    focused_panel: folder_focused,
                },
            ),
            Some(i) => {
                let e = &state.asset_index[i];
                let expanded = state.expanded_dirs.contains(&e.path);
                let has_children = folders::has_children(state, &e.path);
                let (glyph, color) = asset_icon(e, expanded);
                let is_selected = browsing_folders && state.current_dir == e.path;
                kit::tree_row(
                    tree,
                    state,
                    TreeRowSpec {
                        id: format!("ProjDir_{i}"),
                        depth: depth.min(max_depth),
                        expanded: has_children.then_some(expanded),
                        fold_id: format!("AssetFold_{i}"),
                        icon: glyph,
                        icon_color: color,
                        label: &e.name,
                        label_color: pk::HI,
                        suffix: None,
                        badge: None,
                        selected: is_selected,
                        focused_panel: folder_focused,
                    },
                )
            }
        };
        tree.add_child(pane, row);
    }
    pane
}

fn build_project_main(tree: &mut UiTree, state: &EditorState, w: f32, h: f32, resizing: Option<f32>) -> UiNodeId {
    let main = tree.spawn(
        "ProjectMain",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, corner_radius: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    let compact = w < 520.0;
    let narrow_search = w < 224.0;
    let filt_active = state.project_type_filter != AssetTypeFilter::All;
    let filt_lbl = if filt_active { state.project_type_filter.label() } else { "Type" };
    let search_width = (w * 0.28).clamp(140.0, 220.0);
    let navigation_width = 3.0 * pathnav::BUTTON_WIDTH + 3.0 * 5.0;
    let crumb_width = if compact { w - 16.0 - navigation_width }
        else { w - 16.0 - navigation_width - 3.0 * 24.0 - 5.0 * 5.0 - kit::text_btn_width(filt_lbl, true, true) - search_width };
    let bar = toolbar_row(tree, "ProjectBar");
    let tools = if compact { toolbar_row(tree, "ProjectFilterBar") } else { bar };
    pathnav::attach_buttons(tree, state, bar);
    let add = kit::icon_btn(tree, state, "ProjCreateBtn", ic::PLUS, 24.0, 15.0, state.open_menu == OpenMenu::ProjectCreate, pk::TEXT);
    tree.add_child(tools, add);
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
            let root = state.assets_root.file_name().map_or_else(|| "Assets".into(), |name| name.to_string_lossy());
            let relative = state.current_dir.strip_prefix(&state.assets_root).unwrap_or_else(|_| std::path::Path::new(""));
            let segs: Vec<_> = std::iter::once(root).chain(relative.iter().map(|part| part.to_string_lossy())).collect();
            let ancestor_width = |label: &str| kit::measure(label, 12.0, FontKind::Sans) + 10.0;
            let separator = 12.0 + 4.0 + 2.0 * 4.0;
            let elide_cost = ancestor_width("…") + separator;
            let leaf_width = kit::measure(segs.last().unwrap(), 12.0, FontKind::SansSemibold) + 10.0;
            let mut budget = crumb_width - leaf_width.clamp(48.0, 112.0);
            let mut first = segs.len() - 1;
            if !compact {
                while first > 0 {
                    let cost = ancestor_width(&segs[first - 1]) + separator;
                    if budget < cost + if first > 1 { elide_cost } else { 0.0 } { break; }
                    first -= 1;
                    budget -= cost;
                }
            }
            let ellipsis = first.checked_sub(1).filter(|_| budget >= elide_cost);
            for i in ellipsis.into_iter().chain(first..segs.len()) {
                let last = i + 1 == segs.len();
                if i > ellipsis.unwrap_or(first) {
                    let c = kit::icon(tree, format!("ProjectBar::sep{i}"), ic::CHEVRON_RIGHT, 12.0, pk::MUTED);
                    tree.add_child(crumbs, c);
                }
                let label = if ellipsis == Some(i) { "…" } else { segs[i].as_ref() };
                let id = format!("Crumb_{i}");
                let tw = ancestor_width(label);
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
                        flex_shrink: if last { 2.0 } else { 0.0 },
                        ..Default::default()
                    },
                );
                tree.get_mut(b).unwrap().accessible_label = Some(segs[i].to_string());
                tree.add_child(crumbs, b);
            }
        }
    }
    tree.add_child(bar, crumbs);
    let favorite = kit::icon_btn(tree, state, favorites::BUTTON, ic::STAR, 24.0, 13.0, state.open_menu == OpenMenu::ProjectFavorites, pk::TEXT);
    tree.get_mut(favorite).unwrap().accessible_label = Some("Favorites, asset labels and Reimport All".into());
    tree.add_child(tools, favorite);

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
    tree.add_child(tools, filt);
    let busy = state.asset_refresh.running();
    let (id, icon) = if busy { ("AssetCancelRefreshBtn", ic::X) } else { ("AssetRefreshBtn", ic::REFRESH_CW) };
    let ref_btn = kit::icon_btn(tree, state, id, icon, 24.0, 13.0, false, pk::TEXT);
    if !compact || narrow_search { tree.add_child(tools, ref_btn); }

    let sbox = tree.spawn(
        "ProjectSearchWrap",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row, width: Some(if compact { 0.0 } else { search_width }),
            height: Some(24.0), flex_grow: if compact { 1.0 } else { 0.0 },
            align_items: Some(Align::Center), flex_shrink: if compact { 2.0 } else { 0.0 }, ..Default::default()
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
    tree.get_mut(search).unwrap().accessible_label = Some(format!("Search in {scope} by name, type or label (t:prefab l:ui)"));
    tree.add_child(sbox, search);
    if compact && !narrow_search { tree.add_child(sbox, ref_btn); }
    if !narrow_search { tree.add_child(tools, sbox); }
    tree.add_child(main, bar);
    if compact { tree.add_child(main, tools); }
    if narrow_search {
        let search_bar = toolbar_row(tree, "ProjectSearchBar");
        tree.add_child(search_bar, sbox);
        tree.add_child(main, search_bar);
    }
    let l = kit::hline(tree, "ProjectBar::line");
    tree.add_child(main, l);

    // Unfiltered browsing can borrow the directory directly, even for very large folders.
    let filtered = !state.project_search.trim().is_empty() || filt_active;
    let results = state.project_matches();
    let items = state.project_view(results.as_deref());
    let toolbar_h = if narrow_search { 3.0 * BAR_H } else if compact { 2.0 * BAR_H } else { BAR_H };
    let config_h = crate::state::input_actions_editor::project_row(tree, main, state, w) + batch::review_row(tree, main, state, w) + label_row(tree, main, state, w);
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
        rows::reset(state);
        set_scroll_max(state, 2, 0.0);
    } else {
        rows::build(tree, state, grid, results.as_ref(), w, grid_h, !grid_mode(state, w));
    }
    marquee::draw(tree, state, grid);
    tree.add_child(main, grid);

    let l2 = kit::hline(tree, "ProjectFoot::line");
    tree.add_child(main, l2);
    let foot = kit::row(tree, "ProjectFoot", FOOT_H, 6.0, [12.0, 10.0]);
    tree.set_style(foot, UiStyle { fill_color: pk::SUB_BAR, ..tree.get(foot).unwrap().style });
    if let Some(folders) = resizing {
        let mut message = format!("Folders {folders:.0} px   ·   Assets {w:.0} px");
        if w >= 350.0 { message.push_str("      Esc to cancel"); }
        let label = kit::text_grow(tree, "ProjectFoot::resize", &message, 12.0, pk::IC_CANVAS, FontKind::SansSemibold);
        tree.add_child(foot, label);
        tree.add_child(main, foot);
        return main;
    }
    let selected_count = selection::count(state);
    if selected_count > 0 {
        let label = kit::text_grow(tree, "ProjectFoot::path", &format!("{selected_count} selected"), 12.0, pk::HI, FontKind::SansSemibold);
        tree.add_child(foot, label);
        let copy = kit::icon_btn(tree, state, "ProjCopyPathsBtn", ic::COPY, 20.0, 13.0, false, pk::TEXT);
        tree.get_mut(copy).unwrap().accessible_label = Some(format!("Copy paths for {selected_count} selected items"));
        tree.add_child(foot, copy);
    } else if selection::has_foreign_target(state) {
        let label = kit::text_grow(tree, "ProjectFoot::path", "No items selected", 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(foot, label);
    } else if let Some(p) = &state.selected_asset {
        let asset = state.project_footer.selected(state, p);
        let i = kit::icon(tree, "ProjectFoot::ic", asset.icon.0, 13.0, asset.icon.1);
        let t = kit::text_grow(tree, "ProjectFoot::path", &asset.label, 12.0, pk::TEXT, FontKind::Sans);
        tree.add_child(foot, i);
        tree.add_child(foot, t);
    } else {
        let t = kit::text_grow(tree, "ProjectFoot::path", &format!("{} items", items.len()), 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(foot, t);
    }
    let actions = batch::footer(tree, foot, state, selected_count);
    if w >= split::MIN_ASSETS + actions {
        build_zoom_controls(tree, state, foot);
    }
    tree.add_child(main, foot);
    main
}

fn toolbar_row(tree: &mut UiTree, name: &str) -> UiNodeId {
    let row = kit::row(tree, name, BAR_H, 5.0, [8.0, 8.0]);
    tree.set_style(row, UiStyle { fill_color: pk::SUB_BAR, ..tree.get(row).unwrap().style });
    row
}

fn build_zoom_controls(tree: &mut UiTree, state: &EditorState, foot: UiNodeId) {
    let lb = kit::icon_btn(tree, state, "ProjZoomList", ic::LIST, 20.0, 13.0, state.project_zoom < LIST_MODE_ZOOM, pk::MUTED);
    tree.add_child(foot, lb);
    let t = ((state.project_zoom - ZOOM_MIN) / (ZOOM_MAX - ZOOM_MIN)).clamp(0.0, 1.0);
    let slider = tree.spawn("Slider_ProjZoom", WidgetKind::Panel, UiStyle { width: Some(96.0), height: Some(16.0), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() });
    tree.get_mut(slider).unwrap().accessible_label = Some("Resize thumbnails (Ctrl + wheel)".to_owned());
    let track = tree.spawn("Slider_ProjZoom::track", WidgetKind::Panel, UiStyle { width: Some(96.0), height: Some(4.0), corner_radius: 2.0, fill_color: pk::INPUT, border_width: 1.0, border_color: pk::LINE, absolute_pos: Some([0.0, 6.0]), ..Default::default() });
    let thumb = tree.spawn("Slider_ProjZoom::thumb", WidgetKind::Panel, UiStyle { width: Some(10.0), height: Some(10.0), corner_radius: 5.0, fill_color: pk::TEXT, absolute_pos: Some([t * 86.0, 3.0]), ..Default::default() });
    tree.add_child(slider, track);
    tree.add_child(slider, thumb);
    tree.add_child(foot, slider);
    let gb = kit::icon_btn(tree, state, "ProjZoomGrid", ic::LAYOUT_GRID, 20.0, 13.0, state.project_zoom >= LIST_MODE_ZOOM, pk::MUTED);
    tree.add_child(foot, gb);
}

fn label_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32) -> f32 {
    if !crate::asset_db::labels::editing(state) { return 0.0; }
    let row = toolbar_row(tree, "ProjectAssetLabels");
    let tag = kit::icon(tree, "ProjectLabelsIcon", ic::TAG, 13.0, pk::HI);
    tree.add_child(row, tag);
    let input = spawn_asset_rename_input(tree, state, None, (width - 96.0).max(24.0));
    tree.get_mut(input).unwrap().accessible_label = Some("Asset labels, separated by spaces or commas".into());
    tree.add_child(row, input);
    let apply = kit::text_btn(tree, state, "ProjApplyLabels", None, "Apply", false, 22.0, true, false, pk::HI);
    tree.add_child(row, apply);
    tree.add_child(parent, row);
    BAR_H
}

fn spawn_asset_rename_input(tree: &mut UiTree, state: &EditorState, fixed_w: Option<f32>, width: f32) -> UiNodeId {
    crate::name_edit::field(tree, state, crate::name_edit::PROJECT, "AssetName", width - 8.0, UiStyle {
        flex_grow: if fixed_w.is_none() { 1.0 } else { 0.0 },
        width: Some(fixed_w.unwrap_or(0.0)), height: Some(18.0), corner_radius: 3.0, border_width: 1.0,
        border_color: pk::PINK, fill_color: pk::INPUT, pad: Some([4.0, 0.0, 4.0, 0.0]), ..Default::default()
    })
}

fn row_icon(tree: &UiTree, row: UiNodeId) -> Option<UiNodeId> {
    tree.get(row)?.children.iter().copied()
        .find(|id| tree.get(*id).is_some_and(|node| matches!(node.kind, WidgetKind::Icon { .. })))
}

fn asset_list_row(tree: &mut UiTree, state: &EditorState, i: usize, entry: &DiskAssetEntry, focused_panel: bool, width: f32) -> UiNodeId {
    let id = format!("ProjItem_{i}");
    let (glyph, color) = asset_icon(entry, false);
    if state.focused_input == FocusedInput::ProjectRename && state.rename_asset_path.as_ref() == Some(&entry.path) {
        let row = kit::row(tree, &id, ROW_H, 6.0, [24.0, 10.0]);
        let icon = kit::icon(tree, format!("{id}::ic"), glyph, 14.0, color);
        let _ = thumbnails::attach(tree, icon, i, entry, 18.0, 0.0);
        let input = spawn_asset_rename_input(tree, state, None, width - 54.0);
        tree.add_child(row, icon);
        tree.add_child(row, input);
        return row;
    }
    let (stem, ext) = if entry.is_dir { (entry.name.as_str(), "") } else { split_ext(&entry.name) };
    let warning = !entry.is_dir && crate::asset_db::creation::physics_material_2d::diagnostic(state, &entry.path).is_some();
    let git_badge = (!entry.is_dir).then(|| {
        let rel = state.rel_path(&entry.path);
        state.git_vcs.status_for_rel(&rel).map(|s| (s.badge_label(), s.badge_color()))
    }).flatten();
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
        badge: if warning { Some(("●", pk::ERR)) } else { git_badge },
        selected: project_asset_highlight(state, &entry.path),
        focused_panel,
    });
    if project_asset_keyboard_focus(state, &entry.path) {
        let style = tree.get(row).unwrap().style;
        tree.set_style(row, UiStyle { border_width: 2.0, border_color: pk::HI, ..style });
    }
    if let Some(icon) = row_icon(tree, row) {
        let _ = thumbnails::attach(tree, icon, i, entry, 18.0, 0.0);
    }
    prefab_ping_border(tree, state, row, &entry.path);
    apply_ping_highlight(tree, state, row, &entry.path, None);
    row
}

pub(super) fn apply_ping_highlight(
    tree: &mut UiTree,
    state: &EditorState,
    id: UiNodeId,
    path: &std::path::Path,
    slice_id: Option<u32>,
) {
    let Some(ping) = &state.inspector_pro.project_ping else { return; };
    if ping.path != path || ping.slice_id.filter(|&s| s > 0) != slice_id {
        return;
    }
    let Some(pulse) = ping.pulse() else { return; };
    let Some(style) = tree.get(id).map(|n| n.style) else { return; };
    tree.set_style(
        id,
        UiStyle {
            border_width: 2.0,
            border_color: [0.98, 0.76, 0.22, 0.95 * pulse],
            fill_color: [0.98, 0.76, 0.22, 0.30 * pulse],
            ..style
        },
    );
}

fn prefab_ping_border(tree: &mut UiTree, state: &EditorState, id: UiNodeId, path: &std::path::Path) {
    if state.selected_asset.as_deref() == Some(path) && state.prefab_ui.ping.as_ref().is_some_and(|(asset, time)| asset == path && time.elapsed().as_millis() < 600) {
        let style = tree.get(id).unwrap().style;
        tree.set_style(id, UiStyle { border_width: 1.5, border_color: pk::PREFAB_BLUE, ..style });
    }
}

fn project_asset_highlight(state: &EditorState, path: &std::path::Path) -> bool {
    state.tile_palette.project_reveal().as_deref() == Some(path)
        || selection::highlighted(state, &rows::Cursor::Asset(path.to_owned()))
}

fn project_asset_keyboard_focus(state: &EditorState, path: &std::path::Path) -> bool {
    matches!(&state.project_keyboard_cursor, Some(rows::Cursor::Asset(cursor)) if cursor == path)
}

fn attach_unity_folder(tree: &mut UiTree, thumb: UiNodeId, id: &str, z: f32, icon_col: [f32; 4], selected: bool, focused_panel: bool) {
    let fw = (z * 0.78).round().max(20.0);
    let fh = (z * 0.60).round().max(15.0);
    let ox = ((z - fw) * 0.5).floor();
    let oy = ((z - fh) * 0.5 + 2.0).floor();
    let tab_w = (fw * 0.42).round();
    let tab_h = (fh * 0.22).round().max(5.0);
    let tex = icon_col == pk::IC_FOLDER_TEX;
    let back_col = if tex { hex(0x647688) } else { hex(0x727272) };
    let front_col = if selected {
        if focused_panel { hex(0xA6B8CC) } else { hex(0xA6A6A6) }
    } else if tex { hex(0x8398AD) } else { hex(0x949494) };
    let outline = hex(0x282828);
    let part = |tree: &mut UiTree, name: &str, pos: [f32; 2], w: f32, h: f32, r: f32, fill: [f32; 4], bw: f32, bc: [f32; 4]| {
        let node = tree.spawn(format!("{id}::folder_{name}"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some(pos), width: Some(w), height: Some(h), corner_radius: r,
            fill_color: fill, border_width: bw, border_color: bc, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(thumb, node);
    };
    part(tree, "tab", [ox, oy], tab_w, tab_h + 4.0, 2.5, back_col, 1.0, outline);
    part(tree, "back", [ox, oy + tab_h - 1.0], fw, fh - tab_h + 1.0, 2.5, back_col, 1.0, outline);
    part(tree, "front", [ox, oy + tab_h + 2.0], fw, (fh - tab_h - 2.0).max(6.0), 2.5, front_col, 1.0, outline);
    part(tree, "bevel", [ox + 2.0, oy + tab_h + 3.0], (fw - 4.0).max(2.0), 1.0, 0.0, with_alpha(pk::WHITE, 0.18), 0.0, pk::CLEAR);
}

fn asset_tile(tree: &mut UiTree, state: &EditorState, i: usize, e: &DiskAssetEntry, z: f32, focused_panel: bool) -> UiNodeId {
    let id = format!("ProjItem_{i}");
    let selected = project_asset_highlight(state, &e.path);
    let hov = state.hovered == id;
    let kb_focus = project_asset_keyboard_focus(state, &e.path);
    let renaming = state.focused_input == FocusedInput::ProjectRename && state.rename_asset_path.as_ref() == Some(&e.path);
    let ping_active = state.inspector_pro.project_ping.as_ref().is_some_and(|p| {
        p.path == e.path && p.slice_id.filter(|&s| s > 0).is_none() && p.pulse().is_some()
    });
    let fill = if selected && !ping_active {
        with_alpha(pk::ACCENT_FILL, 0.26)
    } else if hov && !selected {
        with_alpha(pk::WHITE, 0.06)
    } else {
        pk::CLEAR
    };
    let (border_width, border_color) = if kb_focus {
        (2.0, pk::HI)
    } else if selected && !ping_active {
        (1.0, pk::ACCENT)
    } else {
        (0.0, pk::CLEAR)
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
            border_width,
            border_color,
            fill_color: fill,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    prefab_ping_border(tree, state, tile, &e.path);
    apply_ping_highlight(tree, state, tile, &e.path, None);
    let thumb = tree.spawn(
        format!("{id}::thumb"),
        WidgetKind::Panel,
        UiStyle { width: Some(z), height: Some(z), corner_radius: 4.0, align_items: Some(Align::Center), justify: Some(Align::Center), flex_shrink: 0.0, ..Default::default() },
    );
    let (glyph, color) = asset_icon(e, false);
    let inset = if state.project_sprite_sources.contains_key(&e.path) { 20.0 } else { 0.0 };
    let preview = thumbnails::attach(tree, thumb, i, e, z, inset).or_else(|| {
        crate::surface_preview::attach_grid_tile(tree, thumb, state, i, &e.path, z)
    });
    if preview.is_none() && e.is_dir {
        attach_unity_folder(tree, thumb, &id, z, color, selected, focused_panel);
    } else {
        if preview.is_none() {
            tree.set_style(thumb, UiStyle {
                fill_color: pk::CANVAS,
                border_width: 1.0,
                border_color: pk::LINE,
                corner_radius: 3.0,
                ..tree.get(thumb).unwrap().style
            });
        }
        let scale = if e.is_dir { 0.74 } else { 0.58 };
        // The preview is opaque, so this placeholder only shows while loading or on failure.
        let ic_node = kit::icon(tree, format!("{id}::ic"), glyph, ((z - inset) * scale).round(), color);
        tree.add_child(preview.unwrap_or(thumb), ic_node);
    }
    if preview.is_none() && !e.is_dir && !e.ext.is_empty() && z >= 56.0 {
        let tag = if me_asset::physics_material_2d::is_material_path(&e.path) {
            "2D".into()
        } else if crate::localization_actions::is_table(&e.path) {
            "LOC".into()
        } else {
            e.ext.to_ascii_uppercase()
        };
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
                hit_test_transparent: true,
                ..Default::default()
            },
        );
        tree.add_child(thumb, badge);
    }
    if !e.is_dir && crate::asset_db::creation::physics_material_2d::diagnostic(state, &e.path).is_some() {
        let dot = tree.spawn(
            format!("{id}::material_warning"),
            WidgetKind::Panel,
            UiStyle { width: Some(8.0), height: Some(8.0), corner_radius: 4.0, fill_color: pk::ERR,
                absolute_pos: Some([z - 10.0, 2.0]), hit_test_transparent: true, ..Default::default() },
        );
        tree.add_child(thumb, dot);
    }
    if !e.is_dir && z >= 40.0 && let Some(status) = state.git_vcs.status_for_rel(&state.rel_path(&e.path)) {
        let c = status.badge_color();
        let pill = tree.spawn(
            format!("{id}::git_badge"),
            WidgetKind::Label { text: status.badge_label().to_owned(), font_size: 9.0 },
            UiStyle { width: Some(14.0), height: Some(14.0), corner_radius: 3.0,
                fill_color: [c[0] * 0.25, c[1] * 0.25, c[2] * 0.25, 0.95], border_width: 1.0, border_color: c,
                text_color: c, font: FontKind::SansSemibold, text_align: TextAlign::Center,
                absolute_pos: Some([2.0, z - 16.0]), hit_test_transparent: true, ..Default::default() },
        );
        tree.add_child(thumb, pill);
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
        let inp = spawn_asset_rename_input(tree, state, Some(z + 12.0), z + 12.0);
        tree.add_child(tile, inp);
    } else {
        let width = z + 12.0;
        let text_w = if selected { (width - 10.0).max(1.0) } else { width };
        let text = if e.is_dir { e.name.clone() } else { grid_caption::display(&e.name, text_w) };
        if !e.is_dir { tree.get_mut(tile).unwrap().accessible_label = Some(e.name.clone()); }
        let label = tree.spawn(
            format!("{id}::lbl"),
            WidgetKind::Label { text, font_size: grid_caption::FONT_SIZE },
            UiStyle {
                width: Some(width),
                height: Some(16.0),
                corner_radius: if selected { 7.0 } else { 0.0 },
                fill_color: if selected {
                    if focused_panel { pk::SEL } else { pk::SEL_UNFOCUSED }
                } else {
                    pk::CLEAR
                },
                pad: selected.then_some([5.0, 0.0, 5.0, 0.0]),
                text_color: if selected {
                    if focused_panel { pk::WHITE } else { pk::HI }
                } else {
                    pk::TEXT
                },
                text_align: TextAlign::Center,
                ellipsis: true,
                hit_test_transparent: true,
                ..Default::default()
            },
        );
        tree.add_child(tile, label);
    }
    tile
}
