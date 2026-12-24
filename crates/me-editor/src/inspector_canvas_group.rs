//! CanvasGroup authoring and inherited-state feedback in the native Inspector.

use crate::canvas_ops::rgba;
use crate::insp_widgets::{checkbox_box, compact_inspector_section, component_header, field_box, fmt_num, inspector_available_width, section_body};
use crate::inspector_canvas_group_actions as actions;
use crate::state::{EditorState, FocusedInput};
use crate::theme_ext::pk;
use crate::{canvas_binding_ui, canvas_nav_actions, kit};
use me_ecs::{Entity, World};
use me_scene::{ButtonClickBinding, CanvasGroup};
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

mod feedback;
#[cfg(test)]
mod tests;
pub(crate) use feedback::{IDENTITY, feedback};
use feedback::{Feedback, conditions, reduced};

const HINT: &str = "CanvasGroupEffectiveHint";
const BANNER: &str = "CanvasGroupInheritedBanner";

pub(crate) fn format_alpha(alpha: f32) -> String {
    let text = fmt_num(alpha);
    match text.split_once('.').map(|(_, fraction)| fraction.len()) {
        None => format!("{text}.00"),
        Some(1) => format!("{text}0"),
        _ => text,
    }
}

pub(crate) fn build(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, world: &World, entity: Entity) {
    let group = feedback(world, entity);
    let Some(local) = group.local else {
        if group.constrained() || group.anchor().is_some() { inherited(tree, state, parent, world, entity, &group); }
        return;
    };
    let open = !state.canvas_fields_folded.contains(actions::FOLD);
    let title = if local.ignore_parent_groups { "Canvas Group · Exempt" } else { "Canvas Group" };
    component_header(tree, state, parent, actions::FOLD, Some((ic::LAYERS, pk::IC_CANVAS)), title, open, Some((actions::MENU, ic::MORE_VERTICAL)));
    if !open { return; }
    let body = section_body(tree, "CanvasGroup::Body");
    tree.add_child(parent, body);
    let width = inspector_available_width(tree, body);
    compact_inspector_section(tree, body, width);
    let inner = inner_width(tree, body, width);
    if group.canvas.is_none() {
        caption(tree, body, actions::FOLD, "outside", "⚠ Outside active Canvas: Effective state stays identity", pk::WARN, inner);
        if !state.is_playing && crate::canvas_ops::canvas_ancestor(world, entity).is_none() {
            buttons(tree, state, body, &[("FixOrphanUiBtn", "Move Under Canvas".into())], width, inner);
        }
    }
    alpha_row(tree, state, body, entity, width, inner, local.alpha, crate::inspector_panel::prefab::field_overridden(world, entity, "ui_canvas_group.alpha"));
    for ((id, label), checked) in actions::CHECKS.into_iter().zip(["Interactable", "Blocks Raycasts", "Ignore Parent Groups"]).zip([local.interactable, local.blocks_raycasts, local.ignore_parent_groups]) {
        let row = kit::row(tree, format!("{id}::Row"), 22.0, 6.0, [0.0; 2]);
        check(tree, state, row, id, label, checked);
        tree.add_child(body, row);
    }
    let line = kit::hline(tree, "CanvasGroup::Divider");
    tree.set_style(line, UiStyle { corner_radius: 0.0, ..tree.get(line).unwrap().style });
    tree.add_child(body, line);
    let card = card(tree, body, HINT);
    state_feedback(tree, state, card, world, entity, &group, (width, inner), HINT);
}

fn inherited(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, world: &World, entity: Entity, group: &Feedback) {
    let body = section_body(tree, "CanvasGroupInherited::Body");
    tree.add_child(parent, body);
    let width = inspector_available_width(tree, body);
    compact_inspector_section(tree, body, width);
    let inner = inner_width(tree, body, width);
    let node = card(tree, body, BANNER);
    state_feedback(tree, state, node, world, entity, group, (width, inner), BANNER);
}

fn inner_width(tree: &UiTree, body: UiNodeId, width: f32) -> f32 {
    let [left, _, right, _] = tree.get(body).unwrap().style.padding_sides();
    (if width.is_finite() { width } else { 300.0 } - left - right).max(0.0)
}

fn card(tree: &mut UiTree, parent: UiNodeId, id: &str) -> UiNodeId {
    let card = tree.spawn(id, WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 4.0, flex_shrink: 0.0, corner_radius: 0.0, ..Default::default() });
    tree.add_child(parent, card);
    card
}

fn alpha_row(tree: &mut UiTree, state: &EditorState, body: UiNodeId, entity: Entity, width: f32, inner: f32, alpha: f32, overridden: bool) {
    let group = tree.spawn("CanvasGroupAlpha::group", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, gap: 5.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(body, group);
    let narrow = width < 260.0;
    let number_width = if narrow { 64.0 } else { 52.0 };
    let (label_width, track) = crate::inspector_style::slider_columns(width, inner, number_width, overridden);
    let row = kit::row(tree, "CanvasGroupAlpha::Row", 24.0, 4.0, [0.0; 2]);
    let label = if narrow { kit::text_grow(tree, "CanvasGroupAlpha::Label", "Alpha", 12.0, pk::TEXT, FontKind::Sans) }
        else { kit::text(tree, "CanvasGroupAlpha::Label", "Alpha", 12.0, pk::TEXT, FontKind::Sans, Some(label_width)) };
    tree.add_child(row, label);
    tree.add_child(group, row);
    if !narrow { slider(tree, row, track, alpha); }
    alpha_input(tree, state, row, entity, actions::ALPHA, alpha, number_width);
    if narrow { slider(tree, group, track, alpha); }
}

fn slider(tree: &mut UiTree, parent: UiNodeId, width: f32, alpha: f32) {
    let id = actions::SLIDER;
    let w = width.max(1.0);
    let slider = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle { width: Some(w), height: Some(18.0), flex_shrink: 0.0, corner_radius: 0.0, ..Default::default() });
    let handle = 6.0 + (w - 12.0).max(0.0) * alpha;
    for (name, bounds, fill_color, corner_radius) in [
        ("Track", [0.0, 7.0, w, 4.0], pk::INPUT_BORDER, 0.0),
        ("Fill", [0.0, 7.0, w * alpha, 4.0], pk::PINK, 0.0),
        ("Handle", [(handle - 6.0).max(0.0), 3.0, 12.0, 12.0], pk::HI, 6.0),
    ] {
        let [x, y, w, h] = bounds;
        let node = tree.spawn(format!("{id}::{name}"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([x, y]), width: Some(w), height: Some(h), fill_color, corner_radius, ..Default::default()
        });
        tree.add_child(slider, node);
    }
    tree.add_child(parent, slider);
}

fn alpha_input(tree: &mut UiTree, state: &EditorState, row: UiNodeId, entity: Entity, field: &str, value: f32, width: f32) {
    let id = format!("CanvasEdit_{field}");
    let active = state.focused_input == FocusedInput::InspectorCanvas && state.numeric_field.as_deref() == Some(field);
    let flash = state.canvas_controls.flash.as_ref().is_some_and(|(e, name, t)| *e == entity && name == field && t.elapsed().as_millis() < 200);
    let widget = field_box(tree, &id, state.hovered == id);
    let style = tree.get(widget).unwrap().style;
    tree.set_style(widget, UiStyle { width: Some(width), flex_grow: 0.0, flex_shrink: 0.0, clip_children: true,
        border_color: if flash || active && actions::alpha_draft(&state.numeric_draft).is_none() { pk::ERR } else if active { pk::PINK } else { style.border_color }, ..style });
    let child = if active {
        tree.spawn(format!("{id}::Draft"), WidgetKind::TextInput { value: state.numeric_draft.clone(), placeholder: String::new(),
            focused: true, ime_preedit: state.ime_preedit.clone() },
            UiStyle { flex_grow: 1.0, width: Some(0.0), height: Some(24.0), font_size: 12.0, text_color: pk::HI, ..Default::default() })
    } else { kit::text_grow(tree, format!("{id}::Value"), &format_alpha(value), 12.0, pk::HI, FontKind::Mono) };
    tree.add_child(widget, child);
    tree.add_child(row, widget);
}

fn check(tree: &mut UiTree, state: &EditorState, row: UiNodeId, id: &str, name: &str, checked: bool) {
    let widget = checkbox_box(tree, id, checked);
    tree.add_child(row, widget);
    crate::inspector_canvas_controls::highlight_check(tree, state, id);
    if !name.is_empty() {
        let label = kit::text_grow(tree, format!("{id}::Label"), name, 12.0, pk::TEXT, FontKind::Sans);
        tree.add_child(row, label);
    }
}

fn caption(tree: &mut UiTree, parent: UiNodeId, id: &str, child: &str, text: &str, color: [f32; 4], width: f32) {
    canvas_binding_ui::wrapped_label(tree, parent, &format!("{id}::{child}"), text, color, width);
}

fn source_name(world: &World, entity: Entity) -> String {
    let id = me_scene::scene_record_id(world, entity).unwrap_or_else(|| entity.to_bits());
    format!("'{}' (#{id})", canvas_nav_actions::name(world, entity))
}

fn state_feedback(tree: &mut UiTree, state: &EditorState, card: UiNodeId, world: &World, entity: Entity, group: &Feedback, (width, inner): (f32, f32), id: &str) {
    let effective = group.effective;
    let local = group.local.unwrap_or_default();
    let c = conditions(world, entity, group);
    if id == HINT && effective == IDENTITY && !local.ignore_parent_groups && c.clickable && c.focusable {
        caption(tree, card, id, "Summary", "✓ Effective: Alpha 1.00 · Visible · Clickable · Blocks · Focusable", pk::MUTED, inner);
        return;
    }
    let title = if id == BANNER {
        format!("Inherited Canvas Group State · via {}", group.ping().map_or_else(String::new, |e| source_name(world, e)))
    } else if local.ignore_parent_groups { "Effective State (Exempt Island Root)".into() }
    else if group.constrained() { "Effective State (Inherited from Parent Groups)".into() }
    else { "Effective State".into() };
    caption(tree, card, id, "Title", &title, if local.ignore_parent_groups { pk::OK } else { pk::IC_CANVAS }, inner);
    let a = effective.effective_alpha;
    let visible = if a == 0.0 { "Visible: No".into() } else { format!("Visible: {}", format_alpha(a)) };
    let visible_color = if a == 0.0 { pk::WARN } else if a < 1.0 { pk::INFO } else { pk::OK };
    let pass = !effective.effective_blocks_raycasts;
    let click = if c.clickable { ("Clickable: Yes", pk::OK) } else if pass && effective.effective_interactable && !c.own_off { ("Clickable: Pass", pk::INFO) } else { ("Clickable: No", pk::MUTED) };
    let block = if c.blocks && !effective.effective_interactable { ("Blocks: Shield", pk::WARN) }
        else if c.blocks { ("Blocks: Yes", pk::OK) } else if pass { ("Blocks: Pass", if effective.effective_interactable { pk::INFO } else { pk::MUTED }) }
        else { ("Blocks: Off", pk::MUTED) };
    let focus = if c.focusable { ("Focusable: Yes", pk::OK) } else { ("Focusable: No", pk::MUTED) };
    for (i, pair) in [[(visible.as_str(), visible_color), click], [block, focus]].into_iter().enumerate() {
        let row = kit::row(tree, format!("{id}::Capsules{i}"), 20.0, 8.0, [0.0; 2]);
        for (label, color) in pair {
            let node = kit::text_grow(tree, format!("{id}::{label}"), label, 10.5, color, FontKind::SansSemibold);
            tree.set_style(node, UiStyle { height: Some(20.0), text_align: TextAlign::Center, border_color: color,
                border_width: 1.0, corner_radius: 5.0, fill_color: [color[0] * 0.16, color[1] * 0.16, color[2] * 0.16, 1.0], ..tree.get(node).unwrap().style });
            tree.add_child(row, node);
        }
        tree.add_child(card, row);
    }
    for (i, text) in attribution(world, group, entity, &c).iter().enumerate() {
        caption(tree, card, id, &format!("Cause{i}"), text, pk::TEXT, inner);
    }
    let mut entries = Vec::new();
    if let Some(source) = group.ping() {
        entries.push((actions::PING, format!("Select '{}'", canvas_nav_actions::name(world, source))));
    }
    if !state.locked_entities.contains(&entity.to_bits()) {
        if group.local.is_none() && group.constrained() && !state.is_playing { entries.push((actions::ADD_EXEMPT, "Exempt This Node".into())); }
        if group.local.is_some() && group.constrained() { entries.push((actions::QUICK_EXEMPT, "Ignore Parent Groups".into())); }
        if group.local.is_some() && reduced(local) {
            entries.push((actions::RESTORE, if local.ignore_parent_groups && local.interactable && local.blocks_raycasts { "Restore Full Alpha (1.00)".into() }
                else { "Restore Full Visibility & Input".into() }));
        }
    }
    buttons(tree, state, card, &entries, width, inner);
}

fn attribution(world: &World, group: &Feedback, entity: Entity, c: &feedback::Conditions) -> Vec<String> {
    let local = group.local.unwrap_or_default();
    let mut lines = Vec::new();
    if let Some(anchor) = group.anchor() { lines.push(format!("Anchored at exempt group {}", source_name(world, anchor))); }
    if local.ignore_parent_groups {
        lines.push(group.ignored.map_or_else(|| "Anchors own subtree with local values.".into(),
            |e| format!("Ignores {}; anchors own subtree with local values.", source_name(world, e))));
    }
    let effective = group.effective;
    if group.canvas.is_some() && effective.effective_alpha < 1.0 {
        let alpha = |value| format_alpha(value);
        let mut terms: Vec<_> = group.ancestors.iter().rev().filter(|(_, g)| g.alpha < 1.0)
            .map(|(e, g)| format!("{} ({})", alpha(g.alpha), source_name(world, *e))).collect();
        if group.local.is_some() { terms.insert(0, format!("{} (local)", alpha(local.alpha))); }
        lines.push(format!("Alpha: {} = {}", terms.join(" × "), alpha(effective.effective_alpha)));
    }
    if !local.interactable { lines.push("Interactable: Off (this Canvas Group)".into()); }
    if let Some(source) = group.source(|g| !g.interactable) {
        let source = source_name(world, source);
        if feedback::own_interactable(world, entity) == Some(true) {
            lines.push(format!("Local Interactable is On, but overridden to Disabled by {source}"));
        } else { lines.push(format!("Interactable: Off — gated by {source}")); }
    }
    if c.own_off { lines.push("Local Interactable is Off".into()); }
    if !local.blocks_raycasts { lines.push("Blocks Raycasts: Off (this Canvas Group)".into()); }
    if let Some(source) = group.source(|g| !g.blocks_raycasts) {
        lines.push(format!("Blocks Raycasts: Off — pass-through via {}", source_name(world, source)));
    }
    if c.ray_off { lines.push(if c.blocks { "Clickable: No (Local Raycast=Off)" } else { "Blocks: Off (Local Raycast=Off)" }.into()); }
    if c.pointer_clipped { lines.push("Clickable: No (Clipped)".into()); }
    if c.nav_muted { lines.push("Focusable: No (Nav Muted)".into()); }
    lines
}

fn buttons(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, entries: &[(&str, String)], width: f32, inner: f32) {
    let columns = if width < 310.0 { 1 } else { 2 };
    for pair in entries.chunks(columns) {
        let row = tree.spawn(format!("{}::Buttons", pair[0].0), WidgetKind::Panel, UiStyle { direction: FlexDir::Row, gap: 6.0, flex_shrink: 0.0, ..Default::default() });
        let available = (inner - 6.0 * (pair.len() - 1) as f32) / pair.len() as f32;
        for (id, label) in pair {
            let button = tree.spawn(*id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle {
                direction: FlexDir::Column, width: Some(0.0), flex_grow: 1.0, justify: Some(Align::Center),
                pad: Some([5.0, 2.0, 5.0, 2.0]), corner_radius: 4.0, border_width: 1.0, border_color: pk::INPUT_BORDER,
                fill_color: if state.hovered == *id { pk::HOVER } else { pk::INPUT }, ..Default::default()
            });
            caption(tree, button, id, "lbl", label, pk::TEXT, (available - 10.0).max(12.0));
            if tree.get(button).unwrap().children.len() == 1 {
                tree.set_style(button, UiStyle { height: Some(24.0), ..tree.get(button).unwrap().style });
            }
            tree.add_child(row, button);
        }
        tree.add_child(parent, row);
    }
}

pub(crate) fn button_binding(tree: &mut UiTree, state: &EditorState, body: UiNodeId, world: &World, entity: Entity, binding: &ButtonClickBinding) {
    let ButtonClickBinding::SetCanvasGroupState { target_name, alpha, interactable, blocks_raycasts, ignore_parent_groups } = binding else { return; };
    crate::inspector_2d::field(tree, state, body, "ActionTarget", "Target Entity", target_name, 24.0);
    let width = inspector_available_width(tree, body);
    if me_scene::resolve_canvas_group_target(world, target_name).is_none() {
        caption(tree, body, "ActionCgTarget", "Warning", &format!("⚠ Target '{target_name}' has no CanvasGroup (no-op at runtime)"), pk::WARN, inner_width(tree, body, width));
    }
    let row = kit::row(tree, "ActionCgAlpha::Row", 24.0, 6.0, [0.0; 2]);
    check(tree, state, row, actions::OVERRIDE_ALPHA, "Set Alpha", alpha.is_some());
    if let Some(alpha) = alpha { alpha_input(tree, state, row, entity, actions::ACTION_ALPHA, *alpha, if width < 260.0 { 64.0 } else { 52.0 }); }
    tree.add_child(body, row);
    for ((enable, value, label), option) in actions::BOOLS.into_iter().zip([interactable, blocks_raycasts, ignore_parent_groups]) {
        let row = kit::row(tree, format!("{enable}::Row"), 24.0, 6.0, [0.0; 2]);
        check(tree, state, row, enable, label, option.is_some());
        if let Some(checked) = option { check(tree, state, row, value, "", *checked); }
        tree.add_child(body, row);
    }
}

pub(crate) fn hierarchy_badge(group: CanvasGroup, narrow: bool) -> (String, [u32; 3]) {
    let group = group.normalized();
    let (label, colors) = if group.ignore_parent_groups {
        (if narrow { "CG↑" } else { "Group↑" }.into(), [0x193226FF, 0x3FB950FF, 0x7EE787FF])
    } else if !group.blocks_raycasts || group.alpha == 0.0 && group.interactable {
        (if narrow { "CG∅" } else if !group.blocks_raycasts { "Group·Pass" } else { "Group·0%" }.into(), [0x23272EFF, 0x4B5263FF, 0x7F8796FF])
    } else if !group.interactable {
        (if narrow { "CG!" } else { "Group·Shield" }.into(), [0x3B2E1AFF, 0xD29922FF, 0xF2CC60FF])
    } else {
        (if narrow { "CG".into() } else if group.alpha < 1.0 { format!("Group·{:.0}%", group.alpha * 100.0) } else { "Group".into() }, [0x1A2E44FF, 0x38BDF8FF, 0x79C0FFFF])
    };
    (label, colors)
}

pub(crate) fn scene_tag(tree: &mut UiTree, parent: UiNodeId, group: &Feedback, [x, y]: [f32; 2], viewport: me_ui::UiRect) {
    let e = group.effective;
    let exempt = group.local.is_some_and(|g| g.ignore_parent_groups);
    if group.canvas.is_none() || e == IDENTITY && !exempt { return; }
    let gate = if exempt { "Exempt" } else if !e.effective_blocks_raycasts { "Pass" }
        else if !e.effective_interactable { "Shield" } else { "Clickable · Blocks" };
    let label = format!("α={} · {gate}", format_alpha(e.effective_alpha));
    let width = (kit::measure(&label, 10.5, FontKind::Mono) + 10.0).min(viewport.width);
    let tag = kit::text(tree, "scene_view::cg_tag", &label, 10.5, if exempt { pk::OK } else { pk::RECT_OUTLINE }, FontKind::Mono, Some(width));
    tree.set_style(tag, UiStyle { absolute_pos: Some([x.clamp(0.0, (viewport.width - width).max(0.0)), (y - 18.0).clamp(0.0, (viewport.height - 16.0).max(0.0))]),
        height: Some(16.0), text_align: TextAlign::Center, overlay: true, fill_color: rgba(0x23272EFF), corner_radius: 3.0, ..tree.get(tag).unwrap().style });
    tree.add_child(parent, tag);
}
