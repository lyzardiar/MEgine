//! Narrow Inspector layout for the group and its authored sources.

use super::{Field, SOLID, composite as ids, form::Form};
use crate::canvas_binding_ui::wrapped_label;
use crate::insp_widgets::{component_header_checkable, disable_checkbox};
use crate::kit;
use crate::theme_ext::pk;
use me_ecs::Entity;
use me_physics::{Collider2D, CompositeCollider2D, CompositeIssue2D, CompositeMember2D, CompositeMemberStatus2D, PhysicsWorld2D, RuntimeBodyBinding, TilemapCollider2D};
use me_ui::{FlexDir, UiNodeId, UiStyle, UiTree, WidgetKind, icons::lucide as ic};

pub(super) fn build(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity) {
    let world = &form.app.world;
    let frame = crate::composite_scene::frame(form.app, form.state);
    let physics = frame.as_deref();
    if let Some(group) = world.get::<CompositeCollider2D>(entity) { build_group(tree, form, parent, entity, *group, physics); }
    if world.get::<Collider2D>(entity).is_some() || world.get::<TilemapCollider2D>(entity).is_some() || world.get::<CompositeMember2D>(entity).is_some() {
        build_source(tree, form, parent, entity, physics);
    }
}

fn build_group(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity, group: CompositeCollider2D, physics: Option<&PhysicsWorld2D>) {
    let state = form.state;
    let playing = state.is_playing;
    let open = !state.canvas_fields_folded.contains(ids::FOLD);
    let menu = if playing { "" } else { ids::MENU };
    let enabled = component_header_checkable(tree, state, parent, ids::FOLD, ids::ENABLED, group.enabled, Some((ic::PACKAGE, SOLID)), "Composite Collider 2D", open, menu);
    if playing { disable_checkbox(tree, enabled); }
    if !open { return; }
    let body = form.section(tree, parent, "P2CompositeSection");
    let width = content_width(tree, body, form.width);
    form.number(tree, body, Field::CompositeFriction, "Friction");
    form.number(tree, body, Field::CompositeRestitution, "Restitution");
    display(tree, body, "P2CompositeMaskLabel", "Collision Mask", pk::TEXT, width);
    button(tree, form, body, ids::MASK, Some(ic::CHEVRON_DOWN), &super::popup::mask_label(group.collision_mask), !playing);

    let members = ids::members(&form.app.world, entity);
    let effective = members.iter().filter(|&&member| physics.and_then(|p| p.composite_member_status(member)) == Some(CompositeMemberStatus2D::Consumed { group: entity })).count();
    let (status, issue) = match physics.and_then(|p| p.composite_group_issue(entity)) {
        Some(CompositeIssue2D::Empty) => ("Empty · No eligible sources".into(), None),
        Some(issue) => {
            let status = match issue {
                CompositeIssue2D::DisabledGroup => "Disabled",
                CompositeIssue2D::InactiveGroup => "Inactive",
                CompositeIssue2D::BuildFailed(_) => "Build failed",
                _ => "Invalid group",
            };
            (status.into(), Some(ids::reason(&form.app.world, entity, issue)))
        }
        None if physics.and_then(|p| p.composite_snapshot(entity)).is_some() => (format!("Active · {effective} effective {}", if effective == 1 { "member" } else { "members" }), None),
        None => ("Awaiting physics synchronization".into(), None),
    };
    display(tree, body, ids::GROUP_STATUS, &status, pk::HI, width);
    if let Some(reason) = issue { display(tree, body, ids::GROUP_REASON, &reason, pk::MUTED, width); }
    display(tree, body, "P2CompositeMembers", &format!("Members · {}", members.len()), pk::TEXT, width);
    for member in members {
        let id = ids::stable_id(&form.app.world, member);
        let (status, reason) = ids::member_display(&form.app.world, physics, member);
        display(tree, body, &format!("P2CompositeMemberName_{id}"), &ids::entity_label(&form.app.world, member), pk::TEXT, width);
        display(tree, body, &format!("P2CompositeMemberStatus_{id}"), status, pk::HI, width);
        if let Some(reason) = reason { display(tree, body, &format!("P2CompositeMemberReason_{id}"), &reason, pk::MUTED, width); }
        button(tree, form, body, &format!("{}{id}", ids::LOCATE_MEMBER), Some(ic::CROSSHAIR), "Locate Member", true);
    }
    button(tree, form, body, ids::MEMBERS, Some(ic::LIST), "Select Members…", !playing);
    show_error(tree, form, body, entity, width);
}

fn build_source(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity, physics: Option<&PhysicsWorld2D>) {
    let divider = kit::hline(tree, "P2CompositeSource::divider");
    tree.get_mut(divider).unwrap().style.hit_test_transparent = true;
    tree.add_child(parent, divider);
    let body = form.section(tree, parent, "P2CompositeSourceSection");
    let width = content_width(tree, body, form.width);
    let world = &form.app.world;
    let authored = ids::binding(world, entity);
    let group = ids::resolve_group(world, authored);
    let value = match authored {
        RuntimeBodyBinding::Unassigned => "Unassigned".into(),
        RuntimeBodyBinding::Entity { stable_id, .. } | RuntimeBodyBinding::Missing(stable_id) => group.map_or_else(|| format!("Missing · #{stable_id}"), |group| ids::entity_label(world, group)),
    };
    let (status, reason) = ids::member_display(world, physics, entity);
    let editable = !form.state.is_playing;
    display(tree, body, "P2CompositeGroupLabel", "Composite Group", pk::TEXT, width);
    display(tree, body, ids::REFERENCE, &value, pk::HI, width);
    display(tree, body, ids::SOURCE_STATUS, status, pk::HI, width);
    if let Some(reason) = reason { display(tree, body, ids::SOURCE_REASON, &reason, pk::MUTED, width); }
    button(tree, form, body, ids::LOCATE, Some(ic::CROSSHAIR), "Locate Group", group.is_some());
    button(tree, form, body, ids::CHANGE, Some(ic::CHEVRON_DOWN), "Change Group…", editable);
    button(tree, form, body, ids::CLEAR, Some(ic::X), "Clear Group", editable && authored != RuntimeBodyBinding::Unassigned);
    if editable && authored != RuntimeBodyBinding::Unassigned && form.state.selected == Some(entity) {
        let visible = crate::composite_scene::authored_source_visible(form.state, entity);
        button(tree, form, body, ids::AUTHOR_OUTLINE, Some(if visible { ic::CHECK } else { ic::SQUARE }), "Authored Source", true);
    }
    show_error(tree, form, body, entity, width);
}

fn show_error(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, entity: Entity, width: f32) {
    if let Some((_, error)) = form.state.physics_ui.composite_error.as_ref().filter(|(owner, _)| *owner == entity) {
        display(tree, parent, ids::ERROR, error, pk::ERR, width);
    }
}

fn content_width(tree: &UiTree, node: UiNodeId, width: f32) -> f32 {
    let style = tree.get(node).unwrap().style;
    let [left, _, right, _] = style.padding_sides();
    width.min(style.width.unwrap_or(width)) - left - right
}

pub(super) fn display(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, color: [f32; 4], width: f32) -> f32 {
    let block = tree.spawn(format!("{id}::display"), WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, gap: 0.0, padding: 0.0, flex_shrink: 0.0, hit_test_transparent: true, ..Default::default()
    });
    wrapped_label(tree, block, id, text, color, (width - 2.0).max(1.0));
    let mut height = 0.0;
    for child in tree.get(block).unwrap().children.clone() {
        let style = &mut tree.get_mut(child).unwrap().style;
        style.hit_test_transparent = true;
        height += style.height.unwrap_or_default();
    }
    tree.add_child(parent, block);
    height
}

fn button(tree: &mut UiTree, form: &Form<'_>, parent: UiNodeId, id: &str, icon: Option<char>, title: &str, enabled: bool) {
    let node = kit::text_btn(tree, form.state, id, icon, title, false, 24.0, true, false, if enabled { pk::TEXT } else { pk::MUTED });
    let style = tree.get(node).unwrap().style;
    tree.set_style(node, UiStyle { width: None, clip_children: true, hit_test_transparent: !enabled, fill_color: if enabled { style.fill_color } else { pk::CLEAR }, ..style });
    tree.add_child(parent, node);
}
