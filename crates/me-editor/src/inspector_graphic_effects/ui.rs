//! Inspector and shared RGBA popover fields.

use super::*;
use crate::{insp_widgets::{checkbox_box, field_box, inspector_available_width}, kit, theme_ext::pk};
use me_ui::{FlexDir, FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

pub(crate) fn is_control(name: &str) -> bool {
    Kind::ALL.into_iter().any(|kind| [kind.fold(), kind.enabled(), kind.menu(), kind.color()].contains(&name))
        || Field::ALL.into_iter().any(|field| name == field.id())
}

pub(crate) fn tab_control(state: &EditorState, name: &str) -> bool {
    Kind::ALL.into_iter().any(|kind| name == kind.fold())
        || state.inspected_entity().is_some_and(|owner| editable(state, owner)) && is_control(name)
}

fn focus(tree: &mut UiTree, node: UiNodeId, active: bool, invalid: bool, disabled: bool) {
    let style = tree.get(node).unwrap().style;
    let border_color = if invalid { pk::ERR } else if active { pk::PINK } else { style.border_color };
    tree.set_style(node, UiStyle { border_width: if active || invalid { 1.0 } else { style.border_width }, border_color,
        text_color: if disabled { pk::MUTED } else { style.text_color }, ..style });
}

fn button(tree: &mut UiTree, state: &EditorState, id: &str, label: &str, width: f32, disabled: bool) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Button { label: label.into(), hovered: false, pressed: false }, UiStyle {
        width: Some(width), height: Some(24.0), flex_shrink: 0.0, corner_radius: 4.0,
        text_color: pk::TEXT, fill_color: if !disabled && state.hovered == id { pk::HOVER } else { pk::CLEAR }, ..Default::default()
    });
    focus(tree, node, state.canvas_controls.focus.as_deref() == Some(id), false, disabled);
    node
}

pub(crate) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, entity: Entity) {
    let width = inspector_available_width(tree, parent);
    let width = if width.is_finite() { width } else { 200.0 };
    for kind in Kind::ALL {
        let Some(authored) = kind.read(&app.world, entity) else { continue; };
        let active = editable(state, entity);
        let value = effective(state, &app.world, entity, kind).unwrap_or(authored);
        let section = tree.spawn(format!("{}::Section", kind.fold()), WidgetKind::Panel, UiStyle {
            direction: FlexDir::Column, gap: 4.0, pad: Some([8.0, 4.0, 8.0, 8.0]), flex_shrink: 0.0, corner_radius: 0.0, ..Default::default()
        });
        tree.add_child(parent, section);
        let header = kit::row(tree, format!("{}::Header", kind.fold()), 24.0, 4.0, [0.0, 0.0]);
        tree.add_child(section, header);
        let collapsed = state.graphic_effects.collapsed[kind as usize];
        let fold = button(tree, state, kind.fold(), if collapsed { "▸" } else { "▾" }, 24.0, false);
        tree.add_child(header, fold);
        let toggle = checkbox_box(tree, kind.enabled(), value.enabled());
        let style = tree.get(toggle).unwrap().style;
        tree.set_style(toggle, UiStyle { width: Some(24.0), height: Some(24.0), fill_color: if active { style.fill_color } else { pk::INPUT }, ..style });
        focus(tree, toggle, state.canvas_controls.focus.as_deref() == Some(kind.enabled()), false, !active);
        tree.add_child(header, toggle);
        let caption = kit::text_grow(tree, format!("{}::Title", kind.fold()), kind.title(), 12.0, pk::TEXT, FontKind::SansSemibold);
        tree.add_child(header, caption);
        let menu = button(tree, state, kind.menu(), "⋯", 24.0, !active);
        tree.add_child(header, menu);
        if collapsed { continue; }

        let wrap = (width - 16.0).max(84.0);
        if host_reason(&app.world, Some(entity)).is_some() {
            crate::canvas_binding_ui::wrapped_label(tree, section, &format!("{}::Inactive", kind.fold()), "Inactive · Requires one Canvas graphic", pk::WARN, wrap);
        }

        let color = value.color();
        let color_invalid = !color.into_iter().all(channel_valid);
        let row = if width < 260.0 {
            crate::canvas_binding_ui::wrapped_label(tree, section, &format!("{}::Label", kind.color()), "Color", pk::TEXT, wrap);
            let row = kit::row(tree, format!("{}::Row", kind.color()), 24.0, 0.0, [0.0, 0.0]);
            tree.add_child(section, row);
            row
        } else {
            crate::insp_widgets::prop_row(tree, section, &format!("{}::Row", kind.color()), "Color")
        };
        let control = field_box(tree, kind.color(), active && state.hovered == kind.color());
        focus(tree, control, state.canvas_controls.focus.as_deref() == Some(kind.color()), color_invalid, !active);
        let rgba = color.map(|channel| if channel_valid(channel) { channel } else { 0.0 });
        let tile = kit::row(tree, format!("{}::Checker", kind.color()), 16.0, 0.0, [0.0, 0.0]);
        for (i, gray) in [0.32, 0.62, 0.32, 0.62].into_iter().enumerate() {
            let cell = tree.spawn(format!("{}::Checker{i}", kind.color()), WidgetKind::Panel, UiStyle {
                width: Some(6.0), height: Some(16.0), corner_radius: 0.0, flex_shrink: 0.0,
                fill_color: std::array::from_fn(|channel| if channel == 3 { 1.0 } else { rgba[channel] * rgba[3] + gray * (1.0 - rgba[3]) }), ..Default::default()
            });
            tree.add_child(tile, cell);
        }
        tree.add_child(control, tile);
        let hex = hex(rgba);
        let label = kit::text_grow(tree, format!("{}::Hex", kind.color()), &hex, 11.0, if active { pk::TEXT } else { pk::MUTED }, FontKind::Mono);
        tree.add_child(control, label);
        tree.add_child(row, control);
        if color_invalid {
            let channels = ["R", "G", "B", "A"].into_iter().zip(color).filter_map(|(name, value)| (!channel_valid(value)).then_some(name)).collect::<Vec<_>>().join(", ");
            crate::canvas_binding_ui::wrapped_label(tree, section, &format!("{}::Error", kind.color()), &format!("Enter finite Color {channels} from 0 to 1."), pk::ERR, wrap);
        }

        let values = tree.spawn(format!("{}::Geometry", kind.fold()), WidgetKind::Panel, UiStyle {
            direction: if kind == Kind::Shadow && width >= 420.0 { FlexDir::Row } else { FlexDir::Column },
            gap: 4.0, flex_shrink: 0.0, ..Default::default()
        });
        tree.add_child(section, values);
        for &field in Field::fields(kind) {
            let number = field.get(value);
            let draft = state.graphic_effects.draft.as_ref().filter(|draft| draft.current(state, &app.world));
            let text = draft.and_then(|draft| match &draft.mode {
                input::Mode::Number { field: current, text, .. } if *current == field => Some(text),
                _ => None,
            });
            let invalid = text.map_or_else(|| !field.valid(number), |text| !text.number().is_some_and(|value| field.valid(value)));
            let group = tree.spawn(format!("{}RowGroup", field.id()), WidgetKind::Panel, UiStyle {
                direction: FlexDir::Column, gap: 2.0, flex_grow: 1.0, flex_shrink: 0.0, ..Default::default()
            });
            tree.add_child(values, group);
            let row = crate::insp_widgets::prop_row(tree, group, &format!("{}::Row", field.id()), field.title());
            let input = field_box(tree, field.id(), active && state.hovered == field.id());
            focus(tree, input, state.canvas_controls.focus.as_deref() == Some(field.id()), invalid, !active);
            let saved = number.to_string();
            let label = kit::text_grow(tree, format!("{}::Value", field.id()), text.map_or(saved.as_str(), |text| text.value.as_str()), 12.0, if active { pk::TEXT } else { pk::MUTED }, FontKind::Mono);
            tree.add_child(input, label);
            tree.add_child(row, input);
            if invalid { crate::canvas_binding_ui::wrapped_label(tree, group, &format!("{}::Error", field.id()), field.error(), pk::ERR, if width >= 420.0 { (wrap - 4.0) * 0.5 } else { wrap }); }
        }
    }
}

pub(crate) fn hex(rgba: [f32; 4]) -> String {
    let [r, g, b, a] = rgba.map(|v| (v * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
}

pub(crate) fn picker_channel(tree: &mut UiTree, row: UiNodeId, state: &EditorState, channel: usize, value: f32) {
    let id = format!("CgeColorChannel{channel}");
    let (selected, edited) = state.graphic_effects.draft.as_ref().map_or((false, None), |draft| match &draft.mode {
        input::Mode::Color { channel: current, text } if *current == channel => (true, text.as_ref()),
        _ => (false, None),
    });
    let invalid = edited.is_some_and(|text| !text.number().is_some_and(channel_valid));
    let input = field_box(tree, &id, state.hovered == id);
    focus(tree, input, selected, invalid, false);
    let saved = format!("{value:.3}");
    let label = kit::text_grow(tree, format!("{id}::Value"), edited.map_or(saved.as_str(), |text| text.value.as_str()), 11.0, pk::TEXT, FontKind::Mono);
    tree.add_child(input, label);
    tree.add_child(row, input);
}

pub(crate) fn picker_footer(tree: &mut UiTree, pop: UiNodeId, state: &EditorState, width: f32) {
    let draft = state.graphic_effects.draft.as_ref();
    let invalid = draft.is_some_and(|draft| draft.invalid() || !draft.value.color().into_iter().all(channel_valid));
    if invalid {
        let channel = draft.and_then(|draft| match draft.mode {
            input::Mode::Color { channel, .. } if draft.invalid() => Some(["R", "G", "B", "A"][channel]),
            _ => None,
        }).unwrap_or("RGBA");
        crate::canvas_binding_ui::wrapped_label(tree, pop, "CgeColor::Error", &format!("Enter finite Color {channel} from 0 to 1."), pk::ERR, width - 24.0);
    }
    let row = kit::row(tree, "CgeColor::Actions", 24.0, 6.0, [0.0, 0.0]);
    let ok = button(tree, state, "CgeColorApply", "Apply", 76.0, invalid);
    let cancel = button(tree, state, "CgeColorCancel", "Cancel", 76.0, false);
    if let Some(input::Mode::Color { channel, .. }) = draft.map(|draft| &draft.mode) {
        focus(tree, ok, *channel == 4, false, invalid);
        focus(tree, cancel, *channel == 5, false, false);
    }
    tree.add_child(row, ok);
    tree.add_child(row, cancel);
    tree.add_child(pop, row);
}
