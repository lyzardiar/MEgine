//! PinK editor UI kit: small composable builders on top of `me-ui` so panels stay declarative.
//!
//! Conventions
//! - Interactive nodes use stable IDs (`controls.rs` routes clicks by name).
//! - Purely decorative children are named `"{parent}::{part}"`; hit-testing climbs to the first
//!   ancestor without `::`, so icons/labels inside a button never swallow its clicks.
//! - Hover is driven by `EditorState::hovered` (resolved from the previous frame's tree).

use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ui::{Align, FlexDir, FontKind, TextAlign, TextEngine, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::cell::RefCell;
use std::collections::HashMap;

pub const ROW_H: f32 = 22.0;

type MeasureCache = (Option<TextEngine>, HashMap<(String, u32, u8), f32>);

thread_local! {
    static MEASURE: RefCell<MeasureCache> = RefCell::new((None, HashMap::new()));
}

/// Real shaped width of a single-line string (cached; first call lazily boots a font system).
pub fn measure(text: &str, size: f32, font: FontKind) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let key = (text.to_owned(), (size * 10.0) as u32, font as u8);
    MEASURE.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(&w) = m.1.get(&key) {
            return w;
        }
        if m.0.is_none() {
            m.0 = Some(TextEngine::new());
        }
        let w = m.0.as_mut().unwrap().measure_with(text, size, font, 4096.0).width.ceil();
        if m.1.len() > 8192 {
            m.1.clear();
        }
        m.1.insert(key, w);
        w
    })
}

/// Horizontal row: fixed height, children vertically centered, fills parent width.
pub fn row(tree: &mut UiTree, name: impl Into<String>, h: f32, gap: f32, pad_lr: [f32; 2]) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            height: Some(h),
            gap,
            pad: Some([pad_lr[0], 0.0, pad_lr[1], 0.0]),
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            corner_radius: 0.0,
            ..Default::default()
        },
    )
}

/// Vertical column that fills the remaining space of its parent.
pub fn grow_col(tree: &mut UiTree, name: impl Into<String>, fill: [f32; 4]) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            flex_grow: 1.0,
            gap: 0.0,
            fill_color: fill,
            corner_radius: 0.0,
            clip_children: true,
            ..Default::default()
        },
    )
}

pub fn spacer(tree: &mut UiTree, name: impl Into<String>) -> UiNodeId {
    tree.spawn(name, WidgetKind::Panel, UiStyle { flex_grow: 1.0, height: Some(1.0), ..Default::default() })
}

pub fn fixed(tree: &mut UiTree, name: impl Into<String>, w: f32, h: f32) -> UiNodeId {
    tree.spawn(name, WidgetKind::Panel, UiStyle { width: Some(w), height: Some(h), flex_shrink: 0.0, ..Default::default() })
}

/// 1px horizontal hairline.
pub fn hline(tree: &mut UiTree, name: impl Into<String>) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle { height: Some(1.0), fill_color: pk::LINE, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
    )
}

/// Vertical hairline (for toolbar separators).
pub fn vsep(tree: &mut UiTree, name: impl Into<String>, h: f32) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle { width: Some(1.0), height: Some(h), fill_color: pk::INPUT_BORDER, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
    )
}

pub fn icon(tree: &mut UiTree, name: impl Into<String>, glyph: char, size: f32, color: [f32; 4]) -> UiNodeId {
    let b = size + 4.0;
    tree.spawn(
        name,
        WidgetKind::Icon { glyph, size },
        UiStyle { width: Some(b), height: Some(b), text_color: color, flex_shrink: 0.0, ..Default::default() },
    )
}

/// Single-line text (left aligned, ellipsis). `w = None` sizes to the measured text width.
pub fn text(tree: &mut UiTree, name: impl Into<String>, s: &str, size: f32, color: [f32; 4], font: FontKind, w: Option<f32>) -> UiNodeId {
    let auto_w = measure(s, size, font) + 2.0;
    tree.spawn(
        name,
        WidgetKind::Label { text: s.to_owned(), font_size: size },
        UiStyle {
            width: Some(w.unwrap_or(auto_w)),
            height: Some((size * 1.5).ceil()),
            text_color: color,
            text_align: TextAlign::Left,
            font,
            ellipsis: true,
            flex_shrink: if w.is_none() { 0.0 } else { 1.0 },
            ..Default::default()
        },
    )
}

/// Text that takes the remaining row space (truncated with `…`).
pub fn text_grow(tree: &mut UiTree, name: impl Into<String>, s: &str, size: f32, color: [f32; 4], font: FontKind) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Label { text: s.to_owned(), font_size: size },
        UiStyle {
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some((size * 1.5).ceil()),
            text_color: color,
            text_align: TextAlign::Left,
            font,
            ellipsis: true,
            ..Default::default()
        },
    )
}

fn hover_fill(state: &EditorState, id: &str, active: bool) -> [f32; 4] {
    if active {
        pk::PRESSED
    } else if state.hovered == id {
        pk::HOVER
    } else {
        pk::CLEAR
    }
}

/// Square icon button (`box_sz` px) with hover / active background.
#[allow(clippy::too_many_arguments)]
pub fn icon_btn(tree: &mut UiTree, state: &EditorState, id: &str, glyph: char, box_sz: f32, icon_sz: f32, active: bool, color: [f32; 4]) -> UiNodeId {
    let b = tree.spawn(
        id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            width: Some(box_sz),
            height: Some(box_sz),
            corner_radius: 5.0,
            fill_color: hover_fill(state, id, active),
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let ic = icon(tree, format!("{id}::ic"), glyph, icon_sz, color);
    tree.add_child(b, ic);
    b
}

/// Text button (optional leading icon / trailing chevron), sized to content.
#[allow(clippy::too_many_arguments)]
pub fn text_btn(
    tree: &mut UiTree,
    state: &EditorState,
    id: &str,
    lead: Option<char>,
    label: &str,
    chevron: bool,
    h: f32,
    bordered: bool,
    active: bool,
    color: [f32; 4],
) -> UiNodeId {
    let w = 18.0 + measure(label, 12.0, FontKind::Sans) + if lead.is_some() { 21.0 } else { 0.0 } + if chevron { 20.0 } else { 0.0 };
    let b = tree.spawn(
        id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(h),
            gap: 4.0,
            pad: Some([8.0, 0.0, 6.0, 0.0]),
            corner_radius: 5.0,
            border_width: if bordered { 1.0 } else { 0.0 },
            border_color: pk::INPUT_BORDER,
            fill_color: hover_fill(state, id, active),
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    if let Some(g) = lead {
        let ic = icon(tree, format!("{id}::lead"), g, 13.0, color);
        tree.add_child(b, ic);
    }
    let t = text_grow(tree, format!("{id}::lbl"), label, 12.0, color, FontKind::Sans);
    tree.add_child(b, t);
    if chevron {
        let ic = icon(tree, format!("{id}::chev"), me_ui::icons::lucide::CHEVRON_DOWN, 12.0, pk::MUTED);
        tree.add_child(b, ic);
    }
    b
}

/// PinK search input (`Search Name or UUID`), grows to fill the row.
pub fn search_box(tree: &mut UiTree, id: &str, value: &str, placeholder: &str, focused: bool, ime: &str) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::TextInput {
            value: value.to_owned(),
            placeholder: placeholder.to_owned(),
            focused,
            ime_preedit: if focused { ime.to_owned() } else { String::new() },
        },
        UiStyle {
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(24.0),
            corner_radius: 4.0,
            border_width: 1.0,
            fill_color: pk::INPUT,
            border_color: if focused { pk::PINK } else { pk::INPUT_BORDER },
            text_color: pk::HI,
            text_align: TextAlign::Left,
            font_size: 12.5,
            ellipsis: true,
            pad: Some([8.0, 0.0, 8.0, 0.0]),
            ..Default::default()
        },
    )
}

/// Row background for tree/list items: selected (focused pink / unfocused grey) or hovered.
pub fn row_fill(state: &EditorState, id: &str, selected: bool, focused_panel: bool) -> ([f32; 4], f32, [f32; 4]) {
    if selected {
        if focused_panel {
            (pk::SEL, 1.0, pk::SEL_BORDER)
        } else {
            (pk::SEL_UNFOCUSED, 0.0, pk::CLEAR)
        }
    } else if state.hovered == id {
        (pk::HOVER, 0.0, pk::CLEAR)
    } else {
        (pk::CLEAR, 0.0, pk::CLEAR)
    }
}

pub struct TreeRowSpec<'a> {
    pub id: String,
    pub depth: usize,
    /// `Some(expanded)` when the node has children (renders a clickable chevron `fold_id`).
    pub expanded: Option<bool>,
    pub fold_id: String,
    pub icon: char,
    pub icon_color: [f32; 4],
    pub label: &'a str,
    pub label_color: [f32; 4],
    pub suffix: Option<&'a str>,
    pub badge: Option<(&'a str, [f32; 4])>,
    pub selected: bool,
    pub focused_panel: bool,
}

/// PinK tree row (22px): indent, chevron, type icon, name (+ dim suffix), optional right badge.
pub fn tree_row(tree: &mut UiTree, state: &EditorState, spec: TreeRowSpec<'_>) -> UiNodeId {
    let (fill, bw, bc) = row_fill(state, &spec.id, spec.selected, spec.focused_panel);
    let r = tree.spawn(
        spec.id.clone(),
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            height: Some(ROW_H),
            gap: 5.0,
            pad: Some([8.0 + spec.depth as f32 * 16.0, 0.0, 10.0, 0.0]),
            corner_radius: 0.0,
            border_width: bw,
            border_color: bc,
            fill_color: fill,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            clip_children: true,
            ..Default::default()
        },
    );
    match spec.expanded {
        Some(open) => {
            let g = if open { me_ui::icons::lucide::CHEVRON_DOWN } else { me_ui::icons::lucide::CHEVRON_RIGHT };
            let chev = tree.spawn(
                spec.fold_id.clone(),
                WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                UiStyle {
                    width: Some(16.0),
                    height: Some(ROW_H),
                    corner_radius: 0.0,
                    align_items: Some(Align::Center),
                    justify: Some(Align::Center),
                    flex_shrink: 0.0,
                    ..Default::default()
                },
            );
            let ic = icon(tree, format!("{}::ic", spec.fold_id), g, 13.0, pk::TEXT);
            tree.add_child(chev, ic);
            tree.add_child(r, chev);
        }
        None => {
            let s = fixed(tree, format!("{}::pad", spec.id), 16.0, ROW_H);
            tree.add_child(r, s);
        }
    }
    let ic = icon(tree, format!("{}::ic", spec.id), spec.icon, 14.0, spec.icon_color);
    tree.add_child(r, ic);
    let label_color = if spec.selected && spec.focused_panel { pk::WHITE } else { spec.label_color };
    if let Some(sfx) = spec.suffix {
        let t = text(tree, format!("{}::lbl", spec.id), spec.label, 13.0, label_color, FontKind::Sans, None);
        tree.add_child(r, t);
        let s = text_grow(tree, format!("{}::sfx", spec.id), sfx, 13.0, pk::MUTED, FontKind::Sans);
        tree.add_child(r, s);
    } else {
        let t = text_grow(tree, format!("{}::lbl", spec.id), spec.label, 13.0, label_color, FontKind::Sans);
        tree.add_child(r, t);
    }
    if let Some((b, c)) = spec.badge {
        let t = text(tree, format!("{}::badge", spec.id), b, 11.0, c, FontKind::SansSemibold, None);
        tree.add_child(r, t);
    }
    r
}

/// Uppercase collapsible section header (`HIERARCHY`, `ASSETS`) with right-side action icons.
pub fn section_header(tree: &mut UiTree, state: &EditorState, fold_id: &str, title: &str, open: bool, actions: &[(&str, char)]) -> UiNodeId {
    let h = tree.spawn(
        fold_id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            height: Some(24.0),
            gap: 3.0,
            pad: Some([4.0, 0.0, 8.0, 0.0]),
            corner_radius: 0.0,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let g = if open { me_ui::icons::lucide::CHEVRON_DOWN } else { me_ui::icons::lucide::CHEVRON_RIGHT };
    let ic = icon(tree, format!("{fold_id}::chev"), g, 13.0, pk::TEXT);
    tree.add_child(h, ic);
    let t = text_grow(tree, format!("{fold_id}::lbl"), title, 11.0, pk::TEXT, FontKind::SansSemibold);
    tree.add_child(h, t);
    for (id, glyph) in actions {
        let b = icon_btn(tree, state, id, *glyph, 22.0, 14.0, false, pk::TEXT);
        tree.add_child(h, b);
    }
    h
}

pub enum MenuEntry<'a> {
    Item {
        id: &'a str,
        icon: Option<char>,
        label: &'a str,
        shortcut: &'a str,
        enabled: bool,
        checked: bool,
    },
    Separator,
}

pub fn item<'a>(id: &'a str, icon: Option<char>, label: &'a str, shortcut: &'a str) -> MenuEntry<'a> {
    MenuEntry::Item { id, icon, label, shortcut, enabled: true, checked: false }
}

/// Floating overlay popover menu (icon column, label, right-aligned shortcut, separators),
/// placed under `anchor = [x, y, w, h]` and clamped inside the window.
pub fn menu_popover(tree: &mut UiTree, state: &EditorState, root: UiNodeId, anchor: [f32; 4], win: [f32; 2], entries: &[MenuEntry<'_>]) {
    let mut w = 180.0f32;
    let mut h = 8.0f32;
    for e in entries {
        match e {
            MenuEntry::Item { label, shortcut, .. } => {
                w = w.max(16.0 + 22.0 + measure(label, 12.5, FontKind::Sans) + 28.0 + measure(shortcut, 11.5, FontKind::Sans) + 14.0);
                h += 26.0;
            }
            MenuEntry::Separator => h += 9.0,
        }
    }
    let x = anchor[0].min(win[0] - w - 4.0).max(4.0);
    let below = anchor[1] + anchor[3] + 2.0;
    let y = if below + h > win[1] - 4.0 { (anchor[1] - h - 2.0).max(4.0) } else { below };
    let menu = tree.spawn(
        "ActivePopoverMenu",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            padding: 4.0,
            gap: 0.0,
            corner_radius: 6.0,
            border_width: 1.0,
            shadow_blur: 16.0,
            fill_color: pk::POPOVER,
            border_color: pk::INPUT_BORDER,
            overlay: true,
            absolute_pos: Some([x, y]),
            ..Default::default()
        },
    );
    for (i, e) in entries.iter().enumerate() {
        match e {
            MenuEntry::Separator => {
                let s = tree.spawn(
                    format!("MenuSep_{i}"),
                    WidgetKind::Panel,
                    UiStyle { height: Some(9.0), pad: Some([6.0, 4.0, 6.0, 4.0]), flex_shrink: 0.0, ..Default::default() },
                );
                let l = hline(tree, format!("MenuSep_{i}::line"));
                tree.add_child(s, l);
                tree.add_child(menu, s);
            }
            MenuEntry::Item { id, icon: ic, label, shortcut, enabled, checked } => {
                let hov = *enabled && state.hovered == *id;
                let fg = if !enabled { pk::DIM } else if hov { pk::WHITE } else { pk::HI };
                let node_id = if *enabled { id.to_string() } else { format!("MenuDisabled_{i}") };
                let r = tree.spawn(
                    node_id,
                    WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                    UiStyle {
                        direction: FlexDir::Row,
                        height: Some(26.0),
                        gap: 8.0,
                        pad: Some([8.0, 0.0, 10.0, 0.0]),
                        corner_radius: 4.0,
                        fill_color: if hov { pk::PINK } else { pk::CLEAR },
                        align_items: Some(Align::Center),
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                );
                let glyph = if *checked { Some(me_ui::icons::lucide::CHECK) } else { *ic };
                let icn = match glyph {
                    Some(g) => icon(tree, format!("{id}::ic"), g, 13.0, if hov { pk::WHITE } else { pk::MUTED }),
                    None => fixed(tree, format!("{id}::ic"), 17.0, 17.0),
                };
                tree.add_child(r, icn);
                let t = text_grow(tree, format!("{id}::lbl"), label, 12.5, fg, FontKind::Sans);
                tree.add_child(r, t);
                if !shortcut.is_empty() {
                    let k = text(tree, format!("{id}::key"), shortcut, 11.5, if hov { pk::WHITE } else { pk::MUTED }, FontKind::Sans, None);
                    tree.add_child(r, k);
                }
                tree.add_child(menu, r);
            }
        }
    }
    tree.add_child(root, menu);
}
