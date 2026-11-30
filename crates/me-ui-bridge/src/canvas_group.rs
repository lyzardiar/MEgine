//! Shared CanvasGroup inheritance, interaction queries, and declared edits.

use crate::{CanvasFrame, CanvasNode};
use bevy_ecs::prelude::*;
use me_ecs::{HierarchyOrder, ParentEntity};
use me_scene::{CanvasGroup, SceneName, UiButton, UiInputField};
use me_ui::{EffectiveCanvasGroup, resolve_effective_group};
use std::collections::HashMap;

pub(crate) fn resolve_groups(world: &mut World, active_preorder: &[Entity]) -> HashMap<Entity, EffectiveCanvasGroup> {
    let mut groups = HashMap::new();
    if world.query::<&CanvasGroup>().iter(world).next().is_none() { return groups; }
    for &entity in active_preorder {
        let parent = world.get::<ParentEntity>(entity).and_then(|parent| groups.get(&parent.0)).copied().unwrap_or_default();
        let local = world.get::<CanvasGroup>(entity).copied().map(Into::into);
        let effective = resolve_effective_group(parent, local);
        if effective != EffectiveCanvasGroup::default() { groups.insert(entity, effective); }
    }
    groups
}

impl CanvasNode {
    pub(crate) fn group_accepts_pointer(&self) -> bool {
        self.effective_group.effective_interactable && self.effective_group.effective_blocks_raycasts
    }
}

impl CanvasFrame {
    /// Frame-derived state for active Canvas entities, including containers without paint geometry.
    pub fn effective_group(&self, entity: Entity) -> EffectiveCanvasGroup {
        if !self.owners.contains_key(&entity) { return EffectiveCanvasGroup::default(); }
        self.group_states.get(&entity).copied().unwrap_or_default()
    }

    /// Whether this node can stop a runtime raycast, before testing a particular pointer location.
    pub fn raycast_eligible(&self, entity: Entity) -> bool {
        self.node(entity).is_some_and(|node| node.raycast_target && node.effective_group.effective_blocks_raycasts)
            && self.clipped_screen_rect(entity).is_some()
    }

    /// Whether this control can receive keyboard or gamepad navigation in this frame.
    pub fn focusable(&self, world: &World, entity: Entity) -> bool { crate::canvas_focus::focusable(self, world, entity) }

    pub(crate) fn group_accepts_pointer(&self, entity: Entity) -> bool {
        self.node(entity).is_none_or(CanvasNode::group_accepts_pointer)
    }

    pub(crate) fn group_interactable(&self, entity: Entity) -> bool { self.effective_group(entity).effective_interactable }
}

pub(crate) fn own_interactable(world: &World, entity: Entity) -> Option<bool> {
    world.get::<UiInputField>(entity).map(|field| field.interactable)
        .or_else(|| world.get::<UiButton>(entity).map(|button| button.interactable))
        .or_else(|| crate::canvas_standard_controls::interactable(world, entity))
}

pub(crate) fn edit_named_group(world: &mut World, name: &str, edit: impl FnOnce(&mut CanvasGroup)) -> bool {
    if name.is_empty() { return false; }
    let target = world.query_filtered::<(Entity, &SceneName, Option<&HierarchyOrder>), With<CanvasGroup>>().iter(world)
        .filter(|(_, scene_name, _)| scene_name.0 == name)
        .min_by_key(|(entity, _, order)| (order.map_or(0, |order| order.0), entity.to_bits()))
        .map(|(entity, ..)| entity);
    let Some(target) = target else { return false; };
    let authored = *world.get::<CanvasGroup>(target).unwrap();
    let mut next = authored;
    edit(&mut next);
    let next = next.normalized();
    if next == authored && next.alpha.to_bits() == authored.alpha.to_bits() { return false; }
    *world.get_mut::<CanvasGroup>(target).unwrap() = next;
    true
}
