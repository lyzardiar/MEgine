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
use std::borrow::{Borrow, Cow};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

mod ui_helpers;
pub use ui_helpers::*;

pub const ROW_H: f32 = 22.0;
const MEASURE_CAP: usize = 8192;

#[derive(Default)]
struct FxHasher(u64);

impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 { self.0 }
    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        const K: u64 = 0x517cc1b727220a95;
        while bytes.len() >= 8 {
            self.0 = (self.0.rotate_left(5) ^ u64::from_ne_bytes(bytes[..8].try_into().unwrap())).wrapping_mul(K);
            bytes = &bytes[8..];
        }
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ b as u64).wrapping_mul(K);
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) { self.0 = (self.0.rotate_left(5) ^ i as u64).wrapping_mul(0x517cc1b727220a95); }
    #[inline]
    fn write_u32(&mut self, i: u32) { self.0 = (self.0.rotate_left(5) ^ i as u64).wrapping_mul(0x517cc1b727220a95); }
    #[inline]
    fn write_usize(&mut self, i: usize) { self.0 = (self.0.rotate_left(5) ^ i as u64).wrapping_mul(0x517cc1b727220a95); }
}

#[derive(Clone, Eq, PartialEq, Hash)]
struct MeasureKey<'a>(Cow<'a, str>, u32, u8);

#[derive(Clone, Eq, PartialEq, Hash)]
struct StoredMeasureKey(Arc<MeasureKey<'static>>);

impl<'a> Borrow<MeasureKey<'a>> for StoredMeasureKey {
    fn borrow(&self) -> &MeasureKey<'a> { &self.0 }
}

#[derive(Default)]
struct WidthCache {
    index: HashMap<StoredMeasureKey, usize, BuildHasherDefault<FxHasher>>,
    entries: Vec<(StoredMeasureKey, f32, Option<usize>, Option<usize>)>,
    oldest: Option<usize>,
    newest: Option<usize>,
}

impl WidthCache {
    fn get(&mut self, key: &MeasureKey<'_>) -> Option<f32> {
        let &i = self.index.get(key)?;
        self.touch(i);
        Some(self.entries[i].1)
    }

    fn insert(&mut self, key: MeasureKey<'_>, width: f32) {
        if let Some(&i) = self.index.get(&key) {
            self.entries[i].1 = width;
            self.touch(i);
            return;
        }
        let owned = StoredMeasureKey(Arc::new(MeasureKey(Cow::Owned(key.0.into_owned()), key.1, key.2)));
        let i = if self.entries.len() == MEASURE_CAP {
            let i = self.oldest.expect("full width cache");
            self.detach(i);
            self.index.remove(&self.entries[i].0);
            self.entries[i] = (owned.clone(), width, None, None);
            i
        } else {
            let i = self.entries.len();
            self.entries.push((owned.clone(), width, None, None));
            i
        };
        self.index.insert(owned, i);
        self.push_newest(i);
    }

    fn touch(&mut self, i: usize) {
        if self.newest == Some(i) { return; }
        self.detach(i);
        self.push_newest(i);
    }

    fn detach(&mut self, i: usize) {
        let (_, _, older, newer) = self.entries[i];
        if let Some(o) = older { self.entries[o].3 = newer; } else { self.oldest = newer; }
        if let Some(n) = newer { self.entries[n].2 = older; } else { self.newest = older; }
    }

    fn push_newest(&mut self, i: usize) {
        let older = self.newest.replace(i);
        self.entries[i].2 = older;
        self.entries[i].3 = None;
        if let Some(o) = older { self.entries[o].3 = Some(i); } else { self.oldest = Some(i); }
    }
}

type MeasureCache = (Option<TextEngine>, WidthCache);

thread_local! {
    static MEASURE: RefCell<MeasureCache> = RefCell::new((None, WidthCache::default()));
}

/// Real shaped width of a single-line string (cached; first call lazily boots a font system).
pub fn measure(text: &str, size: f32, font: FontKind) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let key = MeasureKey(Cow::Borrowed(text), size.to_bits(), font as u8);
    MEASURE.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(w) = m.1.get(&key) {
            return w;
        }
        let w = m.0.get_or_insert_with(TextEngine::new).measure_with(text, size, font, 4096.0).width.ceil();
        m.1.insert(key, w);
        w
    })
}

#[test]
fn kit_measure_distinguishes_fractional_font_sizes() {
    let text = "0123456789".repeat(12);
    let mut engine = TextEngine::new();
    for size in [11.02, 11.08, 11.02] {
        let expected = engine.measure_with(&text, size, FontKind::Mono, 4096.0).width.ceil();
        assert_eq!(measure(&text, size, FontKind::Mono), expected);
    }
}

/// Use the shell's font database and the same line spacing as editor widgets.
pub(crate) fn edit_layout(text: &str, size: f32, rect: me_ui::UiRect, wrap: bool) -> me_ui::text_edit::TextEditLayout {
    let run = me_ui::TextRun { text, font_size: size, rect, font: FontKind::Sans, align: TextAlign::Left,
        color: pk::HI, clip: [0.0; 4], ellipsis: false };
    let layout = me_ui::CanvasTextLayout { wrap, vertical: me_ui::TextAlignV::Top, line_height_scale: 1.35, pixel_perfect: false };
    MEASURE.with(|m| m.borrow_mut().0.get_or_insert_with(TextEngine::new).layout_canvas_edit_text(run, layout))
}

pub(crate) fn wrapped_text_height(text: &str, size: f32, font: FontKind, width: f32) -> f32 {
    MEASURE.with(|m| m.borrow_mut().0.get_or_insert_with(TextEngine::new).measure_with(text, size, font, width).height)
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
        UiStyle { width: Some(1.0), height: Some(h), fill_color: pk::LINE, corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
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
    tree.spawn(
        name,
        WidgetKind::Label { text: s.to_owned(), font_size: size },
        UiStyle {
            width: Some(w.unwrap_or_else(|| measure(s, size, font) + 2.0)),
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
            corner_radius: 3.0,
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
pub fn text_btn_width(label: &str, lead: bool, chevron: bool) -> f32 {
    18.0 + measure(label, 12.0, FontKind::Sans) + if lead { 21.0 } else { 0.0 } + if chevron { 20.0 } else { 0.0 }
}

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
    let w = text_btn_width(label, lead.is_some(), chevron);
    let fill = if bordered {
        if active { pk::SEL } else if state.hovered == id { pk::BTN_HOVER } else { pk::BTN }
    } else {
        hover_fill(state, id, active)
    };
    let b = tree.spawn(
        id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(h),
            gap: 4.0,
            pad: Some([8.0, 0.0, 6.0, 0.0]),
            corner_radius: 3.0,
            border_width: if bordered { 1.0 } else { 0.0 },
            border_color: pk::BTN_BORDER,
            fill_color: fill,
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let fg = if bordered && active { pk::WHITE } else { color };
    if let Some(g) = lead {
        let ic = icon(tree, format!("{id}::lead"), g, 13.0, fg);
        tree.add_child(b, ic);
    }
    let t = text_grow(tree, format!("{id}::lbl"), label, 12.0, fg, FontKind::Sans);
    tree.add_child(b, t);
    if chevron {
        let ic = icon(tree, format!("{id}::chev"), me_ui::icons::lucide::CHEVRON_DOWN, 12.0, if bordered && active { pk::WHITE } else { pk::MUTED });
        tree.add_child(b, ic);
    }
    b
}

const SEARCH_SIZE: f32 = 12.5;

fn prefix_width(text: &str, index: usize) -> f32 {
    let end = text.char_indices().nth(index).map_or(text.len(), |(offset, _)| offset);
    measure(&text[..end], SEARCH_SIZE, FontKind::Sans)
}

pub(crate) fn text_offset(text: &str, dx: f32) -> usize {
    let len = text.chars().count();
    let mut low = 0;
    let mut high = len;
    while low < high {
        let mid = (low + high) / 2;
        if dx < (prefix_width(text, mid) + prefix_width(text, mid + 1)) * 0.5 { high = mid; }
        else { low = mid + 1; }
    }
    low
}

/// Single-line editor content with selection, composition and horizontal scrolling.
pub(crate) fn editable_line(
    tree: &mut UiTree, id: &str, placeholder: &str, display: &me_ui::text_edit::TextEditDisplay,
    width: f32, scroll_x: &std::cell::Cell<f32>, focused: bool,
) -> UiNodeId {
    let caret = prefix_width(&display.text, display.caret);
    let scroll = scroll_x.get().min(caret).max(caret - width + 4.0).max(0.0);
    scroll_x.set(scroll);
    let field = tree.spawn(format!("{id}::input"), WidgetKind::Panel, UiStyle {
        width: Some(0.0), flex_grow: 1.0, height: Some(22.0), clip_children: true, ..Default::default()
    });
    let span = |tree: &mut UiTree, name: &str, x: f32, y, width, height, color| {
        let mark = tree.spawn(format!("{id}::{name}"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([x - scroll, y]), width: Some(width), height: Some(height),
            fill_color: color, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(field, mark);
    };
    if focused && !display.selection.is_empty() {
        let start = prefix_width(&display.text, display.selection.start);
        span(tree, "selection", start, 2.0, prefix_width(&display.text, display.selection.end) - start, 18.0, crate::theme_ext::hex(0x345779));
    }
    let text_width = measure(&display.text, SEARCH_SIZE, FontKind::Sans).max(width) + 2.0;
    let text = tree.spawn(format!("{id}::value"), WidgetKind::TextInput {
        value: display.text.clone(), placeholder: placeholder.into(), focused: false, ime_preedit: String::new()
    }, UiStyle {
        absolute_pos: Some([-scroll, 0.0]), width: Some(text_width), height: Some(22.0),
        font: FontKind::Sans, font_size: SEARCH_SIZE, text_color: pk::HI, text_align: TextAlign::Left, ..Default::default()
    });
    tree.get_mut(text).unwrap().accessible_label = Some(placeholder.into());
    tree.add_child(field, text);
    if focused {
        if !display.preedit.is_empty() {
            let start = prefix_width(&display.text, display.preedit.start);
            span(tree, "preedit", start, 19.0, prefix_width(&display.text, display.preedit.end) - start, 1.0, pk::IC_CANVAS);
        }
        span(tree, "caret", caret, 3.0, 1.0, 16.0, pk::HI);
    }
    field
}

/// Unity pill search input, grows to fill the row.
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
            height: Some(21.0),
            corner_radius: 10.0,
            border_width: 1.0,
            fill_color: pk::INPUT,
            border_color: if focused { pk::ACCENT } else { pk::INPUT_BORDER },
            text_color: pk::HI,
            text_align: TextAlign::Left,
            font_size: 12.0,
            ellipsis: true,
            pad: Some([10.0, 0.0, 10.0, 0.0]),
            ..Default::default()
        },
    )
}

/// Row background for tree/list items: Unity Blue selected / neutral unfocused / hovered.
pub fn row_fill(state: &EditorState, id: &str, selected: bool, focused_panel: bool) -> ([f32; 4], f32, [f32; 4]) {
    if selected {
        if focused_panel {
            (pk::SEL, 0.0, pk::CLEAR)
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
        let t = text(tree, format!("{}::lbl", spec.id), spec.label, 12.0, label_color, FontKind::Sans, None);
        tree.add_child(r, t);
        let s = text_grow(tree, format!("{}::sfx", spec.id), sfx, 12.0, pk::MUTED, FontKind::Sans);
        tree.add_child(r, s);
    } else {
        let t = text_grow(tree, format!("{}::lbl", spec.id), spec.label, 12.0, label_color, FontKind::Sans);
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
