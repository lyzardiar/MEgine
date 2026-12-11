use super::{section, wrapped_label};
use crate::{insp_widgets as widgets, kit, nav_actions::link::{self, End, FOLD, MENU, input::{self, Group}, overlay}, nav_panel, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_scene::{NavMeshLink3D, NavMeshLinkStatus3D};
use me_ui::{Align, FlexDir, FontKind, UiNodeId, UiStyle, UiTree, icons::lucide as ic};

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, parent: UiNodeId, owner: Entity) {
    let Some(committed) = app.world.get::<NavMeshLink3D>(owner) else { return; };
    let link = state.nav.link.drag.as_ref().filter(|drag| drag.owner == owner && drag.valid(state, app)).map_or(committed, |drag| &drag.draft);
    let edit = link::editable(state, app, owner);
    let open = !state.canvas_fields_folded.contains(FOLD);
    let id = |name: &str| format!("{name}@{}", owner.to_bits());
    let toggle = id("NavLinkEnabledToggle");
    let check = widgets::component_header_checkable(tree, state, parent, FOLD, &toggle, link.enabled, None, "NavMesh Link 3D", open, MENU);
    let style = tree.get(check).unwrap().style;
    tree.set_style(check, UiStyle { width: Some(20.0), height: Some(20.0), ..style });
    nav_panel::gate(tree, check, edit);
    focus(tree, state, &toggle);
    focus(tree, state, FOLD);
    focus(tree, state, MENU);
    if !open { return; }
    let (body, width) = section(tree, parent, "NavLinkBody");
    let diag = overlay::diagnosis(app, state, owner);
    for end in End::BOTH {
        let prefix = format!("NavLink{}", end.name());
        wrapped_label(tree, body, &format!("{prefix}Title"), &format!("{} · Local (m)", end.name()), pk::TEXT, width - 20.0);
        let axes = if width < 300.0 { body } else {
            let row = kit::row(tree, format!("{prefix}Axes"), 24.0, 4.0, [0.0, 0.0]);
            tree.add_child(body, row);
            row
        };
        for (axis, value) in ["X", "Y", "Z"].into_iter().zip(end.point(link)) {
            field(tree, state, axes, &id(&format!("{prefix}_{axis}")), Some(axis), value, width, edit, false);
        }
        if let Some(diag) = diag {
            let text = if let Some(hit) = diag.projection(end) {
                format!("Projected · Island #{} · Poly #{}\nWorld (m) X {:.4}  Y {:.4}  Z {:.4}", hit.island_id, hit.poly_id, hit.position.x, hit.position.y, hit.position.z)
            } else { diag.feedback(end).into() };
            wrapped_label(tree, body, &format!("{prefix}Projection"), &text, if diag.failed(end) { pk::ERR } else { pk::MUTED }, width - 20.0);
        }
        let reason = link::mode_reason(state, app, owner, end, committed);
        let active = reason.is_empty() && state.nav.link.mode == Some((owner, end));
        let title = if active { format!("Finish Editing {}", end.name()) } else { format!("Edit {} in Scene", end.name()) };
        let button = id(&format!("NavLinkEdit{}", end.name()));
        nav_panel::button(tree, state, body, &button, &title, reason.is_empty(), active, pk::TEXT);
        focus(tree, state, &button);
        if !reason.is_empty() && edit { wrapped_label(tree, body, &format!("{prefix}Repair"), reason, pk::MUTED, width - 20.0); }
    }
    wrapped_label(tree, body, "NavLinkDirectionTitle", "Direction", pk::TEXT, width - 20.0);
    let direction = id("NavLinkDirection");
    nav_panel::button(tree, state, body, &direction, overlay::direction(link.bidirectional), edit, state.nav.link.direction.is_some(), pk::TEXT);
    focus(tree, state, &direction);
    if edit && let Some(highlight) = state.nav.link.direction.filter(|_| state.nav.link.focus.as_deref() == Some(&direction)) {
        for (name, both) in [("NavLinkOneWay", false), ("NavLinkBothWays", true)] {
            nav_panel::button(tree, state, body, &id(name), overlay::direction(both), true, highlight == both, pk::TEXT);
        }
    }
    wrapped_label(tree, body, "NavLinkCostTitle", "Cost Multiplier", pk::TEXT, width - 20.0);
    field(tree, state, body, &id("NavLinkCost"), None, link.cost_multiplier, width, edit, diag.is_some_and(|d| d.result.status == NavMeshLinkStatus3D::InvalidCost));
    if let Some((_, name, error)) = state.nav.link.error.as_ref().filter(|(entity, _, _)| *entity == owner) {
        let message = if state.nav.link.draft.is_some() { (*error).to_owned() } else { format!("Previous value restored · {error}") };
        wrapped_label(tree, body, &format!("{name}InputError"), &message, pk::ERR, width - 20.0);
    }
    if let Some(diag) = diag {
        let mut message = diag.message();
        if diag.preview { message.push_str(" · Preview"); }
        wrapped_label(tree, body, "NavLinkStatus", &message, diag.color(), width - 20.0);
        if diag.stale { wrapped_label(tree, body, "NavLinkStale", "Out of Date · Using last baked NavMesh", pk::WARN, width - 20.0); }
    }
}

#[allow(clippy::too_many_arguments)]
fn field(tree: &mut UiTree, state: &EditorState, parent: UiNodeId, id: &str, axis: Option<&str>, value: f32, width: f32, edit: bool, invalid: bool) {
    let row = if let Some(axis) = axis {
        let row = tree.spawn(format!("{id}::row"), me_ui::WidgetKind::Panel, UiStyle { direction: FlexDir::Row, gap: 4.0, height: Some(24.0),
            width: (width >= 300.0).then_some(0.0), flex_grow: if width >= 300.0 { 1.0 } else { 0.0 }, align_items: Some(Align::Center), ..Default::default() });
        let label = kit::text(tree, format!("{id}::axis"), axis, 12.0, pk::TEXT, FontKind::Sans, Some(14.0));
        tree.add_child(row, label);
        tree.add_child(parent, row);
        row
    } else { parent };
    let node = widgets::field_box(tree, id, edit && state.hovered == id);
    let name = id.split('@').next().unwrap_or(id);
    let error = state.nav.link.error.as_ref().is_some_and(|(_, field, _)| field == name);
    let style = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { width: axis.map(|_| 20.0), height: Some(24.0), flex_grow: if axis.is_some() { 1.0 } else { 0.0 },
        clip_children: true, border_color: if invalid || error { pk::ERR } else { style.border_color }, ..style });
    let text = input::numeric(name).and_then(|(group, axis)| {
        let draft = state.nav.link.draft.as_ref().filter(|draft| Some(draft.owner) == state.inspected_entity() && draft.group == group)?;
        let text = &draft.text[axis];
        let columns = (((if width >= 300.0 && matches!(group, Group::Endpoint(_)) { width / 3.0 } else { width }) - 47.0) / 7.0).max(4.0) as usize;
        if draft.axis != axis || state.nav.link.focus.as_deref() != Some(id) { return Some(text[..text.len().min(columns)].to_owned()); }
        let start = draft.caret.saturating_sub(columns.saturating_sub(1));
        let end = (start + columns.saturating_sub(1)).min(text.len());
        Some(format!("{}│{}", &text[start..draft.caret], &text[draft.caret..end]))
    }).unwrap_or_else(|| value.to_string());
    let label = kit::text(tree, format!("{id}::value"), &text, 12.0, if edit { pk::HI } else { pk::MUTED }, FontKind::Sans, None);
    tree.add_child(node, label);
    tree.add_child(row, node);
    nav_panel::gate(tree, node, edit);
    if edit { focus(tree, state, id); }
}

fn focus(tree: &mut UiTree, state: &EditorState, id: &str) {
    if state.nav.link.focus.as_deref() != Some(id) { return; }
    let Some(node) = tree.iter().find_map(|(node, widget)| (widget.name == id && !widget.style.hit_test_transparent).then_some(node)) else { return; };
    let style = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { border_color: pk::PINK, border_width: 1.0, ..style });
}
