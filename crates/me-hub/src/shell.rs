#[path = "detail_scroll.rs"]
mod detail_scroll;

use crate::{diagnostics_view::StateCorruptBanner, installs_view, path_fmt, new_project_modal, projects_view, state::{BindingIntent, ObservedBinding, Page, State}};
use me_ui::{Align, FlexDir, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind, icons::lucide};

use std::{collections::{HashMap, HashSet}, path::PathBuf};

pub type Color = [f32; 4];
pub const fn rgb(value: u32) -> Color {
    [((value >> 16) & 255) as f32 / 255.0, ((value >> 8) & 255) as f32 / 255.0, (value & 255) as f32 / 255.0, 1.0]
}
pub const SHELL: Color = rgb(0x181818);
pub const LIST: Color = rgb(0x1f1f1f);
pub const DETAIL: Color = rgb(0x1b1b1d);
pub const CARD: Color = rgb(0x242427);
pub const HOVER: Color = rgb(0x2a2d2e);
pub const LINE: Color = rgb(0x2b2b2b);
pub const INPUT: Color = rgb(0x2a2a2a);
pub const EDGE: Color = rgb(0x3a3a3a);
pub const PINK: Color = rgb(0xf0507a);
pub const SELECTED: Color = [PINK[0], PINK[1], PINK[2], 0.16];
pub const SURFACE: Color = SHELL;
pub const FOCUS_PINK: Color = rgb(0xf472b6);
pub const CYAN: Color = rgb(0x38bdf8);
pub const PURPLE: Color = rgb(0xc792ea);
pub const MINT: Color = rgb(0x34d399);
pub const SLATE: Color = rgb(0x94a3b8);
pub const GREEN: Color = rgb(0x2fbf71);
pub const AMBER: Color = rgb(0xf5a524);
pub const RED: Color = rgb(0xf87171);
pub const TEXT: Color = rgb(0xe4e3e6);
pub const MUTED: Color = rgb(0xaaa8af);
pub const CLEAR: Color = [0.0; 4];

pub struct FieldStyle {
    pub grow: bool,
    pub invalid: bool,
    pub enabled: bool,
}

pub struct Layout {
    pub tree: UiTree,
    pub focus: Vec<String>,
    pub detail_scroll: Option<detail_scroll::DetailScroll>,
    pub project_offset: usize,
    pub focused: String,
    pub new_project_grid: Option<bool>,
    project_rows: HashMap<usize, PathBuf>,
    pin_action: Option<(PathBuf, bool)>,
    pinned_only: bool,
    selected_project: Option<PathBuf>,
    visible_actions: HashSet<String>,
    binding_actions: HashMap<String, ProjectBinding>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum ProjectBinding {
    Row(PathBuf),
    Pin(PathBuf, bool),
    Filter(bool),
    Details(Option<PathBuf>),
    SwitchMenu(ObservedBinding),
    ChangeEngine(BindingIntent),
    BindingConfirmation(u64, [u8; 32]),
}

impl Layout {
    pub fn actionable(&self, id: &str) -> bool { self.visible_actions.contains(id) }

    pub(crate) fn project_root(&self, index: usize) -> Option<&PathBuf> { self.project_rows.get(&index) }

    pub(crate) fn project_binding(&self, id: &str) -> Option<ProjectBinding> {
        if let Some(binding) = self.binding_actions.get(id) { return Some(binding.clone()); }
        match id {
            "HubPinnedOnly" => Some(ProjectBinding::Filter(!self.pinned_only)),
            "HubShowAllProjects" => Some(ProjectBinding::Filter(false)),
            "HubOpenEditorBtn" | "HubOpenInEditorInstead" | "HubRunPlayerBtn" | "HubRetryLaunch" | "HubKeepWaiting" | "HubCancelLaunch" |
            "HubRelocateBtn" | "HubSceneOverridePickBtn" | "HubPickCompatibleScene" | "HubRemoveRecordBtn" | "HubProjEnginePickBtn" |
            "HubRevealBtn" | "HubOpenLogs" => Some(ProjectBinding::Details(self.selected_project.clone())),
            _ if id.starts_with("HubProjectEngine_") => Some(ProjectBinding::Details(self.selected_project.clone())),
            _ if id.starts_with("Proj") => {
                let (action, index) = id.rsplit_once('_')?;
                let root = self.project_root(index.parse().ok()?)?;
                if action == "ProjMenuPin" {
                    let (target, value) = self.pin_action.as_ref()?;
                    return (root == target).then(|| ProjectBinding::Pin(target.clone(), *value));
                }
                Some(ProjectBinding::Row(root.clone()))
            }
            _ => None,
        }
    }

    pub fn detail_contains(&self, x: f32, y: f32) -> bool {
        self.tree.iter().any(|(_, node)| node.name == "HubProjectDetails" && node.computed_rect.contains(x, y))
    }


    pub fn hit(&self, x: f32, y: f32) -> Option<String> {
        let mut hit = self.tree.hit_test(x, y);
        while let Some(node) = hit.and_then(|id| self.tree.get(id)) {
            if self.actionable(&node.name) || (node.name == "HubDragTitle" && self.tree.iter().all(|(_, node)| node.name != "HubModalBackdrop")) {
                return Some(node.name.clone());
            }
            if matches!(node.kind, WidgetKind::Button { .. } | WidgetKind::Toggle { .. } | WidgetKind::TextInput { .. }) { return None; }
            hit = node.parent;
        }
        None
    }

    pub fn hover(&self, x: f32, y: f32) -> Option<String> {
        if let Some(node) = self.tree.hit_test(x, y).and_then(|id| self.tree.get(id))
            && (node.name == "HubCacheBadge" || node.name.ends_with("::pin")) {
            return Some(node.name.clone());
        }
        self.hit(x, y)
    }
}

pub struct Ui<'a> {
    pub state: &'a State,
    tree: UiTree,
    actions: Vec<(String, UiNodeId)>,
    detail_content: Option<(UiNodeId, UiNodeId)>,
    invalid_input_focus: Option<(UiNodeId, UiNodeId)>,
    project_offset: usize,
    project_rows: HashMap<usize, PathBuf>,
    pin_action: Option<(PathBuf, bool)>,
    binding_actions: HashMap<String, ProjectBinding>,
    modal: bool,
    scale: f32,
    hover: Option<&'a str>,
}

pub fn build(state: &State, size: [u32; 2], dpi: f32, hover: Option<&str>) -> Layout {
    let width = size[0] as f32 / dpi;
    let height = size[1] as f32 / dpi;
    let mut ui = Ui { state, tree: UiTree::new(), actions: vec![], detail_content: None, invalid_input_focus: None, project_offset: state.offset,
        project_rows: HashMap::new(), pin_action: None, binding_actions: HashMap::new(), modal: false, scale: dpi, hover };
    // Ui::node and hit testing already use physical pixels. Paint them at the tree's default 1:1 scale.
    let root = ui.node(None, "Hub", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), gap: 0.0, fill_color: SHELL, ..Default::default() });
    ui.tree.set_root(root);
    title(&mut ui, root);
    let narrow = width < 760.0;
    if narrow { navigation(&mut ui, root, None, false); }
    let body = ui.panel(root, "HubBody", UiStyle { direction: FlexDir::Row, flex_grow: 1.0, gap: 0.0, clip_children: true, fill_color: LIST, ..Default::default() });
    if !narrow {
        let toolbar_refresh = state.page == Page::Projects && projects_view::wraps_toolbar(width);
        navigation(&mut ui, body, Some(if width < 1040.0 { 56.0 } else { 192.0 }), !toolbar_refresh);
    }
    let main = ui.panel(body, "HubPage", UiStyle { flex_grow: 1.0, gap: 0.0, clip_children: true, ..Default::default() });
    let page_width = width - if narrow { 0.0 } else if width < 1040.0 { 56.0 } else { 192.0 };
    let banner_height = if let Some(err) = &state.state_error {
        let banner = StateCorruptBanner::new(err, page_width);
        banner.build(&mut ui, main);
        banner.height()
    } else { 0.0 };
    match state.page {
        Page::Projects => projects_view::build(&mut ui, main, width, height, banner_height),
        Page::Installs | Page::Scans => installs_view::build(&mut ui, main, page_width),
    }
    let status = if hover.is_some_and(|id| id.ends_with("::pin")) { Some("Pinned project".into()) }
        else { (760.0..1040.0).contains(&width).then(|| hover.and_then(|id| status_hint(state, id)).or_else(|| status_hint(state, &state.focus))).flatten() };
    let status = status.unwrap_or_else(|| if !state.notice.is_empty() { path_fmt::clean_error_text(&state.notice) } else if !state.snapshot.warnings.is_empty() {
        format!("Skipped {} unreadable scan folders", state.snapshot.warnings.len())
    } else { format!("Scan roots: {} configured", state.snapshot.catalog.scan_dirs.len()) });
    ui.label_box(root, "HubStatusBar", &status, UiStyle { height: Some(26.0), border_width: 1.0, border_color: LINE, corner_radius: 0.0,
        fill_color: SHELL, text_color: MUTED, flex_shrink: 0.0, ..Default::default() }, 11.0);
    ui.deprioritize_focus(&["HubMinimize", "HubMaximize", "HubClose"]);
    if state.modal.is_some() {
        ui.actions.clear();
        ui.binding_actions.clear();
        ui.detail_content = None;
        ui.modal = true;
        new_project_modal::build(&mut ui, root, width, height);
    }
    ui.tree.compute_layout(size[0] as f32, size[1] as f32);
    let detail_scroll = detail_scroll::finish(&mut ui, size);
    if let Some((field, outline)) = ui.invalid_input_focus {
        let UiRect { x, y, width, height } = ui.tree.get(field).expect("focused input").computed_rect;
        let inset = 1.5 * dpi;
        ui.tree.get_mut(outline).expect("input focus outline").computed_rect =
            UiRect { x: x - inset, y: y - inset, width: width + 2.0 * inset, height: height + 2.0 * inset };
    }
    let visible_actions = ui.actions.iter().filter(|(_, id)| fully_visible(&ui.tree, *id)).map(|(name, _)| name.clone()).collect::<HashSet<_>>();
    let focus = ui.actions.into_iter().filter(|(name, _)| visible_actions.contains(name) || detail_scroll.as_ref().is_some_and(|scroll| scroll.reveal(name, 0).is_some()))
        .map(|(name, _)| name).collect();
    Layout { tree: ui.tree, focus, detail_scroll, project_offset: ui.project_offset, focused: state.focus.clone(), new_project_grid: matches!(&state.modal, Some(crate::state::Modal::New(_))).then_some(width >= crate::templates::GRID_WIDTH),
        project_rows: ui.project_rows, pin_action: ui.pin_action, pinned_only: state.snapshot.catalog.pinned_only, selected_project: state.selected.clone(), visible_actions, binding_actions: ui.binding_actions }
}

fn fully_visible(tree: &UiTree, id: UiNodeId) -> bool {
    let Some(node) = tree.get(id) else { return false; };
    let UiRect { x, y, width, height } = node.computed_rect;
    if width <= 0.0 || height <= 0.0 { return false; }
    let mut parent = node.parent;
    while let Some(node) = parent.and_then(|id| tree.get(id)) {
        if node.style.clip_children && (!node.computed_rect.contains(x, y) || !node.computed_rect.contains(x + width, y + height)) { return false; }
        parent = node.parent;
    }
    true
}

fn status_hint(state: &State, id: &str) -> Option<String> {
    let snapshot = &state.snapshot;
    Some(match id {
        "Nav_Projects" => format!("Navigation · Projects ({} recent, {} discovered)", snapshot.recent.len(), snapshot.discovered.len()),
        "Nav_Installs" => format!("Navigation · Engine Installs ({} registered)", snapshot.catalog.engines.len()),
        "Nav_ScanDirs" => format!("Navigation · Scan Folders ({} configured)", snapshot.catalog.scan_dirs.len()),
        "HubRefreshBtn" => "Action · Refresh Projects, Installs & Scan Folders (F5)".into(),
        "HubCacheBadge" => crate::cache_view::status_hint(state, state.selected_row()?),
        _ => {
            let (kind, index) = id.rsplit_once('_')?;
            if !matches!(kind, "ProjRow" | "ProjQuick" | "ProjMenu" | "ProjMenuCache") { return None; }
            let (_, row) = state.visible_rows().nth(index.parse().ok()?)?;
            if kind == "ProjMenuCache" { crate::cache_view::status_hint(state, row) }
            else { format!("{} · {} · {}", row.entry.name, projects_view::status(state, row).0, path_fmt::display_path(&row.entry.root)) }
        }
    })
}

fn title(ui: &mut Ui<'_>, root: UiNodeId) {
    let bar = ui.row(root, "HubTitleBar", Some(40.0), SHELL);
    let drag = ui.panel(bar, "HubDragTitle", UiStyle { direction: FlexDir::Row, flex_grow: 1.0, flex_shrink: 1.0, gap: 8.0, pad: Some([12.0, 0.0, 0.0, 0.0]), align_items: Some(Align::Center), ..Default::default() });
    let mark = ui.panel(drag, "HubDragTitle::mark", UiStyle { width: Some(24.0), height: Some(24.0), fill_color: SELECTED, ..Default::default() });
    ui.label(mark, "HubDragTitle::brand", "M", PINK, 14.0, 24.0);
    ui.label_box(drag, "HubDragTitle::name", "MEngine Hub", UiStyle { width: Some(116.0), height: Some(38.0), text_color: TEXT,
        flex_shrink: 0.0, ..Default::default() }, 15.0);
    if let Some(install) = ui.state.snapshot.installs.iter().find_map(|item| item.install.as_ref().ok()) {
        ui.label_box(drag, "HubDragTitle::engine", &format!("Default Engine · {}", install.manifest.engine_version), UiStyle {
            width: Some(220.0), height: Some(28.0), text_color: MUTED, ..Default::default() }, 11.0);
    }
    for (id, glyph) in [("HubMinimize", lucide::MINUS), ("HubMaximize", lucide::SQUARE), ("HubClose", lucide::X)] {
        ui.icon_button(bar, id, glyph, None, [38.0, 40.0], false);
    }
}

fn navigation(ui: &mut Ui<'_>, root: UiNodeId, width: Option<f32>, refresh: bool) {
    let horizontal = width.is_none();
    let rail = ui.panel(root, "HubNavigation", UiStyle {
        direction: if horizontal { FlexDir::Row } else { FlexDir::Column }, width, height: horizontal.then_some(36.0),
        padding: if horizontal { 2.0 } else { 5.0 }, flex_shrink: 0.0, gap: 4.0, fill_color: SHELL, ..Default::default()
    });
    let labels = [
        (Page::Projects, "Nav_Projects", lucide::FOLDER, format!("Projects  {}", ui.state.snapshot.recent.len())),
        (Page::Installs, "Nav_Installs", lucide::PACKAGE, format!("Installs  {}", ui.state.snapshot.installs.len())),
        (Page::Scans, "Nav_ScanDirs", lucide::SEARCH, "Scan Folders".into()),
    ];
    for (page, id, icon, label) in labels {
        let current = page == ui.state.page;
        ui.icon_button(rail, id, icon, (width != Some(56.0)).then_some(label.as_str()), [if horizontal { 126.0 } else { width.unwrap_or(56.0) - 10.0 }, 32.0], current);
    }
    if refresh {
        ui.panel(rail, "HubNavigation::spacer", UiStyle { flex_grow: 1.0, ..Default::default() });
        ui.icon_button(rail, "HubRefreshBtn", lucide::REFRESH_CW, (width != Some(56.0)).then_some("Refresh (F5)"), [width.unwrap_or(56.0) - 10.0, 32.0], false);
    }
}

impl Ui<'_> {
    pub fn node(&mut self, parent: Option<UiNodeId>, name: &str, kind: WidgetKind, mut style: UiStyle) -> UiNodeId {
        let scale = self.scale;
        style.width = style.width.map(|n| n * scale);
        style.height = style.height.map(|n| n * scale);
        style.absolute_pos = style.absolute_pos.map(|pos| pos.map(|n| n * scale));
        style.pad = style.pad.map(|pad| pad.map(|n| n * scale));
        style.padding *= scale;
        style.gap *= scale;
        style.border_width *= scale;
        style.corner_radius *= scale;
        style.shadow_blur *= scale;
        style.font_size = if style.font_size == 0.0 { 12.0 * scale } else { style.font_size * scale };
        let id = self.tree.spawn(name, kind, style);
        if let Some(parent) = parent { self.tree.add_child(parent, id); }
        id
    }

    pub fn panel(&mut self, parent: UiNodeId, id: &str, style: UiStyle) -> UiNodeId {
        self.node(Some(parent), id, WidgetKind::Panel, style)
    }

    pub fn row(&mut self, parent: UiNodeId, id: &str, height: Option<f32>, fill_color: Color) -> UiNodeId {
        self.panel(parent, id, UiStyle { direction: FlexDir::Row, height, flex_shrink: 0.0, gap: 6.0, align_items: Some(Align::Center), fill_color, ..Default::default() })
    }

    pub fn label(&mut self, parent: UiNodeId, id: &str, text: &str, color: Color, size: f32, height: f32) -> UiNodeId {
        self.label_box(parent, id, text, UiStyle { text_color: color, height: Some(height), flex_shrink: 0.0, ..Default::default() }, size)
    }

    pub fn label_box(&mut self, parent: UiNodeId, id: &str, text: &str, mut style: UiStyle, size: f32) -> UiNodeId {
        style.text_align = TextAlign::Left;
        style.ellipsis = true;
        style.padding = 4.0;
        self.styled_label(parent, id, text, style, size)
    }

    pub fn styled_label(&mut self, parent: UiNodeId, id: &str, text: &str, style: UiStyle, size: f32) -> UiNodeId {
        self.node(Some(parent), id, WidgetKind::Label { text: text.into(), font_size: size * self.scale }, style)
    }

    pub fn action(&mut self, parent: UiNodeId, id: &str, mut style: UiStyle, enabled: bool, kind: WidgetKind) -> UiNodeId {
        if enabled {
            if self.state.focus == id && style.border_color != RED {
                style.border_width = 1.5;
                style.border_color = FOCUS_PINK;
            }
            if self.hover == Some(id) && style.fill_color != PINK && !matches!(&kind, WidgetKind::Toggle { checked: true, .. }) {
                style.fill_color = HOVER;
            }
        } else {
            style.text_color = MUTED;
            if style.fill_color == PINK { style.fill_color = SELECTED; }
        }
        let node = self.node(Some(parent), id, kind, style);
        if enabled && (self.modal || self.state.modal.is_none()) { self.actions.push((id.into(), node)); }
        node
    }

    pub fn detail_content(&mut self, parent: UiNodeId, width: f32) -> UiNodeId { detail_scroll::content(self, parent, width) }

    pub fn set_project_offset(&mut self, offset: usize) { self.project_offset = offset; }

    pub fn bind_project_row(&mut self, index: usize, root: PathBuf) { self.project_rows.insert(index, root); }

    pub fn bind_pin_action(&mut self, root: PathBuf, pinned: bool) { self.pin_action = Some((root, pinned)); }

    pub(crate) fn bind_engine_action(&mut self, id: &str, binding: ProjectBinding) { self.binding_actions.insert(id.into(), binding); }

    pub fn accessible_label(&mut self, id: UiNodeId, label: &str) {
        self.tree.get_mut(id).expect("UI node").accessible_label = Some(label.into());
    }

    pub fn focus_after_add_menu(&mut self) {
        if let Some(index) = self.actions.iter().position(|(name, _)| name == "HubNewProjectBtn") {
            self.actions[index..].rotate_left(1);
        }
    }

    pub fn button(&mut self, parent: UiNodeId, id: &str, label: &str, size: (Option<f32>, f32), fill_color: Color, enabled: bool) -> UiNodeId {
        let (width, height) = size;
        self.action(parent, id, UiStyle {
            width, height: Some(height), corner_radius: 3.0, flex_shrink: 0.0, text_align: TextAlign::Center,
            fill_color, text_color: if fill_color == PINK { SHELL } else { TEXT }, ellipsis: true, padding: 3.0, ..Default::default()
        }, enabled, WidgetKind::Button { label: label.into(), hovered: false, pressed: false })
    }

    pub fn icon_button(&mut self, parent: UiNodeId, id: &str, icon: char, label: Option<&str>, size: [f32; 2], active: bool) {
        let [width, height] = size;
        let fill_color = if active { SELECTED } else { SHELL };
        let item = self.action(parent, id, UiStyle { width: Some(width), height: Some(height), direction: FlexDir::Row, gap: 3.0,
            align_items: Some(Align::Center), justify: label.is_none().then_some(Align::Center), corner_radius: 2.0, fill_color, ..Default::default() }, true, WidgetKind::Panel);
        if active {
            self.panel(item, &format!("{id}::active"), UiStyle { width: Some(3.0), height: Some(height), fill_color: PINK, corner_radius: 0.0, ..Default::default() });
        }
        self.node(Some(item), &format!("{id}::icon"), WidgetKind::Icon { glyph: icon, size: 16.0 * self.scale }, UiStyle {
            width: Some(28.0), height: Some(height), text_color: if active { PINK } else { TEXT }, ..Default::default()
        });
        if let Some(label) = label {
            self.label_box(item, &format!("{id}::label"), label, UiStyle { flex_grow: 1.0, height: Some(height), text_color: TEXT, ..Default::default() }, 12.0);
        }
    }

    pub fn input(&mut self, parent: UiNodeId, id: &str, value: &str, placeholder: &str, field: FieldStyle) {
        self.input_sized(parent, id, value, placeholder, field, 30.0);
    }

    pub fn input_sized(&mut self, parent: UiNodeId, id: &str, value: &str, placeholder: &str, field: FieldStyle, height: f32) {
        let FieldStyle { grow, invalid, enabled } = field;
        let focused = self.state.focus == id && enabled;
        let input = self.action(parent, id, UiStyle { height: Some(height), flex_grow: if grow { 1.0 } else { 0.0 }, padding: 8.0,
            corner_radius: 3.0, border_width: 1.0, border_color: if invalid { RED } else { EDGE }, fill_color: INPUT,
            text_color: TEXT, text_align: TextAlign::Left, ellipsis: true, ..Default::default() }, enabled, WidgetKind::TextInput {
            value: value.into(), placeholder: placeholder.into(), focused, ime_preedit: if focused { self.state.ime.preedit.clone() } else { String::new() }
        });
        if focused && invalid {
            // Size the outer stroke from the final input rect, preserving the red validation border.
            let outline = self.panel(input, &format!("{id}::focusRing"), UiStyle { absolute_pos: Some([0.0, 0.0]), corner_radius: 4.5,
                border_width: 1.5, border_color: FOCUS_PINK, ..Default::default() });
            self.invalid_input_focus = Some((input, outline));
        }
    }

    fn deprioritize_focus(&mut self, names: &[&str]) {
        self.actions.sort_by_key(|(id, _)| names.iter().position(|name| id == name).map_or(0, |index| index + 1));
    }
}
