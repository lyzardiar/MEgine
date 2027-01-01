use super::*;
use crate::theme_ext::pk;
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

mod details;
mod dialogs;
pub(super) mod color;
mod linked;
use details::{details, report};

const ROW: f32 = 24.0;
const TITLE: f32 = 34.0;
const SPLIT: f32 = 5.0;
const PAD: f32 = 8.0;
type Rect = [f32; 4];

struct Ui<'a> {
    tree: &'a mut UiTree,
    state: &'a EditorState,
}

impl Ui<'_> {
    fn ui(&self) -> &State { &self.state.external_projects }

    fn node(&mut self, parent: UiNodeId, id: impl Into<String>, kind: WidgetKind, [x, y, w, h]: Rect, style: UiStyle) -> UiNodeId {
        let node = self.tree.spawn(id, kind, UiStyle { absolute_pos: Some([x, y]), width: Some(w.max(0.0)), height: Some(h.max(0.0)), flex_shrink: 0.0, ..style });
        self.tree.add_child(parent, node);
        node
    }

    fn panel(&mut self, parent: UiNodeId, id: &str, rect: Rect, color: [f32; 4], clip: bool) -> UiNodeId {
        self.node(parent, id, WidgetKind::Panel, rect, UiStyle { fill_color: color, clip_children: clip, corner_radius: 0.0, ..Default::default() })
    }

    fn label(&mut self, parent: UiNodeId, id: &str, value: impl Into<String>, rect: Rect, color: [f32; 4], size: f32) {
        self.node(parent, id, WidgetKind::Label { text: value.into(), font_size: size }, rect, UiStyle {
            hit_test_transparent: true, text_color: color, ellipsis: true, ..Default::default()
        });
    }

    fn button(&mut self, parent: UiNodeId, id: &str, value: impl Into<String>, rect: Rect, selected: bool) -> UiNodeId {
        self.button_style(parent, id, value, rect, selected, false, pk::HI)
    }

    fn row(&mut self, parent: UiNodeId, id: &str, value: impl Into<String>, rect: Rect, selected: bool, tone: [f32; 4]) -> UiNodeId {
        self.button_style(parent, id, value, rect, selected, true, tone)
    }

    fn button_style(&mut self, parent: UiNodeId, id: &str, value: impl Into<String>, rect: Rect, selected: bool, row: bool, text_color: [f32; 4]) -> UiNodeId {
        let focused = self.ui().focus == id;
        let hover = self.state.hovered == id;
        let fill_color = if selected { pk::SEL } else if hover { pk::HOVER } else if row { pk::CLEAR } else { pk::INPUT };
        self.ui().focus_order.borrow_mut().push(id.into());
        self.node(parent, id, WidgetKind::Button { label: value.into(), hovered: hover, pressed: selected }, rect, UiStyle {
            fill_color, text_color, border_width: if focused { 1.0 } else { 0.0 }, border_color: pk::SEL_BORDER,
            text_align_left: row, padding: if row { PAD } else { 0.0 }, corner_radius: if row { 0.0 } else { 3.0 },
            font_size: 12.0, ellipsis: true, ..Default::default()
        })
    }

    fn copy(&mut self, parent: UiNodeId, id: &str, title: &str, value: &str, rect: Rect, selected: bool) {
        let label = if title.is_empty() { value.to_owned() } else { format!("{title}  {value}") };
        self.copy_as(parent, id, &label, value, rect, selected);
    }

    fn copy_path(&mut self, parent: UiNodeId, id: &str, title: &str, path: &str, rect: Rect, selected: bool) {
        let prefix = if title.is_empty() { String::new() } else { format!("{title}  ") };
        let width = rect[2] - 46.0 - crate::kit::measure(&prefix, 12.0, FontKind::Sans);
        let label = prefix + &fit_tail(path, width);
        self.copy_as(parent, id, &label, path, rect, selected);
    }

    fn copy_as(&mut self, parent: UiNodeId, id: &str, label: &str, value: &str, rect: Rect, selected: bool) {
        self.ui().copy_values.borrow_mut().insert(id.into(), value.into());
        let [x, y, width, height] = rect;
        let copy_width = width.clamp(0.0, 26.0);
        let copy_height = (height - 4.0).clamp(0.0, 22.0);
        self.row(parent, id, label, [x, y, width - copy_width - 4.0, height], selected, pk::TEXT);
        let copy_id = format!("{id}_Copy");
        self.ui().copy_values.borrow_mut().insert(copy_id.clone(), value.into());
        self.icon_button(parent, &copy_id, ic::COPY, [x + width - copy_width, y + (height - copy_height) * 0.5, copy_width, copy_height], false, "Copy value");
    }

    fn icon_button(&mut self, parent: UiNodeId, id: &str, glyph: char, rect: Rect, row: bool, accessible_label: &str) {
        let [_, _, width, height] = rect;
        let button = self.button_style(parent, id, "", rect, false, row, pk::TEXT);
        if let Some(node) = self.tree.get_mut(button) {
            node.style.padding = 0.0;
            node.accessible_label = Some(accessible_label.into());
        }
        self.node(button, format!("{id}::icon"), WidgetKind::Icon { glyph, size: 14.0 }, [0.0, 0.0, width, height], UiStyle {
            hit_test_transparent: true, text_color: pk::TEXT, ..Default::default()
        });
    }

    fn tree_toggle(&mut self, parent: UiNodeId, id: &str, open: bool, rect: Rect) {
        self.icon_button(parent, id, if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, rect, true,
            if open { "Collapse" } else { "Expand" });
    }

    fn accessible(&mut self, id: UiNodeId, label: impl Into<String>) {
        if let Some(node) = self.tree.get_mut(id) { node.accessible_label = Some(label.into()); }
    }

    fn placed_icon(&mut self, parent: UiNodeId, id: impl Into<String>, glyph: char, size: f32, color: [f32; 4], pos: [f32; 2], transparent: bool) {
        let icon = crate::kit::icon(self.tree, id, glyph, size, color);
        if let Some(node) = self.tree.get_mut(icon) {
            node.style.absolute_pos = Some(pos);
            if transparent { node.style.hit_test_transparent = true; }
        }
        self.tree.add_child(parent, icon);
    }

    fn input(&mut self, parent: UiNodeId, id: &str, value: String, placeholder: &str, focused: bool, ime_preedit: String, rect: Rect, style: UiStyle) -> UiNodeId {
        self.ui().focus_order.borrow_mut().push(id.into());
        self.node(parent, id, WidgetKind::TextInput { value, placeholder: placeholder.into(), focused, ime_preedit }, rect, UiStyle {
            fill_color: pk::INPUT, text_color: pk::TEXT, border_width: 1.0,
            border_color: if focused { pk::SEL_BORDER } else { pk::LINE }, ..style
        })
    }

    fn chrome_icon(&mut self, parent: UiNodeId, id: &str, glyph: char, [x, y, width, height]: Rect) {
        let button = self.button(parent, id, "", [x, y, width, height], false);
        self.placed_icon(button, format!("{id}::icon"), glyph, 13.0, pk::TEXT, [(width - 13.0) * 0.5, (height - 13.0) * 0.5], true);
    }

    #[allow(clippy::too_many_arguments)]
    fn checker_swatch(&mut self, parent: UiNodeId, id: &str, rect: Rect, base_color: [f32; 4], tile_color: [f32; 4], tile_w: f32, count: usize, tile_prefix: &str, fill_id: &str, color: [f32; 4]) -> UiNodeId {
        let [_, _, w, h] = rect;
        let base = self.panel(parent, id, rect, base_color, true);
        let tile_h = h * 0.5;
        for i in 0..count {
            self.panel(base, &format!("{tile_prefix}{i}"), [i as f32 * tile_w, (i % 2) as f32 * tile_h, tile_w, tile_h], tile_color, false);
        }
        self.panel(base, fill_id, [0., 0., w, h], color, false);
        base
    }

    fn scroll_bar(&mut self, parent: UiNodeId, id: &str, width: f32, height: f32, total: usize, start: usize, visible: usize) {
        if total <= visible || height <= 0.0 { return; }
        let track = self.panel(parent, &format!("{id}::track"), [width - 6.0, 0.0, 6.0, height], pk::LINE, false);
        let thumb = (height * visible as f32 / total as f32).max(16.0).min(height);
        let top = (height - thumb) * start as f32 / (total - visible).max(1) as f32;
        self.panel(track, &format!("{id}::thumb"), [1.0, top.min(height - thumb), 4.0, thumb], pk::DIM, false);
    }
}

pub(crate) fn workspace(app: &mut App, state: &EditorState, width: f32, height: f32) -> Option<UiTree> {
    if !state.external_projects.active() { return None; }
    state.external_projects.focus_order.borrow_mut().clear();
    state.external_projects.copy_values.borrow_mut().clear();
    let mut tree = UiTree::new();
    let root = tree.spawn("EditorRoot", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), fill_color: pk::SIDE, corner_radius: 0.0, ..Default::default() });
    tree.set_root(root);
    let mut ui = Ui { tree: &mut tree, state };
    title(&mut ui, root, width);
    actions(&mut ui, root, width);
    let top = TITLE + 65.0;
    let body_h = (height - top).max(0.0);
    let left_w = ui.ui().left_width.clamp(200.0, (width - if width >= 1120.0 { 570.0 } else { 374.0 }).max(200.0));
    let wide = width >= 1120.0;
    let min_right = if ui.ui().link.is_some() { 268.0 } else { 200.0 };
    let right_w = if wide { ui.ui().right_width.clamp(min_right, (width - left_w - 360.0 - 2.0 * SPLIT).max(min_right)) } else { 0.0 };
    let mid_x = left_w + SPLIT;
    let mid_w = (width - mid_x - right_w - if wide { SPLIT } else { 0.0 }).max(0.0);
    let left = ui.panel(root, "ExternalLeft", [0.0, top, left_w, body_h], pk::SIDE, true);
    if wide {
        let project_h = (body_h - SPLIT) * ui.ui().top_ratio;
        project(&mut ui, left, [0.0, 0.0, left_w, project_h], true);
        ui.panel(left, "ExternalSplitVertical", [0.0, project_h, left_w, SPLIT], pk::LINE, false);
        hierarchy(&mut ui, left, [0.0, project_h + SPLIT, left_w, body_h - project_h - SPLIT], true);
    } else {
        let project_selected = ui.ui().left_tab == LeftTab::Project;
        ui.button(left, "ExternalProjectTab", "Project", [4.0, 3.0, left_w / 2.0 - 5.0, 28.0], project_selected);
        ui.button(left, "ExternalHierarchyTab", "Hierarchy", [left_w / 2.0 + 1.0, 3.0, left_w / 2.0 - 5.0, 28.0], !project_selected);
        let rect = [0.0, TITLE, left_w, body_h - TITLE];
        if project_selected { project(&mut ui, left, rect, false); } else { hierarchy(&mut ui, left, rect, false); }
    }
    ui.panel(root, "ExternalSplitLeft", [left_w, top, SPLIT, body_h], pk::LINE, false);
    let mid = ui.panel(root, "ExternalMiddle", [mid_x, top, mid_w, body_h], pk::CANVAS, true);
    let content = ui.ui().content;
    let linked = ui.ui().link.is_some();
    let tabs = if wide { 2.0 } else if linked { 5.0 } else { 4.0 };
    let tab_w = ((mid_w - 12.0) / tabs - 4.0).min(154.0);
    ui.button(mid, "ExternalPreviewTab", if linked {"Layout"} else {"Preview"}, [4.0, 3.0, tab_w, 28.0], content == Content::Preview || wide && content == Content::Details);
    ui.button(mid, "ExternalReportTab", if linked {"Compatibility"} else {"Compatibility Report"}, [8.0 + tab_w, 3.0, tab_w, 28.0], content == Content::Report);
    if !wide {
        let details_selected = content == Content::Details;
        ui.button(mid, "ExternalDetailsTab", "Details", [12.0 + 2.0 * tab_w, 3.0, tab_w, 28.0], details_selected && !ui.ui().references && !ui.ui().editing_link());
        if linked { ui.button(mid,"LinkEditTab","Edit",[20.0+4.0*tab_w,3.0,tab_w,28.0],details_selected&&ui.ui().editing_link()); }
        ui.button(mid, "ExternalReferencesTab", "References", [16.0 + 3.0 * tab_w, 3.0, tab_w, 28.0], details_selected && ui.ui().references);
    }
    let region = [0.0, TITLE, mid_w, body_h - TITLE];
    match content {
        Content::Report => report(&mut ui, mid, region, false),
        Content::Details if !wide => details(&mut ui, mid, region, false),
        _ => preview(&mut ui, mid, region),
    }
    if wide {
        let right_x = mid_x + mid_w;
        ui.panel(root, "ExternalSplitRight", [right_x, top, SPLIT, body_h], pk::LINE, false);
        details(&mut ui, root, [right_x + SPLIT, top, right_w, body_h], true);
    }
    tree.compute_layout(width, height);
    if state.open_menu != OpenMenu::None {
        crate::menus::attach_active_popover(&mut tree, root, app, state, width, height);
        let mut focus = state.external_projects.focus_order.borrow_mut();
        focus.clear();
        focus.push(if state.open_menu == OpenMenu::File { "Menu_File" } else { "Menu_Edit" }.into());
        let mut menu_focus = None;
        for (id, node) in tree.iter().filter(|(_, node)| node.name.starts_with("MenuSub_") || matches!(node.name.as_str(), OPEN_NATIVE | OPEN_EXTERNAL | PREFERENCES | "ExternalExit")) {
            focus.push(node.name.clone());
            if node.name == state.external_projects.focus { menu_focus = Some(id); }
        }
        drop(focus);
        if let Some(id) = menu_focus && let Some(node) = tree.get_mut(id) {
            node.style.border_width = 1.0;
            node.style.border_color = pk::SEL_BORDER;
        }
    }
    attach(&mut tree, root, state, width, height);
    if crate::scene_leave::blocking(state) {
        crate::modal_windows::attach_active_modal(&mut tree, root, app, state, width, height);
    }
    tree.compute_layout(width, height);
    Some(tree)
}

pub(crate) fn attach(tree: &mut UiTree, root: UiNodeId, state: &EditorState, width: f32, height: f32) -> bool {
    if state.external_projects.dialog.is_none() { return false; }
    state.external_projects.focus_order.borrow_mut().clear();
    state.external_projects.copy_values.borrow_mut().clear();
    dialogs::attach(&mut Ui { tree, state }, root, width, height);
    true
}

fn title(ui: &mut Ui<'_>, root: UiNodeId, width: f32) {
    let title = ui.panel(root, "TitleBar", [0.0, 0.0, width, TITLE], pk::TITLE, false);
    ui.button(title, "Menu_File", "File", [8.0, 3.0, 48.0, 28.0], ui.state.open_menu == OpenMenu::File);
    ui.button(title, "Menu_Edit", "Edit", [60.0, 3.0, 48.0, 28.0], ui.state.open_menu == OpenMenu::Edit);
    ui.panel(title, "TitleDragArea", [113.0, 0.0, width - 247.0, TITLE], pk::TITLE, false);
    for (i, (id, icon)) in [("WinMinBtn", ic::MINUS), ("WinMaxBtn", ic::SQUARE), ("WinCloseBtn", ic::X)].into_iter().enumerate() {
        ui.chrome_icon(title, id, icon, [width - 126.0 + i as f32 * 42.0, 0.0, 42.0, TITLE]);
    }
}

fn actions(ui: &mut Ui<'_>, root: UiNodeId, width: f32) {
    let session = ui.ui().session().unwrap();
    let probe = session.probe();
    let name = if probe.name.is_empty() { session.root.file_name().unwrap_or_default().to_string_lossy().into_owned() } else { probe.name.clone() };
    let adapter = probe.declaration.map_or("External project", |declaration| declaration.name);
    let version = version_text(probe.version.as_ref());
    let root_text = me_project::cache_paths::display(&session.root);
    let stale = session.stale;
    let issues = ui.ui().report_issues().len();
    let busy = ui.ui().registry.busy() && ui.ui().pending.is_none();
    let offer_link = probe.declaration.is_some_and(|adapter| adapter.id == "cocos.creator");
    let inline_link = offer_link && width >= 700.0;
    let top_link = offer_link && !inline_link;
    let bar = ui.panel(root, "ExternalHeader", [0.0, TITLE, width, 65.0], pk::SIDE, true);
    if ui.ui().link.is_some() {
        linked::toolbar(ui,bar,width,&name,&root_text,stale,busy);
        return;
    }
    ui.placed_icon(bar, "ExternalReadOnlyIcon", ic::LOCK, 14.0, pk::TEXT, [12.0, 8.0], false);
    let has_notice = ui.ui().notice.is_some();
    let top_reserve = if top_link { 120.0 } else { 0.0 };
    ui.label(bar, "ExternalTitle", format!("{name}   {adapter} {version}   Read-only"), [32.0, 5.0, (width - top_reserve - if busy || stale || has_notice { 350.0 } else { 45.0 }).max(0.0), 24.0], pk::HI, 13.0);
    let progress = ui.ui().registry.scan_status();
    let state_label = if busy && ui.ui().startup_scene_path.is_some() { "Opening prefab…" }
        else if busy { progress.as_deref().unwrap_or("Refreshing… · Showing previous snapshot") } else if stale { "Snapshot out of date" } else { "" };
    if !busy && let Some(notice) = ui.ui().notice.clone() {
        ui.copy(bar, "ExternalSnapshotStatus", state_label, &notice, [width - 311.0 - top_reserve, 4.0, 301.0, ROW], false);
    } else {
        ui.label(bar, "ExternalSnapshotStatus", state_label, [width - 306.0 - top_reserve, 6.0, 296.0, 24.0], pk::MUTED, 12.0);
    }
    let action_x = width - 509.0;
    let root_end = if inline_link { action_x - 121.0 } else { action_x };
    ui.copy_path(bar, "ExternalRootPath", "Folder", &root_text, [8.0, 32.0, (root_end - 16.0).max(0.0), 28.0], false);
    if inline_link {
        ui.button(bar, "ExternalCreatorLink", "Link & Edit…", [action_x - 120.0, 33.0, 114.0, 28.0], false);
    } else if top_link {
        ui.button(bar, "ExternalCreatorLink", "Link & Edit…", [width - 122.0, 3.0, 112.0, 24.0], false);
    }
    let (refresh_id, refresh_text) = if busy { ("ExternalCancelRefresh", "Cancel Refresh") } else if stale { ("ExternalRefresh", "Retry") } else { ("ExternalRefresh", "Refresh") };
    ui.button(bar, refresh_id, refresh_text, [action_x, 33.0, 105.0, 28.0], false);
    ui.button(bar, "ExternalOpenReport", format!("Report ({issues})"), [action_x + 111.0, 33.0, 94.0, 28.0], ui.ui().content == Content::Report);
    ui.button(bar, "ExternalClosePreview", "Close Preview", [action_x + 211.0, 33.0, 109.0, 28.0], false);
    ui.button(bar, OPEN_NATIVE, "Open MEgine Project…", [action_x + 326.0, 33.0, 173.0, 28.0], false);
}

pub(super) fn version_text(value: Option<&serde_json::Value>) -> String {
    match value {
        None => "Missing".into(),
        Some(serde_json::Value::String(value)) if !value.is_empty() => value.clone(),
        Some(value) => value.to_string(),
    }
}

pub(super) fn asset_rows(state: &State) -> &[(usize, usize)] {
    if state.asset_query.is_empty() { &state.asset_tree.rows } else { &state.asset_tree.search_rows }
}

pub(super) fn node_rows(state: &State) -> Vec<(&crate::external_projects::cocos::Node, usize)> {
    let Some(scene) = state.scene() else { return Vec::new(); };
    let mut next = vec![(scene.root, 0)];
    let mut rows = Vec::new();
    while let Some((index, depth)) = next.pop() {
        let Some(node) = scene.node(index) else { continue; };
        rows.push((node, depth));
        if !state.hierarchy_closed.contains(&node.id) { next.extend(node.children.iter().rev().map(|&index| (index, depth + 1))); }
    }
    rows
}

pub(super) fn scene_rows(state: &State) -> impl Iterator<Item = (usize, &crate::external_projects::cocos::Scene)> {
    state.session().into_iter().flat_map(|session| session.data.scenes.iter().enumerate())
        .filter(|(_, scene)| Path::new(&scene.path).extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("scene")))
}

fn visible(total: usize, requested: usize, height: f32, reserved: f32, row: f32) -> (usize, usize) {
    let count = (((height - reserved).max(0.0) / row).floor() as usize).min(256);
    (requested.min(total.saturating_sub(count)), count)
}

fn project(ui: &mut Ui<'_>, parent: UiNodeId, rect: Rect, heading: bool) {
    let [_, _, width, height] = rect;
    let panel = ui.panel(parent, "ExternalProject", rect, pk::SIDE, true);
    let offset = if heading {
        ui.row(panel, "ExternalProjectTitle", "Project", [0.0, 0.0, width, TITLE], false, pk::HI); TITLE
    } else { 0.0 };
    let list = ui.panel(panel, "ExternalProjectList", [0.0, offset, width, height - offset], pk::SIDE, true);
    let scene_count = scene_rows(ui.ui()).count();
    if ui.ui().project_scenes {
        ui.button(list, "ExternalAssetsMode", "Assets", [5.0, 0.0, 68.0, ROW], false);
        ui.label(list, "ExternalScenesHeading", format!("Scenes ({scene_count})"), [82.0, 0.0, width - 94.0, ROW], pk::HI, 12.0);
        let (start, count) = visible(scene_count, ui.ui().pages.scenes, height - offset, ROW * 2.0, ROW);
        ui.ui().project_scroll.set(ScrollWindow { total: scene_count, start, count });
        let rows: Vec<_> = scene_rows(ui.ui()).skip(start).take(count).map(|(index, scene)| {
            (index, file_name(&scene.path).to_owned(), ui.ui().selected_scene.as_ref() == Some(&scene.id))
        }).collect();
        for (row, (index, title, selected)) in rows.into_iter().enumerate() {
            ui.row(list, &format!("ExternalScene_{index}"), title, [5.0, (row + 1) as f32 * ROW, width - 13.0, ROW], selected, pk::TEXT);
        }
        if start + count < scene_count && count > 0 {
            ui.row(list, "ExternalAssetMore", "More scenes…", [5.0, (count + 1) as f32 * ROW, width - 13.0, ROW], false, pk::INFO);
        }
        ui.scroll_bar(list, "ExternalAssetScroll", width, height - offset, scene_count, start, count);
        return;
    }
    let opened = ui.ui().project_open.contains("assets");
    let scene_width = if scene_count > 1 { 94.0 } else { 0.0 };
    ui.row(list, "ExternalAssetRoot", if opened { "▾  assets/" } else { "▸  assets/" }, [0.0, 0.0, width - 7.0 - scene_width, ROW], false, pk::IC_FOLDER);
    if scene_count > 1 {
        ui.button(list, "ExternalScenesMode", format!("Scenes ({scene_count})"), [width - 7.0 - scene_width, 0.0, scene_width, ROW], false);
    }
    let searching = !ui.ui().asset_query.is_empty();
    let search_focused = ui.ui().search_focused();
    let search_width = width - 44.0;
    let preedit = if search_focused { ui.ui().ime_preedit.as_str() } else { "" };
    let (query, ime_preedit) = search_display(&ui.ui().asset_query, preedit, search_focused, search_width - 10.0);
    ui.input(list, "ExternalAssetSearch", query, "Search assets by path", search_focused, ime_preedit, [5.0, ROW, search_width, ROW],
        UiStyle { padding: 4.0, font_size: 12.0, text_align: TextAlign::Left, ellipsis: true, ..Default::default() });
    if searching { ui.button(list, "ExternalClearAssetSearch", "×", [width - 37.0, ROW, 29.0, ROW], false); }
    let (total, start, count, rows) = {
        let rows = asset_rows(ui.ui());
        let (start, count) = visible(rows.len(), ui.ui().pages.assets, height - offset, ROW * 3.0, ROW);
        (rows.len(), start, count, rows.iter().copied().skip(start).take(count).collect::<Vec<_>>())
    };
    if total == 0 && (opened || searching) {
        ui.label(list, "ExternalProjectEmpty", if searching { "No matching assets" } else { "No files in this folder" }, [13.0, ROW * 2.0, width - 19.0, ROW], pk::MUTED, 12.0);
    }
    ui.ui().project_scroll.set(ScrollWindow { total, start, count });
    for (offset, (index, depth)) in rows.into_iter().enumerate() {
        let asset = &ui.ui().session().unwrap().data.assets.entries()[index];
        let title = if searching { asset.path.as_str() } else { file_name(&asset.path) }.to_owned();
        let (directory, expanded, selected, kind) = (asset.directory, ui.ui().project_open.contains(&asset.path), matches!(&ui.ui().selected, Some(Selection::Asset(id)) if id == &asset.id), asset.kind.as_str());
        let (glyph, color) = if directory { (ic::FOLDER_OPEN, pk::IC_FOLDER) } else if kind == "scene" || kind == "prefab" { (ic::BOX, pk::TEXT) }
            else if kind == "script" { (ic::FILE_CODE_2, pk::IC_DB) } else if kind == "image" { (ic::IMAGE, pk::IC_IMAGE) } else { (ic::FILE, pk::TEXT) };
        let y = (offset + 2) as f32 * ROW;
        let indent = 8.0 + (depth as f32 * 12.0).min(width / 4.0);
        if directory { ui.tree_toggle(list, &format!("ExternalAssetToggle_{index}"), expanded, [indent, y, 20.0, ROW]); }
        let title = if searching { fit_tail(&title, width - indent - 58.0) } else { title };
        ui.row(list, &format!("ExternalAsset_{index}"), title,
            [indent + 32.0, y, width - indent - 42.0, ROW], selected, pk::TEXT);
        ui.placed_icon(list, format!("ExternalAssetIcon_{index}"), glyph, 12.0, color, [indent + 21.0, y + 6.0], true);
    }
    if start + count < total && count > 0 {
        ui.row(list, "ExternalAssetMore", "More assets…", [5.0, (count + 2) as f32 * ROW, width - 13.0, ROW], false, pk::INFO);
    }
    ui.scroll_bar(list, "ExternalAssetScroll", width, height - offset, total, start, count);
}

fn hierarchy(ui: &mut Ui<'_>, parent: UiNodeId, rect: Rect, heading: bool) {
    let [_, _, width, height] = rect;
    let panel = ui.panel(parent, "ExternalHierarchy", rect, pk::SIDE, true);
    let start_y = if heading {
        ui.label(panel, "ExternalHierarchyTitle", "Hierarchy", [8.0, 4.0, width - PAD, 26.0], pk::HI, 13.0);
        TITLE
    } else { 0.0 };
    let Some(path) = ui.ui().scene().map(|scene| scene.path.clone()) else {
        ui.ui().hierarchy_scroll.set(ScrollWindow::default());
        ui.label(panel, "ExternalHierarchyEmpty", "Select a scene in Project", [8.0, start_y, width - 16.0, ROW], pk::MUTED, 12.0);
        return;
    };
    ui.copy_path(panel, "ExternalScenePath", "", &path, [5.0, start_y, width - 10.0, 28.0], false);
    let list_height = height - start_y - 29.0;
    let list = ui.panel(panel, "ExternalHierarchyList", [0.0, start_y + 29.0, width, list_height], pk::SIDE, true);
    let (total, start, count, rows) = {
        let rows = node_rows(ui.ui());
        let component_node = match &ui.ui().selected {
            Some(Selection::Component(id)) => ui.ui().scene().and_then(|scene| scene.components.iter().find(|component| &component.id == id)).map(|component| component.node_index),
            _ => None,
        };
        let (start, count) = visible(rows.len(), ui.ui().pages.nodes, list_height, ROW, ROW);
        let visible = rows.iter().skip(start).take(count).map(|(node, depth)| {
            let active = if !node.active { " · Inactive" } else if !node.active_in_hierarchy { " · Parent inactive" } else { "" };
            (node.object_index, *depth, format!("{}{active}", node.name), !node.children.is_empty(), !ui.ui().hierarchy_closed.contains(&node.id),
                matches!(&ui.ui().selected, Some(Selection::Node(id)) if id == &node.id) || component_node == Some(node.object_index), active.is_empty())
        }).collect::<Vec<_>>();
        (rows.len(), start, count, visible)
    };
    ui.ui().hierarchy_scroll.set(ScrollWindow { total, start, count });
    if total == 0 { ui.label(list, "ExternalSceneEmpty", "No scene nodes", [8.0, 0.0, width - 16.0, ROW], pk::MUTED, 12.0); }
    for (offset, (index, depth, title, children, open, selected, active)) in rows.into_iter().enumerate() {
        let indent = 4.0 + (depth as f32 * 13.0).min(width * 0.4);
        let y = offset as f32 * ROW;
        if children { ui.tree_toggle(list, &format!("ExternalNodeToggle_{index}"), open, [indent, y, 20.0, ROW]); }
        let hidden = ui.ui().preview.suppressed.contains(&index);
        let can_hide = active && ui.ui().frame().is_some() && width - indent > 72.0;
        let trailing = if can_hide { 51.0 } else { 28.0 };
        ui.row(list, &format!("ExternalNode_{index}"), title, [indent + 20.0, y, width - indent - trailing, ROW], selected, if active && !hidden { pk::HI } else { pk::MUTED });
        if can_hide {
            ui.icon_button(list, &format!("ExternalNodeVisibility_{index}"), if hidden { ic::EYE_OFF } else { ic::EYE },
                [width - 31.0, y, 22.0, ROW], true, if hidden { "Show in preview" } else { "Hide in preview" });
        }
    }
    if start + count < total { ui.row(list, "ExternalHierarchyMore", "More nodes…", [5.0, count as f32 * ROW, width - 13.0, ROW], false, pk::INFO); }
    ui.scroll_bar(list, "ExternalNodeScroll", width, list_height, total, start, count);
}

fn preview(ui: &mut Ui<'_>, parent: UiNodeId, rect: Rect) {
    let [_, _, width, height] = rect;
    let panel = ui.panel(parent, "ExternalPreview", rect, pk::CANVAS, true);
    let t = ui.ui().scene().map(|scene| scene.name.clone()).unwrap_or_else(|| "Preview".into());
    let mut camera = ui.ui().preview.frame.as_ref().map(|frame| frame.camera.clone()).unwrap_or_default();
    if width > 465.0 && let Some(scene) = ui.ui().scene() {
        let separator = if camera.is_empty() { "" } else { "  ·  " };
        let scope = if scene.serialized.is_some() { "expanded nodes" } else { "nodes" };
        camera.push_str(&format!("{separator}{} {scope}", scene.nodes.len()));
    }
    if let Some(movement) = &ui.ui().preview.moving {
        let [x, y] = movement.position();
        camera = format!("Move · X {x:.2}   Y {y:.2}   ·   Release to stage   ·   Esc to cancel");
    } else if ui.ui().preview.moved.is_some() {
        camera = "Position preview   ·   Ctrl+S saves the document".into();
    } else if ui.ui().editing_link() && ui.ui().selection_bounds().is_some() && width >= 585. {
        camera.push_str("   ·   Drag selected artwork to move   ·   Middle drag to pan");
    }
    let filtered = !ui.ui().preview.hidden.is_empty();
    let title_width = (width - if filtered { 255.0 } else { 170.0 }).max(0.0);
    ui.label(panel, "ExternalSceneTitle", fit_tail(&t, title_width), [8.0, 5.0, title_width, 24.0], pk::HI, 13.0);
    if filtered {
        ui.button(panel, "ExternalShowAll", "Show all", [width - 220.0, 4.0, 80.0, 28.0], false);
    }
    ui.button(panel, "ExternalFit", "Fit", [width - 135.0, 4.0, 54.0, 28.0], ui.ui().preview.zoom.is_none());
    ui.button(panel, "ExternalActualSize", "100%", [width - 76.0, 4.0, 66.0, 28.0], ui.ui().preview.zoom == Some(1.0));
    ui.label(panel, "ExternalCameraSummary", camera, [8.0, 32.0, width - 16.0, 24.0], pk::MUTED, 12.0);
    let status = ui.ui().preview.frame.as_ref().map(|frame| frame.status);
    let reason = ui.ui().preview.frame.as_ref().and_then(|frame| frame.reason.clone());
    let clear = ui.ui().preview.frame.as_ref().and_then(|frame| frame.clear).unwrap_or(pk::TITLE);
    let view_size = [(width - 16.0).max(0.0), (height - 99.0).max(0.0)];
    let view = ui.panel(panel, "ExternalPreviewViewport", [8.0, 59.0, view_size[0], view_size[1]], clear, true);
    if let Some((_, pixels)) = ui.ui().frame() {
        let [w, h] = [pixels.width() as f32, pixels.height() as f32];
        let zoom = ui.ui().preview.zoom.unwrap_or_else(|| (view_size[0] / w).min(view_size[1] / h));
        let [draw_w, draw_h] = [w * zoom, h * zoom];
        let [dx, dy] = ui.ui().preview.pan;
        let left = (view_size[0] - draw_w) * 0.5 + dx;
        let top = (view_size[1] - draw_h) * 0.5 + dy;
        ui.node(view, "ExternalFrame", WidgetKind::ViewportSlot { view_id: VIEW_ID, title: String::new() },
            [left, top, draw_w, draw_h], UiStyle::default());
        if let Some([x, y, w, h]) = ui.ui().selection_bounds() {
            let [mx,my] = ui.ui().preview.moving.as_ref().map_or([0.,0.], |movement| movement.offset);
            ui.node(view, "ExternalSelectionOutline", WidgetKind::Panel,
                [left + x * zoom + mx - 3., top + y * zoom + my - 3., w * zoom + 6., h * zoom + 6.],
                UiStyle { overlay: true, hit_test_transparent: true, fill_color: pk::CLEAR, border_color: pk::INFO,
                    border_width: 2.0, corner_radius: 0., ..Default::default() });
        }
    } else {
        let message = if ui.ui().scene().is_none() { reason.as_deref().unwrap_or("Select a scene or prefab in Project") }
            else if ui.ui().preview.receiver.is_some() { "Rendering preview…" } else { reason.as_deref().unwrap_or("No supported static camera or preview is available") };
        ui.label(view, "ExternalPreviewEmpty", message, [PAD, PAD, view_size[0] - 2.0 * PAD, 48.0], pk::MUTED, 12.0);
    }
    if status == Some("PARTIAL") {
        let message = if ui.ui().preview.receiver.is_some() {
            "Updating preview…".into()
        } else if filtered {
            format!("Partial preview · {} hidden", ui.ui().preview.suppressed.len())
        } else { "Partial preview".into() };
        ui.label(panel, "ExternalPreviewStatus", message, [8.0, height - 35.0, width - 130.0, 28.0], pk::WARN, 12.0);
        ui.button(panel, "ExternalViewReport", "View Report", [width - 113.0, height - 35.0, 105.0, 28.0], false);
    }
    if status == Some("UNAVAILABLE") {
        ui.button(view, "ExternalViewReport", "View Report", [PAD, 62.0, 105.0, 28.0], false);
    }
}

pub(super) fn fit_zoom(tree: &UiTree, ui: &State) -> Option<f32> {
    let (_, pixels) = ui.frame()?;
    let viewport = crate::workspace::find_rect(tree, "ExternalPreviewViewport")?;
    Some((viewport.width / pixels.width() as f32).min(viewport.height / pixels.height() as f32))
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn fit_tail(value: &str, width: f32) -> String {
    let measure = |text: &str| crate::kit::measure(text, 12.0, FontKind::Sans);
    if measure(value) <= width { return value.into(); }
    if measure("…") > width { return String::new(); }
    let chars: Vec<_> = value.char_indices().map(|(index, _)| index).collect();
    let (mut low, mut high) = (0, chars.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        let candidate = format!("…{}", &value[chars[chars.len() - mid]..]);
        if measure(&candidate) <= width { low = mid; } else { high = mid - 1; }
    }
    if low == 0 { "…".into() } else { format!("…{}", &value[chars[chars.len() - low]..]) }
}

fn search_display(value: &str, preedit: &str, focused: bool, width: f32) -> (String, String) {
    let measure = |text: &str| crate::kit::measure(text, 12.0, FontKind::Sans);
    // The painter appends the IME composition and caret to an explicitly aligned input.
    let width = (width - if focused { measure("|") } else { 0.0 }).max(0.0);
    let preedit = fit_tail(preedit, width);
    let query = fit_tail(value, (width - measure(&preedit)).max(0.0));
    (query, preedit)
}

pub(super) fn references(ui: &State, cursor: usize) -> Option<crate::external_projects::Page<&crate::external_projects::cocos::Reference>> {
    let id = match &ui.selected {
        Some(Selection::Asset(id) | Selection::Node(id) | Selection::Component(id)) => id,
        None => ui.selected_scene.as_ref()?,
    };
    Some(ui.session()?.list_references(id, cursor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_display_keeps_the_path_tail_and_ime_composition() {
        let measure = |text: &str| crate::kit::measure(text, 12.0, FontKind::Sans);
        let file = "登录界面.prefab";
        let path = format!("assets/resources/prefab/ui/game/{file}");
        let composition = "测试";
        let width = measure(&format!("…{file}")) + measure(composition) + measure("|") + 2.0;
        let (query, preedit) = search_display(&path, composition, true, width);
        assert!(query.starts_with('…') && query.ends_with(file));
        assert_eq!(preedit, composition);
        assert!(measure(&format!("{query}{preedit}|")) <= width);
        assert_eq!(search_display("short.scene", "", false, 200.0), ("short.scene".to_owned(), String::new()));
    }

    #[test]
    fn scene_names_show_the_file_without_its_parent_folders() {
        assert_eq!(file_name("assets/scene/tower.scene"), "tower.scene");
        assert_eq!(file_name(r"assets\scene\tower.scene"), "tower.scene");
    }
}
