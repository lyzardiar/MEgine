//! Scrollbar author fields, reference slots and effective frame readouts.

use crate::insp_widgets::{self as widgets, picker_field};
use crate::inspector_canvas_control_actions as shared;
use crate::inspector_canvas_controls::{AMBER, Form, middle_ellipsis, wrap_caption};
use crate::inspector_standard_control_actions as actions;
use crate::kit;
use crate::state::{EditorState, OpenMenu};
use crate::theme_ext::pk;
use me_ecs::{Entity, World};
use me_scene::{CanvasBindingError as Error, CanvasBindingSlot as Slot, RuntimeCanvasEntityBinding as Binding, ScrollbarAxis, UiScrollbar, resolve_scrollbar_scroll_rect};
use me_ui::{FontKind, UiNodeId, UiStyle, UiTree, WidgetKind};

mod readings;
#[cfg(test)]
mod tests;

pub(crate) const CHECK: &str = "Chk_ScrollbarHeaderInteractable";
const AXIS: &str = "Drop_ScrollbarAxis";
const VALUE: &str = "Input_ScrollbarValue";
const SIZE: &str = "Input_ScrollbarSize";

pub(super) fn editable(state: &EditorState, owner: Entity) -> bool {
    !state.is_playing && !state.is_paused && !state.locked_entities.contains(&owner.to_bits())
}

impl Form<'_> {
    pub(super) fn standard_scrollbar(&mut self, value: &UiScrollbar, editable: bool) {
        let row = self.row(AXIS, "Axis", 24.0, self.narrow());
        let axis = if value.axis == ScrollbarAxis::Horizontal { "Horizontal" } else { "Vertical" };
        pick(self, row, AXIS, axis, editable, false);
        let handle = reference(self, Slot::ScrollbarHandle, "Handle", editable);
        let target = reference(self, Slot::ScrollbarScrollRect, "ScrollRect", editable);
        values(self, value, handle, target, editable);
    }
}

fn reference(form: &mut Form<'_>, slot: Slot, name: &str, editable: bool) -> Result<Entity, Error> {
    let &(_, id, locate, clear) = actions::SLOTS.iter().find(|(kind, ..)| *kind == slot).unwrap();
    let world = &form.app.world;
    let binding = slot.binding(world, form.e).unwrap_or_default();
    let target = binding.resolve(world);
    let result = slot.resolve(world, form.e);
    let value = match (result, target) {
        (Err(Error::Missing(stable_id)), _) => format!("Missing(#{stable_id})"),
        (_, Some(target)) => reference_path(world, target, binding),
        _ if slot == Slot::ScrollbarHandle => "No handle".into(),
        _ => "None · Independent".into(),
    };
    let inner = form.inner_width();
    let narrow = form.narrow();
    let tree = &mut form.tree;
    let group = tree.spawn(format!("{id}::Group"), WidgetKind::Panel, UiStyle { gap: 0.0, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(form.body, group);
    let row = kit::row(tree, format!("{id}::PickRow"), 24.0, 4.0, [0.0; 2]);
    let label = kit::text(tree, format!("{id}::Label"), name, 11.0, pk::MUTED, FontKind::Sans, if narrow { None } else { Some((inner - 4.0) * 0.38) });
    tree.set_style(label, UiStyle { height: Some(16.0), ..tree.get(label).unwrap().style });
    if narrow {
        tree.add_child(group, label);
        spacer(tree, group, id, "PickGap", 2.0);
    } else { tree.add_child(row, label); }
    tree.add_child(group, row);
    let available = if narrow { inner } else { (inner - 4.0) * 0.62 };
    let display = middle_ellipsis(&value, (available - 35.0).max(0.0));
    pick(form, row, id, &display, editable, target.is_some() && result.is_err() || matches!(result, Err(Error::Missing(_))));

    let tree = &mut form.tree;
    spacer(tree, group, id, "ActionGap", 4.0);
    let actions = kit::row(tree, format!("{id}::Actions"), 24.0, 4.0, [0.0; 2]);
    tree.add_child(group, actions);
    for (action, label, enabled) in [(locate, "Locate", target.is_some()), (clear, "Clear", editable && binding != Binding::Unassigned)] {
        let button = kit::text_btn(tree, form.state, action, None, label, false, 24.0, true, false, if enabled { pk::TEXT } else { pk::MUTED });
        tree.set_style(button, UiStyle { width: Some(0.0), flex_grow: 1.0, ..tree.get(button).unwrap().style });
        outline(tree, form.state, button, action, enabled);
        if !enabled { disable(tree, button); }
        tree.add_child(actions, button);
    }
    let rejected = actions::scrollbar_rejected_pick(form.state, form.e, slot);
    if let Some(message) = actions::scrollbar_binding_issue(world, form.e, slot) {
        spacer(tree, group, id, "IssueGap", 4.0);
        let text = if let Some(id) = binding_id(binding).filter(|_| target.is_some()) { format!("{message} (#{id})") } else { message };
        diagnostic(tree, group, &format!("{id}::Diagnostic"), &text, inner);
    }
    if let Some(rejected) = rejected {
        spacer(tree, group, id, "RejectedGap", 4.0);
        diagnostic(tree, group, &format!("{id}::Rejected"), rejected, inner);
    }
    result
}

fn values(form: &mut Form<'_>, value: &UiScrollbar, handle: Result<Entity, Error>, target: Result<Entity, Error>, editable: bool) {
    let independent = value.scroll_rect == Binding::Unassigned;
    let available = handle.is_ok() && (independent || target.is_ok());
    let mode = if !available { "Unavailable" } else if independent { "Independent" } else { "Bound" };
    form.caption("Scrollbar::Mode", mode, if available { pk::HI } else { AMBER });
    if independent {
        let (value, size) = value.effective_values();
        for (id, title, number) in [(VALUE, "Value", value), (SIZE, "Size", size)] {
            let row = form.row(id, title, 24.0, form.narrow());
            let stored = widgets::fmt_num(number);
            form.field_box(row, id, "", None, (!editable).then_some(stored.as_str()), 24.0);
            if !editable && let Some(&field) = form.tree.get(row).and_then(|node| node.children.last()) { disable(form.tree, field); }
        }
        if available && size == 1.0 { form.caption("Scrollbar::NoTravel", "No travel · Size is 100%", pk::MUTED); }
    } else {
        let world = &form.app.world;
        let readout = if available { resolve_scrollbar_scroll_rect(world, form.e).ok().flatten().and_then(|target| readings::effective(world, form.e, value.axis, target)) } else { None };
        let progress = readout.map(|reading| percent(reading.progress));
        let size = readout.map(|reading| percent(reading.size));
        let overflow = readout.map(|reading| format!("{} px", widgets::fmt_num(reading.overflow)));
        for (id, label, entry) in [("Progress", "Progress", progress), ("HandleSize", "Handle Size", size), ("Overflow", "Overflow", overflow)] {
            form.caption(&format!("Scrollbar::{id}"), &format!("{label} {}", entry.as_deref().unwrap_or("—")), pk::MUTED);
        }
        if readout.is_some_and(|reading| reading.overflow == 0.0) { form.caption("Scrollbar::NoOverflow", "No overflow · Content fits", pk::MUTED); }
    }
    if !value.interactable { form.caption("Scrollbar::Disabled", "Disabled · Interactable off", pk::MUTED); }
}

fn percent(value: f32) -> String { format!("{}%", widgets::fmt_num(value * 100.0)) }

fn pick(form: &mut Form<'_>, row: UiNodeId, id: &str, value: &str, editable: bool, broken: bool) {
    let open = editable && form.state.open_menu == OpenMenu::CanvasPicker && form.state.canvas_picker.as_deref() == Some(id);
    let field = picker_field(form.tree, form.state, id, None, value, open);
    let node = form.tree.get_mut(field).unwrap();
    node.style.clip_children = true;
    if broken { node.style.border_color = AMBER; }
    let label = node.children[0];
    if let WidgetKind::Label { font_size, .. } = &mut form.tree.get_mut(label).unwrap().kind { *font_size = 11.0; }
    outline(form.tree, form.state, field, id, editable);
    if !editable { disable(form.tree, field); }
    form.tree.add_child(row, field);
}

fn outline(tree: &mut UiTree, state: &EditorState, node: UiNodeId, id: &str, enabled: bool) {
    if enabled && state.canvas_controls.focus.as_deref() == Some(id) { tree.get_mut(node).unwrap().style.border_color = pk::PINK; }
}

pub(super) fn disable(tree: &mut UiTree, id: UiNodeId) {
    let node = tree.get_mut(id).unwrap();
    node.kind = WidgetKind::Panel;
    node.style.hit_test_transparent = true;
    let children = node.children.clone();
    for child in children { tree.get_mut(child).unwrap().style.text_color = pk::MUTED; }
}

fn spacer(tree: &mut UiTree, parent: UiNodeId, id: &str, name: &str, height: f32) {
    let gap = tree.spawn(format!("{id}::{name}"), WidgetKind::Panel, UiStyle { height: Some(height), flex_shrink: 0.0, hit_test_transparent: true, ..Default::default() });
    tree.add_child(parent, gap);
}

fn diagnostic(tree: &mut UiTree, group: UiNodeId, id: &str, message: &str, width: f32) {
    let wrapped = wrap(message, (width - 8.0).max(12.0));
    let label = kit::text(tree, id, &wrapped, 11.0, AMBER, FontKind::Sans, None);
    tree.set_style(label, UiStyle { width: None, height: Some(wrapped.lines().count() as f32 * 16.0), ellipsis: false, ..tree.get(label).unwrap().style });
    tree.add_child(group, label);
}

pub(crate) fn wrap(text: &str, width: f32) -> String {
    let mut lines = Vec::new();
    let measure = |line: &str| kit::measure(line, 11.0, FontKind::Sans);
    for line in wrap_caption(text, width).split('\n') {
        if measure(line) <= width { lines.push(line.to_owned()); continue; }
        let mut part = String::new();
        for ch in line.chars() {
            part.push(ch);
            if part.len() > ch.len_utf8() && measure(&part) > width {
                part.pop();
                lines.push(std::mem::take(&mut part));
                part.push(ch);
            }
        }
        lines.push(part);
    }
    lines.join("\n")
}

fn binding_id(binding: Binding) -> Option<u64> {
    match binding { Binding::Entity { stable_id, .. } | Binding::Missing(stable_id) => Some(stable_id), Binding::Unassigned => None }
}

fn reference_path(world: &World, target: Entity, binding: Binding) -> String {
    let full = shared::path(world, target);
    full.rsplit_once(" #").zip(binding_id(binding)).map_or_else(|| full.clone(), |((path, _), id)| format!("{path} #{id}"))
}

pub(crate) fn reference_tip(world: &World, owner: Entity, id: &str) -> Option<String> {
    let slot = actions::SLOTS.iter().find(|(slot, field, _, _)| matches!(slot, Slot::ScrollbarHandle | Slot::ScrollbarScrollRect) && *field == id)?.0;
    let binding = slot.binding(world, owner)?;
    Some(reference_path(world, binding.resolve(world)?, binding))
}
