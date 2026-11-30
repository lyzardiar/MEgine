//! Frame-local Toggle appearance.

use crate::CanvasFrame;
use bevy_ecs::prelude::*;
use me_ecs::ParentEntity;
use me_scene::{RuntimeCanvasEntityBinding, UiImage, UiToggle, normalize_state_color};
pub use me_scene::toggle_group::*;
use me_ui::SelectableVisualState;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct ToggleVisuals {
    suppressed: HashSet<Entity>,
    tints: HashMap<Entity, [f32; 4]>,
}

impl ToggleVisuals {
    /// Collect only frame-local suppression and tint. The router supplies shared hover/press/focus state.
    pub fn collect(world: &World, frame: &CanvasFrame, mut visual_state: impl FnMut(Entity) -> SelectableVisualState) -> Self {
        let mut overrides = Self::default();
        for node in &frame.nodes {
            let Some(toggle) = world.get::<UiToggle>(node.entity) else { continue };
            if !frame.active_in_world(world, node.entity, node.canvas) { continue; }
            let state = if toggle.interactable { visual_state(node.entity) } else { SelectableVisualState::Disabled };
            let tint = toggle_state_tint(toggle, state);
            let graphic = visual_target(world, frame, node.entity, node.canvas, toggle.graphic);
            if let Some(graphic) = graphic {
                if !toggle.is_on { overrides.suppressed.insert(graphic); }
                else if state == SelectableVisualState::Disabled { overrides.tints.insert(graphic, tint); }
            }
            if let Some(target) = visual_target(world, frame, node.entity, node.canvas, toggle.target_graphic)
                && world.get::<UiImage>(target).is_some() {
                overrides.tints.insert(target, tint);
            }
        }
        overrides
    }

    pub fn is_suppressed(&self, entity: Entity) -> bool { self.suppressed.contains(&entity) }

    pub fn color_multiplier(&self, entity: Entity) -> [f32; 4] { self.tints.get(&entity).copied().unwrap_or([1.0; 4]) }
}

fn visual_target(world: &World, frame: &CanvasFrame, owner: Entity, canvas: Entity, binding: RuntimeCanvasEntityBinding) -> Option<Entity> {
    let target = binding.resolve(world)?;
    (frame.active_in_world(world, target, canvas) && target != owner && std::iter::successors(Some(target), |&entity| world.get::<ParentEntity>(entity).map(|parent| parent.0)).take(world.entities().len() as usize).any(|entity| entity == owner)).then_some(target)
}

pub fn toggle_state_tint(toggle: &UiToggle, state: SelectableVisualState) -> [f32; 4] {
    let defaults = UiToggle::default();
    let state = if toggle.interactable { state } else { SelectableVisualState::Disabled };
    let (color, fallback) = match state {
        SelectableVisualState::Disabled => (toggle.disabled_color, defaults.disabled_color),
        SelectableVisualState::Pressed => (toggle.pressed_color, defaults.pressed_color),
        SelectableVisualState::Focused => (toggle.focused_color, defaults.focused_color),
        SelectableVisualState::Hovered => (toggle.hovered_color, defaults.hovered_color),
        SelectableVisualState::Normal => (toggle.normal_color, defaults.normal_color),
    };
    normalize_state_color(color, fallback)
}

#[cfg(test)]
#[path = "canvas_toggle_tests.rs"]
mod tests;
