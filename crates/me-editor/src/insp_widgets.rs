//! Reusable Inspector-style form widgets: collapsible component headers, labeled rows,
//! checkboxes, dropdown pickers, color swatch buttons, sliders with second-pass fill/thumb, and number formatting.

use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

pub const LABEL_W: f32 = 96.0;
pub const FIELD_H: f32 = 24.0;

#[allow(clippy::too_many_arguments)]
pub fn component_header(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    fold_id: &str,
    icon_spec: Option<(char, [f32; 4])>,
    title: &str,
    open: bool,
    action: Option<(&str, char)>,
) {
    let line = kit::hline(tree, format!("{fold_id}::top"));
    tree.add_child(parent, line);
    let h = tree.spawn(
        fold_id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            height: Some(28.0),
            gap: 6.0,
            pad: Some([6.0, 0.0, 8.0, 0.0]),
            corner_radius: 0.0,
            fill_color: if state.audio.keyboard.as_deref() == Some(fold_id) { pk::PRESSED } else if state.hovered == fold_id { pk::HOVER } else { pk::CLEAR },
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let chev = kit::icon(tree, format!("{fold_id}::chev"), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 12.0, pk::MUTED);
    tree.add_child(h, chev);
    if let Some((g, c)) = icon_spec {
        let i = kit::icon(tree, format!("{fold_id}::ic"), g, 13.5, c);
        tree.add_child(h, i);
    }
    let t = kit::text_grow(tree, format!("{fold_id}::lbl"), title, 12.0, pk::HI, FontKind::SansSemibold);
    tree.add_child(h, t);
    if let Some((id, g)) = action {
        let b = kit::icon_btn(tree, state, id, g, 22.0, 13.0, false, pk::TEXT);
        tree.add_child(h, b);
    }
    tree.add_child(parent, h);
}

#[allow(clippy::too_many_arguments)]
pub fn component_header_checkable(
    tree: &mut UiTree,
    state: &EditorState,
    parent: UiNodeId,
    fold_id: &str,
    check_id: &str,
    checked: bool,
    icon_spec: Option<(char, [f32; 4])>,
    title: &str,
    open: bool,
    menu_id: &str,
) -> UiNodeId {
    let line = kit::hline(tree, format!("{fold_id}::top"));
    tree.add_child(parent, line);
    let h = tree.spawn(
        fold_id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            height: Some(28.0),
            gap: 6.0,
            pad: Some([6.0, 0.0, 8.0, 0.0]),
            corner_radius: 0.0,
            fill_color: if state.hovered == fold_id { pk::HOVER } else { pk::CLEAR },
            align_items: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let chev = kit::icon(tree, format!("{fold_id}::chev"), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 12.0, pk::MUTED);
    tree.add_child(h, chev);
    let cb = checkbox_box(tree, check_id, checked);
    tree.add_child(h, cb);
    if let Some((g, c)) = icon_spec {
        let i = kit::icon(tree, format!("{fold_id}::ic"), g, 13.5, if checked { c } else { pk::DIM });
        tree.add_child(h, i);
    }
    let t = kit::text_grow(tree, format!("{fold_id}::lbl"), title, 12.0, if checked { pk::HI } else { pk::MUTED }, FontKind::SansSemibold);
    tree.add_child(h, t);
    if !menu_id.is_empty() {
        let b = kit::icon_btn(tree, state, menu_id, ic::MORE_VERTICAL, 22.0, 13.0, false, pk::TEXT);
        tree.add_child(h, b);
    }
    tree.add_child(parent, h);
    cb
}

pub fn section_body(tree: &mut UiTree, name: &str) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, gap: 5.0, pad: Some([18.0, 2.0, 12.0, 10.0]), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
    )
}

pub(crate) fn inspector_available_width(tree: &UiTree, parent: UiNodeId) -> f32 {
    let mut node = Some(parent);
    while let Some(id) = node.and_then(|id| tree.get(id)) {
        if let Some(width) = id.style.width { return width; }
        node = id.parent;
    }
    f32::INFINITY
}

pub(crate) fn compact_inspector_section(tree: &mut UiTree, parent: UiNodeId, width: f32) {
    let Some(style) = tree.get(parent).map(|node| node.style) else { return };
    if style.pad == Some([18.0, 2.0, 12.0, 10.0]) && width < 300.0 {
        let pad = if width < 260.0 { [8.0, 2.0, 8.0, 8.0] } else { [12.0, 2.0, 8.0, 8.0] };
        tree.set_style(parent, UiStyle { pad: Some(pad), ..style });
    }
}

pub fn prop_row(tree: &mut UiTree, parent: UiNodeId, name: &str, label: &str) -> UiNodeId {
    let width = inspector_available_width(tree, parent);
    compact_inspector_section(tree, parent, width);
    let label_width = if width < 260.0 { 68.0 } else if width < 300.0 { 76.0 } else { LABEL_W };
    let r = kit::row(tree, name, FIELD_H, if width < 300.0 { 5.0 } else { 8.0 }, [0.0, 0.0]);
    let l = kit::text(tree, format!("{name}::lbl"), label, 12.0, pk::TEXT, FontKind::Sans, Some(label_width));
    tree.add_child(r, l);
    tree.add_child(parent, r);
    r
}

pub fn checkbox_box(tree: &mut UiTree, id: &str, checked: bool) -> UiNodeId {
    let b = tree.spawn(
        id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            width: Some(16.0),
            height: Some(16.0),
            corner_radius: 3.0,
            border_width: 1.0,
            border_color: if checked { pk::PINK } else { pk::INPUT_BORDER },
            fill_color: if checked { pk::PINK } else { pk::INPUT },
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    if checked {
        let ck = kit::icon(tree, format!("{id}::ck"), ic::CHECK, 11.0, pk::WHITE);
        tree.add_child(b, ck);
    }
    b
}

pub fn checkbox_row(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, checked: bool) {
    let r = prop_row(tree, parent, &format!("{id}_Row"), label);
    let cb = checkbox_box(tree, id, checked);
    tree.add_child(r, cb);
}

pub fn field_box(tree: &mut UiTree, id: &str, hover: bool) -> UiNodeId {
    tree.spawn(
        id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            direction: FlexDir::Row,
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(FIELD_H),
            gap: 6.0,
            pad: Some([8.0, 0.0, 6.0, 0.0]),
            corner_radius: 4.0,
            border_width: 1.0,
            border_color: if hover { pk::MUTED } else { pk::INPUT_BORDER },
            fill_color: pk::INPUT,
            align_items: Some(Align::Center),
            ..Default::default()
        },
    )
}

pub fn picker_field(tree: &mut UiTree, state: &EditorState, id: &str, lead: Option<(char, [f32; 4])>, value: &str, open: bool) -> UiNodeId {
    let f = field_box(tree, id, open || state.hovered == id);
    if let Some((g, c)) = lead {
        let i = kit::icon(tree, format!("{id}::ic"), g, 13.0, c);
        tree.add_child(f, i);
    }
    let t = kit::text_grow(tree, format!("{id}::lbl"), value, 12.0, pk::HI, FontKind::Sans);
    tree.add_child(f, t);
    let chev = kit::icon(tree, format!("{id}::chev"), ic::CHEVRON_DOWN, 11.5, pk::MUTED);
    tree.add_child(f, chev);
    f
}

pub fn color_swatch_btn(tree: &mut UiTree, state: &EditorState, id: &str, rgba: [f32; 4]) -> UiNodeId {
    let hov = state.hovered == id;
    let f = tree.spawn(
        id,
        WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle {
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(FIELD_H),
            padding: 3.0,
            corner_radius: 4.0,
            border_width: 1.0,
            border_color: if hov { pk::PINK } else { pk::INPUT_BORDER },
            fill_color: pk::INPUT,
            ..Default::default()
        },
    );
    let s = tree.spawn(
        format!("{id}::fill"),
        WidgetKind::Panel,
        UiStyle { flex_grow: 1.0, corner_radius: 2.0, fill_color: [rgba[0], rgba[1], rgba[2], 1.0], ..Default::default() },
    );
    tree.add_child(f, s);
    f
}

pub fn fmt_num(v: f32) -> String {
    let v = if v.abs() < 0.0005 { 0.0 } else { v };
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

pub fn slider_row(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, value: f32, min: f32, max: f32) {
    let r = prop_row(tree, parent, &format!("{id}_Row"), label);
    let t = ((value - min) / (max - min).max(1e-4)).clamp(0.0, 1.0);
    let hit = tree.spawn(
        id,
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(FIELD_H), corner_radius: 0.0, align_items: Some(Align::Center), ..Default::default() },
    );
    let track = tree.spawn(
        format!("{id}::track"),
        WidgetKind::Panel,
        UiStyle { flex_grow: 1.0, height: Some(3.0), corner_radius: 1.5, fill_color: pk::INPUT_BORDER, ..Default::default() },
    );
    tree.add_child(hit, track);
    tree.add_child(r, hit);
    let num = tree.spawn(
        format!("{id}_Val"),
        WidgetKind::Label { text: format!("{value:.2}"), font_size: 12.0 },
        UiStyle {
            width: Some(48.0),
            height: Some(FIELD_H),
            corner_radius: 4.0,
            border_width: 1.0,
            border_color: pk::INPUT_BORDER,
            fill_color: pk::INPUT,
            text_color: pk::HI,
            text_align: TextAlign::Right,
            pad: Some([4.0, 0.0, 6.0, 0.0]),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    tree.add_child(r, num);
    SLIDER_FRACTIONS.with(|s| s.borrow_mut().push((id.to_owned(), t)));
}

thread_local! {
    pub static SLIDER_FRACTIONS: std::cell::RefCell<Vec<(String, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn finalize_sliders(tree: &mut UiTree) {
    let list: Vec<(String, f32)> = SLIDER_FRACTIONS.with(|s| std::mem::take(&mut *s.borrow_mut()));
    if list.is_empty() {
        return;
    }
    let ids: Vec<(UiNodeId, f32, f32)> = list
        .iter()
        .filter_map(|(name, t)| tree.iter().find(|(_, n)| &n.name == name).map(|(id, n)| (id, n.computed_rect.width, *t)))
        .collect();
    for (id, w, t) in ids {
        let fill = tree.spawn(
            "SliderFill::fill",
            WidgetKind::Panel,
            UiStyle { width: Some((w * t).max(2.0)), height: Some(3.0), corner_radius: 1.5, fill_color: pk::PINK, absolute_pos: Some([0.0, FIELD_H * 0.5 - 1.5]), ..Default::default() },
        );
        let thumb = tree.spawn(
            "SliderFill::thumb",
            WidgetKind::Panel,
            UiStyle { width: Some(12.0), height: Some(12.0), corner_radius: 6.0, fill_color: pk::HI, absolute_pos: Some([(w * t - 6.0).clamp(0.0, (w - 12.0).max(0.0)), FIELD_H * 0.5 - 6.0]), ..Default::default() },
        );
        tree.add_child(id, fill);
        tree.add_child(id, thumb);
    }
}
