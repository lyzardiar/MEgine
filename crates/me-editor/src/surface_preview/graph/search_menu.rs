//! Fuzzy-search node creation popup (Space, right-click canvas, or wire drop on blank canvas).
use super::{Document, input, view};
use crate::{keyboard::EditorKeyInput, theme_ext::{pk, with_alpha}};
use me_asset::surface_shader::graph::{Kind, Link, Port, search_catalog};
use me_ui::{FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) const MENU_W: f32 = 276.0;
const ROW_H: f32 = 24.0;
const HEADER_H: f32 = 54.0;
const VISIBLE_ROWS: usize = 9;
const FOOTER_H: f32 = 20.0;

#[derive(Clone, Debug)]
pub(super) enum SearchItem {
    Catalog { category: &'static str, label: &'static str, make: fn() -> Kind },
    Property { name: String, label: String, port: Port },
    Keyword { name: String, label: String },
    StickyNote,
}

impl SearchItem {
    pub(super) fn category(&self) -> &str {
        match self {
            Self::Catalog { category, .. } => category,
            Self::Property { port, .. } => port.label(),
            Self::Keyword { .. } => "Keyword",
            Self::StickyNote => "Utility",
        }
    }

    pub(super) fn label(&self) -> &str {
        match self {
            Self::Catalog { label, .. } => label,
            Self::Property { label, .. } | Self::Keyword { label, .. } => label.as_str(),
            Self::StickyNote => "Sticky Note",
        }
    }

    pub(super) fn into_kind(self) -> Option<Kind> {
        match self {
            Self::Catalog { make, .. } => Some(make()),
            Self::Property { name, .. } => Some(Kind::Property(name)),
            Self::Keyword { name, .. } => Some(Kind::KeywordBranch(name)),
            Self::StickyNote => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct SearchMenu {
    /// Menu anchor position relative to `GraphCanvas`.
    pub(super) canvas_pos: [f32; 2],
    /// Graph world coordinate where the created node will be placed.
    pub(super) world_pos: [f32; 2],
    pub(super) query: String,
    pub(super) selected: usize,
    pub(super) scroll: usize,
    /// When triggered by dropping a wire on blank canvas, auto-connects from this node ID.
    pub(super) auto_link_from: Option<u32>,
}

impl SearchMenu {
    pub(super) fn new(canvas_pos: [f32; 2], doc: &Document, auto_link_from: Option<u32>) -> Self {
        let world_pos = [
            (canvas_pos[0] - doc.pan[0]) / doc.zoom,
            (canvas_pos[1] - doc.pan[1]) / doc.zoom,
        ];
        Self {
            canvas_pos,
            world_pos,
            query: String::new(),
            selected: 0,
            scroll: 0,
            auto_link_from,
        }
    }

    pub(super) fn results(&self, doc: &Document) -> Vec<SearchItem> {
        let q = self.query.trim().to_ascii_lowercase();
        let terms: Vec<&str> = q.split_whitespace().collect();
        let matches = |cat: &str, lbl: &str| {
            let c = cat.to_ascii_lowercase();
            let l = lbl.to_ascii_lowercase();
            terms.is_empty() || terms.iter().all(|t| c.contains(t) || l.contains(t))
        };
        let mut out = Vec::new();
        for prop in &doc.graph.properties {
            let lbl = prop.ui_label().to_owned();
            if matches("blackboard property", &format!("{} {}", prop.name, lbl)) {
                out.push(SearchItem::Property {
                    name: prop.name.clone(),
                    label: lbl,
                    port: prop.kind.port(),
                });
            }
        }
        for kw in &doc.graph.keywords {
            let lbl = if kw.display_name.is_empty() { kw.name.clone() } else { kw.display_name.clone() };
            if matches("keyword branch", &format!("{} {}", kw.name, lbl)) {
                out.push(SearchItem::Keyword { name: kw.name.clone(), label: lbl });
            }
        }
        if terms.iter().all(|t| "utility sticky note comment".contains(t)) {
            out.push(SearchItem::StickyNote);
        }
        for entry in search_catalog(&self.query) {
            if doc.is_subgraph() && matches!(entry.category, "Output") {
                continue;
            }
            out.push(SearchItem::Catalog {
                category: entry.category,
                label: entry.label,
                make: entry.kind,
            });
        }
        out
    }

    fn clamp_selection(&mut self, len: usize) {
        if len == 0 {
            self.selected = 0;
            self.scroll = 0;
            return;
        }
        self.selected = self.selected.min(len - 1);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + VISIBLE_ROWS {
            self.scroll = self.selected + 1 - VISIBLE_ROWS;
        }
    }
}

pub(super) fn open_at(doc: &mut Document, canvas_pos: [f32; 2], auto_link_from: Option<u32>) {
    doc.number = None;
    doc.text_field = None;
    doc.search_menu = Some(SearchMenu::new(canvas_pos, doc, auto_link_from));
}

pub(super) fn open_centered(doc: &mut Document, canvas: UiRect) {
    open_at(doc, [canvas.width * 0.5 - MENU_W * 0.5, canvas.height * 0.3], None);
}

pub(super) fn find_compatible_input(doc: &Document, from_id: u32, target_id: u32) -> Option<u8> {
    let from = doc.graph.nodes.iter().find(|n| n.id == from_id)?;
    let from_port = doc.node_output(from)?;
    let to = doc.graph.nodes.iter().find(|n| n.id == target_id)?;
    let inputs = doc.node_inputs(to);
    // Prefer exact port match before coercible match.
    if let Some((idx, _)) = inputs.iter().enumerate().find(|(_, (_, p))| *p == from_port) {
        return Some(idx as u8);
    }
    inputs
        .iter()
        .enumerate()
        .find(|(_, (_, p))| Port::can_coerce(from_port, *p))
        .map(|(idx, _)| idx as u8)
}

pub(super) fn confirm_item(doc: &mut Document, index: usize) -> Option<u32> {
    let menu = doc.search_menu.take()?;
    let items = menu.results(doc);
    let item = items.get(index)?.clone();
    let Some(kind) = item.into_kind() else {
        super::layout_ops::add_sticky_note(doc, menu.world_pos);
        return None;
    };
    let before = doc.graph.clone();
    let new_id = input::add_at(doc, kind, menu.world_pos)?;
    if let Some(from_id) = menu.auto_link_from {
        if let Some(input_idx) = find_compatible_input(doc, from_id, new_id) {
            if let Err(err) = doc.connect(Link { from: from_id, to: new_id, input: input_idx }) {
                doc.fail(err);
            }
        }
    }
    doc.changed(before);
    Some(new_id)
}

pub(super) fn handle_click(doc: &mut Document, name: &str) -> bool {
    if doc.search_menu.is_none() {
        return false;
    }
    if let Some(idx) = name.strip_prefix("GraphSearchItem_").and_then(|s| s.parse::<usize>().ok()) {
        confirm_item(doc, idx);
        return true;
    }
    if name == "GraphSearchBox" || name == "GraphSearchQuery" || name == "GraphSearchPopup" {
        return true;
    }
    doc.search_menu = None;
    false
}

pub(super) fn handle_key(doc: &mut Document, key: EditorKeyInput<'_>, mods: ModifiersState) -> bool {
    if doc.search_menu.is_none() {
        return false;
    }
    if mods.control_key() || mods.alt_key() || mods.super_key() {
        return true;
    }
    let len = doc.search_menu.as_ref().unwrap().results(doc).len();
    match key.code {
        Some(KeyCode::Escape) => {
            doc.search_menu = None;
            return true;
        }
        Some(KeyCode::ArrowDown) => {
            if len > 0 {
                let menu = doc.search_menu.as_mut().unwrap();
                menu.selected = (menu.selected + 1) % len;
                menu.clamp_selection(len);
            }
            return true;
        }
        Some(KeyCode::ArrowUp) => {
            if len > 0 {
                let menu = doc.search_menu.as_mut().unwrap();
                menu.selected = if menu.selected == 0 { len - 1 } else { menu.selected - 1 };
                menu.clamp_selection(len);
            }
            return true;
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
            let idx = doc.search_menu.as_ref().unwrap().selected;
            confirm_item(doc, idx);
            return true;
        }
        Some(KeyCode::Backspace) => {
            doc.search_menu.as_mut().unwrap().query.pop();
            let new_len = doc.search_menu.as_ref().unwrap().results(doc).len();
            let menu = doc.search_menu.as_mut().unwrap();
            menu.selected = 0;
            menu.scroll = 0;
            menu.clamp_selection(new_len);
            return true;
        }
        _ => {
            if let Some(chars) = key.text {
                insert_text(doc, chars);
            }
            true
        }
    }
}

pub(super) fn insert_text(doc: &mut Document, raw: &str) -> bool {
    if doc.search_menu.is_none() {
        return false;
    }
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    if cleaned.is_empty() {
        return true;
    }
    let menu = doc.search_menu.as_mut().unwrap();
    if menu.query.len() + cleaned.len() <= 64 {
        menu.query.push_str(&cleaned);
        menu.selected = 0;
        menu.scroll = 0;
    }
    true
}

fn category_color(category: &str) -> [f32; 4] {
    match category {
        "Input" => pk::IC_CANVAS,
        "Constant" => pk::IC_FONT,
        "Texture" => pk::IC_AUDIO,
        "Math" => pk::ACCENT,
        "Vector" => pk::IC_IMAGE,
        "UV" => pk::IC_PHYSICS,
        "Procedural" => pk::IC_ANIM,
        "Color" => pk::WARN,
        "Normal" => pk::IC_MODEL,
        "Logic" => pk::IC_LIGHT,
        "Blackboard" | "Float" | "Vec2" | "RGB" | "Vec4" | "Bool" => pk::OK,
        "Keyword" => pk::ERR,
        "Output" => pk::ERR,
        _ => pk::MUTED,
    }
}

pub(super) fn draw_popup(
    tree: &mut UiTree,
    canvas: UiNodeId,
    doc: &Document,
    canvas_rect: UiRect,
    hovered: &str,
) {
    let Some(menu) = &doc.search_menu else {
        return;
    };
    let items = menu.results(doc);
    let shown = items.len().clamp(1, VISIBLE_ROWS);
    let h = HEADER_H + shown as f32 * ROW_H + FOOTER_H;
    let x = menu.canvas_pos[0].clamp(8.0, (canvas_rect.width - MENU_W - 8.0).max(8.0));
    let y = menu.canvas_pos[1].clamp(8.0, (canvas_rect.height - h - 8.0).max(8.0));

    let popup = tree.spawn(
        "GraphSearchPopup",
        WidgetKind::Panel,
        UiStyle {
            absolute_pos: Some([x, y]),
            width: Some(MENU_W),
            height: Some(h),
            fill_color: pk::POPOVER,
            border_color: pk::ACCENT,
            border_width: 1.0,
            corner_radius: 6.0,
            clip_children: true,
            ..Default::default()
        },
    );
    tree.add_child(canvas, popup);

    let title = if menu.auto_link_from.is_some() {
        "Create & Connect Node"
    } else {
        "Create Node"
    };
    view::label(tree, popup, "GraphSearchTitle", [10.0, 4.0, MENU_W - 20.0, 18.0], title, 11.0, pk::HI, FontKind::SansSemibold);

    let box_node = tree.spawn(
        "GraphSearchBox",
        WidgetKind::Panel,
        UiStyle {
            absolute_pos: Some([8.0, 24.0]),
            width: Some(MENU_W - 16.0),
            height: Some(24.0),
            fill_color: pk::INPUT,
            border_color: pk::ACCENT,
            border_width: 1.0,
            corner_radius: 4.0,
            clip_children: true,
            ..Default::default()
        },
    );
    tree.add_child(popup, box_node);
    let q_text = if menu.query.is_empty() { "Search 100+ nodes..." } else { menu.query.as_str() };
    let q_col = if menu.query.is_empty() { pk::DIM } else { pk::HI };
    view::label(tree, box_node, "GraphSearchQuery", [7.0, 0.0, MENU_W - 30.0, 24.0], q_text, 11.0, q_col, FontKind::Sans);

    if items.is_empty() {
        view::label(tree, popup, "GraphSearchEmpty", [12.0, HEADER_H + 2.0, MENU_W - 24.0, ROW_H], "No matching nodes", 11.0, pk::MUTED, FontKind::Sans);
    } else {
        let start = menu.scroll.min(items.len().saturating_sub(VISIBLE_ROWS));
        for (row, (idx, item)) in items.iter().enumerate().skip(start).take(VISIBLE_ROWS).enumerate() {
            let ry = HEADER_H + row as f32 * ROW_H;
            let row_id = format!("GraphSearchItem_{idx}");
            let is_sel = idx == menu.selected;
            let fill = if is_sel {
                pk::SEL
            } else if hovered == row_id {
                pk::HOVER
            } else {
                pk::CLEAR
            };
            let entry = view::panel(tree, popup, &row_id, [4.0, ry, MENU_W - 8.0, ROW_H - 1.0], fill, true);
            tree.get_mut(entry).unwrap().style.corner_radius = 3.0;
            let cat = item.category();
            let cat_color = category_color(cat);
            let badge = view::panel(tree, entry, "GraphSearchBadge", [6.0, 4.0, 68.0, 15.0], with_alpha(cat_color, 0.22), true);
            let bs = &mut tree.get_mut(badge).unwrap().style;
            bs.corner_radius = 3.0;
            bs.hit_test_transparent = true;
            let bl = view::label(tree, badge, "GraphSearchCat", [2.0, 0.0, 64.0, 15.0], cat, 9.5, cat_color, FontKind::SansSemibold);
            tree.get_mut(bl).unwrap().style.text_align = TextAlign::Center;
            view::label(tree, entry, "GraphSearchName", [80.0, 0.0, MENU_W - 94.0, ROW_H - 1.0], item.label(), 11.0, pk::HI, FontKind::Sans);
        }
    }

    let foot_y = h - FOOTER_H;
    let footer_text = format!("{} match(es) · ↑↓ Select · Enter Create · Esc", items.len());
    view::label(tree, popup, "GraphSearchFooter", [10.0, foot_y, MENU_W - 20.0, FOOTER_H], footer_text, 9.5, pk::MUTED, FontKind::Sans);
}
