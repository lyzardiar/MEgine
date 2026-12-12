mod overlays;
mod rows;

use crate::theme_ext::pk;
use me_ui::{UiStyle, WidgetKind};
use super::*;

const ROW: f32 = 22.0;
const GAP: f32 = 4.0;
const PAD: f32 = 8.0;
type Color = [f32; 4];

#[derive(Clone, Copy)]
struct Box2 { x: f32, y: f32, w: f32, h: f32 }

impl Box2 {
    fn new(x: f32, y: f32, w: f32, h: f32) -> Self { Self { x, y, w: w.max(0.0), h: h.max(0.0) } }
    fn row(self, y: f32) -> Self { Self::new(self.x, self.y + y, self.w, ROW) }
    fn inset(self, x: f32, w: f32) -> Self { Self::new(self.x + x, self.y, w, self.h) }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Size { Narrow, Compact, Wide }

struct View<'a> {
    tree: &'a mut UiTree,
    state: &'a mut InputActionsPanelState,
    root: UiNodeId,
    parent: UiNodeId,
    visible: bool,
    size: Size,
    layer: Layer,
}

impl View<'_> {
    fn node(&mut self, id: impl Into<String>, kind: WidgetKind, rect: Box2, mut style: UiStyle) -> UiNodeId {
        if !self.visible { return self.parent; }
        style.width = Some(rect.w);
        style.height = Some(rect.h);
        style.absolute_pos = Some([rect.x, rect.y]);
        style.flex_shrink = 0.0;
        if rect.w <= 4.0 || rect.h <= 4.0 { style.corner_radius = 0.0; }
        let node = self.tree.spawn(id, kind, style);
        self.tree.add_child(self.parent, node);
        node
    }

    fn panel(&mut self, id: impl Into<String>, rect: Box2, color: Color) -> UiNodeId {
        self.node(id, WidgetKind::Panel, rect, UiStyle { fill_color: color, corner_radius: 0.0, ..Default::default() })
    }

    fn mark(&mut self, id: String, rect: Box2, color: Color) {
        self.node(id, WidgetKind::Panel, rect, UiStyle { fill_color: color, hit_test_transparent: true, corner_radius: 0.0, ..Default::default() });
    }

    fn label(&mut self, id: impl Into<String>, label: impl Into<String>, rect: Box2, color: Color) -> UiNodeId {
        self.node(id, WidgetKind::Label { text: label.into(), font_size: 11.0 }, rect, UiStyle { text_color: color, font_size: 11.0, text_align_left: true, hit_test_transparent: true, ellipsis: true, ..Default::default() })
    }

    fn register(&mut self, id: String, control: Control) {
        self.state.controls.push(FocusEntry { name: id, control, layer: self.layer, row: self.state.row_controls });
    }

    fn button(&mut self, id: impl Into<String>, label: &str, rect: Box2, control: Option<Control>, color: Color) -> UiNodeId {
        let id = id.into();
        let enabled = control.is_some();
        if let Some(control) = control { self.register(id.clone(), control); }
        let focused = enabled && self.state.focus_id() == Some(&id) && self.state.layer() == self.layer;
        let node = self.node(id.clone(), WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, rect, UiStyle {
            fill_color: if focused { pk::SEL } else { pk::INPUT }, border_color: if focused { pk::PINK } else { pk::INPUT_BORDER }, border_width: 1.0,
            corner_radius: 3.0, ..Default::default()
        });
        if self.visible {
            let parent = std::mem::replace(&mut self.parent, node);
            let icon = rect.w <= 32.0;
            self.node(format!("{id}::lbl"), WidgetKind::Label { text: label.into(), font_size: 11.0 }, Box2::new(if icon { 0.0 } else { 6.0 }, 0.0, rect.w - if icon { 0.0 } else { 12.0 }, rect.h),
                UiStyle { hit_test_transparent: true, ellipsis: true, font_size: 11.0, text_color: color, text_align_left: !icon, ..Default::default() });
            self.parent = parent;
        }
        node
    }

    fn field(&mut self, id: String, value: &str, rect: Box2, control: Option<Control>) {
        let invalid = self.state.draft.name_error.is_some() && self.state.edit_text.as_ref().is_some_and(|(name, _)| name == &id);
        let value = self.state.edit_text.as_ref().filter(|(name, _)| name == &id).map_or_else(|| value.into(), |(_, value)| value.clone());
        let focused = control.is_some() && self.state.focus_id() == Some(&id) && self.state.layer() == self.layer;
        if let Some(control) = control { self.register(id.clone(), control); }
        self.node(id, WidgetKind::TextInput { value, placeholder: String::new(), focused, ime_preedit: String::new() }, rect, UiStyle {
            text_align_left: true, ellipsis: true, font_size: 11.0, fill_color: pk::INPUT, text_color: pk::TEXT, corner_radius: 3.0,
            border_width: 1.0, border_color: if invalid { pk::ERR } else if focused { pk::PINK } else { pk::INPUT_BORDER }, ..Default::default()
        });
    }

    fn tip(&mut self, node: UiNodeId, text: String) {
        if self.visible { if let Some(node) = self.tree.get_mut(node) { node.accessible_label = Some(text); } }
    }

    fn icon(&mut self, button: UiNodeId, glyph: char) {
        if !self.visible { return; }
        if let Some(label) = self.tree.get(button).and_then(|node| node.children.first()).copied() {
            if let Some(node) = self.tree.get_mut(label) { node.kind = WidgetKind::Icon { glyph, size: 11.0 }; }
        }
    }

    fn message(&mut self, id: &str, text: &str, rect: Box2, color: Color, max_lines: usize) -> f32 {
        let lines = wrap(text, rect.w - 12.0, max_lines);
        for (index, line) in lines.iter().enumerate() {
            self.label(format!("{id}::line_{index}"), line, Box2::new(rect.x + 6.0, rect.y + 3.0 + index as f32 * 14.0, rect.w - 12.0, 14.0), color);
        }
        6.0 + lines.len() as f32 * 14.0
    }
}

fn wrap(text: &str, w: f32, max_lines: usize) -> Vec<String> {
    let limit = (w / 6.0).floor().max(1.0) as usize;
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().unwrap();
        if !line.is_empty() && line.chars().count() + word.chars().count() + 1 > limit {
            if lines.len() == max_lines {
                lines.last_mut().unwrap().push('…');
                break;
            }
            lines.push(word.into());
        } else {
            if !line.is_empty() { line.push(' '); }
            line.push_str(word);
        }
    }
    lines
}

pub(super) fn tooltip(tree: &mut UiTree, root: UiNodeId, hovered: &str) -> bool {
    let Some(root_node) = tree.get(root) else { return false; };
    let bounds = root_node.computed_rect;
    let name = hovered.split_once("::").map_or(hovered, |(name, _)| name);
    let target = tree.iter().find_map(|(_, node)| {
        let rect = node.computed_rect;
        (node.name == name && rect.x >= bounds.x && rect.y >= bounds.y && rect.x + rect.width <= bounds.x + bounds.width && rect.y + rect.height <= bounds.y + bounds.height)
            .then(|| node.accessible_label.as_ref().map(|text| (text.clone(), rect))).flatten()
    });
    let Some((text, target)) = target else { return false; };
    let w = bounds.width.min(272.0);
    let lines: Vec<_> = text.lines().flat_map(|line| wrap(line, w - 12.0, 5)).collect();
    let h = 8.0 + lines.len() as f32 * 14.0;
    if h > bounds.height { return false; }
    let x = (target.x - bounds.x).clamp(0.0, (bounds.width - w).max(0.0));
    let below = target.y + target.height + GAP - bounds.y;
    let y = if below + h <= bounds.height { below } else { (target.y - bounds.y - h - GAP).max(0.0) };
    let tip = tree.spawn("InputActions::tooltip", WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(w), height: Some(h),
        fill_color: pk::POPOVER, border_color: pk::INPUT_BORDER, border_width: 1.0, popup: true, hit_test_transparent: true, ..Default::default() });
    tree.add_child(root, tip);
    for (index, line) in lines.into_iter().enumerate() {
        let child = tree.spawn(format!("InputActions::tooltip_line_{index}"), WidgetKind::Label { text: line, font_size: 11.0 },
            UiStyle { absolute_pos: Some([6.0, 4.0 + index as f32 * 14.0]), width: Some(w - 12.0), height: Some(14.0), font_size: 11.0, ellipsis: true,
                text_align_left: true, text_color: pk::HI, hit_test_transparent: true, ..Default::default() });
        tree.add_child(tip, child);
    }
    true
}

pub(super) fn build(tree: &mut UiTree, state: &mut InputActionsPanelState, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn("Win_InputActions", WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), clip_children: true, fill_color: pk::SIDE, corner_radius: 0.0, ..Default::default() });
    let size = if w >= 560.0 { Size::Wide } else if w >= 320.0 { Size::Compact } else { Size::Narrow };
    state.controls.clear();
    state.row_controls = None;
    state.clamp_map();
    let mut ui = View { tree, state, root, parent: root, visible: true, size, layer: Layer::Main };
    let content = Box2::new(PAD, 0.0, w - 2.0 * PAD, h);
    let asset = ui.state.asset().clone();
    let map_index = ui.state.map;
    let selected = asset.maps.get(map_index);
    let mut top = ui.header(content);
    if size == Size::Wide { ui.maps(content.row(top).inset(0.0, 160.0), &asset, h - top - 66.0); }
    else {
        let label = selected.map_or("Action Maps".into(), |map| format!("{}  ({})  ▾", map.name, map.actions.len()));
        ui.button("Btn_InputMapDropdown", &label, content.row(top), Some(Control::MapMenu), pk::TEXT);
        top += ROW + GAP;
        if ui.state.authoring() {
            ui.button("Btn_InputAddMap", "+ Map", content.row(top), Some(Control::AddMap), pk::PINK);
            top += ROW + GAP;
        }
    }
    let area = if size == Size::Wide { content.inset(168.0, content.w - 168.0) } else { content };
    if let Some(map) = selected { top = ui.map_toolbar(area.row(top), map, map_index); }
    let footer_y = ui.footer(area, h, selected.is_some());
    if let Some(map) = selected {
        ui.actions(area.row(top), footer_y, map, map_index);
    }
    // Keyboard order follows the document rather than the absolute drawing positions.
    let mut tail = Vec::new();
    ui.state.controls.retain(|entry| {
        let footer = matches!(entry.control, Control::AddAction(_) | Control::ResetAll | Control::Save | Control::Revert);
        if footer { tail.push(FocusEntry { name: entry.name.clone(), control: entry.control.clone(), layer: entry.layer, row: entry.row }); }
        !footer
    });
    ui.state.controls.extend(tail);
    ui.overlays(content, h, &asset);
    root
}

impl View<'_> {
    fn header(&mut self, content: Box2) -> f32 {
        let title = if self.state.runtime.is_some() { "Input Actions · Runtime" } else if self.state.draft.dirty() { "InputActions.ron *" } else { "InputActions.ron" };
        self.label("InputActionsTitle", title, content.row(4.0), pk::HI);
        self.mark("InputActionsTitle::line".into(), Box2::new(content.x, 27.0, content.w, 1.0), pk::LINE);
        let mut y = 32.0;
        let banner = if self.state.sandbox {
            Some(("InputPlaySandboxBanner", "▶ Play Mode Sandbox — Runtime rebinds stay in memory & reset on Stop (ProjectSettings/InputActions.ron untouched)".into(), pk::INFO))
        } else if self.state.runtime.is_some() && self.state.corrupt_overrides {
            Some(("InputOverridesWarning", "⚠ Ignored unreadable local keybinds — Using project defaults".into(), pk::WARN))
        } else if self.state.runtime.is_none() {
            if let Some(err) = self.state.disk_error.as_ref().or(self.state.draft.load_error.as_ref()) {
                Some(("InputActionsAssetError", err.clone(), pk::ERR))
            }
            else if self.state.draft.legacy {
                Some(("InputLegacyBanner", "Using Built-in Default Actions (Read-Only in Memory · 0 Disk Files)\n12 built-in actions (Gameplay & UI) are active automatically. Create an asset to customize project bindings.".into(), pk::WARN))
            } else { None }
        } else { None };
        if let Some((id, message, color)) = banner {
            let lines = if self.size == Size::Narrow { 7 } else { 4 };
            let height = 6.0 + wrap(&message, content.w - 12.0, lines).len() as f32 * 14.0;
            let parent = self.panel(id, Box2::new(content.x, y, content.w, height), pk::INPUT);
            self.parent = parent;
            self.message(id, &message, Box2::new(0.0, 0.0, content.w, height), color, lines);
            self.parent = self.root;
            y += height + GAP;
        }
        if self.state.runtime.is_none() && !self.state.sandbox && self.state.draft.has_project() {
            if self.state.draft.legacy && self.state.draft.load_error.is_none() {
                self.button("Btn_CreateInputActions", "+ Create InputActions.ron", content.row(y), Some(Control::Create), pk::PINK);
                y += ROW + GAP;
            }
            self.button("Btn_InputReload", "Reload from Disk", content.row(y).inset(0.0, content.w.min(120.0)), Some(Control::Reload), pk::TEXT);
            y += ROW + GAP;
        }
        y
    }

    fn maps(&mut self, rect: Box2, asset: &InputActionAsset, height: f32) {
        let parent = self.parent;
        self.parent = self.panel("InputActionMaps", Box2::new(rect.x, rect.y, rect.w, height.max(ROW)), pk::EDITOR);
        let r = Box2::new(0.0, 0.0, rect.w, ROW);
        self.label("InputActionMaps::heading", "ACTION MAPS", r.inset(6.0, 94.0), pk::MUTED);
        if self.state.authoring() { self.button("Btn_InputAddMap", "+ Map", r.inset(104.0, r.w - 104.0), Some(Control::AddMap), pk::PINK); }
        let capacity = ((height - ROW) / (ROW + GAP)).floor().max(0.0) as usize;
        let focused = self.state.focus_id().and_then(|id| id.strip_prefix("MapRow_")).and_then(|id| id.parse::<usize>().ok()).unwrap_or(self.state.map);
        let start = focused.saturating_sub(capacity.saturating_sub(1));
        for (i, map) in asset.maps.iter().enumerate() {
            self.visible = i >= start && i - start < capacity;
            self.map_row(r.row((i.saturating_sub(start) + 1) as f32 * (ROW + GAP)), i, map);
        }
        self.visible = true;
        self.parent = parent;
    }

    fn map_row(&mut self, rect: Box2, i: usize, map: &me_platform::action_model::ActionMapDef) {
        let label = format!("{}  ({})", map.name, map.actions.len());
        let node = self.button(format!("MapRow_{i}"), &label, rect, Some(Control::Map(i)), if self.state.map == i { pk::HI } else { pk::TEXT });
        let parent = std::mem::replace(&mut self.parent, node);
        if self.state.map == i { self.mark(format!("MapRow_{i}::selection"), Box2::new(0.0, 0.0, 3.0, ROW), pk::PINK); }
        self.parent = parent;
    }

    fn map_toolbar(&mut self, rect: Box2, map: &me_platform::action_model::ActionMapDef, m: usize) -> f32 {
        if self.state.authoring() {
            let narrow = self.size == Size::Narrow;
            let width = if narrow { rect.w - 26.0 } else { rect.w - 158.0 };
            self.field(format!("Inp_MapName_{m}"), &map.name, rect.inset(0.0, width), Some(Control::MapName(m)));
            let checkbox = if map.default_enabled { "✓ Default Enabled" } else { "Default Enabled" };
            let enabled_rect = if narrow { rect.row(ROW + GAP) } else { rect.inset(width + GAP, 124.0) };
            self.button(format!("Chk_MapDefaultEnabled_{m}"), checkbox, enabled_rect, Some(Control::ToggleMap(m)), pk::TEXT);
            self.button(format!("Btn_InputDeleteMap_{m}"), "×", rect.inset(rect.w - 22.0, 22.0), Some(Control::DeleteMap(m)), pk::WARN);
            let mut next = rect.y + (ROW + GAP) * if narrow { 2.0 } else { 1.0 };
            if let Some(error) = self.name_error(&format!("Inp_MapName_{m}")) {
                self.label(format!("Inp_MapName_{m}::error"), error, Box2::new(rect.x + 4.0, next, rect.w - 8.0, 16.0), pk::ERR);
                next += 16.0;
            }
            return next;
        }
        if self.state.runtime.is_some() {
            self.button(format!("Btn_ResetMap_{m}"), &format!("Reset {} Map", map.name), rect, Some(Control::ResetMap(m)), pk::TEXT);
            return rect.y + ROW + GAP;
        }
        rect.y
    }

    fn name_error(&self, field: &str) -> Option<String> {
        self.state.edit_text.as_ref().filter(|(id, _)| id == field).and(self.state.draft.name_error.clone())
    }

    fn footer(&mut self, area: Box2, h: f32, has_map: bool) -> f32 {
        let width = area.w;
        let stacked = self.size == Size::Narrow;
        let runtime = self.state.runtime.is_some();
        let authoring = self.state.authoring();
        let status = self.state.feedback.as_ref().map(|feedback| (feedback.message.clone(), feedback.color));
        let status_h = status.as_ref().map_or(0.0, |(message, _)| 6.0 + wrap(message, width - 12.0, 3).len() as f32 * 14.0);
        let rows = if authoring { if stacked { 2 } else { 1 } } else if runtime { if stacked { 2 } else { 1 } } else { 0 };
        let footer = h - PAD - status_h - rows as f32 * (ROW + GAP);
        if rows > 0 { self.mark("InputActionsFooter::line".into(), Box2::new(area.x, footer - 2.0, width, 1.0), pk::LINE); }
        if authoring {
            let first = area.row(footer);
            let save_w = 72.0;
            let second = if stacked { first.row(ROW + GAP) } else { first };
            if has_map { self.button(format!("Btn_InputAddAction_{}", self.state.map), "+ Add Action", first.inset(0.0, 86.0), Some(Control::AddAction(self.state.map)), pk::PINK); }
            let x = if stacked { 90.0 } else { 90.0_f32.min(width - 190.0) };
            self.button("Btn_InputUndo", "↶", first.inset(x, 22.0), self.state.draft.can_undo().then_some(Control::Undo), pk::TEXT);
            self.button("Btn_InputRedo", "↷", first.inset(x + 26.0, 22.0), self.state.draft.can_redo().then_some(Control::Redo), pk::TEXT);
            let revert_x = if stacked { 0.0 } else { x + 52.0 };
            self.button("Btn_InputRevert", "Revert Unsaved Edits", second.inset(revert_x, width - revert_x - save_w - GAP), self.state.draft.dirty().then_some(Control::Revert), pk::TEXT);
            self.button("Btn_InputSave", "Save Asset", second.inset(width - save_w, save_w), self.state.draft.name_error.is_none().then_some(Control::Save), if self.state.draft.name_error.is_none() { pk::PINK } else { pk::DIM });
        } else if runtime {
            let first = area.row(footer);
            let half = if stacked { width } else { (width - GAP) * 0.5 };
            self.button("Btn_ResetAllDefaults", "Reset All to Defaults", first.inset(0.0, half), Some(Control::ResetAll), pk::TEXT);
            let second = if stacked { first.row(ROW + GAP) } else { first.inset(half + GAP, half) };
            self.button("Btn_SaveKeybinds", "Save Keybinds", second, Some(Control::Save), pk::PINK);
        }
        if let Some((message, color)) = status { self.message("InputActionsStatus", &message, area.row(h - PAD - status_h), color, 3); }
        footer - GAP
    }
}
