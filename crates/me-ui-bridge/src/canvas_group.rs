//! Shared CanvasGroup inheritance, interaction queries, and declared edits.

use crate::{CanvasFrame, CanvasNode};
use bevy_ecs::prelude::*;
use me_ecs::ParentEntity;
use me_scene::{CanvasGroup, UiButton, UiInputField, UiScrollbar};
use me_ui::{EffectiveCanvasGroup, resolve_effective_group};
use std::collections::HashMap;

pub(crate) fn resolve_groups(world: &World, active_preorder: &[Entity]) -> HashMap<Entity, EffectiveCanvasGroup> {
    let mut groups = HashMap::new();
    let has_groups = world.try_query::<&CanvasGroup>().is_some_and(|mut query| query.iter(world).next().is_some());
    let has_virtual_rows = || world.try_query::<&crate::canvas_virtual_list::VirtualRowInteractable>().is_some_and(|mut query| query.iter(world).next().is_some());
    if !has_groups && !has_virtual_rows() { return groups; }
    for &entity in active_preorder {
        let parent = world.get::<ParentEntity>(entity).and_then(|parent| groups.get(&parent.0)).copied().unwrap_or_default();
        let local = world.get::<CanvasGroup>(entity).copied().map(Into::into);
        let mut effective = resolve_effective_group(parent, local);
        if world.get::<crate::canvas_virtual_list::VirtualRowInteractable>(entity).is_some_and(|row| !row.0) {
            effective.effective_interactable = false;
        }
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
        self.node(entity).is_some_and(|node| node.raycast_candidate() || self.text_raycast_candidate(entity) && node.effective_group.effective_blocks_raycasts)
            && self.clipped_screen_rect(entity).is_some()
    }

    /// Whether this control can receive keyboard or gamepad navigation in this frame.
    pub fn focusable(&self, world: &World, entity: Entity) -> bool { crate::canvas_focus::focusable(self, world, entity) }

    pub(crate) fn group_accepts_pointer(&self, entity: Entity) -> bool {
        self.node(entity).is_none_or(CanvasNode::group_accepts_pointer)
    }

    pub(crate) fn group_interactable(&self, entity: Entity) -> bool { self.effective_group(entity).effective_interactable }

    /// Local control availability before group and navigation policy.
    pub(crate) fn control_interactable(&self, world: &World, entity: Entity) -> bool {
        own_interactable(world, entity).unwrap_or_else(|| {
            world.get::<UiScrollbar>(entity).is_some_and(|bar| bar.interactable)
                && self.scrollbar_status(entity).is_some_and(|status| status.adjustable)
        })
    }

    /// The Handle subtree supplies presentation for its scrollbar root.
    pub(crate) fn is_scrollbar_part(&self, world: &World, mut entity: Entity) -> bool {
        if self.scrollbar_handles.is_empty() { return false; }
        let Some(&canvas) = self.owners.get(&entity) else { return false; };
        for _ in 0..self.owners.len() {
            if self.scrollbar_handle_owner(entity).is_some() { return true; }
            let Some(parent) = world.get::<ParentEntity>(entity).filter(|parent| self.owners.get(&parent.0) == Some(&canvas)) else { break; };
            entity = parent.0;
        }
        false
    }
}

pub(crate) fn own_interactable(world: &World, entity: Entity) -> Option<bool> {
    world.get::<UiInputField>(entity).map(|field| field.interactable)
        .or_else(|| world.get::<UiButton>(entity).map(|button| button.interactable))
        .or_else(|| crate::canvas_standard_controls::interactable(world, entity))
}
