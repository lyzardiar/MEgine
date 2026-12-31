//! Canvas control bindings and diagnostics shared by the hosts.

use crate::CanvasFrame;
use bevy_ecs::prelude::*;
use me_ecs::{ParentEntity, SceneActive};
use me_scene::{CanvasBindingSlot, ScrollRect, UiCanvas, UiInputField};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasControlIssue {
    InvalidMaskPadding,
    SafeAreaOnCanvasRoot,
    EmptyMask,
    ScrollContentUnassigned,
    InvalidScrollViewport(me_scene::CanvasBindingError),
    InvalidScrollContent(me_scene::CanvasBindingError),
    InputTextTargetMissing(me_scene::CanvasBindingError),
    InvalidImageAlphaThreshold,
    ImageAlphaUnavailable(crate::CanvasImageAlphaSourceIssue),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasControlDiagnostic {
    pub view_id: u64,
    pub canvas: Entity,
    pub entity: Entity,
    pub issue: CanvasControlIssue,
}

impl CanvasControlDiagnostic {
    pub(crate) fn new(view_id: u64, canvas: Entity, entity: Entity, issue: CanvasControlIssue) -> Self {
        Self { view_id, canvas, entity, issue }
    }
}

impl CanvasFrame {
    pub(crate) fn active_in_world(&self, world: &World, entity: Entity, canvas: Entity) -> bool {
        if self.owners.get(&entity) != Some(&canvas) { return false; }
        active_under_canvas(world, entity, canvas)
    }
}

pub(crate) fn active_under_canvas(world: &World, entity: Entity, canvas: Entity) -> bool {
        let mut ancestor = entity;
        let mut reached_canvas = false;
        for _ in 0..=world.entities().len() {
            if world.get_entity(ancestor).is_err() || world.get::<SceneActive>(ancestor).is_some_and(|active| !active.0) { return false; }
            if !reached_canvas && world.get::<UiCanvas>(ancestor).is_some() {
                if ancestor != canvas { return false; }
                reached_canvas = true;
            }
            let Some(parent) = world.get::<ParentEntity>(ancestor) else { return reached_canvas; };
            if world.get_entity(parent.0).is_err() { return reached_canvas; }
            ancestor = parent.0;
        }
        false
}

impl CanvasFrame {
    pub(crate) fn validate_control_bindings(&mut self, world: &World, view_id: u64) {
        for node in &self.nodes {
            let issue = if world.get::<ScrollRect>(node.entity).is_some() {
                crate::canvas_scroll::scroll_binding(world, node.entity).err()
            } else { None };
            if let Some(issue) = issue {
                self.control_diagnostics.push(CanvasControlDiagnostic::new(view_id, node.canvas, node.entity, issue));
            }
            if world.get::<UiInputField>(node.entity).is_some() {
                match CanvasBindingSlot::InputText.resolve(world, node.entity) {
                    Ok(text) => { self.input_text_owners.insert(text, node.entity); }
                    Err(error) => self.control_diagnostics.push(CanvasControlDiagnostic::new(view_id, node.canvas, node.entity, CanvasControlIssue::InputTextTargetMissing(error))),
                }
            }
        }
    }
}
