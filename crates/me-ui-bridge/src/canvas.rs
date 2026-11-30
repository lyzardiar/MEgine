//! Scene hierarchy extraction, Canvas frame layout and pixel pointer routing.

use crate::canvas_actions::{ButtonHistory, CanvasClick, sync_demo_counters};
use bevy_ecs::prelude::*;
use me_ecs::{ParentEntity, SceneActive, SiblingIndex, SiblingOrdinal, sibling_sort_key};
use me_scene::{CanvasRenderMode, CanvasScaleMode, CanvasScaler, RectTransform, UiButton, UiCanvas, UiImage, UiText};
use me_ui::UiRect;
use me_ui::pointer::{ButtonPointer, ButtonState, PointerAction};
use me_ui::rect_layout::{CanvasLayout, CanvasRect, CanvasScaleSpec, CanvasViewport, RectTransformSpec, contains_pixel, intersect_rect};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct CanvasNode {
    pub entity: Entity,
    pub canvas: Entity,
    pub logical_rect: CanvasRect,
    pub parent_rect: CanvasRect,
    pub target_rect: UiRect,
    pub clip: Option<UiRect>,
    pub(crate) target_scale_y: f32,
    pub(crate) pixel_perfect: bool,
    raycast_target: bool,
    button: Option<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasHit {
    pub entity: Entity,
    /// The nearest ancestor button, even when it is disabled.
    pub button: Option<Entity>,
}

#[derive(Default)]
pub struct CanvasFrame {
    pub nodes: Vec<CanvasNode>,
    viewport: Option<CanvasViewport>,
    layouts: HashMap<Entity, CanvasLayout>,
}

impl CanvasFrame {
    pub fn node(&self, entity: Entity) -> Option<&CanvasNode> {
        self.nodes.iter().find(|node| node.entity == entity)
    }

    pub fn layout(&self, canvas: Entity) -> Option<CanvasLayout> {
        self.layouts.get(&canvas).copied()
    }

    pub fn hit_test(&self, window_pixel: [f32; 2]) -> Option<CanvasHit> {
        let pixel = self.viewport?.window_to_target(window_pixel)?;
        self.nodes.iter().rev().find(|node| {
            node.raycast_target && contains_pixel(node.target_rect, pixel) && node.clip.is_some_and(|clip| contains_pixel(clip, pixel))
        }).map(|node| CanvasHit { entity: node.entity, button: node.button })
    }
}

/// One shared runtime for each game view. The host lays out before routing events and drawing.
#[derive(Resource, Default)]
pub struct CanvasRuntime {
    frame: CanvasFrame,
    pointer: ButtonPointer<Entity>,
    pointer_position: Option<[f32; 2]>,
    history: HashMap<Entity, ButtonHistory>,
}

impl CanvasRuntime {
    /// Start a play session after the host has loaded the scene or captured its edit snapshot.
    pub fn begin_play(&mut self, world: &mut World) {
        self.reset_interaction();
        sync_demo_counters(world);
    }

    pub fn frame(&self) -> &CanvasFrame {
        &self.frame
    }

    /// Use a full target viewport in Player and the letterboxed game slot in Editor.
    pub fn layout_frame(&mut self, world: &mut World, viewport: CanvasViewport) -> &CanvasFrame {
        self.frame.nodes.clear();
        self.frame.layouts.clear();
        self.frame.viewport = Some(viewport);
        if world.query::<&UiCanvas>().iter(world).next().is_some() {
            let hierarchy = CanvasHierarchy::extract(world);
            let mut canvases: Vec<_> = hierarchy.active_preorder.iter().enumerate()
                .filter_map(|(index, &entity)| Some((entity, world.get::<UiCanvas>(entity)?, index)))
                .filter(|(_, canvas, _)| canvas.render_mode == CanvasRenderMode::ScreenSpaceOverlay)
                .collect();
            canvases.sort_unstable_by_key(|&(_, canvas, index)| (canvas.sorting_order, index));
            for (entity, canvas, _) in canvases {
                self.frame.extract_canvas(world, &hierarchy, entity, canvas, viewport);
            }
        }
        self.pointer.retain_capture(|entity| self.frame.node(entity).is_some() && enabled_button(world, entity));
        self.pointer.update(self.enabled_hit(world, self.pointer_position), PointerAction::Move);
        &self.frame
    }

    /// Pass physical window pixels. A missing position represents a cursor outside the window.
    pub fn handle_pointer(&mut self, world: &mut World, position: Option<[f32; 2]>, action: PointerAction) -> Option<CanvasClick> {
        if action.cancels_capture() {
            self.cancel_pointer();
            return None;
        }
        self.pointer_position = position;
        let button = self.pointer.update(self.enabled_hit(world, position), action)?;
        let history = self.history.entry(button).or_default();
        let (click, hierarchy_changed) = history.dispatch(world, button);
        if hierarchy_changed && let Some(viewport) = self.frame.viewport {
            self.layout_frame(world, viewport);
        }
        Some(click)
    }

    pub fn button_state(&self, entity: Entity, interactable: bool) -> ButtonState {
        self.pointer.state(entity, interactable)
    }

    /// Clear capture and hover on focus loss, editor Pause, or input cancellation.
    pub fn cancel_pointer(&mut self) {
        self.pointer = ButtonPointer::default();
        self.pointer_position = None;
    }

    /// Reset a play session on Stop, restart or scene replacement.
    pub fn reset_interaction(&mut self) {
        self.cancel_pointer();
        self.history.clear();
        self.frame = CanvasFrame::default();
    }

    fn enabled_hit(&self, world: &World, position: Option<[f32; 2]>) -> Option<Entity> {
        self.frame.hit_test(position?)?.button.filter(|&entity| enabled_button(world, entity))
    }
}

fn enabled_button(world: &World, entity: Entity) -> bool {
    world.get::<UiButton>(entity).is_some_and(|button| button.interactable)
}

struct CanvasHierarchy {
    children: HashMap<Entity, Vec<Child>>,
    active_preorder: Vec<Entity>,
}

type Child = ((u32, usize, u32), Entity);

impl CanvasHierarchy {
    fn extract(world: &mut World) -> Self {
        let mut roots = Vec::new();
        let mut children: HashMap<Entity, Vec<_>> = HashMap::new();
        for (entity, parent, sibling, ordinal) in world.query::<(Entity, Option<&ParentEntity>, Option<&SiblingIndex>, Option<&SiblingOrdinal>)>().iter(world) {
            let entry = (sibling_sort_key(entity, sibling, ordinal), entity);
            if let Some(parent) = parent && world.get_entity(parent.0).is_ok() {
                children.entry(parent.0).or_default().push(entry);
            } else {
                roots.push(entry);
            }
        }
        for siblings in children.values_mut() {
            siblings.sort_unstable_by_key(|&(order, _)| order);
        }
        roots.sort_unstable_by_key(|&(order, _)| order);
        let mut active_preorder = Vec::new();
        let mut stack: Vec<_> = roots.into_iter().rev().collect();
        while let Some((_, entity)) = stack.pop() {
            if world.get::<SceneActive>(entity).is_some_and(|active| !active.0) { continue; }
            active_preorder.push(entity);
            if let Some(siblings) = children.get(&entity) {
                stack.extend(siblings.iter().rev().copied());
            }
        }
        Self { children, active_preorder }
    }
}

struct Branch {
    entity: Entity,
    parent_rect: CanvasRect,
    clip: Option<UiRect>,
    button: Option<Entity>,
}

impl CanvasFrame {
    fn extract_canvas(&mut self, world: &World, hierarchy: &CanvasHierarchy, root: Entity, canvas: &UiCanvas, viewport: CanvasViewport) {
        let layout = canvas_layout(world, root, viewport);
        self.layouts.insert(root, layout);
        let mut stack = vec![Branch { entity: root, parent_rect: layout.root(), clip: Some(viewport.target_rect()), button: None }];
        let target_scale_y = layout.target_scale()[1];
        while let Some(Branch { entity, parent_rect, clip, button }) = stack.pop() {
            if entity != root && (world.get::<UiCanvas>(entity).is_some() || world.get::<SceneActive>(entity).is_some_and(|active| !active.0)) { continue; }
            let button = if world.get::<UiButton>(entity).is_some() { Some(entity) } else { button };
            let transform = world.get::<RectTransform>(entity);
            let logical_rect = if entity == root { layout.root() } else { transform.map_or(parent_rect, |rect| rect_spec(rect).solve(parent_rect)) };
            let target_rect = layout.to_target(logical_rect, canvas.pixel_perfect);
            let image = world.get::<UiImage>(entity);
            if entity == root || transform.is_some() {
                let raycast_target = image.is_some_and(|image| image.raycast_target) || world.get::<UiText>(entity).is_some_and(|text| text.raycast_target);
                self.nodes.push(CanvasNode { entity, canvas: root, logical_rect, parent_rect, target_rect, clip, target_scale_y, pixel_perfect: canvas.pixel_perfect, raycast_target, button });
            }
            let child_clip = if image.is_some_and(|image| image.clip_children) { clip.and_then(|clip| intersect_rect(clip, target_rect)) } else { clip };
            if let Some(children) = hierarchy.children.get(&entity) {
                stack.extend(children.iter().rev().map(|&(_, entity)| Branch { entity, parent_rect: logical_rect, clip: child_clip, button }));
            }
        }
    }
}

/// Resolve authored Canvas scaling for a viewport, independently of runtime activation.
pub fn canvas_layout(world: &World, canvas: Entity, viewport: CanvasViewport) -> CanvasLayout {
    let scaler = world.get::<CanvasScaler>(canvas).copied().unwrap_or_default();
    let scale = match scaler.scale_mode {
        CanvasScaleMode::ConstantPixelSize => CanvasScaleSpec::ConstantPixelSize { scale_factor: scaler.scale_factor },
        CanvasScaleMode::ScaleWithScreenSize => CanvasScaleSpec::ScaleWithScreenSize { reference_resolution: scaler.reference_resolution, match_width_or_height: scaler.match_width_or_height },
    };
    scale.solve(viewport)
}

pub fn rect_spec(rect: &RectTransform) -> RectTransformSpec {
    RectTransformSpec { anchor_min: rect.anchor_min, anchor_max: rect.anchor_max, pivot: rect.pivot, anchored_position: rect.anchored_position, size_delta: rect.size_delta }
}
