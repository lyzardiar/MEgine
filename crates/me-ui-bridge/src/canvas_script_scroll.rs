//! ScrollRect commands commit in script order and publish with the next Game layout.

use crate::canvas_controls::active_under_canvas;
use crate::canvas_fit_scroll::{FittedScroll, FittedScrolls};
use crate::canvas_scroll::{script_scroll_geometry, scroll_binding};
use crate::canvas_scrollbar::ScrollbarLegacyLayout;
use crate::canvas_scrollbar_input::{axis_index, changed_progress, target_progress};
use crate::{CanvasFrame, CanvasRuntime, CanvasScrollbarChange, CanvasScrollbarChangeSource};
use bevy_ecs::prelude::*;
use me_scene::{ScrollRect, ScrollbarAxis, scene_record_id};
use me_script::ScriptScrollRectBinding;
use std::collections::HashMap;

#[derive(Resource)]
pub(crate) struct PendingScriptScrolls {
    view: u64,
    fitted: HashMap<Entity, FittedScroll>,
    legacy: HashMap<Entity, ScrollbarLegacyLayout>,
    changes: Vec<CanvasScrollbarChange>,
}

impl PendingScriptScrolls {
    pub(crate) fn seed_fitted(&self, view: u64, fitted: &mut FittedScrolls) {
        if self.view == view {
            for (&owner, &state) in &self.fitted { fitted.restore(owner, state); }
        }
    }
}

pub(crate) fn valid_binding(world: &World, binding: ScriptScrollRectBinding) -> bool {
    world.get::<ScrollRect>(binding.owner).is_some_and(|scroll| scroll.enabled)
        && scroll_binding(world, binding.owner) == Ok((binding.viewport, binding.content))
        && [binding.owner, binding.viewport, binding.content].into_iter().all(|entity| active_under_canvas(world, entity, binding.canvas))
}

pub(crate) fn commit(frame: &mut CanvasFrame, world: &mut World, binding: ScriptScrollRectBinding, value: [f64; 2], previous: Option<ScrollbarLegacyLayout>) -> bool {
    let Some(view) = frame.view() else { return false; };
    let Some(geometry) = script_scroll_geometry(frame, world, binding.owner).filter(|geometry| geometry.script_binding() == binding) else { return false; };
    let mut before = geometry.status();
    let mut axes = [false; 2];
    for bar in frame.scrollbars.values() {
        if bar.issue.is_none() && bar.target.is_some_and(|target| target.scroll_rect == binding.owner) {
            axes[axis_index(bar.axis)] = true;
        }
    }
    let previous = world.get_resource::<PendingScriptScrolls>().filter(|pending| pending.view == view.id)
        .and_then(|pending| pending.legacy.get(&binding.owner).copied()).or(previous)
        .filter(|old| !before.fitted && old.status.receiver == before.receiver
            && old.status.viewport == before.viewport && old.status.content == before.content);
    let resized = std::array::from_fn(|i| {
        let Some(old) = previous else { return false; };
        if axes[i] && old.axes[i] && before.overflow[i] > 0.0
            && (old.status.viewport_size[i] != before.viewport_size[i] || old.status.content_size[i] != before.content_size[i])
        {
            before.normalized_position[i] = old.status.normalized_position[i];
            return true;
        }
        false
    });
    let Some(after) = geometry.set_script_position(world, &mut frame.fitted_scrolls, value, resized) else { return false; };
    let stable_id = scene_record_id(world, binding.owner).unwrap_or_else(|| binding.owner.to_bits());
    let new_pending = || PendingScriptScrolls { view: view.id, fitted: HashMap::new(), legacy: HashMap::new(), changes: Vec::new() };
    let mut pending = world.get_resource_or_insert_with(new_pending);
    if pending.view != view.id { *pending = new_pending(); }
    if let Some(state) = frame.fitted_scrolls.get(binding.owner, binding.viewport, binding.content) {
        pending.fitted.insert(binding.owner, state);
    } else {
        pending.legacy.insert(binding.owner, ScrollbarLegacyLayout { status: after, axes });
    }
    for axis in [ScrollbarAxis::Horizontal, ScrollbarAxis::Vertical] {
        let old_progress = target_progress(before, axis);
        let new_progress = target_progress(after, axis);
        if axes[axis_index(axis)] && changed_progress(old_progress, new_progress) {
            pending.changes.push(CanvasScrollbarChange { stable_id, axis, old_progress, new_progress, source: CanvasScrollbarChangeSource::Script });
        }
    }
    true
}

impl CanvasRuntime {
    pub(crate) fn apply_script_scrolls(&mut self, world: &mut World, view: u64) {
        let Some(pending) = world.remove_resource::<PendingScriptScrolls>().filter(|pending| pending.view == view) else { return; };
        pending.seed_fitted(view, &mut self.frame.fitted_scrolls);
        self.frame.scrollbar_legacy_layouts.extend(pending.legacy);
        self.scrollbar_changes.extend(pending.changes);
    }

    pub(crate) fn publish_script_scrolls_before_input(&mut self, world: &mut World) {
        if self.visual_subpass || self.frame.scene_ghost_layout { return; }
        for _ in 0..me_script::MAX_UI_CALLBACK_DEPTH {
            let Some(view) = self.frame.view().filter(|view| view.is_main_game() && view.viewport.is_valid()
                && world.get_resource::<PendingScriptScrolls>().is_some_and(|pending| pending.view == view.id)) else { break; };
            self.relayout(world, view);
        }
    }
}
