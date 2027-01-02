//! Reusable Inspector-style form widgets: collapsible component headers, labeled rows,
//! checkboxes, dropdown pickers, color swatch buttons, sliders with second-pass fill/thumb, and number formatting.

use crate::{inspector_style as style, kit};
use crate::state::EditorState;
use crate::theme_ext::pk;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

pub(crate) mod number_display;

pub const LABEL_W: f32 = 96.0;
pub const FIELD_H: f32 = 24.0;

#[allow(clippy::too_many_arguments)]
pub fn component_header(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, fold_id: &str, icon_spec: Option<(char, [f32; 4])>, title: &str, open: bool, action: Option<(&str, char)>) {
    fold_header(tree, state, parent, fold_id, icon_spec, title, open, action, None, false);
}

#[allow(clippy::too_many_arguments)]
pub fn component_header_checkable(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, fold_id: &str, check_id: &str, checked: impl Into<Option<bool>>,
    icon_spec: Option<(char, [f32; 4])>, title: &str, open: bool, menu_id: &str) -> UiNodeId {
    let action = (!menu_id.is_empty()).then_some((menu_id, ic::MORE_VERTICAL));
    fold_header(tree, state, parent, fold_id, icon_spec, title, open, action, Some((check_id, checked.into())), false).unwrap()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn group_header(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, icon: Option<(char, [f32; 4])>, title: &str, open: bool, check: Option<(&str, bool)>) {
    fold_header(tree, state, parent, id, icon, title, open, None, check.map(|(key, value)| (key, Some(value))), true);
}

fn darken_rgb(color: [f32; 4], factor: f32) -> [f32; 4] {
    [color[0] * factor, color[1] * factor, color[2] * factor, color[3]]
}

#[allow(clippy::too_many_arguments)]
fn fold_header(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, icon: Option<(char, [f32; 4])>, title: &str, open: bool,
    action: Option<(&str, char)>, check: Option<(&str, Option<bool>)>, group: bool) -> Option<UiNodeId> {
    let line = kit::hline(tree, format!("{id}::top"));
    tree.get_mut(line).unwrap().style.fill_color = style::EDGE;
    tree.add_child(parent, line);
    let focused = state.audio.keyboard.as_deref() == Some(id) || state.canvas_controls.focus.as_deref() == Some(id);
    let hovered = state.hovered == id;
    let pressed = state.inspector_pro.pressed_node.as_deref() == Some(id);
    let fill = if pressed {
        darken_rgb(style::HEADER, 0.88)
    } else if hovered {
        style::HEADER_HOVER
    } else if group {
        style::GROUP
    } else {
        style::HEADER
    };
    let left = if group { 10.0 } else { 4.0 };
    let h = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered, pressed }, UiStyle {
        direction: FlexDir::Row, height: Some(if group { style::GROUP_H } else { style::HEADER_H }), gap: 4.0, pad: Some([left, 0.0, 4.0, 0.0]),
        align_items: Some(Align::Center), flex_shrink: 0.0, corner_radius: 0.0, fill_color: fill,
        border_width: if focused { 2.0 } else { 0.0 }, border_color: if focused { pk::PINK } else { fill }, ..Default::default()
    });
    tree.get_mut(h).unwrap().accessible_label = Some(title.into());
    let chev = kit::icon(tree, format!("{id}::chev"), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 12.0, pk::TEXT);
    tree.add_child(h, chev);
    let toggle = check.map(|(name, value)| {
        let cb = checkbox_value(tree, name, value, !name.ends_with("::readonly"));
        let node = tree.get_mut(cb).unwrap();
        node.accessible_label = Some(format!("Enable {title}"));
        node.style.hit_test_transparent = false;
        tree.set_tooltip(cb, "Enable / Disable Component");
        tree.add_child(h, cb);
        cb
    });
    let enabled = !matches!(check, Some((_, Some(false))));
    if let Some((glyph, color)) = icon {
        let i = kit::icon(tree, format!("{id}::ic"), glyph, 13.5, if enabled { color } else { pk::DIM });
        tree.add_child(h, i);
    }
    let color = if !enabled { pk::MUTED } else if group { pk::TEXT } else { pk::HI };
    // Measure the actual fixed slots. Long asset names may elide, but cannot push the menu off screen.
    let [pad_l, _, pad_r, _] = tree.get(parent).map(|n| n.style.padding_sides()).unwrap_or([0.0; 4]);
    let slots = tree.get(h).map(|n| {
        n.children.iter().map(|&item| tree.get(item).and_then(|c| c.style.width).unwrap_or(0.0) + 4.0).sum::<f32>()
    }).unwrap_or(0.0);
    let available = (inspector_available_width(tree, parent) - pad_l - pad_r - left - 4.0 - slots - if action.is_some() { 26.0 } else { 0.0 }).max(1.0);
    let fits = |s: &str| kit::measure(s, 12.0, FontKind::SansSemibold) + 2.0 <= available;
    let split = if fits(title) { None } else {
        title.match_indices(' ').map(|(at, _)| at).take_while(|&at| fits(&title[..at])).last().or_else(|| title.find(' '))
    };
    let label = if let Some(at) = split {
        let column = tree.spawn(format!("{id}::title"), WidgetKind::Panel, UiStyle { width: Some(0.0), flex_grow: 1.0, ..Default::default() });
        for (suffix, text) in [("", &title[..at]), ("::line_1", &title[at + 1..])] {
            let line = kit::text(tree, format!("{id}::lbl{suffix}"), text, 12.0, color, FontKind::SansSemibold, Some(available));
            tree.add_child(column, line);
        }
        tree.set_style(h, UiStyle { height: Some(40.0), ..tree.get(h).unwrap().style });
        column
    } else { kit::text_grow(tree, format!("{id}::lbl"), title, 12.0, color, FontKind::SansSemibold) };
    tree.add_child(h, label);
    if let Some((key, glyph)) = action {
        let color = if state.hovered == key { pk::HI } else { pk::MUTED };
        let button = kit::icon_btn(tree, state, key, glyph, 22.0, 13.0, false, color);
        tree.set_tooltip(button, "Component Options (Reset / Copy / Paste / Preset / Remove)");
        tree.add_child(h, button);
    }
    if !group {
        let help = crate::inspector_pro::toolbar::component_help_text(title);
        if !help.is_empty() { tree.set_tooltip(h, help); }
    }
    tree.add_child(parent, h);
    toggle
}

pub(crate) fn section_fold(tree: &mut UiTree, state: &EditorState, body: UiNodeId, id: &str, title: &str, open: bool) -> bool {
    let hovered = state.hovered == id;
    let pressed = state.inspector_pro.pressed_node.as_deref() == Some(id);
    let bar = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered, pressed }, UiStyle {
        direction: FlexDir::Row, height: Some(style::GROUP_H), flex_shrink: 0.0, gap: 4.0, pad: Some([2.0, 0.0, 4.0, 0.0]),
        align_items: Some(Align::Center), corner_radius: 2.0,
        fill_color: if pressed { darken_rgb(style::HEADER, 0.88) } else if hovered { style::HEADER_HOVER } else { pk::CLEAR }, ..Default::default()
    });
    let text = kit::text_grow(tree, format!("{id}::label"), title, 12.0, pk::TEXT, FontKind::SansSemibold);
    let arrow = kit::icon(tree, format!("{id}::chevron"), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, 12.0, pk::TEXT);
    tree.get_mut(bar).unwrap().accessible_label = Some(title.into());
    tree.add_child(bar, arrow);
    tree.add_child(bar, text);
    tree.add_child(body, bar);
    open
}

const SECTION_PAD: [f32; 4] = [18.0, 6.0, 12.0, 8.0];

pub fn section_body(tree: &mut UiTree, name: &str) -> UiNodeId {
    tree.spawn(
        name,
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, gap: 5.0, pad: Some(SECTION_PAD), corner_radius: 0.0, flex_shrink: 0.0, ..Default::default() },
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
    if style.pad == Some(SECTION_PAD) && width < 300.0 {
        let pad = [if width < 260.0 { 8.0 } else { 12.0 }, 6.0, 8.0, 8.0];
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
    let label_width = if width < 260.0 { 68.0 } else if width.is_finite() { crate::inspector_style::label_width(width) } else { LABEL_W };
    let column_gap = 4.0;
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

pub(crate) fn checkbox_value(tree: &mut UiTree, id: &str, value: Option<bool>, enabled: bool) -> UiNodeId {
    let control = checkbox_control(tree, id, value == Some(true), enabled);
    if value.is_none()
        && let Some(&mark) = tree.get(control).and_then(|n| n.children.first())
    {
        let line = tree.spawn(format!("{id}::mixed"), WidgetKind::Panel, UiStyle { width: Some(9.0), height: Some(2.0), corner_radius: 0.0, flex_shrink: 0.0,
            hit_test_transparent: true, fill_color: if enabled { pk::HI } else { pk::MUTED }, ..Default::default() });
        tree.add_child(mark, line);
    }
    control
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
        UiStyle { width: Some(16.0), height: Some(16.0), corner_radius: 2.0, border_width: 1.0,
            border_color: if !enabled { style::OUTLINE } else if checked { crate::theme_ext::hex(0x525252) } else { crate::theme_ext::hex(0x464646) },
            fill_color: if !enabled { style::GROUP } else { style::INPUT },
            align_items: Some(Align::Center), justify: Some(Align::Center), hit_test_transparent: true, ..Default::default() },
    );
    tree.add_child(b, mark);
    if checked {
        let ck = kit::icon(tree, format!("{id}::ck"), ic::CHECK, 11.5, if enabled { pk::HI } else { pk::MUTED });
        tree.add_child(mark, ck);
    }
    b
}

pub(crate) fn disable_checkbox(tree: &mut UiTree, control: UiNodeId) {
    let Some(node) = tree.get_mut(control) else { return };
    node.kind = WidgetKind::Panel;
    // A disabled title switch must absorb clicks so the parent does not fold.
    node.style.hit_test_transparent = false;
    let Some(&mark) = node.children.first() else { return };
    let Some(mark) = tree.get_mut(mark) else { return };
    mark.style.fill_color = style::GROUP;
    mark.style.border_color = style::OUTLINE;
    if let Some(&child) = mark.children.first()
        && let Some(glyph) = tree.get_mut(child)
    {
        if matches!(glyph.kind, WidgetKind::Icon { .. }) { glyph.style.text_color = pk::MUTED; }
        else { glyph.style.fill_color = pk::MUTED; }
    }
}

pub fn checkbox_row(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, checked: bool) {
    let r = checkbox_property(tree, parent, &format!("{id}_Row"), label, 0.0);
    let cb = checkbox_box(tree, id, checked);
    tree.add_child(r, cb);
}

pub(crate) fn checkbox_property(tree: &mut UiTree, parent: UiNodeId, name: &str, label: &str, group_width: f32) -> UiNodeId {
    let width = inspector_available_width(tree, parent);
    compact_inspector_section(tree, parent, width);
    let [left, _, right, _] = tree.get(parent).map(|n| n.style.padding_sides()).unwrap_or([0.0; 4]);
    let available = width - left - right - 24.0;
    let measured = kit::measure(label, 12.0, FontKind::Sans).ceil() + 2.0;
    if measured > available { return property_rows(tree, parent, name, label, 20.0, 4.0).1; }
    let row = prop_row(tree, parent, name, label);
    if let Some(&caption) = tree.get(row).and_then(|n| n.children.first())
        && let Some(style) = tree.get(caption).map(|n| n.style)
    {
        let column = style.width.unwrap_or_default().max(group_width).min(available);
        tree.set_style(caption, UiStyle { width: Some(column), flex_shrink: 0.0, ..style });
    }
    row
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
            gap: 3.0,
            pad: Some([5.0, 0.0, 4.0, 0.0]),
            corner_radius: 2.0,
            border_width: 1.0,
            border_color: if hover { pk::MUTED } else { style::OUTLINE },
            fill_color: style::INPUT,
            align_items: Some(Align::Center),
            ..Default::default()
        },
    )
}

fn is_object_picker(id: &str) -> bool {
    matches!(
        id,
        "InspMeshField" | "MaterialPickBtn" | "UiImgSpritePickBtn" | "SpriteAssetPickBtn"
            | "AlbedoTexPickBtn" | "OrmTexPickBtn" | "NormalTexPickBtn" | "EmissionTexPickBtn"
            | "AudioClipPickBtn" | "Slot_Skin3dModel"
            | "SurfaceShaderPickBtn" | "Particle3DMesh" | "Particle3DTexture"
            | "Btn_Col3dMaterialPick" | "RawImageTexturePick"
            | "Slot_Skin2dRig" | "Slot_Anim2dClip" | "Slot_Anim2dController"
            | "UiTextFontPickBtn"
    ) || id.ends_with("AssetPickBtn") || id.ends_with("TexPickBtn") || id.ends_with("SpritePickBtn")
}

pub(crate) fn ping_icon_btn(tree: &mut UiTree, state: &EditorState, id: &str, enabled: bool, tooltip: &str) -> UiNodeId {
    let hovered = enabled && state.hovered == id;
    let pressed = enabled && state.inspector_pro.pressed_node.as_deref() == Some(id);
    let (kind, fill_color, border_color, icon_color) = if enabled {
        (
            WidgetKind::Button { label: String::new(), hovered, pressed },
            if pressed { darken_rgb(style::INPUT, 0.86) } else if hovered { style::HEADER_HOVER } else { style::INPUT },
            if hovered || pressed { pk::ACCENT } else { style::OUTLINE },
            if hovered { pk::HI } else { pk::TEXT },
        )
    } else {
        (WidgetKind::Panel, style::INPUT, style::EDGE, pk::DIM)
    };
    let btn = tree.spawn(
        id,
        kind,
        UiStyle {
            width: Some(22.0),
            height: Some(FIELD_H),
            corner_radius: 2.0,
            border_width: 1.0,
            border_color,
            fill_color,
            align_items: Some(Align::Center),
            justify: Some(Align::Center),
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    tree.get_mut(btn).unwrap().accessible_label = Some(tooltip.into());
    let icn = kit::icon(tree, format!("{id}::ic"), ic::LOCATE_FIXED, 12.5, icon_color);
    tree.get_mut(icn).unwrap().style.hit_test_transparent = true;
    tree.add_child(btn, icn);
    tree.set_tooltip(btn, tooltip);
    btn
}

pub fn picker_field(tree: &mut UiTree, state: &EditorState, id: &str, lead: Option<(char, [f32; 4])>, value: &str, open: bool) -> UiNodeId {
    let object = is_object_picker(id);
    let hovered = state.hovered == id;
    let pressed = state.inspector_pro.pressed_node.as_deref() == Some(id);
    let f = field_box(tree, id, hovered);
    let node = tree.get_mut(f).unwrap();
    node.kind = WidgetKind::Button { label: String::new(), hovered, pressed };
    let base_fill = if object { style::INPUT } else { style::PICKER };
    node.style.fill_color = if pressed { darken_rgb(base_fill, 0.86) } else { base_fill };
    node.style.corner_radius = 2.0;
    node.style.border_color = if open || pressed { pk::ACCENT } else if hovered { pk::MUTED } else { style::OUTLINE };
    node.accessible_label = Some(value.into());
    if let Some((g, c)) = lead {
        let i = kit::icon(tree, format!("{id}::ic"), g, 13.0, c);
        tree.add_child(f, i);
    }
    let t = kit::text_grow(tree, format!("{id}::lbl"), value, 12.0, pk::HI, FontKind::Sans);
    tree.add_child(f, t);
    let chev = kit::icon(tree, format!("{id}::chev"), if object { ic::CIRCLE } else { ic::CHEVRON_DOWN }, if object { 11.0 } else { 11.5 }, pk::MUTED);
    tree.add_child(f, chev);
    crate::controls::material_drop::highlight(state, tree, f);
    f
}

pub fn color_swatch_btn(tree: &mut UiTree, state: &EditorState, id: &str, rgba: [f32; 4]) -> UiNodeId {
    let hov = state.hovered == id;
    let pressed = state.inspector_pro.pressed_node.as_deref() == Some(id);
    let f = tree.spawn(
        id,
        WidgetKind::Button { label: String::new(), hovered: hov, pressed },
        UiStyle {
            flex_grow: 1.0,
            width: Some(0.0),
            height: Some(FIELD_H),
            padding: 3.0,
            corner_radius: 4.0,
            border_width: 1.0,
            border_color: if pressed { pk::ACCENT } else if hov { pk::PINK } else { pk::INPUT_BORDER },
            fill_color: if pressed { darken_rgb(style::INPUT, 0.86) } else { pk::INPUT },
            ..Default::default()
        },
    );
    let s = tree.spawn(
        format!("{id}::fill"),
        WidgetKind::Panel,
        UiStyle { flex_grow: 1.0, corner_radius: 2.0, fill_color: [rgba[0], rgba[1], rgba[2], 1.0], ..Default::default() },
    );
    tree.add_child(f, s);
    if rgba[3] < 1.0 && (id.starts_with("OpenColor_") || crate::canvas_color::CanvasColor::from_trigger(id).is_some()) {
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

pub(crate) fn slider_track(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, value: f32, min: f32, max: f32) -> UiNodeId {
    let r = property_rows(tree, parent, &format!("{id}_Row"), label, 108.0, 4.0).1;
    slider_bar(tree, r, id, value, min, max);
    r
}

pub(crate) fn slider_bar(tree: &mut UiTree, r: UiNodeId, id: &str, value: f32, min: f32, max: f32) {
    let rail = slider_rail(tree, r, id);
    slider_marks(tree, rail, (value - min) / (max - min).max(1e-4));
}

pub(crate) fn slider_rail(tree: &mut UiTree, r: UiNodeId, id: &str) -> UiNodeId {
    let hit = tree.spawn(
        id,
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(FIELD_H), corner_radius: 0.0, align_items: Some(Align::Center), ..Default::default() },
    );
    let track = tree.spawn(
        format!("{id}::track"),
        WidgetKind::Panel,
        UiStyle { flex_grow: 1.0, height: Some(3.0), corner_radius: 1.5, fill_color: style::TRACK, ..Default::default() },
    );
    tree.add_child(hit, track);
    tree.add_child(r, hit);
    hit
}

pub fn slider_row(tree: &mut UiTree, parent: UiNodeId, id: &str, label: &str, value: f32, min: f32, max: f32) {
    let r = slider_track(tree, parent, id, label, value, min, max);
    let (text, width) = slider_readout(value, min, max);
    let num = tree.spawn(
        format!("{id}_Val"),
        WidgetKind::Label { text, font_size: 12.0 },
        UiStyle {
            width: Some(width), height: Some(FIELD_H), corner_radius: 4.0, border_width: 1.0,
            border_color: pk::INPUT_BORDER, fill_color: pk::INPUT, text_color: pk::HI,
            text_align: TextAlign::Right, pad: Some([4.0, 0.0, 6.0, 0.0]), flex_shrink: 0.0, ..Default::default()
        },
    );
    tree.add_child(r, num);
}

#[allow(clippy::too_many_arguments)]
pub fn slider_row_editable(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, value: f32, min: f32, max: f32) {
    let r = slider_track(tree, parent, id, label, value, min, max);
    let (text, width) = slider_readout(value, min, max);
    let field = format!("{id}_Val");
    let editing = state.focused_input == crate::state::FocusedInput::InspectorNumber && state.numeric_field.as_deref() == Some(field.as_str());
    let hovered = state.hovered == field;
    let pressed = state.inspector_pro.pressed_node.as_deref() == Some(field.as_str());
    let scrubbing = state.inspector_pro.value_scrub.as_ref().is_some_and(|(f, _, _)| f == &field);
    let box_node = tree.spawn(&field, WidgetKind::Button { label: String::new(), hovered, pressed }, UiStyle {
        direction: FlexDir::Row, width: Some(width), height: Some(FIELD_H), align_items: Some(Align::Center),
        corner_radius: 2.0, border_width: 1.0, clip_children: true, flex_shrink: 0.0,
        border_color: if editing || scrubbing { pk::ACCENT } else if hovered { pk::MUTED } else { style::OUTLINE },
        fill_color: if pressed { darken_rgb(style::INPUT, 0.86) } else { style::INPUT },
        pad: Some([4.0, 0.0, 5.0, 0.0]), ..Default::default()
    });
    let content = if editing {
        number_display::line(tree, &field, "inp", "0", crate::name_edit::display(state), 20.0, 12.5)
    } else {
        let lbl = kit::text_grow(tree, format!("{field}::v"), &text, 12.0, pk::HI, FontKind::Sans);
        tree.set_style(lbl, UiStyle { text_align: TextAlign::Right, hit_test_transparent: true, ..tree.get(lbl).unwrap().style });
        lbl
    };
    tree.add_child(box_node, content);
    tree.set_tooltip(box_node, format!("Range: {min:.2} .. {max:.2}"));
    tree.add_child(r, box_node);
}

pub(crate) fn inspector_slider(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, value: f32) {
    let limits = crate::inspector_actions::fields::range(id).expect("Inspector slider binding");
    inspector_slider_range(tree, state, parent, id, label, value, limits);
}

pub(crate) fn inspector_slider_range(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, value: f32, limits: (f32, f32)) {
    selection_slider(tree, state, parent, id, label, Some(value), limits);
}

pub(crate) fn selection_slider(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, value: Option<f32>, (min, max): (f32, f32)) {
    selection_slider_at(tree, state, parent, id, label, value, value.map(|v| (v, min, max)));
}

pub(crate) fn selection_slider_at(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, label: &str, value: Option<f32>, track: Option<(f32, f32, f32)>) {
    let row = property_rows(tree, parent, &format!("{id}_Row"), label, 108.0, 4.0).1;
    if let Some((position, min, max)) = track { slider_bar(tree, row, id, position, min, max); }
    else { slider_rail(tree, row, id); }
    let field = format!("{id}_Val");
    let invalid = if let Some(value) = value {
        number_box(tree, state, row, &field, value, None)
    } else {
        number_text(tree, state, row, &field, crate::inspector_actions::transforms::MIXED.into(), false, None)
    };
    if invalid {
        let message = if crate::inspector_actions::fields::whole_number(id) { "Use a whole number (0–255)." } else { "Enter a finite number." };
        property_message(tree, parent, &format!("{id}_Error"), message, pk::ERR);
    }
}

pub(crate) fn number_box(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, value: f32, axis: Option<(&str, [f32; 4])>) -> bool {
    let text = if value != 0.0 && value.abs() < 0.001 || value.abs() >= 1e6 { format!("{value:.2e}") } else { fmt_num(value) };
    number_text(tree, state, row, id, text, !value.is_finite(), axis)
}

pub(crate) fn integer_box(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, value: i32) -> bool {
    number_text(tree, state, row, id, value.to_string(), false, None)
}

pub(crate) fn number_text(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, text: String, invalid: bool, axis: Option<(&str, [f32; 4])>) -> bool {
    let field_id = number_control(id);
    let editing = state.focused_input == crate::state::FocusedInput::InspectorNumber && field_id.is_some_and(|field| state.numeric_field.as_deref() == Some(field));
    let invalid = if editing { !crate::inspector_actions::valid_number(field_id.unwrap_or_default(), state) } else { invalid };
    let grow = axis.is_some() || id.starts_with("Scrub_CtrlInt_") || id.starts_with("Scrub_Multi_");
    let hovered = state.hovered == id;
    let pressed = state.inspector_pro.pressed_node.as_deref() == Some(id);
    let scrubbing = state.inspector_pro.value_scrub.as_ref().is_some_and(|(f, _, _)| f == id || field_id.is_some_and(|fid| f == fid));
    let focused = state.focused_input == crate::state::FocusedInput::None && state.canvas_controls.focus.as_deref() == Some(id);
    let is_mixed = text == crate::inspector_actions::transforms::MIXED;
    let content = if editing {
        number_display::line(tree, id, "inp", "0", crate::name_edit::display(state), if axis.is_some() { 18.0 } else { 20.0 }, 12.5)
    } else {
        let label = kit::text_grow(tree, format!("{id}::v"), &text, 12.0, if is_mixed { pk::MUTED } else { pk::HI }, FontKind::Sans);
        if axis.is_none() { tree.set_style(label, UiStyle { text_align: TextAlign::Right, ..tree.get(label).unwrap().style }); }
        label
    };
    let field = if let Some((ax, color)) = axis {
        let ax_id = format!("{id}::ax");
        let ax_hovered = state.hovered == ax_id;
        let ax_pressed = state.inspector_pro.pressed_node.as_deref() == Some(ax_id.as_str());
        let cap_hot = hovered || ax_hovered || editing || focused || scrubbing || pressed || ax_pressed;
        let cap_fill = if ax_pressed {
            darken_rgb(color, 0.88)
        } else if cap_hot {
            [color[0], color[1], color[2], 1.0]
        } else {
            [color[0] * 0.72, color[1] * 0.72, color[2] * 0.72, 1.0]
        };
        let outer = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered, pressed }, UiStyle {
            direction: FlexDir::Row, width: Some(0.0), height: Some(FIELD_H), flex_grow: 1.0, flex_shrink: 0.0,
            align_items: Some(Align::Center), gap: 1.0, pad: Some([0.0, 0.0, 0.0, 0.0]), corner_radius: 2.0,
            border_width: 0.0, clip_children: true, fill_color: pk::CLEAR,
            border_color: if invalid { pk::ERR } else if editing || focused || scrubbing { pk::ACCENT } else { pk::CLEAR }, ..Default::default()
        });
        let ax_btn = tree.spawn(&ax_id, WidgetKind::Button { label: String::new(), hovered: ax_hovered, pressed: ax_pressed }, UiStyle {
            width: Some(18.0), height: Some(20.0), corner_radius: 2.0, flex_shrink: 0.0,
            align_items: Some(Align::Center), justify: Some(Align::Center), fill_color: cap_fill,
            ..Default::default()
        });
        let ax_txt = kit::text(tree, format!("{id}::ax::t"), ax, 10.5, [1.0, 1.0, 1.0, 0.96], FontKind::SansSemibold, None);
        tree.get_mut(ax_txt).unwrap().style.hit_test_transparent = true;
        tree.add_child(ax_btn, ax_txt);
        let well = tree.spawn(format!("{id}::well"), WidgetKind::Panel, UiStyle {
            direction: FlexDir::Row, flex_grow: 1.0, width: Some(0.0), height: Some(20.0), corner_radius: 2.0, border_width: 1.0,
            fill_color: if pressed { darken_rgb(style::INPUT, 0.86) } else { style::INPUT },
            pad: Some([4.0, 0.0, 3.0, 0.0]), align_items: Some(Align::Center), clip_children: true, hit_test_transparent: true,
            border_color: if invalid { pk::ERR } else if editing || focused || scrubbing { pk::ACCENT } else if hovered || ax_hovered { pk::MUTED } else { style::OUTLINE }, ..Default::default()
        });
        tree.add_child(well, content);
        tree.add_child(outer, ax_btn);
        tree.add_child(outer, well);
        outer
    } else {
        let single = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered, pressed }, UiStyle {
            direction: FlexDir::Row, width: Some(if grow { 0.0 } else { 60.0 }), height: Some(FIELD_H),
            flex_grow: if grow { 1.0 } else { 0.0 }, flex_shrink: 0.0, align_items: Some(Align::Center), gap: 3.0,
            pad: Some([4.0, 0.0, 5.0, 0.0]), corner_radius: 2.0, border_width: 1.0, clip_children: true,
            border_color: if invalid { pk::ERR } else if editing || focused || scrubbing { pk::ACCENT } else if hovered { pk::MUTED } else { style::OUTLINE },
            fill_color: if pressed { darken_rgb(style::INPUT, 0.86) } else { style::INPUT }, ..Default::default()
        });
        tree.add_child(single, content);
        single
    };
    tree.add_child(row, field);
    invalid
}

pub(crate) fn slider_marks(tree: &mut UiTree, id: UiNodeId, fraction: f32) {
    let mark = UiStyle { absolute_pos: Some([0.0; 2]), hit_test_transparent: true, ..Default::default() };
    let fill = tree.spawn("SliderFill::fill", WidgetKind::Panel, UiStyle {
        width: Some(0.0), height: Some(3.0), corner_radius: 1.5, fill_color: pk::PINK, ..mark
    });
    let thumb = tree.spawn("SliderFill::thumb", WidgetKind::Panel, UiStyle {
        width: Some(12.0), height: Some(12.0), corner_radius: 6.0, fill_color: pk::HI, ..mark
    });
    tree.add_slider_marks(id, fill, thumb, fraction);
}

pub(crate) fn is_transform_axis(field: &str) -> bool {
    crate::inspector_actions::transforms::Axis::parse(field).is_some()
}

pub(crate) fn is_number_field(field: &str) -> bool {
    crate::timeline_curves::is_number_field(field)
        || crate::lighting_panel::probe::is_field(field)
        || is_transform_axis(field)
        || crate::inspector_components::animator::number(field).is_some()
        || crate::inspector_actions::physics::Number::parse(field).is_some()
        || (field.starts_with("Uv") || field.ends_with("_Val"))
            && crate::inspector_actions::fields::supports(field)
}

pub(crate) fn number_control(id: &str) -> Option<&str> {
    if let Some(field) = crate::lighting_panel::probe::field_control(id) { return Some(field); }
    let field = id.strip_prefix("Scrub_").or_else(|| {
        (id.starts_with("Slider_") || (id.starts_with("W12") && id.ends_with("_Val"))).then_some(id)
    })?;
    is_number_field(field).then_some(field)
}

pub(crate) fn shared_tab_control(id: &str) -> bool {
    number_control(id).is_some()
        || id.starts_with("OpenColor_")
        || crate::inspector_2d::canvas_renderer::tab_control(id)
        || crate::mesh_inspector::RENDERER_GROUPS.contains(&id)
        || matches!(id, "InspEntityName" | "InspActiveToggle" | "InspStaticToggle"
            | "InspTagPick" | "InspLayerPick" | "InspLayerBtn"
            | "MrEnabledToggle" | "MrRecvShadowsToggle"
            | "DirLightShadowsToggle" | "PointShadowsToggle" | "SpotShadowsToggle" | "CamActiveToggle"
            | "Fold_Transform" | "CompMenu_Transform" | "InspUniformScaleBtn"
            | "Fold_MeshFilter" | "Fold_Mesh" | "Fold_Material" | "Fold_DirLight" | "Fold_PointLight" | "Fold_SpotLight"
            | "Fold_Camera" | "Fold_Animator" | "Fold_Timeline" | "Fold_Sprite" | "SpriteEnableToggle"
            | "SpriteAssetPickBtn" | "SpritePingAssetBtn" | "OpenColor_Sprite" | "SpriteFlipXToggle" | "SpriteFlipYToggle"
            | "MeshPingAssetBtn" | "MatPingAssetBtn" | "SurfaceShaderPingBtn"
            | "AlbedoTexPingBtn" | "NormalTexPingBtn" | "OrmTexPingBtn" | "EmissionTexPingBtn"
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn stepper_row(
    tree: &mut UiTree, state: &EditorState, parent: UiNodeId,
    row_name: &str, label: &str, value_name: &str, value_text: &str, dec_id: &str, inc_id: &str,
) {
    let row = prop_row(tree, parent, row_name, label);
    let dec = kit::icon_btn(tree, state, dec_id, ic::MINUS, 22.0, 11.0, false, pk::TEXT);
    let val = kit::text_grow(tree, value_name, value_text, 11.5, pk::TEXT, FontKind::Sans);
    let inc = kit::icon_btn(tree, state, inc_id, ic::PLUS, 22.0, 11.0, false, pk::TEXT);
    tree.add_child(row, dec);
    tree.add_child(row, val);
    tree.add_child(row, inc);
}

pub(crate) fn compact_btn(tree: &mut UiTree, state: &EditorState, id: &str, label: &str, active: bool, color: [f32; 4]) -> UiNodeId {
    let btn = kit::text_btn(tree, state, id, None, label, false, 22.0, true, active, color);
    let style = tree.get(btn).unwrap().style;
    tree.set_style(btn, UiStyle { width: Some(0.0), flex_grow: 1.0, ..style });
    btn
}

pub(crate) fn parse_entity_suffix(id: &str, prefix: &str) -> Option<me_ecs::Entity> {
    me_ecs::Entity::try_from_bits(id.strip_prefix(prefix)?.parse::<u64>().ok()?)
}
