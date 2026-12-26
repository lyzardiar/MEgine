use crate::canvas_ops::{canvas_ancestor, order_key, rgba};
use crate::inspector_virtual_list_actions::{SCROLL, TEMPLATE, content, descendant, scroll_owner};
use crate::kit;
use me_ecs::{Entity, World};
use me_scene::{CanvasBindingError as Error, CanvasBindingSlot as Slot, CanvasEntityBinding, SceneName, ScrollRect, TransientSceneEntity, UiCanvas, UiText, UiVirtualList, VirtualListRuntimeData};
use me_ui::virtual_list_math::{VirtualListMetrics, VirtualListPadding};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree};
use std::collections::HashSet;

const CREATE_TEMPLATE: (&str, &str) = ("Btn_VListCreateTemplate", "+ Create Default Row Template");
const PICK_TEMPLATE: (&str, &str) = ("Btn_VListPickTemplate", "Pick Existing / Prefab…");
const ADD_SCROLL: (&str, &str) = ("Btn_VListAddScrollRect", "+ Add Scroll Rect");
const SELF_SCROLL: (&str, &str) = ("Btn_VListUseSelfScroll", "Use Self Scroll Rect");

pub(crate) struct Issue { pub slot: &'static str, pub message: String, pub warning: bool, pub actions: &'static [(&'static str, &'static str)] }

fn issue(slot: &'static str, message: impl Into<String>, warning: bool, actions: &'static [(&'static str, &'static str)]) -> Issue {
    Issue { slot, message: message.into(), warning, actions }
}

fn entities(world: &World) -> impl Iterator<Item = Entity> + '_ { world.archetypes().iter().flat_map(|a| a.entities()).map(|e| e.id()) }

pub(crate) fn templates(world: &World) -> HashSet<Entity> {
    let Some(component) = world.component_id::<UiVirtualList>() else { return HashSet::new(); };
    world.archetypes().iter().filter(|a| a.contains(component)).flat_map(|a| a.entities()).filter_map(|entity| {
        let owner = entity.id();
        let target = world.get::<UiVirtualList>(owner)?.row_template.resolve(world)?;
        let canvas = canvas_ancestor(world, owner)?;
        (canvas_ancestor(world, target) == Some(canvas)).then_some(target)
    }).collect()
}

pub(crate) fn hover_tip(world: &World, state: &crate::state::EditorState, id: &str) -> Option<String> {
    if id == ADD_SCROLL.0 { return Some("Add a Scroll Rect with new Viewport and Content objects.".into()); }
    if let Some(row) = id.strip_prefix("EntityRow_") {
        let owner = Entity::try_from_bits(row.split("::").next()?.parse().ok()?)?;
        let list = world.get::<UiVirtualList>(owner)?;
        return list.enabled.then(|| diagnose(world, owner, list).map(|issue| issue.message)).flatten();
    }
    let slot = crate::inspector_virtual_list_actions::slot(id)?;
    let owner = state.inspected_entity()?;
    if let Some(target) = state.hier_drag_entity {
        return slot.validate_target(world, owner, target).err().map(|issue| format!("Invalid Virtual List reference · {issue:?}"));
    }
    diagnose(world, owner, world.get::<UiVirtualList>(owner)?).filter(|issue| issue.slot == id).map(|issue| issue.message)
}

pub(crate) fn primary_owner(world: &World, owner: Entity, list: &UiVirtualList) -> Option<Entity> {
    let scroll = scroll_owner(world, owner, list)?;
    let wanted_content = content(world, owner, list)?;
    let path = |e| {
        let mut path = Vec::new();
        let mut current = e;
        for _ in 0..world.entities().len() {
            path.push(order_key(world, current));
            let Some(parent) = world.get::<me_ecs::ParentEntity>(current) else { break };
            current = parent.0;
        }
        path.reverse();
        path
    };
    entities(world).filter(|&e| e != owner && world.get::<UiVirtualList>(e).is_some_and(|other| other.enabled)
        && me_scene::resolve_virtual_list(world, e).is_ok_and(|other| (other.scroll_rect == scroll && other.content == wanted_content) || descendant(world, owner, other.content) || descendant(world, scroll, other.content) || descendant(world, wanted_content, other.content)))
        .min_by_key(|&e| path(e))
}

pub(crate) fn template_details(world: &World, root: Entity) -> (usize, Option<Entity>) {
    let mut count = 0;
    let mut offender = None;
    for entity in entities(world).filter(|&e| world.get::<TransientSceneEntity>(e).is_none() && descendant(world, e, root)) {
        count += 1;
        if offender.is_none() && (world.get::<UiCanvas>(entity).is_some() || world.get::<UiVirtualList>(entity).is_some() || count == 129) { offender = Some(entity); }
    }
    (count, offender)
}

pub(crate) fn text_targets(world: &World, root: Entity) -> Vec<(Entity, String)> {
    // Existing scenes can bind the template root by name as well as its children.
    let mut targets: Vec<_> = entities(world).filter(|&e| world.get::<TransientSceneEntity>(e).is_none()
        && world.get::<UiText>(e).is_some() && descendant(world, e, root))
        .filter_map(|e| Some((e, world.get::<SceneName>(e)?.0.clone()))).collect();
    targets.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.to_bits().cmp(&b.0.to_bits())));
    targets
}

pub(crate) fn text_target_count(targets: &[(Entity, String)], name: &str) -> usize {
    targets.iter().filter(|(_, candidate)| candidate == name).count()
}

pub(crate) fn viewport(world: &World, owner: Entity, list: &UiVirtualList) -> Option<Entity> {
    world.get::<ScrollRect>(scroll_owner(world, owner, list)?)?.viewport.resolve(world)
}

pub(crate) fn diagnose(world: &World, owner: Entity, list: &UiVirtualList) -> Option<Issue> {
    let (slot, reason) = me_scene::resolve_virtual_list(world, owner).err()?;
    if let CanvasEntityBinding::Missing(id) = list.scroll_rect.status(world) {
        return Some(issue(SCROLL, format!("Missing (#{id}). Press Ctrl+Z to restore deleted entity."), false, &[SELF_SCROLL, ADD_SCROLL]));
    }
    let scroll = scroll_owner(world, owner, list);
    let viewport = viewport(world, owner, list);
    let content = content(world, owner, list);
    if let Some(scroll_rect) = scroll.and_then(|e| world.get::<ScrollRect>(e)) {
        for (name, binding) in [("Viewport", scroll_rect.viewport), ("Content", scroll_rect.content)] {
            if let CanvasEntityBinding::Missing(id) = binding.status(world) {
                return Some(issue(SCROLL, format!("{name} Missing (#{id}). Press Ctrl+Z to restore deleted entity."), false, &[ADD_SCROLL]));
            }
        }
    }
    if reason == Error::ContentLayoutConflict {
        return Some(issue(SCROLL, "ContentLayoutConflict · Content layout is driven by Virtual List", false, &[("Btn_VListDisableContentLayout", "Disable Conflicting Layout on Content")]));
    }
    if reason == Error::NestingConflict {
        return Some(issue(SCROLL, "NestingConflict · Scroll Rect or Content is already managed by another list", false,
            &[("Btn_VListSelectPrimaryOwner", "Select Primary Owner"), ("Btn_VListDisableDuplicate", "Disable Duplicate")]));
    }
    if slot == Slot::VirtualListScrollRect {
        return Some(issue(SCROLL, format!("ScrollRectInvalid · {reason:?}"), false, &[ADD_SCROLL]));
    }
    let template = match list.row_template.status(world) {
        CanvasEntityBinding::Unassigned => return Some(issue(TEMPLATE, "RowTemplateUnassigned · Select or create a row template", true, &[CREATE_TEMPLATE, PICK_TEMPLATE])),
        CanvasEntityBinding::Missing(id) => return Some(issue(TEMPLATE, format!("Missing (#{id}). Press Ctrl+Z to restore deleted entity."), false, &[CREATE_TEMPLATE, PICK_TEMPLATE])),
        CanvasEntityBinding::Entity(_) => list.row_template.resolve(world)?,
    };
    let contains_required = [Some(owner), scroll, viewport, content].into_iter().flatten().any(|e| descendant(world, e, template));
    if contains_required || content.is_some_and(|c| descendant(world, template, c)) {
        const UNBIND: (&str, &str) = ("Btn_VListClearTemplate", "Unbind");
        let buttons: &'static [_] = if contains_required { &[UNBIND] } else { &[("Btn_VListMoveTplOut", "Move Template Under List Root"), UNBIND] };
        return Some(issue(TEMPLATE, "TemplateCycleOrInsideContent · Place Row Template outside Content", false, buttons));
    }
    let (count, offender) = template_details(world, template);
    let message = if count > 128 { format!("TemplateTooComplex · {count} of 128 permitted nodes") }
        else if let Some(offender) = offender { format!("NestedVirtualList · {}", world.get::<SceneName>(offender).map_or("Entity", |name| &name.0)) }
        else { format!("Row Template Invalid · {reason:?}") };
    Some(issue(TEMPLATE, message, false, &[("Btn_VListSelectOffendingNode", "Select Offending Node"), PICK_TEMPLATE]))
}

pub(crate) fn effective_count(world: &World, owner: Entity, value: &UiVirtualList) -> usize {
    world.get::<VirtualListRuntimeData>(owner).map_or(value.item_count as usize, |data| data.items.len())
}

pub(crate) fn metrics(value: &UiVirtualList, count: usize) -> VirtualListMetrics {
    let p = value.padding;
    VirtualListMetrics::new(count, value.row_height, value.row_spacing, VirtualListPadding { left: p.left, right: p.right, top: p.top, bottom: p.bottom }, value.overscan_rows, value.max_pool_extra)
}

type Badge = (&'static str, f32, [u32; 3]);

fn list_badge(world: &World, e: Entity, active: bool, narrow: bool) -> Option<Badge> {
    let list = world.get::<UiVirtualList>(e)?;
    if !active || !list.enabled { return Some((if narrow { "VL" } else { "VList" }, if narrow { 20.0 } else { 38.0 }, [0x23272E, 0x4B5263, 0x7F8796])); }
    if diagnose(world, e, list).is_some() { return Some((if narrow { "!VL" } else { "!VList" }, if narrow { 26.0 } else { 44.0 }, [0x3B2E1A, 0xD29922, 0xF2CC60])); }
    if effective_count(world, e, list) == 0 { return Some((if narrow { "VL·0" } else { "VList·0" }, if narrow { 30.0 } else { 48.0 }, [0x1B2430, 0x4B6584, 0x95AFC0])); }
    Some((if narrow { "VL" } else { "VList" }, if narrow { 20.0 } else { 38.0 }, [0x162C3D, 0x38BDF8, 0x79C0FF]))
}

pub(crate) fn badge(tree: &mut UiTree, row: UiNodeId, id: &str, world: &World, e: Entity, active: bool, template: bool, narrow: bool) {
    let template = template.then_some((if narrow { "Tpl" } else { "RowTpl" }, if narrow { 24.0 } else { 44.0 }, [0x2B2144, 0xA371F7, 0xD2A8FF]));
    for (label, width, colors) in [list_badge(world, e, active, narrow), template].into_iter().flatten() {
        let [fill_color, border_color, text_color] = colors.map(|rgb| rgba((rgb << 8) | 255));
        let node = kit::text(tree, format!("{id}::Badge::{label}"), label, 10.0, text_color, FontKind::Mono, Some(width));
        tree.set_style(node, UiStyle { height: Some(15.0), fill_color, border_color, border_width: 1.0, corner_radius: 5.0, text_align: TextAlign::Center, ..tree.get(node).unwrap().style });
        tree.add_child(row, node);
    }
}
