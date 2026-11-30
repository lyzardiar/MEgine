//! Layout and projection shared by Canvas drawing, hit testing and editing tools.

use crate::canvas_layout::{CanvasAutoLayout, LayoutDiagnostic, LayoutDriver, LayoutElementFallback, LayoutGroupInfo, MeasuredGroup, authored_preferred_size};
use crate::canvas_projection::{CanvasProjection, ScreenMap, axis_aligned, bounds, clip_has_area, snap_to_screen};
use crate::{CanvasControlDiagnostic, CanvasControlIssue};
use bevy_ecs::prelude::*;
use me_base::{Mat3, Mat4, Vec2, Vec3};
use me_ecs::{ParentEntity, SceneActive, SiblingIndex, SiblingOrdinal, WorldTransform, sibling_sort_key};
use me_render::{Camera3D, ExtractedScene, FrameCamera};
use me_scene::{CanvasBindingSlot, CanvasRenderMode, CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasCameraBinding, SceneName, ScrollRect, UiButton, UiCanvas, UiImage, UiInputField, UiLayoutElement, UiLayoutGroup, UiText};
use me_ui::UiRect;
use me_ui::canvas_clip::{CanvasClip, ClipChainId};
use me_ui::rect_layout::{CanvasLayout, CanvasRect, CanvasScaleSpec, CanvasViewport, RectTransformSpec, contains_pixel, intersect_rect};
use me_ui::scroll_math::padded_mask_rect;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug)]
pub struct CanvasView {
    pub id: u64,
    pub viewport: CanvasViewport,
    pub camera: Option<FrameCamera>,
    /// Retains the extraction's selected identity when its matrices fail validation.
    pub presented_camera: Option<Entity>,
    /// Optional Scene camera for editing World canvases independently of the Game binding.
    pub world_preview: Option<FrameCamera>,
}

impl CanvasView {
    pub fn new(id: u64, viewport: CanvasViewport, camera: Option<FrameCamera>) -> Self {
        Self { id, viewport, camera, presented_camera: camera.and_then(|camera| camera.entity), world_preview: None }
    }

    pub fn from_extracted(id: u64, viewport: CanvasViewport, scene: &ExtractedScene, max_texture_side: u32) -> Self {
        Self { presented_camera: scene.active_camera, ..Self::new(id, viewport, scene.frame_camera(viewport.target_size, max_texture_side)) }
    }
}

impl From<CanvasViewport> for CanvasView {
    fn from(viewport: CanvasViewport) -> Self { Self::new(0, viewport, None) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasIssue {
    CameraRequired,
    NoPresentedSceneCamera,
    CameraMissing,
    CameraComponentMissing,
    CameraInactive,
    CameraNotPresented,
    InvalidProjection,
    InvalidCanvasTransform,
    InvalidPlaneDistance,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasDiagnostic {
    pub view_id: u64,
    pub canvas: Entity,
    pub name: String,
    pub entity: Entity,
    pub mode: CanvasRenderMode,
    pub binding: RuntimeCanvasCameraBinding,
    pub reason: CanvasIssue,
}

impl CanvasDiagnostic {
    pub fn binding_id(&self) -> Option<u64> {
        match self.binding {
            RuntimeCanvasCameraBinding::Unassigned => None,
            RuntimeCanvasCameraBinding::Entity { stable_id, .. } | RuntimeCanvasCameraBinding::Missing(stable_id) => Some(stable_id),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CanvasRoot {
    pub entity: Entity,
    pub mode: CanvasRenderMode,
    pub sorting_order: i32,
    pub depth: f32,
    pub layout: CanvasLayout,
    pub local_rect: CanvasRect,
    pub(crate) projection: CanvasProjection,
}

#[derive(Clone, Copy, Debug)]
pub struct CanvasNode {
    pub entity: Entity,
    pub canvas: Entity,
    /// The solved rect in parent space, in root coordinates along the legacy path.
    pub logical_rect: CanvasRect,
    pub parent_rect: CanvasRect,
    pub parent_local_rect: CanvasRect,
    pub target_rect: UiRect,
    /// Exact axis-aligned inherited clip for the legacy path, otherwise the viewport's coarse clip.
    pub clip: Option<UiRect>,
    pub clip_chain: Option<ClipChainId>,
    pub(crate) children_clip_chain: Option<ClipChainId>,
    pub(crate) children_clipped_out: bool,
    pub(crate) clipped_out: bool,
    pub local_rect: CanvasRect,
    /// Unsnapped transform, for authoring relative to the parent.
    pub plane_from_parent: Mat3,
    pub plane_from_local: Mat3,
    /// Inverse of the rendered transform, including any screen-space edge snapping.
    pub local_from_plane: Option<Mat3>,
    pub(crate) paint_to_plane: Mat3,
    pub(crate) root_index: usize,
    pub(crate) legacy: bool,
    pub(crate) target_scale_y: f32,
    pub(crate) pixel_perfect: bool,
    authored_preferred: [f32; 2],
    raycast_target: bool,
    button: Option<Entity>,
    button_interactable: bool,
    input: Option<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasHit {
    pub entity: Entity,
    /// The nearest ancestor button, even when it is disabled.
    pub button: Option<Entity>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasHitDetail {
    pub entity: Entity,
    pub canvas: Entity,
    pub button: Option<Entity>,
    /// The nearest input field, including a disabled field that blocks lower layers.
    pub input: Option<Entity>,
    /// An accepted hit blocks lower layers even if this flag is false.
    pub interactable: bool,
    pub point: CanvasLocalPoint,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasLocalPoint {
    pub target: [f32; 2],
    pub plane: [f32; 2],
    pub local: [f32; 2],
    pub in_view: bool,
    pub in_frustum: bool,
    pub in_rect: bool,
    pub in_clip: bool,
}

#[derive(Default)]
pub struct CanvasFrame {
    pub roots: Vec<CanvasRoot>,
    pub nodes: Vec<CanvasNode>,
    pub(crate) view: Option<CanvasView>,
    pub(crate) clips: CanvasClip,
    pub(crate) owners: HashMap<Entity, Entity>,
    pub(crate) diagnostics: Vec<CanvasDiagnostic>,
    pub(crate) control_diagnostics: Vec<CanvasControlDiagnostic>,
    pub(crate) input_text_owners: HashMap<Entity, Entity>,
    node_indices: HashMap<Entity, usize>,
    auto_layout: CanvasAutoLayout,
}

impl CanvasFrame {
    pub fn view(&self) -> Option<CanvasView> { self.view }
    pub fn node(&self, entity: Entity) -> Option<&CanvasNode> { self.nodes.get(*self.node_indices.get(&entity)?) }
    pub fn root(&self, entity: Entity) -> Option<&CanvasRoot> { self.roots.iter().find(|root| root.entity == entity) }
    pub fn layout(&self, canvas: Entity) -> Option<CanvasLayout> { Some(self.root(canvas)?.layout) }
    pub fn clips(&self) -> &CanvasClip { &self.clips }
    pub fn diagnostics(&self) -> &[CanvasDiagnostic] { &self.diagnostics }
    pub fn layout_diagnostics(&self) -> &[LayoutDiagnostic] { &self.auto_layout.diagnostics }
    pub fn layout_driver(&self, child: Entity) -> Option<LayoutDriver> {
        self.node(child)?;
        self.auto_layout.slots.get(&child).map(|&(_, driver)| driver)
    }
    /// Unrotated slot in the direct parent's Y-up local coordinates.
    pub fn layout_slot(&self, child: Entity) -> Option<CanvasRect> {
        self.node(child)?;
        self.auto_layout.slots.get(&child).map(|&(slot, _)| slot)
    }
    pub fn layout_group_info(&self, parent: Entity) -> Option<LayoutGroupInfo> { self.auto_layout.groups.get(&parent).copied() }
    pub fn layout_element_fallback(&self, entity: Entity) -> Option<LayoutElementFallback> {
        let node = self.node(entity)?;
        if node.entity == node.canvas { return None; }
        Some(self.auto_layout.fallbacks.get(&entity).copied().unwrap_or(LayoutElementFallback {
            min: [0.0; 2], preferred: node.authored_preferred, flexible: [0.0; 2], measured: false,
        }))
    }
    pub fn control_diagnostics(&self) -> &[CanvasControlDiagnostic] { &self.control_diagnostics }

    pub(crate) fn active_in_world(&self, world: &World, entity: Entity, canvas: Entity) -> bool {
        if self.owners.get(&entity) != Some(&canvas) { return false; }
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

    /// Project from the node's Y-up local space to final target pixels, including edge snapping.
    pub fn project_local(&self, entity: Entity, local: [f32; 2]) -> Option<[f32; 2]> {
        let node = self.node(entity)?;
        let projection = self.roots[node.root_index].projection;
        Some(projection.project(node.paint_to_plane.transform_point2(local.into()))?.to_array())
    }

    /// Project a point in the root's common plane, for Clip and authoring guides.
    pub fn project_plane(&self, canvas: Entity, plane: [f32; 2]) -> Option<[f32; 2]> {
        Some(self.root(canvas)?.projection.project(plane.into())?.to_array())
    }

    /// Return the plane intersection even outside the rect, Clip chain, viewport or clip depth.
    pub fn window_to_local(&self, entity: Entity, window: [f32; 2]) -> Option<CanvasLocalPoint> {
        let node = self.node(entity)?;
        let viewport = self.view?.viewport;
        let old_target = viewport.window_to_target(window);
        let mut target = viewport.window_to_target_unbounded(window)?;
        if node.legacy { target = old_target.unwrap_or(target); }
        let sample = self.roots[node.root_index].projection.unproject(target.into())?;
        self.local_at(node, target, old_target, sample)
    }

    pub fn window_to_parent(&self, entity: Entity, window: [f32; 2]) -> Option<[f32; 2]> {
        let node = self.node(entity)?;
        let point = self.window_to_local(entity, window)?;
        Some(node.plane_from_parent.try_inverse()?.transform_point2(point.plane.into()).to_array())
    }

    fn local_at(&self, node: &CanvasNode, target: [f32; 2], old_target: Option<[f32; 2]>, (plane, in_frustum): (Vec2, bool)) -> Option<CanvasLocalPoint> {
        let projection = self.roots[node.root_index].projection;
        let local = node.local_from_plane?.transform_point2(plane);
        if !local.is_finite() { return None; }
        let (in_view, in_rect, in_clip) = if node.legacy {
            let pixel = old_target.unwrap_or(target);
            (old_target.is_some(), contains_pixel(node.target_rect, pixel), node.clip.is_some_and(|clip| contains_pixel(clip, pixel)))
        } else {
            (contains_pixel(projection.visible, target), node.local_rect.contains(local), !node.clipped_out && self.clips.contains(node.clip_chain, plane))
        };
        Some(CanvasLocalPoint { target, plane: plane.to_array(), local: local.to_array(), in_view, in_frustum, in_rect, in_clip })
    }

    pub fn hit_test_detail(&self, window: [f32; 2]) -> Option<CanvasHitDetail> {
        let viewport = self.view?.viewport;
        let target = viewport.window_to_target_unbounded(window)?;
        let old_target = viewport.window_to_target(window);
        let mut current_root = None;
        let mut sample = None;
        self.nodes.iter().rev().filter(|node| node.raycast_target && !node.clipped_out).find_map(|node| {
            let projection = self.roots[node.root_index].projection;
            let point = if node.legacy {
                let pixel = old_target?;
                if !contains_pixel(node.target_rect, pixel) || !node.clip.is_some_and(|clip| contains_pixel(clip, pixel)) { return None; }
                self.local_at(node, pixel, old_target, projection.unproject(pixel.into())?)?
            } else {
                if !contains_pixel(projection.visible, target) { return None; }
                if current_root != Some(node.root_index) {
                    current_root = Some(node.root_index);
                    sample = projection.unproject(target.into());
                }
                self.local_at(node, target, old_target, sample?)?
            };
            (point.in_view && point.in_frustum && point.in_rect && point.in_clip).then_some(CanvasHitDetail {
                entity: node.entity, canvas: node.canvas, button: node.button, input: node.input, interactable: node.button_interactable, point,
            })
        })
    }

    pub fn hit_test(&self, window: [f32; 2]) -> Option<CanvasHit> {
        self.hit_test_detail(window).map(|hit| CanvasHit { entity: hit.entity, button: hit.button })
    }

    pub(crate) fn rebuild(&mut self, world: &mut World, view: CanvasView) {
        self.nodes.clear();
        self.roots.clear();
        self.owners.clear();
        self.clips.clear();
        self.node_indices.clear();
        self.diagnostics.clear();
        self.auto_layout.clear();
        self.control_diagnostics.clear();
        self.input_text_owners.clear();
        self.view = Some(view);
        if !view.viewport.is_valid() || world.query::<&UiCanvas>().iter(world).next().is_none() { return; }
        let hierarchy = CanvasHierarchy::extract(world);
        let mut roots = Vec::new();
        for &entity in &hierarchy.active_preorder {
            let Some(canvas) = world.get::<UiCanvas>(entity) else { continue; };
            match prepare_root(world, &hierarchy, view, entity, *canvas) {
                Ok(Some(root)) => roots.push(root),
                Ok(None) => {}
                Err(reason) => self.report(world, view.id, entity, entity, *canvas, reason),
            }
        }
        roots.sort_by(|a, b| {
            mode_order(a.mode).cmp(&mode_order(b.mode)).then_with(|| a.sorting_order.cmp(&b.sorting_order))
                .then_with(|| b.depth.partial_cmp(&a.depth).unwrap_or(std::cmp::Ordering::Equal))
        });
        self.roots = roots;
        let has_auto_layout = world.query_filtered::<Entity, Or<(With<UiLayoutGroup>, With<UiLayoutElement>)>>().iter(world).next().is_some();
        for index in 0..self.roots.len() {
            let groups = if has_auto_layout { self.auto_layout.measure_root(world, &hierarchy, self.roots[index].entity, view.id) } else { HashMap::new() };
            self.append_root(world, &hierarchy, view, index, groups);
        }
        for node in &self.nodes {
            let issue = if world.get::<ScrollRect>(node.entity).is_some() {
                crate::canvas_scroll::scroll_binding(world, node.entity).err()
            } else { None };
            if let Some(issue) = issue {
                self.control_diagnostics.push(CanvasControlDiagnostic::new(view.id, node.canvas, node.entity, issue));
            }
            if world.get::<UiInputField>(node.entity).is_some() {
                match CanvasBindingSlot::InputText.resolve(world, node.entity) {
                    Ok(text) => { self.input_text_owners.insert(text, node.entity); }
                    Err(error) => self.control_diagnostics.push(CanvasControlDiagnostic::new(view.id, node.canvas, node.entity, CanvasControlIssue::InputTextTargetMissing(error))),
                }
            }
        }
    }

    fn report(&mut self, world: &World, view_id: u64, canvas: Entity, entity: Entity, authored: UiCanvas, reason: CanvasIssue) {
        self.diagnostics.push(CanvasDiagnostic {
            view_id, canvas, entity, mode: authored.render_mode, binding: authored.camera_binding, reason,
            name: world.get::<SceneName>(canvas).map_or_else(String::new, |name| name.0.clone()),
        });
    }

    fn append_root(&mut self, world: &World, hierarchy: &CanvasHierarchy, view: CanvasView, root_index: usize, mut groups: HashMap<Entity, MeasuredGroup>) {
        let root = self.roots[root_index];
        let authored = *world.get::<UiCanvas>(root.entity).unwrap();
        let overlay = root.mode == CanvasRenderMode::ScreenSpaceOverlay;
        let mut stack = vec![Branch {
            entity: root.entity, parent_local: root.local_rect, parent_logical: root.local_rect, plane_from_parent: Mat3::IDENTITY,
            clip: Some(root.projection.visible), chain: None, button: None, input: None, legacy: overlay, clipped_out: false, has_mask: false,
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
            let mut child = Branch { button, input, ..branch };
            if is_root || authored_rect.is_some() {
                let angle = authored_rect.map_or(0.0, |rect| rect.rotation_degrees % 360.0);
                if authored_rect.is_some_and(|rect| !rect_is_finite(rect)) {
                    self.report(world, view.id, root.entity, entity, authored, CanvasIssue::InvalidCanvasTransform);
                    continue;
                }
                let legacy = branch.legacy && angle == 0.0;
                let slot = self.auto_layout.slots.get(&entity).map(|&(slot, _)| slot);
                let (local_rect, placed, plane_from_local) = authored_rect.map_or(
                    (root.local_rect, root.local_rect, Mat3::IDENTITY),
                    |rect| place_node(branch, rect, angle, slot.unwrap_or_else(|| rect_spec(rect).solve(branch.parent_local))),
                );
                let logical_rect = if !legacy {
                    placed
                } else if let Some(slot) = slot {
                    // The legacy overlay's target conversion consumes root coordinates.
                    let offset = Vec2::from_array(branch.parent_logical.min) - Vec2::from_array(branch.parent_local.min);
                    CanvasRect { min: (Vec2::from_array(slot.min) + offset).to_array(), max: (Vec2::from_array(slot.max) + offset).to_array() }
                } else {
                    authored_rect.map_or(root.local_rect, |rect| rect_spec(rect).solve(branch.parent_logical))
                };
                if !plane_from_local.is_finite() || !local_rect.size().is_finite() || !logical_rect.size().is_finite() {
                    self.report(world, view.id, root.entity, entity, authored, CanvasIssue::InvalidCanvasTransform);
                    continue;
                }
                let (paint_to_plane, target_rect) = paint_geometry(root, authored, local_rect, logical_rect, plane_from_local, legacy);
                let local_from_plane = paint_to_plane.try_inverse().filter(Mat3::is_finite);
                let clip = if branch.clipped_out { None } else if legacy { branch.clip } else { Some(root.projection.visible) };
                let image = world.get::<UiImage>(entity);
                let raycast_target = is_input || image.is_some_and(|image| image.raycast_target) || world.get::<UiText>(entity).is_some_and(|text| text.raycast_target);
                let button_interactable = input.and_then(|input| world.get::<UiInputField>(input)).is_some_and(|field| field.interactable)
                    || button.and_then(|button| world.get::<UiButton>(button)).is_some_and(|button| button.interactable);
                child = Branch { parent_local: local_rect, parent_logical: logical_rect, plane_from_parent: plane_from_local, legacy, ..child };
                let image_clip = image.is_some_and(|image| image.clip_children);
                let mut applied_clip = None;
                if let Some(mask) = world.get::<RectMask2D>(entity).filter(|mask| mask.enabled) {
                    child.has_mask = true;
                    if mask.padding.iter().any(|pad| !pad.is_finite()) {
                        self.control_diagnostics.push(CanvasControlDiagnostic::new(view.id, root.entity, entity, CanvasControlIssue::InvalidMaskPadding));
                    }
                    let padded = padded_mask_rect(local_rect, mask.padding, image_clip);
                    if padded.is_none() {
                        self.control_diagnostics.push(CanvasControlDiagnostic::new(view.id, root.entity, entity, CanvasControlIssue::EmptyMask));
                    }
                    child.chain = Some(self.clips.push_rect(branch.chain, padded.unwrap_or(local_rect), padded.and(local_from_plane)));
                    applied_clip = padded;
                    child.clipped_out |= padded.is_none() || local_from_plane.is_none();
                    if legacy {
                        child.clip = branch.clip.and_then(|clip| {
                            let padded_target = bounds(padded?, |p| root.projection.project(paint_to_plane.transform_point2(p)))?;
                            intersect_rect(clip, padded_target)
                        });
                        child.clipped_out |= child.clip.is_none();
                    }
                } else if image_clip {
                    child.chain = Some(self.clips.push_rect(branch.chain, local_rect, local_from_plane));
                    applied_clip = Some(local_rect);
                    if legacy { child.clip = branch.clip.and_then(|clip| intersect_rect(clip, target_rect)); }
                }
                if child.has_mask && !child.clipped_out && let Some(applied) = applied_clip {
                    child.clipped_out = if legacy { child.clip.is_none() }
                        else { !clip_has_area(applied, paint_to_plane, root.projection, self.clips.chain(child.chain)) };
                }
                self.node_indices.insert(entity, self.nodes.len());
                self.nodes.push(CanvasNode {
                    entity, canvas: root.entity, logical_rect, parent_rect: if legacy { branch.parent_logical } else { branch.parent_local }, parent_local_rect: branch.parent_local,
                    target_rect, clip, clip_chain: branch.chain, children_clip_chain: child.chain, children_clipped_out: child.clipped_out,
                    clipped_out: branch.clipped_out,
                    local_rect, plane_from_parent: branch.plane_from_parent, plane_from_local,
                    local_from_plane, paint_to_plane, root_index, legacy, pixel_perfect: legacy && authored.pixel_perfect,
                    target_scale_y: if legacy { root.layout.target_scale()[1] } else { 1.0 }, raycast_target, button, button_interactable, input,
                    authored_preferred: authored_rect.map_or([0.0; 2], authored_preferred_size),
                });
                if let Some(group) = groups.remove(&entity) {
                    self.auto_layout.arrange_group(world, entity, group, local_rect, child.chain.is_some());
                }
            }
            self.owners.insert(entity, root.entity);
            stack.extend(hierarchy.children_of(entity).rev().map(|entity| Branch { entity, ..child }));
        }
    }
}

fn mode_order(mode: CanvasRenderMode) -> u8 {
    match mode {
        CanvasRenderMode::WorldSpace => 0,
        CanvasRenderMode::ScreenSpaceCamera => 1,
        CanvasRenderMode::ScreenSpaceOverlay => 2,
    }
}

/// Build a standalone frame for drawing, tool guides and hit testing.
pub fn layout_frame(world: &mut World, view: CanvasView) -> CanvasFrame {
    let mut frame = CanvasFrame::default();
    frame.rebuild(world, view);
    frame
}

fn prepare_root(world: &World, hierarchy: &CanvasHierarchy, view: CanvasView, entity: Entity, canvas: UiCanvas) -> Result<Option<CanvasRoot>, CanvasIssue> {
    let viewport = view.viewport;
    let target_size = viewport.target_size;
    let mode = canvas.render_mode;
    let (layout, local_rect, projection, depth) = if mode == CanvasRenderMode::ScreenSpaceOverlay {
        let layout = canvas_layout(world, entity, viewport);
        let screen = ScreenMap { rect: viewport.target_rect(), size: valid_size(layout.logical_size)? };
        (layout, layout.root(), CanvasProjection::overlay(target_size, screen), 0.0)
    } else {
        let camera = match view.world_preview {
            Some(camera) if mode == CanvasRenderMode::WorldSpace => camera,
            _ => bound_camera(world, hierarchy, view, canvas)?,
        };
        if camera.visible_rect[2..].contains(&0) || camera.projection_rect[2..].contains(&0) { return Ok(None); }
        if mode == CanvasRenderMode::ScreenSpaceCamera {
            let d = canvas.plane_distance;
            if !d.is_finite() || d <= camera.near || d >= camera.far { return Err(CanvasIssue::InvalidPlaneDistance); }
            let [x, y, w, h] = camera.projection_rect.map(|v| v as f32);
            let mut slot = viewport.window_slot;
            slot.width *= w / target_size[0] as f32;
            slot.height *= h / target_size[1] as f32;
            let layout = canvas_layout(world, entity, CanvasViewport { window_slot: slot, target_size: [w as u32, h as u32], ..viewport });
            let screen = ScreenMap { rect: UiRect { x, y, width: w, height: h }, size: valid_size(layout.logical_size)? };
            let projection = CanvasProjection::camera(target_size, camera, screen, d).ok_or(CanvasIssue::InvalidProjection)?;
            (layout, layout.root(), projection, 0.0)
        } else {
            let rect = world.get::<RectTransform>(entity).ok_or(CanvasIssue::InvalidCanvasTransform)?;
            let size = valid_size(rect.size_delta)?;
            let pivot = Vec2::from_array(rect.pivot);
            let ppu = canvas.world_pixels_per_unit;
            if !rect.pivot.into_iter().all(|v| (0.0..=1.0).contains(&v)) || !ppu.is_finite() || ppu <= 0.0 { return Err(CanvasIssue::InvalidCanvasTransform); }
            let transform = world.get::<WorldTransform>(entity).ok_or(CanvasIssue::InvalidCanvasTransform)?.to_mat4();
            let world_from_plane = transform * Mat4::from_scale(Vec3::new(ppu.recip(), ppu.recip(), 1.0));
            let projection = CanvasProjection::world(target_size, camera, world_from_plane, None).ok_or(CanvasIssue::InvalidCanvasTransform)?;
            let depth = (transform.w_axis.truncate() - camera.position).dot(camera.forward);
            if !depth.is_finite() { return Err(CanvasIssue::InvalidCanvasTransform); }
            let layout = CanvasLayout { viewport, logical_size: rect.size_delta, scale_factor: 1.0 };
            (layout, CanvasRect { min: (-pivot * size).to_array(), max: ((Vec2::ONE - pivot) * size).to_array() }, projection, depth)
        }
    };
    Ok(Some(CanvasRoot { entity, mode, sorting_order: canvas.sorting_order, depth, layout, local_rect, projection }))
}

fn bound_camera(world: &World, hierarchy: &CanvasHierarchy, view: CanvasView, canvas: UiCanvas) -> Result<FrameCamera, CanvasIssue> {
    let entity = match canvas.camera_binding {
        RuntimeCanvasCameraBinding::Unassigned if canvas.render_mode == CanvasRenderMode::ScreenSpaceCamera => return Err(CanvasIssue::CameraRequired),
        RuntimeCanvasCameraBinding::Unassigned => view.presented_camera.ok_or(CanvasIssue::NoPresentedSceneCamera)?,
        RuntimeCanvasCameraBinding::Missing(_) => return Err(CanvasIssue::CameraMissing),
        RuntimeCanvasCameraBinding::Entity { entity, .. } => entity,
    };
    if world.get_entity(entity).is_err() { return Err(CanvasIssue::CameraMissing); }
    let component = world.get::<Camera3D>(entity).ok_or(CanvasIssue::CameraComponentMissing)?;
    if !component.active || !hierarchy.active.contains(&entity) { return Err(CanvasIssue::CameraInactive); }
    if view.presented_camera != Some(entity) { return Err(CanvasIssue::CameraNotPresented); }
    view.camera.filter(|camera| camera.entity == Some(entity)).ok_or(CanvasIssue::InvalidProjection)
}

fn valid_size(size: [f32; 2]) -> Result<Vec2, CanvasIssue> {
    let size = Vec2::from_array(size);
    if size.is_finite() && size.min_element() > 0.0 { Ok(size) } else { Err(CanvasIssue::InvalidCanvasTransform) }
}

#[derive(Clone, Copy)]
struct Branch {
    entity: Entity,
    parent_local: CanvasRect,
    parent_logical: CanvasRect,
    plane_from_parent: Mat3,
    clip: Option<UiRect>,
    chain: Option<ClipChainId>,
    button: Option<Entity>,
    input: Option<Entity>,
    legacy: bool,
    clipped_out: bool,
    has_mask: bool,
}

pub(crate) fn rect_is_finite(rect: &RectTransform) -> bool {
    rect.rotation_degrees.is_finite() && [rect.anchor_min, rect.anchor_max, rect.pivot, rect.anchored_position, rect.size_delta].into_iter().flatten().all(f32::is_finite)
}

fn place_node(branch: Branch, rect: &RectTransform, angle: f32, placed: CanvasRect) -> (CanvasRect, CanvasRect, Mat3) {
    let size = placed.size();
    let pivot = Vec2::from_array(rect.pivot) * size;
    let origin = Vec2::from_array(placed.min) + pivot;
    let local_rect = CanvasRect { min: (-pivot).to_array(), max: (size - pivot).to_array() };
    (local_rect, placed, branch.plane_from_parent * Mat3::from_scale_angle_translation(Vec2::ONE, angle.to_radians(), origin))
}

fn paint_geometry(root: CanvasRoot, authored: UiCanvas, local: CanvasRect, logical: CanvasRect, plane_from_local: Mat3, legacy: bool) -> (Mat3, UiRect) {
    let screen = root.projection.screen;
    if legacy {
        let rect = root.layout.to_target(logical, authored.pixel_perfect);
        let screen = screen.unwrap();
        let local_size = local.size();
        if local_size.min_element() <= 0.0 { return (plane_from_local, rect); }
        let min = screen.to_plane(Vec2::new(rect.x, rect.y + rect.height));
        let max = screen.to_plane(Vec2::new(rect.x + rect.width, rect.y));
        let scale = (max - min) / local_size;
        let transform = Mat3::from_scale_angle_translation(scale, 0.0, min - scale * Vec2::from_array(local.min));
        (transform, rect)
    } else {
        let transform = if let Some(screen) = screen && authored.pixel_perfect && axis_aligned(plane_from_local) {
            snap_to_screen(local, plane_from_local, screen)
        } else { plane_from_local };
        let rect = bounds(local, |p| root.projection.project(transform.transform_point2(p))).unwrap_or_default();
        (transform, rect)
    }
}

pub(crate) struct CanvasHierarchy {
    children: HashMap<Entity, Vec<Child>>,
    active_preorder: Vec<Entity>,
    active: HashSet<Entity>,
}

type Child = ((u32, usize, u32), Entity);

impl CanvasHierarchy {
    pub fn children_of(&self, entity: Entity) -> impl DoubleEndedIterator<Item = Entity> + ExactSizeIterator + '_ {
        self.children.get(&entity).map_or(&[][..], Vec::as_slice).iter().map(|&(_, child)| child)
    }

    pub fn is_active(&self, entity: Entity) -> bool { self.active.contains(&entity) }

    pub fn in_canvas(&self, world: &World, entity: Entity) -> bool { self.is_active(entity) && world.get::<UiCanvas>(entity).is_none() }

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
        for siblings in children.values_mut() { siblings.sort_unstable_by_key(|&(order, _)| order); }
        roots.sort_unstable_by_key(|&(order, _)| order);
        let mut active_preorder = Vec::new();
        let mut active = HashSet::new();
        let mut stack: Vec<_> = roots.into_iter().rev().collect();
        while let Some((_, entity)) = stack.pop() {
            if world.get::<SceneActive>(entity).is_some_and(|active| !active.0) || !active.insert(entity) { continue; }
            active_preorder.push(entity);
            if let Some(siblings) = children.get(&entity) { stack.extend(siblings.iter().rev().copied()); }
        }
        Self { children, active_preorder, active }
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
