//! Elastic overscroll rubber-band damping and velocity-based inertia spring-back.

use crate::canvas_scroll::{ScrollAxis, scroll_geometry};
use crate::{CanvasFrame, CanvasRuntime};
use bevy_ecs::prelude::*;
use me_base::Vec2;
use me_scene::{ScrollMovementType, ScrollRect};
use std::collections::HashMap;

const MIN_ELASTICITY: f32 = 0.001;
const STOP_SPEED: f32 = 0.5;
const STOP_OVERSCROLL: f32 = 0.25;

/// Compute damped elastic displacement using Unity's hyperbolic rubber-band curve:
/// `factor = 1 / (1 + overscroll / (viewport_extent * 0.55))`.
#[inline]
pub fn elastic_rubber_band(delta: f32, overscroll: f32, viewport_extent: f32) -> f32 {
    if !delta.is_finite() || delta == 0.0 { return 0.0; }
    let extent = (viewport_extent.max(1.0)) * 0.55;
    let over = overscroll.max(0.0);
    delta / (1.0 + over / extent)
}

/// Apply rubber-band resistance when `requested` (content-space delta) pulls beyond `[0, overflow]`.
pub(crate) fn elastic_axis_delta(axis: usize, offset: f32, overflow: f32, viewport_extent: f32, requested: f32) -> f32 {
    if !requested.is_finite() || requested == 0.0 { return 0.0; }
    let max_offset = overflow.max(0.0);
    let next = if axis == 0 { offset - requested } else { offset + requested };
    if next >= 0.0 && next <= max_offset {
        return requested;
    }
    let overscroll = if next < 0.0 { (-offset).max(0.0) } else { (offset - max_offset).max(0.0) };
    // Only damp movement that pushes further past the boundary; pulling back toward bounds moves 1:1.
    let pulling_out = (offset <= 0.0 && next < offset) || (offset >= max_offset && next > offset);
    if pulling_out {
        elastic_rubber_band(requested, overscroll, viewport_extent)
    } else {
        requested
    }
}

/// Per-ScrollRect runtime inertia velocities (logical units / sec in scroll-offset space).
#[derive(Default)]
pub struct ScrollInertiaState {
    velocities: HashMap<Entity, [f32; 2]>,
}

impl ScrollInertiaState {
    pub fn set_velocity(&mut self, owner: Entity, velocity: [f32; 2]) {
        if velocity.into_iter().all(f32::is_finite) {
            self.velocities.insert(owner, velocity);
        }
    }

    pub fn velocity(&self, owner: Entity) -> [f32; 2] {
        self.velocities.get(&owner).copied().unwrap_or([0.0; 2])
    }

    pub fn clear(&mut self, owner: Entity) {
        self.velocities.remove(&owner);
    }

    pub fn clear_all(&mut self) {
        self.velocities.clear();
    }
}

/// Advance elastic spring-back and inertia decay for all active `ScrollRect`s in `frame`.
/// Returns `true` if any scroll offset moved and layout should be refreshed.
pub fn advance_scroll_inertia(
    world: &mut World,
    frame: &mut CanvasFrame,
    state: &mut ScrollInertiaState,
    dt_secs: f32,
) -> bool {
    if !dt_secs.is_finite() || dt_secs <= 0.0 { return false; }
    let owners: Vec<Entity> = frame.nodes.iter()
        .map(|node| node.entity)
        .filter(|&entity| {
            world.get::<ScrollRect>(entity).is_some_and(|scroll| {
                scroll.enabled && (scroll.movement_type == ScrollMovementType::Elastic || scroll.inertia)
            })
        })
        .collect();
    if owners.is_empty() {
        state.clear_all();
        return false;
    }
    let mut changed = false;
    let dt = dt_secs.min(0.25);
    for owner in owners {
        let Some(scroll) = world.get::<ScrollRect>(owner).copied() else { continue; };
        let Some(geometry) = scroll_geometry(frame, world, owner) else { continue; };
        let status = geometry.status();
        let mut vel = state.velocity(owner);
        let mut delta = Vec2::ZERO;
        let elasticity = if scroll.elasticity.is_finite() { scroll.elasticity.max(MIN_ELASTICITY) } else { 0.1 };
        let decel = if scroll.deceleration_rate.is_finite() { scroll.deceleration_rate.clamp(0.0, 1.0) } else { 0.135 };
        for axis in [ScrollAxis::Horizontal, ScrollAxis::Vertical] {
            let i = axis.index();
            if !geometry.supports(axis) {
                vel[i] = 0.0;
                continue;
            }
            let offset = status.offset[i];
            let max_offset = status.overflow[i].max(0.0);
            let clamped = offset.clamp(0.0, max_offset);
            let overscroll = offset - clamped;
            let next_offset = if scroll.movement_type == ScrollMovementType::Elastic && overscroll.abs() > STOP_OVERSCROLL {
                let factor = (-dt / elasticity).exp();
                let snapped = clamped + overscroll * factor;
                vel[i] *= factor;
                if (snapped - clamped).abs() <= STOP_OVERSCROLL {
                    vel[i] = 0.0;
                    clamped
                } else {
                    snapped
                }
            } else if scroll.inertia && vel[i].abs() > STOP_SPEED {
                let step = vel[i] * dt;
                vel[i] *= decel.powf(dt);
                if vel[i].abs() <= STOP_SPEED { vel[i] = 0.0; }
                let candidate = offset + step;
                if scroll.movement_type == ScrollMovementType::Clamped {
                    candidate.clamp(0.0, max_offset)
                } else {
                    candidate
                }
            } else {
                vel[i] = 0.0;
                offset
            };
            let diff = next_offset - offset;
            if diff.abs() > 1e-4 {
                // Convert offset-space diff back to content-space delta (X: -diff, Y: +diff).
                delta[i] = if i == 0 { -diff } else { diff };
            }
        }
        if vel[0] == 0.0 && vel[1] == 0.0 {
            state.clear(owner);
        } else {
            state.set_velocity(owner, vel);
        }
        if delta != Vec2::ZERO {
            changed |= geometry.move_content_unchecked(world, &mut frame.fitted_scrolls, delta);
        }
    }
    if changed {
        frame.mark_dirty();
    }
    changed
}

impl CanvasRuntime {
    /// Record an explicit inertia velocity (logical units / sec) for a `ScrollRect`.
    pub fn set_scroll_velocity(&mut self, owner: Entity, velocity: [f32; 2]) {
        self.scroll_inertia.set_velocity(owner, velocity);
    }

    /// Advance elastic spring-back and scroll inertia by `dt_secs`. Returns `true` if any scroll moved.
    pub fn advance_scroll_inertia(&mut self, world: &mut World, dt_secs: f32) -> bool {
        advance_scroll_inertia(world, &mut self.frame, &mut self.scroll_inertia, dt_secs)
    }
}
