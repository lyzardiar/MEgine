//! Build paint and hit geometry from final layout slots and scroll positions.

use super::{CanvasFrame, CanvasHierarchy, CanvasIssue, CanvasNode, CanvasView, rect_is_finite, rect_spec};
use crate::canvas_content_fit::CanvasLayoutAxisSource;
use crate::canvas_fit_scroll::ScrollBindings;
use crate::canvas_layout::authored_preferred_size;
use crate::canvas_projection::{CanvasProjection, ScreenMap, axis_aligned, bounds, paint_geometry, snap_overlay_geometry};
use crate::canvas_scrollbar::ScrollbarBindings;
use crate::{CanvasControlDiagnostic, CanvasControlIssue};
use bevy_ecs::prelude::*;
use me_base::{Mat3, Vec2};
use me_scene::{CanvasRenderMode, RectMask2D, RectTransform, UiButton, UiCanvas, UiImage, UiInputField, UiMask, UiText};
use me_ui::UiRect;
use me_ui::canvas_clip::{CanvasClip, ClipChainId};
use me_ui::rect_layout::{CanvasRect, intersect_rect};
use me_ui::scroll_math::padded_mask_rect;

impl CanvasFrame {
    pub(super) fn append_root(&mut self, world: &World, hierarchy: &CanvasHierarchy, view: CanvasView, root_index: usize, scrolls: &ScrollBindings, scrollbars: &ScrollbarBindings, slider_rects: &std::collections::HashMap<Entity, RectTransform>, preview: bool) {
        let root = self.roots[root_index];
        let authored = *world.get::<UiCanvas>(root.entity).unwrap();
        let overlay = root.mode == CanvasRenderMode::ScreenSpaceOverlay;
        let target_overlay = overlay && !root.is_projected_overlay();
        let mut stack = vec![Branch {
            entity: root.entity, parent_local: root.local_rect, parent_logical: root.local_rect, plane_from_parent: Mat3::IDENTITY,
            clip: Some(root.projection.visible), chain: None, hit_mask: None, depth: 0, button: None, input: None, receiver: None, scrollbar: None,
            legacy: target_overlay, unrotated: overlay, scale_collapsed: false, clipped_out: false, plane_clip: None,
        }];
        while let Some(branch) = stack.pop() {
            let entity = branch.entity;
            let is_root = entity == root.entity;
            if !is_root && !hierarchy.in_canvas(world, entity) { continue; }
            let is_input = world.get::<UiInputField>(entity).is_some();
            let (button, input) = if is_input { (None, Some(entity)) }
                else if world.get::<UiButton>(entity).is_some() { (Some(entity), None) }
                else { (branch.button, branch.input) };
            let authored_rect = world.get::<RectTransform>(entity).filter(|_| !is_root);
            let rect_spec = |rect: &RectTransform| rect_spec(slider_rects.get(&entity).unwrap_or(rect));
            let receiver = crate::canvas_group::own_interactable(world, entity).map(|_| entity).or(branch.receiver);
            let effective_group = self.group_states.get(&entity).copied().unwrap_or_default();
            let scrollbar = scrollbars.is_receiver(entity).then_some(entity).or(branch.scrollbar);
            let mut child = Branch { button, input, receiver, scrollbar, ..branch };
            if is_root || authored_rect.is_some() {
                let angle = authored_rect.map_or(0.0, |rect| rect.rotation_degrees % 360.0);
                let scale = if is_root { Vec2::ONE } else { super::rect_local_scale(world, entity) };
                if !scale.is_finite() || authored_rect.is_some_and(|rect| !rect_is_finite(rect)) {
                    let reason = if world.get::<UiMask>(entity).is_some_and(|mask| mask.enabled) { CanvasIssue::InvalidMaskGeometry } else { CanvasIssue::InvalidCanvasTransform };
                    self.report(world, view.id, root.entity, entity, authored, reason);
                    continue;
                }
                // Keep logical Overlay placement independent of visual scale. Only
                // translation-only subtrees may paint directly in target pixels.
                let unrotated = branch.unrotated && angle == 0.0;
                let legacy = branch.legacy && angle == 0.0 && scale == Vec2::ONE;
                let scale_collapsed = branch.scale_collapsed || scale.x == 0.0 || scale.y == 0.0;
                let mut placement = self.auto_layout.placements.get(&entity).copied();
                let virtual_height = self.virtual_contents.get(&entity).map(|&(_, height)| height);
                let grouped = self.auto_layout.slots.contains_key(&entity);
                if is_root && world.get::<me_scene::UiSafeArea>(entity).is_some() {
                    self.control_diagnostics.push(CanvasControlDiagnostic::new(view.id, root.entity, entity, CanvasControlIssue::SafeAreaOnCanvasRoot));
                }
                let safe = unrotated && !scale_collapsed && root.safe_area.is_some() && world.get::<me_scene::UiSafeArea>(entity).is_some_and(|safe| safe.enabled);
                let driven = virtual_height.is_some() || grouped || safe || (0..2).any(|axis| {
                    self.layout_axis(entity, axis).is_some_and(|info| matches!(info.source, CanvasLayoutAxisSource::SelfFitter | CanvasLayoutAxisSource::AspectRatioFitter))
                }) || self.auto_layout.cycle_fallbacks.contains(&entity);
                if grouped && let Some(rect) = authored_rect.filter(|_| scrolls.legacy_contents.contains(&entity)) {
                    // Legacy grouped content uses the authored position as its offset from the slot.
                    placement = placement.map(|slot| translate(slot, rect.anchored_position.into()));
                }
                let (local_rect, mut placed, mut plane_from_local) = authored_rect.map_or(
                    (root.local_rect, root.local_rect, Mat3::IDENTITY),
                    |rect| {
                        let mut rect = *rect;
                        if let Some(height) = virtual_height {
                            rect.anchor_min[1] = 1.0;
                            rect.anchor_max[1] = 1.0;
                            rect.pivot[1] = 1.0;
                            rect.anchored_position[1] = 0.0;
                            rect.size_delta[1] = height;
                            placement = None;
                        }
                        let placed = placement.unwrap_or_else(|| rect_spec(&rect).solve(branch.parent_local));
                        let (local, plane) = super::place_rect(branch.plane_from_parent, &rect, placed, scale);
                        (local, placed, plane)
                    },
                );
                let fit = scrolls.fitted.get(&entity).and_then(|fit| Some((*fit, self.node(fit.viewport).copied()?)));
                if let Some((binding, viewport)) = fit {
                    let delta = self.fitted_scrolls.place(binding, viewport, local_rect, plane_from_local, branch.plane_from_parent);
                    placed = translate(placed, delta);
                    let plane_delta = branch.plane_from_parent.transform_vector2(delta);
                    plane_from_local = Mat3::from_translation(plane_delta) * plane_from_local;
                }
                let logical_rect = if !unrotated {
                    placed
                } else if driven || fit.is_some() {
                    // Axis-aligned overlays consume root coordinates, including the final layout and scroll displacement.
                    let offset = Vec2::from_array(branch.parent_logical.min) - Vec2::from_array(branch.parent_local.min);
                    translate(placed, offset)
                } else {
                    authored_rect.map_or(root.local_rect, |rect| rect_spec(rect).solve(branch.parent_logical))
                };
                if !plane_from_local.is_finite() || !local_rect.size().is_finite() || !logical_rect.size().is_finite() {
                    self.report(world, view.id, root.entity, entity, authored, CanvasIssue::InvalidCanvasTransform);
                    continue;
                }
                let snap_screen = root.projection.screen.filter(|_| target_overlay && authored.pixel_perfect && axis_aligned(plane_from_local));
                let (paint_to_plane, target_rect) = if let Some(screen) = snap_screen {
                    snap_overlay_geometry(screen, local_rect, logical_rect, plane_from_local, legacy)
                } else { paint_geometry(root, authored, local_rect, logical_rect, plane_from_local, legacy) };
                let local_from_plane = paint_to_plane.try_inverse().filter(|matrix| !scale_collapsed && matrix.is_finite());
                let clipped_out = branch.clipped_out || scale_collapsed;
                let clip = if clipped_out { None } else if legacy { branch.clip } else { Some(root.projection.visible) };
                let image = world.get::<UiImage>(entity);
                let raw_image = image.is_none().then(|| world.get::<me_scene::UiRawImage>(entity)).flatten();
                let is_handle = scrollbars.handles.contains_key(&entity);
                let text = world.get::<UiText>(entity);
                let independent_raycast_target = !is_handle && (is_input || crate::canvas_standard_controls::interactable(world, entity).is_some());
                let text_raycast_target = !is_handle && text.is_some_and(|text| text.raycast_target);
                let image_raycast_target = !is_handle && image.map_or_else(|| raw_image.is_some_and(|raw| raw.raycast_target), |image| image.raycast_target);
                let receiver_group = receiver.and_then(|entity| self.group_states.get(&entity)).copied().unwrap_or_default();
                let receiver_interactable = receiver.and_then(|entity| crate::canvas_group::own_interactable(world, entity))
                    .map(|enabled| enabled && receiver_group.effective_interactable);
                let receiver_accepts_pointer = receiver_group.effective_blocks_raycasts;
                child = Branch { parent_local: local_rect, parent_logical: logical_rect, plane_from_parent: plane_from_local, legacy, unrotated, scale_collapsed, clipped_out, ..child };
                let image_clip = image.is_some_and(|image| image.clip_children);
                let mask = world.get::<RectMask2D>(entity).filter(|mask| mask.enabled);
                let local_clip = if let Some(mask) = mask {
                    if mask.padding.iter().any(|pad| !pad.is_finite()) {
                        self.control_diagnostics.push(CanvasControlDiagnostic::new(view.id, root.entity, entity, CanvasControlIssue::InvalidMaskPadding));
                    }
                    let padded = padded_mask_rect(local_rect, mask.padding, image_clip);
                    if padded.is_none() {
                        self.control_diagnostics.push(CanvasControlDiagnostic::new(view.id, root.entity, entity, CanvasControlIssue::EmptyMask));
                    }
                    Some(padded)
                } else { image_clip.then_some(Some(local_rect)) };
                if let Some(padded) = local_clip {
                    let exact_target = (padded == Some(local_rect)).then_some(target_rect);
                    child.push_clip(&mut self.clips, root.projection, padded, paint_to_plane, exact_target, snap_screen, mask);
                }
                let mut node = CanvasNode {
                    entity, canvas: root.entity, logical_rect, effective_parent_rect: placed,
                    parent_rect: if unrotated { branch.parent_logical } else { branch.parent_local }, parent_local_rect: branch.parent_local,
                    target_rect, clip, clip_chain: branch.chain, children_clip_chain: child.chain, children_clipped_out: child.clipped_out,
                    clipped_out, scale_collapsed, hit_mask: branch.hit_mask, stencil_depth: branch.depth,
                    local_rect, plane_from_parent: branch.plane_from_parent, plane_from_local,
                    local_from_plane, paint_to_plane, root_index, legacy, target_aligned: snap_screen.is_some(), pixel_perfect: legacy && authored.pixel_perfect,
                    target_scale_y: if legacy { root.layout.target_scale()[1] } else { 1.0 }, independent_raycast_target, image_raycast_target, scrollbar_ancestor: branch.scrollbar,
                    text_raycast_target,
                    image_hit_rect: image.and_then(|image| padded_hit_rect(local_rect, image.raycast_padding))
                        .or_else(|| raw_image.and_then(|raw| padded_hit_rect(local_rect, raw.raycast_padding))),
                    text_hit_rect: text.and_then(|text| padded_hit_rect(local_rect, text.raycast_padding)),
                    effective_group, button, receiver_interactable, receiver_accepts_pointer, input,
                    authored_preferred: authored_rect.map_or([0.0; 2], authored_preferred_size),
                };
                if !preview && !self.scene_ghost_layout && !node.clipped_out && let Some(mask) = world.get::<UiMask>(entity).filter(|mask| mask.enabled) {
                    if !mask.alpha_cutoff.is_finite() {
                        self.report(world, view.id, root.entity, entity, authored, CanvasIssue::InvalidMaskCutoff);
                    }
                    match self.build_mask(world, &node, image, *mask) {
                        Ok(Some(index)) => {
                            node.hit_mask = Some(index);
                            node.stencil_depth += 1;
                            child.hit_mask = node.hit_mask;
                            child.depth = node.stencil_depth;
                        }
                        result => {
                            if let Err(reason) = result { self.report(world, view.id, root.entity, entity, authored, reason); }
                            node.clipped_out = true;
                            child.clipped_out = true;
                            node.children_clipped_out = true;
                        }
                    }
                }
                if !preview && !self.scene_ghost_layout && let Some(image) = image {
                    self.build_image_alpha_hit(world, view.id, &node, image);
                }
                self.node_indices.insert(entity, self.nodes.len());
                self.nodes.push(node);
                if let Some(group) = self.auto_layout.groups.get_mut(&entity) { group.clipped = child.chain.is_some(); }
            }
            self.owners.insert(entity, root.entity);
            stack.extend(hierarchy.children_of(entity).rev().map(|entity| Branch { entity, ..child }));
        }
    }
}

fn padded_hit_rect(rect: CanvasRect, padding: [f32; 4]) -> Option<CanvasRect> {
    if padding == [0.0; 4] { return None; }
    let [left, bottom, right, top] = padding;
    let min = [rect.min[0] + left, rect.min[1] + bottom];
    let max = [rect.max[0] - right, rect.max[1] - top];
    if !rect.size().cmpgt(Vec2::ZERO).all() || !min.into_iter().chain(max).all(f32::is_finite) {
        return Some(CanvasRect { min: [0.0; 2], max: [0.0; 2] });
    }
    // Do not reorder inverted edges. Excessive insets intentionally leave an empty hit area.
    Some(CanvasRect { min, max })
}

fn translate(rect: CanvasRect, offset: Vec2) -> CanvasRect {
    CanvasRect { min: (Vec2::from_array(rect.min) + offset).to_array(), max: (Vec2::from_array(rect.max) + offset).to_array() }
}

#[derive(Clone, Copy)]
struct Branch {
    entity: Entity,
    parent_local: CanvasRect,
    parent_logical: CanvasRect,
    plane_from_parent: Mat3,
    clip: Option<UiRect>,
    chain: Option<ClipChainId>,
    hit_mask: Option<usize>,
    depth: u8,
    button: Option<Entity>,
    input: Option<Entity>,
    receiver: Option<Entity>,
    scrollbar: Option<Entity>,
    legacy: bool,
    unrotated: bool,
    scale_collapsed: bool,
    clipped_out: bool,
    plane_clip: Option<UiRect>,
}

impl Branch {
    fn push_clip(&mut self, clips: &mut CanvasClip, projection: CanvasProjection, local: Option<CanvasRect>, paint_to_plane: Mat3, exact_target: Option<UiRect>, snap_screen: Option<ScreenMap>, mask: Option<&RectMask2D>) {
        let plane = local.filter(|rect| rect.size().cmpgt(Vec2::ZERO).all())
            .and_then(|rect| bounds(rect, |point| Some(paint_to_plane.transform_point2(point)).filter(|point| point.is_finite())))
            .filter(|rect| rect.width.is_finite() && rect.height.is_finite() && rect.width > 0.0 && rect.height > 0.0);
        let as_canvas_rect = |rect: UiRect| CanvasRect { min: [rect.x, rect.y], max: [rect.x + rect.width, rect.y + rect.height] };
        let rect = plane.map(as_canvas_rect).unwrap_or(CanvasRect { min: [0.0; 2], max: [0.0; 2] });
        let target = snap_screen.and_then(|screen| {
            exact_target.or_else(|| bounds(local?, |point| Some(screen.overlay_target(paint_to_plane.transform_point2(point), false))))
        });
        // Preserve the oriented clip of existing UiImages. RectMask2D uses a plane AABB.
        self.chain = Some(if let Some(target) = target.filter(|_| plane.is_some()) {
            clips.push_target_rect(self.chain, rect, target, mask.map_or([0; 2], |mask| mask.softness))
        } else if let Some(mask) = mask {
            if plane.is_some() { clips.push_plane_rect(self.chain, rect, mask.softness) } else { clips.push_rect(self.chain, rect, None) }
        } else {
            clips.push_rect(self.chain, local.unwrap_or(rect), paint_to_plane.try_inverse())
        });
        self.plane_clip = plane.and_then(|rect| self.plane_clip.map_or(Some(rect), |parent| intersect_rect(rect, parent)));
        self.clipped_out |= self.plane_clip.is_none();
        if self.legacy {
            let target = target.or(exact_target).or_else(|| bounds(local?, |point| projection.project(paint_to_plane.transform_point2(point))));
            self.clip = self.clip.and_then(|visible| intersect_rect(visible, target?));
            self.clipped_out |= self.clip.is_none();
        }
    }
}
