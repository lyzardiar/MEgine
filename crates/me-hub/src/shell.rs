use crate::{installs_view, new_project_modal, projects_view, state::{Page, State}};
use me_ui::{Align, FlexDir, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide};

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
pub const CYAN: Color = rgb(0x38bdf8);
pub const PURPLE: Color = rgb(0xc792ea);
pub const GREEN: Color = rgb(0x2fbf71);
pub const AMBER: Color = rgb(0xf5a524);
pub const RED: Color = rgb(0xf04d58);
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
}

impl Layout {
    pub fn hit(&self, x: f32, y: f32) -> Option<String> {
        let mut hit = self.tree.hit_test(x, y);
        while let Some(node) = hit.and_then(|id| self.tree.get(id)) {
            if self.focus.iter().any(|name| name == &node.name) || (node.name == "HubDragTitle" && self.tree.iter().all(|(_, node)| node.name != "HubModalBackdrop")) {
                return Some(node.name.clone());
            }
            hit = node.parent;
        }
        None
    }
}

pub struct Ui<'a> {
    pub state: &'a State,
    tree: UiTree,
    focus: Vec<String>,
    modal: bool,
    scale: f32,
    hover: Option<&'a str>,
}

pub fn build(state: &State, size: [u32; 2], dpi: f32, hover: Option<&str>) -> Layout {
    let width = size[0] as f32 / dpi;
    let height = size[1] as f32 / dpi;
    let mut ui = Ui { state, tree: UiTree::new(), focus: vec![], modal: false, scale: dpi, hover };
    ui.tree.set_scale_factor(dpi);
    let root = ui.node(None, "Hub", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), gap: 0.0, fill_color: SHELL, ..Default::default() });
    ui.tree.set_root(root);
    title(&mut ui, root);
    let narrow = width < 760.0;
    if narrow { navigation(&mut ui, root, None); }
    let body = ui.panel(root, "HubBody", UiStyle { direction: FlexDir::Row, flex_grow: 1.0, gap: 0.0, clip_children: true, fill_color: LIST, ..Default::default() });
    if !narrow { navigation(&mut ui, body, Some(if width < 1040.0 { 56.0 } else { 192.0 })); }
    let main = ui.panel(body, "HubPage", UiStyle { flex_grow: 1.0, gap: 0.0, clip_children: true, ..Default::default() });
    if let Some(err) = &state.state_error {
        let banner = ui.panel(main, "HubStateCorruptBanner", UiStyle { height: Some(64.0), padding: 6.0, gap: 2.0, fill_color: CARD, flex_shrink: 0.0, ..Default::default() });
        ui.label(banner, "HubStateCorruptBanner::message", &err.to_string(), RED, 12.0, 22.0);
        if err.code == "StateCorrupt" { ui.button(banner, "HubBackupResetStateBtn", "Backup Original & Reset Clean State", (None, 26.0), CARD, true); }
    }
    match state.page {
        Page::Projects => projects_view::build(&mut ui, main, width, height),
        Page::Installs | Page::Scans => installs_view::build(&mut ui, main),
    }
    let status = if !state.notice.is_empty() { state.notice.clone() } else if !state.snapshot.warnings.is_empty() {
        format!("Skipped {} unreadable scan folders", state.snapshot.warnings.len())
    } else { format!("Scan roots: {} configured", state.snapshot.catalog.scan_dirs.len()) };
    ui.label_box(root, "HubStatusBar", &status, UiStyle { height: Some(26.0), border_width: 1.0, border_color: LINE, corner_radius: 0.0,
        fill_color: SHELL, text_color: MUTED, flex_shrink: 0.0, ..Default::default() }, 11.0);
    ui.prioritize_focus(&["Nav_Projects", "Nav_Installs", "Nav_ScanDirs", "HubSearchInput", "HubRefreshBtn", "HubAddBtn", "HubNewProjectBtn"]);
    if state.modal.is_some() {
        ui.focus.clear();
        ui.modal = true;
        new_project_modal::build(&mut ui, root, width, height);
    }
    ui.tree.compute_layout(size[0] as f32, size[1] as f32);
    Layout { tree: ui.tree, focus: ui.focus }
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

fn navigation(ui: &mut Ui<'_>, root: UiNodeId, width: Option<f32>) {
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
    if !horizontal {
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
        self.node(Some(parent), id, WidgetKind::Label { text: text.into(), font_size: size * self.scale }, style)
    }

    pub fn action(&mut self, parent: UiNodeId, id: &str, mut style: UiStyle, enabled: bool, kind: WidgetKind) -> UiNodeId {
        if enabled {
            if self.modal || self.state.modal.is_none() { self.focus.push(id.into()); }
            if self.state.focus == id {
                style.border_width = 1.5;
                style.border_color = PINK;
            }
            if self.hover == Some(id) && style.fill_color != PINK {
                style.fill_color = HOVER;
            }
        } else {
            style.text_color = MUTED;
            if style.fill_color == PINK { style.fill_color = SELECTED; }
        }
        self.node(Some(parent), id, kind, style)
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
        let FieldStyle { grow, invalid, enabled } = field;
        let focused = self.state.focus == id && enabled;
        self.action(parent, id, UiStyle { height: Some(30.0), flex_grow: if grow { 1.0 } else { 0.0 }, padding: 8.0,
            corner_radius: 3.0, border_width: 1.0, border_color: if invalid { RED } else { EDGE }, fill_color: INPUT,
            text_color: TEXT, ellipsis: true, ..Default::default() }, enabled, WidgetKind::TextInput {
            value: value.into(), placeholder: placeholder.into(), focused, ime_preedit: if focused { self.state.ime.preedit.clone() } else { String::new() }
        });
    }

    fn prioritize_focus(&mut self, names: &[&str]) {
        self.focus.sort_by_key(|id| names.iter().position(|name| id == name).unwrap_or(names.len()));
    }
}
