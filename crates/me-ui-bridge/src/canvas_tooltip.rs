//! View-local hover timing. Tooltips only produce paint primitives.

use super::*;
use me_ecs::ParentEntity;
use me_scene::UiTooltipTrigger;

const WARM_MS: f32 = 300.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum CanvasTooltipState {
    #[default]
    Hidden,
    Pending { source: CanvasReceiver, elapsed_ms: f32 },
    Open { source: CanvasReceiver, anchor: [f32; 2] },
    WarmGrace { remaining_ms: f32 },
}

impl CanvasTooltipState {
    fn active(self) -> Option<CanvasReceiver> {
        match self { Self::Pending { source, .. } | Self::Open { source, .. } => Some(source), _ => None }
    }
}

#[derive(Default)]
pub(super) struct TooltipRuntime {
    state: CanvasTooltipState,
    epoch: u64,
}

impl CanvasRuntime {
    fn tooltip_ready(&self, boundary: TooltipInputBoundary) -> bool {
        self.standard.playing && !self.nav.paused && !self.visual_subpass && self.touches.is_empty()
            && !boundary.requires_external_move && !boundary.suppressed_by_capture
            && self.frame.view().is_some_and(|view| view.viewport.is_valid() && view.world_preview.is_none() && view.overlay_preview.is_none())
    }

    pub fn tooltip_state(&self) -> CanvasTooltipState {
        let input = self.tooltip_input_boundary();
        if self.tooltip.epoch == input.epoch && self.tooltip_ready(input) { self.tooltip.state } else { CanvasTooltipState::Hidden }
    }

    pub(crate) fn tooltip_paint<'a>(&self, world: &'a World) -> Option<(CanvasReceiver, [f32; 2], &'a UiTooltipTrigger)> {
        let CanvasTooltipState::Open { source, anchor } = self.tooltip_state() else { return None; };
        let point = self.tooltip_input_boundary().position?;
        let (current, trigger) = hover_source(&self.frame, world, point)?;
        (source == current).then_some((source, if trigger.follow_cursor { point } else { anchor }, trigger))
    }

    pub(super) fn update_tooltip_pointer(&mut self, world: &World) {
        let input = self.tooltip_input_boundary();
        let state = self.tooltip_state();
        self.tooltip.epoch = input.epoch;
        if !self.tooltip_ready(input) { self.tooltip.state = CanvasTooltipState::Hidden; return; }
        let source = input.position.and_then(|point| hover_source(&self.frame, world, point));
        let anchor = input.position.unwrap_or_default();
        self.tooltip.state = match (state, source) {
            (state, Some((source, _))) if state.active() == Some(source) => state,
            (CanvasTooltipState::Open { .. } | CanvasTooltipState::WarmGrace { .. }, Some((source, _))) =>
                CanvasTooltipState::Open { source, anchor },
            (_, Some((source, trigger))) if trigger.delay_ms() == 0 => CanvasTooltipState::Open { source, anchor },
            (_, Some((source, _))) => CanvasTooltipState::Pending { source, elapsed_ms: 0.0 },
            (CanvasTooltipState::Open { .. }, None) => CanvasTooltipState::WarmGrace { remaining_ms: WARM_MS },
            (state @ CanvasTooltipState::WarmGrace { .. }, None) => state,
            (_, None) => CanvasTooltipState::Hidden,
        };
    }

    /// Advance the hover clock with unscaled milliseconds. Replays call this in event order.
    pub fn advance_tooltip(&mut self, world: &World, elapsed_ms: f32) {
        let ms = if elapsed_ms.is_finite() { elapsed_ms.max(0.0) } else { 0.0 };
        let state = self.tooltip_state();
        let input = self.tooltip_input_boundary();
        self.tooltip.epoch = input.epoch;
        self.tooltip.state = match state {
            CanvasTooltipState::WarmGrace { remaining_ms } if remaining_ms > ms =>
                CanvasTooltipState::WarmGrace { remaining_ms: remaining_ms - ms },
            active if active.active().is_some() => {
                let current = input.position.and_then(|point| hover_source(&self.frame, world, point));
                if let Some((source, trigger)) = current {
                    if active.active() != Some(source) {
                        self.update_tooltip_pointer(world);
                        return;
                    }
                    match state {
                        CanvasTooltipState::Pending { elapsed_ms, .. } if elapsed_ms + ms >= trigger.delay_ms() as f32 =>
                            CanvasTooltipState::Open { source, anchor: input.position.unwrap_or_default() },
                        CanvasTooltipState::Pending { elapsed_ms, .. } => CanvasTooltipState::Pending { source, elapsed_ms: elapsed_ms + ms },
                        open => open,
                    }
                } else { CanvasTooltipState::Hidden }
            }
            _ => CanvasTooltipState::Hidden,
        };
    }
}

fn hover_source<'a>(frame: &CanvasFrame, world: &'a World, point: [f32; 2]) -> Option<(CanvasReceiver, &'a UiTooltipTrigger)> {
    let hit = frame.hit_test_detail(point)?;
    if frame.scene_ghost_layout { return None; }
    if crate::canvas_focus::modal_panel(frame, world).is_some_and(|panel| !crate::canvas_focus::within_panel(world, hit.entity, panel)) { return None; }
    let mut entity = hit.entity;
    // A valid extracted hierarchy contains no cycles. The bound also protects stale frames
    // if a script changes ParentEntity between extraction and this input sample.
    for _ in 0..frame.nodes.len() {
        if entity == hit.canvas { return None; }
        if let Some(trigger) = world.get::<UiTooltipTrigger>(entity).filter(|trigger| trigger.enabled && !trigger.text().trim().is_empty()) {
            let node = frame.node(entity)?;
            let group = node.effective_group;
            if node.canvas != hit.canvas || !frame.active_in_world(world, entity, hit.canvas) || !group.effective_blocks_raycasts
                || group.effective_alpha <= 0.0 || frame.clipped_screen_rect(entity).is_none()
                || !trigger.show_when_disabled && (!group.effective_interactable || crate::canvas_group::own_interactable(world, entity) == Some(false))
            { return None; }
            return Some((CanvasReceiver { entity, canvas: hit.canvas }, trigger));
        }
        entity = world.get::<ParentEntity>(entity)?.0;
    }
    None
}
