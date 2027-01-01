//! Runtime-only pixel offsets for ScrollRect content managed by layout.

use crate::canvas::{CanvasFrame, CanvasHierarchy, CanvasNode};
use crate::canvas_input::CanvasRuntime;
use crate::canvas_scroll::scroll_binding;
use bevy_ecs::prelude::*;
use me_base::{Mat3, Vec2};
use me_scene::{ContentFitMode, ContentSizeFitter, ScrollMovementType, ScrollRect, UiLayoutGroup};
use me_ui::auto_layout::{fit_scroll_normalized, fit_scroll_offset};
use me_ui::rect_layout::CanvasRect;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub(crate) struct FittedBinding {
    pub owner: Entity,
    pub viewport: Entity,
    pub content: Entity,
    scroll: ScrollRect,
    preserve_progress: [bool; 2],
    aspect_session: bool,
}

#[derive(Default)]
pub(crate) struct ScrollBindings {
    pub fitted: HashMap<Entity, FittedBinding>,
    pub legacy_contents: HashSet<Entity>,
    pub legacy_owners: Vec<Entity>,
}

impl ScrollBindings {
    pub fn collect(world: &World, hierarchy: &CanvasHierarchy, frame: &CanvasFrame, scrollbar_axes: &HashMap<Entity, [bool; 2]>) -> Self {
        let mut bindings = Self::default();
        let Some(mut query) = world.try_query::<(Entity, &ScrollRect)>() else { return bindings; };
        for (owner, &scroll) in query.iter(world) {
            if !hierarchy.is_active(owner) || !scroll.enabled || !(scroll.horizontal || scroll.vertical) { continue; }
            let Ok((viewport, content)) = scroll_binding(world, owner) else { continue; };
            if !hierarchy.is_active(viewport) || !hierarchy.is_active(content) { continue; }
            let aspect_active = frame.aspect_fit_active(viewport) || frame.aspect_fit_active(content);
            // After Aspect releases the size, keep the session offset separate from the authored position.
            let aspect_session = aspect_active || frame.fitted_scrolls.get(owner, viewport, content).is_some_and(|entry| entry.aspect_session);
            let virtual_list = frame.virtual_contents.get(&content).is_some_and(|&(scroll, _)| scroll == owner);
            if frame.virtual_contents.contains_key(&content) && !virtual_list { continue; }
            if virtual_list || aspect_session || is_fitted_content(world, content) {
                let preserve_progress = scrollbar_axes.get(&owner).copied().unwrap_or_default().map(|mirrored| mirrored && !aspect_active && !virtual_list);
                let binding = FittedBinding { owner, viewport, content, scroll, preserve_progress, aspect_session };
                let entry = bindings.fitted.entry(content).or_insert(binding);
                if owner < entry.owner { *entry = binding; }
            } else {
                bindings.legacy_contents.insert(content);
                bindings.legacy_owners.push(owner);
            }
        }
        bindings.legacy_contents.retain(|content| !bindings.fitted.contains_key(content));
        bindings
    }
}

fn is_fitted_content(world: &World, content: Entity) -> bool {
    world.get::<ContentSizeFitter>(content).is_some_and(|fit| fit.modes() != [ContentFitMode::Unconstrained; 2])
        || world.get::<UiLayoutGroup>(content).is_some_and(|group| group.enabled)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FittedScroll {
    viewport: Entity,
    content: Entity,
    authored: [f32; 2],
    preserve_progress: [bool; 2],
    aspect_session: bool,
    pub offset: [f32; 2],
    pub overflow: [f32; 2],
}

impl FittedScroll {
    pub fn normalized(self) -> [f32; 2] { fit_scroll_normalized(self.offset, self.overflow) }
}

#[derive(Clone, Default)]
pub(crate) struct FittedScrolls {
    entries: HashMap<Entity, FittedScroll>,
    legacy: HashMap<Entity, LegacyScroll>,
    managed_contents: HashSet<Entity>,
    seen: HashSet<Entity>,
    revision: u64,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LegacyScroll {
    pub viewport: Entity,
    pub content: Entity,
    pub authored: [f32; 2],
    pub offset: [f32; 2],
}

pub(crate) fn authored_position(scroll: ScrollRect) -> [f32; 2] {
    std::array::from_fn(|axis| {
        let value = scroll.normalized_position[axis];
        if value.is_finite() { value } else { axis as f32 }
    })
}

impl FittedScrolls {
    pub(crate) fn same_layout_input(&self, other: &Self) -> bool {
        self.entries == other.entries && self.legacy == other.legacy
    }

    pub(crate) fn revision(&self) -> u64 { self.revision }

    pub fn clear(&mut self) {
        if !self.entries.is_empty() || !self.legacy.is_empty() || !self.managed_contents.is_empty() {
            self.revision = self.revision.wrapping_add(1);
        }
        self.entries.clear(); self.legacy.clear(); self.managed_contents.clear(); self.seen.clear();
    }
    pub fn begin_frame(&mut self, contents: impl Iterator<Item = Entity>) {
        self.seen.clear();
        self.managed_contents.clear();
        self.managed_contents.extend(contents);
    }
    pub fn end_frame(&mut self) {
        let before = self.entries.len();
        self.entries.retain(|owner, _| self.seen.contains(owner));
        if self.entries.len() != before { self.revision = self.revision.wrapping_add(1); }
    }
    pub fn manages(&self, content: Entity) -> bool { self.managed_contents.contains(&content) }

    pub fn update_legacy(&mut self, legacy: HashMap<Entity, LegacyScroll>) {
        if self.legacy != legacy {
            self.revision = self.revision.wrapping_add(1);
            self.legacy = legacy;
        }
    }
    pub fn store_legacy_position(&mut self, owner: Entity, authored: [f32; 2]) {
        if let Some(state) = self.legacy.get_mut(&owner) && state.authored != authored {
            state.authored = authored;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn get(&self, owner: Entity, viewport: Entity, content: Entity) -> Option<FittedScroll> {
        self.entries.get(&owner).copied().filter(|entry| entry.viewport == viewport && entry.content == content)
    }

    pub fn restore(&mut self, owner: Entity, state: FittedScroll) {
        self.entries.insert(owner, state);
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn place(&mut self, binding: FittedBinding, viewport: CanvasNode, local: CanvasRect, plane_from_content: Mat3, plane_from_parent: Mat3) -> Vec2 {
        self.seen.insert(binding.owner);
        let Some(viewport_from_plane) = viewport.plane_from_local.try_inverse() else { return Vec2::ZERO; };
        let viewport_from_parent = viewport_from_plane * plane_from_parent;
        let Some(parent_from_viewport) = viewport_from_parent.try_inverse() else { return Vec2::ZERO; };
        let Some(content) = transformed_rect(local, viewport_from_plane * plane_from_content) else { return Vec2::ZERO; };
        let overflow = (content.size() - viewport.local_rect.size()).max(Vec2::ZERO).to_array();
        if !overflow.into_iter().all(f32::is_finite) { return Vec2::ZERO; }
        let authored = authored_position(binding.scroll);
        let previous = self.get(binding.owner, binding.viewport, binding.content).map(|entry| {
            let initial = fit_scroll_offset(None, authored, overflow, false);
            std::array::from_fn(|axis| {
                if entry.authored[axis] != authored[axis] { return initial[axis]; }
                if binding.preserve_progress[axis] && entry.preserve_progress[axis] && entry.overflow[axis] != overflow[axis] {
                    return if entry.overflow[axis] > 0.0 { entry.offset[axis] / entry.overflow[axis] * overflow[axis] } else { 0.0 };
                }
                entry.offset[axis]
            })
        }).or_else(|| {
            let entry = self.legacy.get(&binding.owner).filter(|entry| entry.viewport == binding.viewport && entry.content == binding.content && binding.aspect_session)?;
            let initial = fit_scroll_offset(None, authored, overflow, false);
            Some(std::array::from_fn(|axis| if entry.authored[axis] == authored[axis] { entry.offset[axis] } else { initial[axis] }))
        });
        let clamped = binding.scroll.movement_type != ScrollMovementType::Unrestricted;
        let offset = fit_scroll_offset(previous, authored, overflow, clamped);
        if !offset.into_iter().all(f32::is_finite) { return Vec2::ZERO; }
        let delta = Vec2::new(
            if binding.scroll.horizontal { viewport.local_rect.min[0] - content.min[0] - offset[0] } else { 0.0 },
            if binding.scroll.vertical { viewport.local_rect.max[1] - content.max[1] + offset[1] } else { 0.0 },
        );
        let delta = parent_from_viewport.transform_vector2(delta);
        if !delta.is_finite() { return Vec2::ZERO; }
        self.entries.insert(binding.owner, FittedScroll { viewport: binding.viewport, content: binding.content, authored,
            preserve_progress: binding.preserve_progress, aspect_session: binding.aspect_session, offset, overflow });
        delta
    }

    pub fn move_by(&mut self, owner: Entity, applied: Vec2) -> bool {
        let Some(state) = self.entries.get_mut(&owner) else { return false; };
        let offset = [state.offset[0] - applied.x, state.offset[1] + applied.y];
        if offset == state.offset || !offset.into_iter().all(f32::is_finite) { return false; }
        state.offset = offset;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn set_axis_offset(&mut self, owner: Entity, axis: usize, offset: f32) -> bool {
        let Some(state) = self.entries.get_mut(&owner) else { return false; };
        if !offset.is_finite() || offset == state.offset[axis] { return false; }
        state.offset[axis] = offset;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn remove_fitted(&mut self, owner: Entity) {
        if self.entries.remove(&owner).is_some() {
            self.revision = self.revision.wrapping_add(1);
        }
    }
}

pub(crate) fn transformed_rect(rect: CanvasRect, transform: Mat3) -> Option<CanvasRect> {
    let [left, bottom] = rect.min;
    let [right, top] = rect.max;
    let corners = [[left, bottom], [left, top], [right, bottom], [right, top]].map(|p| transform.transform_point2(p.into()));
    if !corners.iter().all(|point| point.is_finite()) { return None; }
    let min = corners.into_iter().reduce(Vec2::min)?.to_array();
    let max = corners.into_iter().reduce(Vec2::max)?.to_array();
    Some(CanvasRect { min, max })
}

impl CanvasRuntime {
    /// Auxiliary draws inherit the primary view's scroll offsets and leave fit warnings to that view.
    pub fn prepare_visual_subpass(&mut self, primary: &CanvasFrame) {
        self.visual_subpass = true;
        self.frame.scrollbar_visual_subpass = true;
        self.frame.fitted_scrolls.clone_from(&primary.fitted_scrolls);
        self.frame.virtual_contents.clone_from(&primary.virtual_contents);
    }
}
