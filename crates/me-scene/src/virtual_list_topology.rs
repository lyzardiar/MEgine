//! Resolve authored list bindings and report topology failures.

use crate::{CanvasBindingError as Issue, CanvasBindingSlot as Slot, CanvasEntityBinding, ContentFitMode, ContentSizeFitter, RectTransform, ScrollRect, TransientSceneEntity, UiLayoutGroup, UiVirtualList};
use crate::control_bindings::{canvas_root, in_subtree};
use bevy_ecs::prelude::*;
use me_ecs::{ParentEntity, sibling_sort_key};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VirtualListTopology {
    pub scroll_rect: Entity,
    pub viewport: Entity,
    pub content: Entity,
    pub row_template: Entity,
}

type Problem = (Slot, Issue);

pub fn resolve_virtual_list(world: &World, owner: Entity) -> Result<VirtualListTopology, (Slot, Issue)> {
    let topology = resolve_bindings(world, owner)?;
    let mut owner_order = None;
    let Some(mut candidates) = world.try_query::<(Entity, &UiVirtualList)>() else { return Ok(topology); };
    for (peer, list) in candidates.iter(world) {
        if peer == owner || !list.enabled { continue; }
        let Ok(other) = resolve_bindings(world, peer) else { continue };
        let nested = in_subtree(world, owner, other.content) || in_subtree(world, topology.scroll_rect, other.content)
            || (topology.content != other.content && in_subtree(world, topology.content, other.content));
        let duplicate = other.scroll_rect == topology.scroll_rect && other.content == topology.content;
        if nested || duplicate && hierarchy_key(world, peer) < *owner_order.get_or_insert_with(|| hierarchy_key(world, owner)) {
            return Err((Slot::VirtualListScrollRect, Issue::NestingConflict));
        }
    }
    Ok(topology)
}

fn resolve_bindings(world: &World, owner: Entity) -> Result<VirtualListTopology, Problem> {
    let scroll = Slot::VirtualListScrollRect;
    let template = Slot::VirtualListRowTemplate;
    let (scroll_rect, viewport, content) = scroll.resolve_binding(world, owner)
        .and_then(|target| validate_scroll(world, owner, target)).map_err(|issue| (scroll, issue))?;
    let row_template = template.resolve_binding(world, owner).map_err(|issue| (template, issue))?;
    validate_template_for(world, owner, row_template, Some((scroll_rect, viewport, content))).map_err(|issue| (template, issue))?;
    Ok(VirtualListTopology { scroll_rect, viewport, content, row_template })
}

fn validate_pair(world: &World, owner: Entity, target: Entity) -> Result<(), Issue> {
    if [owner, target].into_iter().any(|entity| world.get::<TransientSceneEntity>(entity).is_some()) { return Err(Issue::TransientTarget); }
    if [owner, target].into_iter().any(|entity| world.get::<RectTransform>(entity).is_none()) { return Err(Issue::RectTransformMissing); }
    let canvas = canvas_root(world, owner).ok_or(Issue::CanvasMissing)?;
    if canvas_root(world, target) != Some(canvas) { return Err(Issue::DifferentCanvas); }
    Ok(())
}

fn scroll_targets(world: &World, owner: Entity, target: Entity) -> Result<(Entity, Entity, Entity), Issue> {
    validate_pair(world, owner, target)?;
    let scroll = world.get::<ScrollRect>(target).ok_or(Issue::ComponentMissing)?;
    if !scroll.enabled { return Err(Issue::ScrollRectDisabled); }
    let viewport = Slot::ScrollViewport.resolve(world, target)?;
    let content = Slot::ScrollContent.resolve(world, target)?;
    validate_pair(world, owner, viewport)?;
    validate_pair(world, owner, content)?;
    Ok((target, viewport, content))
}

pub(crate) fn validate_scroll(world: &World, owner: Entity, target: Entity) -> Result<(Entity, Entity, Entity), Issue> {
    let result @ (_, _, content) = scroll_targets(world, owner, target)?;
    if in_subtree(world, owner, content) { return Err(Issue::VirtualListSelfContainment); }
    if world.get::<UiLayoutGroup>(content).is_some_and(|group| group.enabled)
        || world.get::<ContentSizeFitter>(content).is_some_and(|fitter| fitter.modes() != [ContentFitMode::Unconstrained; 2])
    {
        return Err(Issue::ContentLayoutConflict);
    }
    Ok(result)
}

pub(crate) fn validate_template(world: &World, owner: Entity, target: Entity) -> Result<(), Issue> {
    let scroll = Slot::VirtualListScrollRect.resolve_binding(world, owner).ok().and_then(|target| scroll_targets(world, owner, target).ok());
    validate_template_for(world, owner, target, scroll)
}

fn validate_template_for(world: &World, owner: Entity, target: Entity, scroll: Option<(Entity, Entity, Entity)>) -> Result<(), Issue> {
    validate_pair(world, owner, target)?;
    if in_subtree(world, owner, target) || scroll.is_some_and(|(scroll, viewport, content)| {
        [scroll, viewport, content].into_iter().any(|entity| in_subtree(world, entity, target)) || in_subtree(world, target, content)
    }) {
        return Err(Issue::VirtualListSelfContainment);
    }
    crate::virtual_list_template::template_nodes(world, target)?;
    Ok(())
}

pub(crate) fn order_key(world: &World, entity: Entity) -> (u32, usize, u32) {
    sibling_sort_key(entity, world.get(entity), world.get(entity))
}

fn hierarchy_key(world: &World, mut entity: Entity) -> Vec<(u32, usize, u32)> {
    let mut visited = HashSet::new();
    let mut path = Vec::new();
    while visited.insert(entity) {
        path.push(order_key(world, entity));
        let Some(parent) = world.get::<ParentEntity>(entity) else { break; };
        entity = parent.0;
    }
    path.reverse();
    path
}

/// Keeps one warning per live owner, slot, target and issue until the condition clears.
#[derive(Resource, Default)]
pub struct VirtualListDiagnostics {
    active: HashMap<u64, (Slot, CanvasEntityBinding, Issue)>,
}

impl VirtualListDiagnostics {
    /// Refresh once per validation pass with the complete set of enabled owners in this view.
    pub fn refresh(&mut self, world: &World, owners: impl IntoIterator<Item = Entity>) {
        self.refresh_with(world, owners, |_, _| {});
    }

    /// Share this pass's resolved bindings with layout. Nothing is cached across
    /// frames, so edits, missing entities and conflicting owners are rechecked.
    pub fn refresh_with(&mut self, world: &World, owners: impl IntoIterator<Item = Entity>,
        mut resolved: impl FnMut(Entity, VirtualListTopology),
    ) {
        let mut active = HashMap::new();
        for owner in owners {
            if world.get::<UiVirtualList>(owner).is_none_or(|list| !list.enabled) { continue; }
            let (slot, issue) = match resolve_virtual_list(world, owner) {
                Ok(topology) => {
                    resolved(owner, topology);
                    continue;
                }
                Err(problem) => problem,
            };
            let target = slot.binding(world, owner).unwrap_or_default().status(world);
            let state = (slot, target, issue);
            if active.insert(owner.to_bits(), state).is_none() && self.active.get(&owner.to_bits()) != Some(&state) {
                tracing::warn!(?owner, ?slot, ?target, ?issue, "InvalidVirtualList: {issue:?}");
            }
        }
        self.active = active;
    }
}
