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

#[derive(Clone, Copy)]
pub(crate) struct FittedBinding {
    pub owner: Entity,
    pub viewport: Entity,
    pub content: Entity,
    scroll: ScrollRect,
    preserve_progress: [bool; 2],
}

#[derive(Default)]
pub(crate) struct ScrollBindings {
    pub fitted: HashMap<Entity, FittedBinding>,
    pub legacy_contents: HashSet<Entity>,
}

impl ScrollBindings {
    pub fn collect(world: &mut World, hierarchy: &CanvasHierarchy, scrollbar_axes: &HashMap<Entity, [bool; 2]>) -> Self {
        let mut bindings = Self::default();
        let mut query = world.query::<(Entity, &ScrollRect)>();
        for (owner, &scroll) in query.iter(world) {
            if !hierarchy.is_active(owner) || !scroll.enabled || !(scroll.horizontal || scroll.vertical) { continue; }
            let Ok((viewport, content)) = scroll_binding(world, owner) else { continue; };
            if !hierarchy.is_active(viewport) || !hierarchy.is_active(content) { continue; }
            if is_fitted_content(world, content) {
                let preserve_progress = scrollbar_axes.get(&owner).copied().unwrap_or_default();
                let binding = FittedBinding { owner, viewport, content, scroll, preserve_progress };
                let entry = bindings.fitted.entry(content).or_insert(binding);
                if owner < entry.owner { *entry = binding; }
            } else {
                bindings.legacy_contents.insert(content);
            }
        }
        bindings
    }
}

pub(crate) fn is_fitted_content(world: &World, content: Entity) -> bool {
    world.get::<ContentSizeFitter>(content).is_some_and(|fit| fit.modes() != [ContentFitMode::Unconstrained; 2])
        || world.get::<UiLayoutGroup>(content).is_some_and(|group| group.enabled)
}

#[derive(Clone, Copy)]
pub(crate) struct FittedScroll {
    viewport: Entity,
    content: Entity,
    authored: [f32; 2],
    preserve_progress: [bool; 2],
    pub offset: [f32; 2],
    pub overflow: [f32; 2],
}

impl FittedScroll {
    pub fn normalized(self) -> [f32; 2] { fit_scroll_normalized(self.offset, self.overflow) }
}

#[derive(Clone, Default)]
pub(crate) struct FittedScrolls {
    entries: HashMap<Entity, FittedScroll>,
    seen: HashSet<Entity>,
}

impl FittedScrolls {
    pub fn clear(&mut self) { self.entries.clear(); self.seen.clear(); }
    pub fn begin_frame(&mut self) { self.seen.clear(); }
    pub fn end_frame(&mut self) { self.entries.retain(|owner, _| self.seen.contains(owner)); }

    pub fn get(&self, owner: Entity, viewport: Entity, content: Entity) -> Option<FittedScroll> {
        self.entries.get(&owner).copied().filter(|entry| entry.viewport == viewport && entry.content == content)
    }

    pub fn restore(&mut self, owner: Entity, state: FittedScroll) { self.entries.insert(owner, state); }

    pub fn place(&mut self, binding: FittedBinding, viewport: CanvasNode, local: CanvasRect, plane_from_content: Mat3, plane_from_parent: Mat3) -> Vec2 {
        let Some(viewport_from_plane) = viewport.plane_from_local.try_inverse() else { return Vec2::ZERO; };
        let viewport_from_parent = viewport_from_plane * plane_from_parent;
        let Some(parent_from_viewport) = viewport_from_parent.try_inverse() else { return Vec2::ZERO; };
        let Some(content) = transformed_rect(local, viewport_from_plane * plane_from_content) else { return Vec2::ZERO; };
        let overflow = (content.size() - viewport.local_rect.size()).max(Vec2::ZERO).to_array();
        if !overflow.into_iter().all(f32::is_finite) { return Vec2::ZERO; }
        let authored = std::array::from_fn(|axis| {
            let value = binding.scroll.normalized_position[axis];
            if value.is_finite() { value } else { axis as f32 }
        });
        let previous = self.get(binding.owner, binding.viewport, binding.content).map(|entry| {
            let initial = fit_scroll_offset(None, authored, overflow, false);
            std::array::from_fn(|axis| {
                if entry.authored[axis] != authored[axis] { return initial[axis]; }
                if binding.preserve_progress[axis] && entry.preserve_progress[axis] && entry.overflow[axis] != overflow[axis] {
                    return if entry.overflow[axis] > 0.0 { entry.offset[axis] / entry.overflow[axis] * overflow[axis] } else { 0.0 };
                }
                entry.offset[axis]
            })
        });
        let clamped = binding.scroll.movement_type == ScrollMovementType::Clamped;
        let offset = fit_scroll_offset(previous, authored, overflow, clamped);
        if !offset.into_iter().all(f32::is_finite) { return Vec2::ZERO; }
        let delta = Vec2::new(
            if binding.scroll.horizontal { viewport.local_rect.min[0] - content.min[0] - offset[0] } else { 0.0 },
            if binding.scroll.vertical { viewport.local_rect.max[1] - content.max[1] + offset[1] } else { 0.0 },
        );
        let delta = parent_from_viewport.transform_vector2(delta);
        if !delta.is_finite() { return Vec2::ZERO; }
        self.seen.insert(binding.owner);
        self.entries.insert(binding.owner, FittedScroll { viewport: binding.viewport, content: binding.content, authored, preserve_progress: binding.preserve_progress, offset, overflow });
        delta
    }

    pub fn move_by(&mut self, owner: Entity, applied: Vec2) -> bool {
        let Some(state) = self.entries.get_mut(&owner) else { return false; };
        let offset = [state.offset[0] - applied.x, state.offset[1] + applied.y];
        if offset == state.offset || !offset.into_iter().all(f32::is_finite) { return false; }
        state.offset = offset;
        true
    }

    pub fn set_axis_offset(&mut self, owner: Entity, axis: usize, offset: f32) -> bool {
        let Some(state) = self.entries.get_mut(&owner) else { return false; };
        if !offset.is_finite() || offset == state.offset[axis] { return false; }
        state.offset[axis] = offset;
        true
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
    }
}
