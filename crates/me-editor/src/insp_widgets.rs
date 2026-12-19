//! Reusable Inspector-style form widgets: collapsible component headers, labeled rows,
//! checkboxes, dropdown pickers, color swatch buttons, sliders with second-pass fill/thumb, and number formatting.

use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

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
            fill_color: if state.audio.keyboard.as_deref() == Some(fold_id) { pk::PRESSED } else if state.hovered == fold_id { pk::HOVER } else { pk::INPUT },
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
            fill_color: if state.hovered == fold_id { pk::HOVER } else { pk::INPUT },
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
    let slots = 14.0 + 16.0 + 20.0 + 12.0
        + if icon_spec.is_some() { 17.5 + 6.0 } else { 0.0 }
        + if menu_id.is_empty() { 0.0 } else { 22.0 + 6.0 };
    let available = inspector_available_width(tree, parent) - slots;
    let color = if checked { pk::HI } else { pk::MUTED };
    let t = if kit::measure(title, 12.0, FontKind::SansSemibold) + 2.0 <= available {
        kit::text_grow(tree, format!("{fold_id}::lbl"), title, 12.0, color, FontKind::SansSemibold)
    } else {
        let column = tree.spawn(format!("{fold_id}::title"), WidgetKind::Panel, UiStyle { width: Some(0.0), flex_grow: 1.0, gap: 0.0, ..Default::default() });
        crate::canvas_binding_ui::wrapped_label_size(tree, column, &format!("{fold_id}::lbl"), title, color, (available - 2.0).max(1.0), 12.0);
        let height = (tree.get(column).unwrap().children.len() as f32 * 18.0 + 4.0).max(28.0);
        tree.set_style(h, UiStyle { height: Some(height), ..tree.get(h).unwrap().style });
        column
    };
    tree.add_child(h, t);
    if !menu_id.is_empty() {
        let b = kit::icon_btn(tree, state, menu_id, ic::MORE_VERTICAL, 22.0, 13.0, false, pk::TEXT);
        tree.add_child(h, b);
    }
    tree.add_child(parent, h);
    cb
}

pub(crate) fn section_fold(tree: &mut UiTree, state: &EditorState, body: UiNodeId, id: &str, title: &str, open: bool) -> bool {
    let bar = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
        direction: FlexDir::Row, height: Some(22.0), flex_shrink: 0.0, pad: Some([7.0, 0.0, 6.0, 0.0]),
        align_items: Some(Align::Center), corner_radius: 1.0,
        fill_color: if state.hovered == id { pk::INPUT_BORDER } else { pk::PRESSED }, ..Default::default()
    });
    let text = kit::text_grow(tree, format!("{id}::label"), title, 12.0, pk::HI, FontKind::SansSemibold);
    let arrow = kit::icon(tree, format!("{id}::chevron"), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 12.0, pk::TEXT);
    tree.add_child(bar, text);
    tree.add_child(bar, arrow);
    tree.add_child(body, bar);
    open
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
    property_rows(tree, parent, name, label, 0.0, 8.0).1
}

pub(crate) fn property_rows(tree: &mut UiTree, parent: UiNodeId, name: &str, label: &str, min_controls: f32, gap: f32) -> (UiNodeId, UiNodeId) {
    let width = inspector_available_width(tree, parent);
    compact_inspector_section(tree, parent, width);
    let [left, _, right, _] = tree.get(parent).unwrap().style.padding_sides();
    let label_width = if width < 260.0 { 68.0 } else if width < 300.0 { 76.0 } else { LABEL_W };
    let column_gap = if width < 300.0 { 5.0 } else { 8.0 };
    let stacked = min_controls > 0.0 && (kit::measure(label, 12.0, FontKind::Sans) + 1.0 > label_width
        || width - left - right - label_width - column_gap < min_controls);
    let caption = kit::text(tree, format!("{name}::lbl"), label, 12.0, pk::TEXT, FontKind::Sans, (!stacked).then_some(label_width));
    if !stacked {
        let row = kit::row(tree, name, FIELD_H, column_gap, [0.0; 2]);
        tree.add_child(row, caption);
        tree.add_child(parent, row);
        return (row, row);
    }
    let group = tree.spawn(name, WidgetKind::Panel, UiStyle { height: Some(20.0 + FIELD_H), gap: 0.0, flex_shrink: 0.0, ..Default::default() });
    let heading = kit::row(tree, format!("{name}::title"), 20.0, gap, [0.0; 2]);
    tree.set_style(caption, UiStyle { flex_grow: 1.0, width: Some(0.0), ..tree.get(caption).unwrap().style });
    let row = kit::row(tree, format!("{name}::controls"), FIELD_H, gap, [0.0; 2]);
    tree.add_child(heading, caption);
    tree.add_child(group, heading);
    tree.add_child(group, row);
    tree.add_child(parent, group);
    (heading, row)
}

pub(crate) fn property_message(tree: &mut UiTree, parent: UiNodeId, id: &str, message: &str, color: [f32; 4]) {
    let [left, _, right, _] = tree.get(parent).unwrap().style.padding_sides();
    let width = inspector_available_width(tree, parent) - left - right - 2.0;
    crate::canvas_binding_ui::wrapped_label(tree, parent, id, message, color, width);
}

pub fn checkbox_box(tree: &mut UiTree, id: &str, checked: bool) -> UiNodeId {
    checkbox_control(tree, id, checked, true)
}

pub(crate) fn checkbox_control(tree: &mut UiTree, id: &str, checked: bool, enabled: bool) -> UiNodeId {
    let b = tree.spawn(
        id,
        if enabled { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel },
        UiStyle { width: Some(20.0), height: Some(20.0), corner_radius: 3.0, align_items: Some(Align::Center),
            justify: Some(Align::Center), flex_shrink: 0.0, hit_test_transparent: !enabled, ..Default::default() },
    );
    let mark = tree.spawn(
        format!("{id}::mark"), WidgetKind::Panel,
        UiStyle { width: Some(16.0), height: Some(16.0), corner_radius: 3.0, border_width: 1.0,
            border_color: if !enabled { pk::DIM } else if checked { pk::PINK } else { pk::INPUT_BORDER },
            fill_color: if !enabled { pk::INPUT } else if checked { pk::PINK } else { pk::INPUT },
            align_items: Some(Align::Center), justify: Some(Align::Center), hit_test_transparent: true, ..Default::default() },
    );
    tree.add_child(b, mark);
    if checked {
        let ck = kit::icon(tree, format!("{id}::ck"), ic::CHECK, 11.0, if enabled { pk::WHITE } else { pk::MUTED });
        tree.add_child(mark, ck);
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
    let object = matches!(id, "UiImgSpritePickBtn" | "SpriteAssetPickBtn");
    let chev = kit::icon(tree, format!("{id}::chev"), if object { ic::CIRCLE } else { ic::CHEVRON_DOWN }, 11.5, pk::TEXT);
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
    if rgba[3] < 1.0 && crate::canvas_color::CanvasColor::from_trigger(id).is_some() {
        let alpha = kit::row(tree, format!("{id}::alpha"), 3.0, 0.0, [0.0; 2]);
        let a = rgba[3].clamp(0.0, 1.0);
        for (part, weight, color) in [("opaque", a, pk::WHITE), ("clear", 1.0 - a, pk::TITLE)] {
            let bar = tree.spawn(format!("{id}::{part}"), WidgetKind::Panel, UiStyle {
                height: Some(3.0), width: Some(0.0), flex_grow: weight, corner_radius: 0.0,
                fill_color: color, hit_test_transparent: true, ..Default::default()
            });
            tree.add_child(alpha, bar);
        }
        tree.add_child(f, alpha);
    }
    f
}

pub fn fmt_num(v: f32) -> String {
    let v = if v.abs() < 0.0005 { 0.0 } else { v };
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

// Size for both ends of the range so a drag never changes the hit track.
fn slider_readout(value: f32, min: f32, max: f32) -> (String, f32) {
    let text = format!("{value:.2}");
    let mut width = 48.0_f32;
    for end in [min.min(value), max.max(value)] {
        if end <= -10.0 || end >= 100.0 {
            width = width.max(kit::measure(&format!("{end:.2}"), 12.0, FontKind::Sans) + 14.0);
        }
    }
    (text, width.min(96.0))
}

#[test]
fn camera_far_slider_shows_the_full_value_without_shifting_the_track() {
    let (text, width) = slider_readout(2000.0, 20.0, 2000.0);
    assert_eq!(text, "2000.00");
    assert!(width >= kit::measure(&text, 12.0, FontKind::Sans) + 12.0);
    assert_eq!(width, slider_readout(20.0, 20.0, 2000.0).1);
    assert_eq!(slider_readout(0.5, 0.0, 1.0).1, 48.0);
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
    let (text, width) = slider_readout(value, min, max);
    let num = tree.spawn(
        format!("{id}_Val"),
        WidgetKind::Label { text, font_size: 12.0 },
        UiStyle {
            width: Some(width),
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

pub(crate) fn is_transform_axis(field: &str) -> bool {
    matches!(field.split_once('_'), Some(("Pos" | "Rot" | "Scale", "X" | "Y" | "Z")))
}

pub(crate) fn shared_tab_control(id: &str) -> bool {
    id.strip_prefix("Scrub_").is_some_and(is_transform_axis)
        || crate::inspector_2d::canvas_renderer::tab_control(id)
        || crate::mesh_inspector::RENDERER_GROUPS.contains(&id)
        || matches!(id, "Fold_Transform" | "CompMenu_Transform" | "InspUniformScaleBtn" | "Fold_Sprite" | "SpriteEnableToggle"
            | "SpriteAssetPickBtn" | "SpritePingAssetBtn" | "OpenColor_Sprite" | "SpriteFlipXToggle" | "SpriteFlipYToggle"
            | "SortingLayerPickBtn" | "CanvasEdit_OrderInLayer" | "OrderDecBtn" | "OrderIncBtn" | "Particle2DFoldComponent"
            | crate::inspector_image_fill::native_size::BUTTON)
}

pub(crate) fn sort_tab_rows(order: &mut [(String, UiRect)]) {
    let center_y = |rect: UiRect| rect.y + rect.height * 0.5;
    order.sort_by(|a, b| center_y(a.1).total_cmp(&center_y(b.1)));
    let mut start = 0;
    while start < order.len() {
        let y = center_y(order[start].1);
        let end = start + order[start..].partition_point(|(_, rect)| center_y(*rect) <= y + 1.0);
        order[start..end].sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        start = end;
    }
}
