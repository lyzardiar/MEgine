//! Layout and projection shared by Canvas drawing, hit testing and editing tools.

use crate::canvas_input_field::CanvasInputFields;
use crate::canvas_content_fit::{CanvasAspectFitStatus, CanvasAutoLayout, CanvasLayoutAxis, CanvasTextIntrinsic, ContentFitIssue};
use crate::canvas_layout::{LayoutDiagnostic, LayoutDriver, LayoutElementFallback, LayoutGroupInfo};
use crate::canvas_fit_scroll::{FittedScrolls, ScrollBindings};
use crate::canvas_scrollbar::{CanvasScrollbarStatus, ScrollbarBindings, ScrollbarLegacyLayout, sync_scrollbar_sizes};
use crate::canvas_projection::{CanvasProjection, ScreenMap};
use crate::CanvasControlDiagnostic;
use bevy_ecs::prelude::*;
use me_base::{Mat3, Mat4, Vec2, Vec3};
use me_ecs::{ParentEntity, SceneActive, SiblingIndex, SiblingOrdinal, WorldTransform, sibling_sort_key};
use me_ecs::transform::RuntimeDisplayTransforms;
use me_render::{Camera3D, ExtractedScene, FrameCamera};
use me_scene::{CanvasRenderMode, CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, RectTransform, RuntimeCanvasCameraBinding, SceneLayer, SceneName, UiCanvas};
use me_ui::{TextEngine, UiRect};
use me_ui::canvas_clip::{CanvasClip, ClipChainId};
use me_ui::rect_layout::{CanvasLayout, CanvasRect, CanvasScaleSpec, CanvasViewport, RectTransformSpec, contains_pixel};
use std::collections::{HashMap, HashSet};
use crate::canvas_font::CanvasFrameFonts;
use crate::canvas_script_layout::CanvasGeometryKey;

#[path = "canvas_nodes.rs"]
mod nodes;
#[path = "canvas_hierarchy.rs"]
mod hierarchy;

#[cfg(test)]
#[path = "canvas_scale_tests.rs"]
mod scale_tests;

/// Canvas roots already carry their own projection, including WorldTransform in World Space.
pub(crate) fn rect_local_scale(world: &World, entity: Entity) -> Vec2 {
    world.get::<me_ecs::LocalTransform>(entity).map_or(Vec2::ONE, |local| local.scale_vec().truncate())
}

pub(crate) fn place_rect(parent: Mat3, rect: &RectTransform, placed: CanvasRect, scale: Vec2) -> (CanvasRect, Mat3) {
    let size = placed.size();
    let pivot = Vec2::from_array(rect.pivot) * size;
    let origin = Vec2::from_array(placed.min) + pivot;
    let local = CanvasRect { min: (-pivot).to_array(), max: (size - pivot).to_array() };
    (local, parent * me_ui::rect_layout::rect_local_transform(origin, rect.rotation_degrees, scale))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasView {
    pub id: u64,
    pub viewport: CanvasViewport,
    pub safe_insets: crate::SafeAreaInsets,
    pub orientation: crate::ScreenOrientation,
    /// Lay out screen canvases in output pixels when a host embeds a fixed-resolution display.
    pub layout_in_target_pixels: bool,
    pub camera: Option<FrameCamera>,
    /// Retains the extraction's selected identity when its matrices fail validation.
    pub presented_camera: Option<Entity>,
    /// Use the same runtime pose source as the extracted camera and scene objects.
    pub uses_runtime_display: bool,
    /// Optional Scene camera for editing World canvases independently of the Game binding.
    pub world_preview: Option<FrameCamera>,
    /// Layout reference and independent Scene camera for Overlay authoring.
    pub overlay_preview: Option<(CanvasViewport, Option<FrameCamera>)>,
}

impl CanvasView {
    pub fn new(id: u64, viewport: CanvasViewport, camera: Option<FrameCamera>) -> Self {
        Self { id, viewport, safe_insets: crate::SafeAreaInsets::ZERO, orientation: crate::ScreenOrientation::from_size(viewport.target_size), layout_in_target_pixels: false, camera, presented_camera: camera.and_then(|camera| camera.entity), uses_runtime_display: false, world_preview: None, overlay_preview: None }
    }

    pub fn from_extracted(id: u64, viewport: CanvasViewport, scene: &ExtractedScene, max_texture_side: u32) -> Self {
        Self { presented_camera: scene.active_camera, uses_runtime_display: scene.uses_runtime_display, ..Self::new(id, viewport, scene.frame_camera(viewport.target_size, max_texture_side)) }
    }

    pub fn with_safe_area(mut self, insets: crate::SafeAreaInsets, orientation: crate::ScreenOrientation) -> Self {
        self.safe_insets = if self.viewport.is_valid() { insets.sanitize(self.viewport.window_slot) } else { crate::SafeAreaInsets::ZERO };
        self.orientation = orientation;
        self
    }

    pub(crate) fn is_main_game(self) -> bool {
        self.id != 0 && self.id != crate::render_texture::AUX_CANVAS_VIEW && self.world_preview.is_none() && self.overlay_preview.is_none()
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
    InvalidMaskCutoff,
    MissingMaskImage,
    MissingMaskSprite,
    InvalidMaskGeometry,
    MaskDepthExceeded,
}

impl CanvasIssue {
    pub fn is_image_mask(self) -> bool {
        matches!(self, Self::InvalidMaskCutoff | Self::MissingMaskImage | Self::MissingMaskSprite | Self::InvalidMaskGeometry | Self::MaskDepthExceeded)
    }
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

    pub fn same_occurrence(&self, other: &Self) -> bool {
        self.view_id == other.view_id && self.canvas == other.canvas && self.entity == other.entity
            && self.mode == other.mode && self.reason == other.reason && self.binding == other.binding
    }

    /// Emit a confirmed layout diagnostic. Hosts that publish resources after
    /// reference layout may call this once that publication has completed.
    pub fn trace_warning(&self) {
        tracing::warn!(target: "me_ui_bridge::canvas_input", view_id = self.view_id,
            canvas_id = self.canvas.to_bits(), node_id = self.entity.to_bits(), canvas = %self.name,
            mode = ?self.mode, binding_id = ?self.binding_id(), reason = ?self.reason, "Canvas layout failed");
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasRoot {
    pub entity: Entity,
    pub mode: CanvasRenderMode,
    pub sorting_order: i32,
    pub depth: f32,
    pub layout: CanvasLayout,
    pub local_rect: CanvasRect,
    pub owner: CanvasOwner,
    camera_order: usize,
    pub(crate) projection: CanvasProjection,
    pub(crate) safe_area: Option<CanvasRect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasOwner {
    Camera(Entity),
    Overlay,
    ScenePreview,
}

#[derive(Clone, Copy, Debug)]
pub struct CanvasNode {
    pub entity: Entity,
    pub canvas: Entity,
    /// The solved rect in parent space, in root coordinates for unrotated Overlay hierarchies.
    pub logical_rect: CanvasRect,
    /// Placement in the direct parent's Y-up space after ScrollRect translation and before rotation, scale or snapping.
    pub effective_parent_rect: CanvasRect,
    pub parent_rect: CanvasRect,
    pub parent_local_rect: CanvasRect,
    pub target_rect: UiRect,
    /// Exact axis-aligned inherited clip for the legacy path, otherwise the viewport's coarse clip.
    pub clip: Option<UiRect>,
    pub clip_chain: Option<ClipChainId>,
    pub(crate) children_clip_chain: Option<ClipChainId>,
    pub(crate) children_clipped_out: bool,
    pub(crate) clipped_out: bool,
    pub(crate) hit_mask: Option<usize>,
    pub(crate) stencil_depth: u8,
    pub local_rect: CanvasRect,
    /// Unsnapped transform, for authoring relative to the parent.
    pub plane_from_parent: Mat3,
    pub plane_from_local: Mat3,
    // A singular ancestor can acquire a spurious nonzero determinant through roundoff.
    pub(crate) scale_collapsed: bool,
    /// Inverse of the rendered transform, including any screen-space edge snapping.
    pub local_from_plane: Option<Mat3>,
    pub(crate) paint_to_plane: Mat3,
    pub(crate) root_index: usize,
    pub(crate) legacy: bool,
    pub(crate) target_scale_y: f32,
    pub(crate) pixel_perfect: bool,
    pub(crate) target_aligned: bool,
    authored_preferred: [f32; 2],
    pub(crate) independent_raycast_target: bool,
    text_raycast_target: bool,
    image_hit_rect: Option<CanvasRect>,
    text_hit_rect: Option<CanvasRect>,
    pub(crate) image_raycast_target: bool,
    scrollbar_ancestor: Option<Entity>,
    pub effective_group: me_ui::EffectiveCanvasGroup,
    button: Option<Entity>,
    receiver_interactable: Option<bool>,
    receiver_accepts_pointer: bool,
    input: Option<Entity>,
}

impl CanvasNode {
    /// Image-mask depth for this node's color and hit geometry.
    pub fn stencil_depth(&self) -> u8 { self.stencil_depth }

    pub fn raycast_candidate(&self) -> bool {
        (self.independent_raycast_target || self.image_raycast_target || self.text_raycast_target) && self.effective_group.effective_blocks_raycasts
    }

    // Keep the original pixel-edge rule for zero padding. The inverse paint transform
    // already accounts for canvas scaling, rotation, scroll displacement and snapping.
    pub(crate) fn image_contains(&self, point: CanvasLocalPoint) -> bool {
        self.image_hit_rect.map_or(point.in_rect, |rect| rect.contains(point.local.into()))
    }

    pub(crate) fn text_contains(&self, point: CanvasLocalPoint) -> bool {
        self.text_hit_rect.map_or(point.in_rect, |rect| rect.contains(point.local.into()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasHit {
    pub entity: Entity,
    /// The nearest ancestor button reached by the hit, including a disabled button.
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
    /// Geometric RectTransform containment, independent of per-graphic raycast padding.
    pub in_rect: bool,
    pub in_clip: bool,
}

type ScriptNodeEntry = (usize, CanvasRect, CanvasRect, Option<Mat3>);
type ScriptNodesCache = (std::sync::Arc<[CanvasProjection]>, std::sync::Arc<[(Entity, ScriptNodeEntry)]>);
type ScriptFilteredCache = (bevy_ecs::world::WorldId, Box<[bool]>, std::sync::Arc<HashMap<Entity, ScriptNodeEntry>>);

#[derive(Default)]
pub struct CanvasFrame {
    pub roots: Vec<CanvasRoot>,
    pub nodes: Vec<CanvasNode>,
    pub(crate) view: Option<CanvasView>,
    pub(crate) screen: Option<std::sync::Arc<crate::canvas_screen::CanvasScreenPlan>>,
    pub(crate) clips: CanvasClip,
    pub(crate) masks: crate::canvas_mask::CanvasMasks,
    pub(crate) image_alpha_hits: HashMap<Entity, crate::canvas_image_alpha_hit::ImageAlphaHit>,
    pub(crate) scene_ghost_layout: bool,
    pub(crate) owners: HashMap<Entity, Entity>,
    pub row_owners: HashMap<Entity, Entity>,
    pub(crate) virtual_contents: HashMap<Entity, (Entity, f32)>,
    pub(crate) group_states: HashMap<Entity, me_ui::EffectiveCanvasGroup>,
    pub(crate) diagnostics: Vec<CanvasDiagnostic>,
    pub(crate) control_diagnostics: Vec<CanvasControlDiagnostic>,
    pub(crate) input_text_owners: HashMap<Entity, Entity>,
    pub(crate) node_indices: HashMap<Entity, usize>,
    auto_layout: CanvasAutoLayout,
    pub(crate) fonts: CanvasFrameFonts,
    pub(crate) fitted_scrolls: FittedScrolls,
    pub(crate) scrollbars: HashMap<Entity, CanvasScrollbarStatus>,
    pub(crate) scrollbar_handles: HashMap<Entity, Entity>,
    pub(crate) scrollbar_visual_subpass: bool,
    pub(crate) scrollbar_legacy_layouts: HashMap<Entity, ScrollbarLegacyLayout>,
    pub(crate) auto_sizes: HashMap<Entity, f32>,
    pub(crate) text_links: HashMap<Entity, crate::canvas_text_links::LinkLayout>,
    pub(crate) script_geometry_key: Option<CanvasGeometryKey>,
    dirty_guard: Option<crate::canvas_dirty::CanvasDirtyGuard>,
    perf: crate::canvas_dirty::CanvasPerfMetrics,
    frame_generation: u64,
    picking_cache: std::sync::OnceLock<std::sync::Arc<Self>>,
    script_nodes_cache: std::sync::OnceLock<ScriptNodesCache>,
    script_filtered_cache: parking_lot::Mutex<Option<ScriptFilteredCache>>,
}

impl CanvasRoot {
    pub(crate) fn is_projected_overlay(self) -> bool { self.mode == CanvasRenderMode::ScreenSpaceOverlay && self.projection.screen.is_none() }
}

impl CanvasFrame {
    pub(crate) fn publish_script_coordinates(&self, world: &mut World, viewport: CanvasViewport) {
        if !viewport.is_valid() {
            me_script::ScriptCanvasLayoutSource::invalidate(world);
            return;
        }
        let picking = self.picking_snapshot();
        let key = self.script_geometry_key.clone().map(|key| key.with_scrolls(&self.fitted_scrolls));
        let coordinates = self.script_coordinates(world, viewport, key).with_raycast(move |point| {
            picking.hits_filtered(point, |_| true, false).into_iter().flatten().map(|hit| me_script::CanvasRaycastHit {
                entity: hit.entity, canvas: hit.canvas, interactable: hit.interactable,
            }).collect()
        });
        world.insert_resource(coordinates);
    }

    pub(crate) fn invalidate_caches(&mut self) {
        self.picking_cache.take();
        self.script_nodes_cache.take();
        *self.script_filtered_cache.get_mut() = None;
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.dirty_guard = None;
    }

    pub fn perf_metrics(&self) -> crate::canvas_dirty::CanvasPerfMetrics {
        self.perf
    }

    pub fn frame_generation(&self) -> u64 {
        self.frame_generation
    }

    /// Return a cached `Arc` snapshot of the data read by picking so repaints and runtime
    /// mutations cannot change a publication, and repeated snapshots within a frame are O(1).
    fn picking_snapshot(&self) -> std::sync::Arc<Self> {
        self.picking_cache.get_or_init(|| {
            std::sync::Arc::new(Self {
                roots: self.roots.clone(), nodes: self.nodes.clone(), view: self.view,
                clips: self.clips.clone(), masks: self.masks.picking_snapshot(), image_alpha_hits: self.image_alpha_hits.clone(),
                node_indices: self.node_indices.clone(), scrollbars: self.scrollbars.clone(), scrollbar_handles: self.scrollbar_handles.clone(),
                text_links: self.text_links.clone(), ..Self::default()
            })
        }).clone()
    }

    pub(crate) fn script_coordinates(&self, world: &World, viewport: CanvasViewport, key: Option<CanvasGeometryKey>) -> me_script::ScriptCanvasCoordinates {
        let (projections, all_nodes) = self.script_nodes_cache.get_or_init(|| {
            let projections: std::sync::Arc<[CanvasProjection]> = self.roots.iter().map(|root| root.projection).collect();
            let all_nodes: std::sync::Arc<[(Entity, ScriptNodeEntry)]> = self.nodes.iter().map(|node| {
                let inverse = node.plane_from_local.try_inverse().filter(|matrix| !node.scale_collapsed && matrix.is_finite());
                (node.entity, (node.root_index, node.local_rect, node.effective_parent_rect, inverse))
            }).collect();
            (projections, all_nodes)
        }).clone();
        let world_id = world.id();
        let nodes = {
            let mut cache = self.script_filtered_cache.lock();
            if let Some((cached_world, present, cached)) = cache.as_ref()
                && *cached_world == world_id
                && all_nodes.iter().zip(present.iter()).all(|((entity, _), &had)| world.get::<RectTransform>(*entity).is_some() == had)
            {
                std::sync::Arc::clone(cached)
            } else {
                let mut present = Vec::with_capacity(all_nodes.len());
                let mut filtered = HashMap::new();
                for &(entity, entry) in all_nodes.iter() {
                    let has_rect = world.get::<RectTransform>(entity).is_some();
                    present.push(has_rect);
                    if has_rect {
                        filtered.insert(entity, entry);
                    }
                }
                let filtered = std::sync::Arc::new(filtered);
                *cache = Some((world_id, present.into_boxed_slice(), std::sync::Arc::clone(&filtered)));
                filtered
            }
        };
        let point_nodes = nodes.clone();
        let to_tuple = |rect: CanvasRect| [rect.min[0], rect.min[1], rect.size().x, rect.size().y];
        let snapshot = me_script::ScriptCanvasCoordinates::with_layout(move |entity, point| {
            let &(root, rect, _, inverse) = point_nodes.get(&entity)?;
            let target = viewport.window_to_target_unbounded(point)?;
            let plane = projections[root].unproject_forward(target.into())?;
            let local = inverse?.transform_point2(plane);
            local.is_finite().then(|| (local.to_array(), rect.contains(local)))
        }, move |entity| {
            let &(_, local, parent, _) = nodes.get(&entity)?;
            Some(me_script::CanvasLayoutRects { local: to_tuple(local), parent: to_tuple(parent) })
        }).with_scrolls(self.nodes.iter().filter_map(|node| {
            let scroll = crate::canvas_scroll::script_scroll_geometry(self, world, node.entity)?;
            Some((scroll.script_binding(), scroll.script_position()))
        }));
        match key { Some(key) => snapshot.with_layout_key(key), None => snapshot }
    }

    pub fn view(&self) -> Option<CanvasView> { self.view }

    /// Borrow the engine pinned to this frame's fonts. Append methods accept that same borrowed engine.
    pub fn with_layout_text<R>(&self, use_text: impl FnOnce(&mut TextEngine) -> R) -> R {
        self.fonts.with_text(use_text)
    }
    pub fn node(&self, entity: Entity) -> Option<&CanvasNode> { self.nodes.get(*self.node_indices.get(&entity)?) }
    pub fn root(&self, entity: Entity) -> Option<&CanvasRoot> { self.roots.iter().find(|root| root.entity == entity) }
    pub fn owner(&self, canvas: Entity) -> Option<CanvasOwner> { Some(self.root(canvas)?.owner) }
    pub fn layout(&self, canvas: Entity) -> Option<CanvasLayout> { Some(self.root(canvas)?.layout) }
    pub fn plane_to_clip(&self, canvas: Entity) -> Option<Mat4> { Some(self.root(canvas)?.projection.plane_to_clip) }
    pub fn clips(&self) -> &CanvasClip { &self.clips }
    pub fn diagnostics(&self) -> &[CanvasDiagnostic] { &self.diagnostics }
    /// Per-axis logical layout values for this frame. X is 0 and Y is 1.
    pub fn layout_axis(&self, entity: Entity, axis: usize) -> Option<CanvasLayoutAxis> { self.auto_layout.axes.get(&entity)?.get(axis).copied() }
    /// Effective ownership and pre-scroll geometry for an entity with an AspectRatioFitter.
    pub fn aspect_fit_status(&self, entity: Entity) -> Option<CanvasAspectFitStatus> { self.auto_layout.aspect.get(&entity).copied() }
    /// Pass 2/4 placement in parent-local coordinates, before ScrollRect translation.
    pub fn unscrolled_layout_rect(&self, entity: Entity) -> Option<CanvasRect> {
        self.node(entity)?;
        self.auto_layout.placements.get(&entity).copied()
    }
    /// Final placement in the same coordinate space as `unscrolled_layout_rect`.
    pub fn effective_layout_rect(&self, entity: Entity) -> Option<CanvasRect> { Some(self.node(entity)?.effective_parent_rect) }
    /// Solved Aspect ownership and fallback in draw order. Status rectangles are before scrolling.
    pub fn aspect_fit_statuses(&self) -> impl Iterator<Item = CanvasAspectFitStatus> + '_ {
        self.nodes.iter().filter_map(|node| self.aspect_fit_status(node.entity))
    }
    pub(crate) fn aspect_fit_active(&self, entity: Entity) -> bool {
        self.aspect_fit_status(entity).is_some_and(|status| status.size_sources.contains(&crate::CanvasLayoutAxisSource::AspectRatioFitter))
    }
    /// Natural width and line metrics after horizontal arrangement, before element overrides.
    pub fn text_intrinsic(&self, entity: Entity) -> Option<CanvasTextIntrinsic> { self.auto_layout.text.get(&entity).copied() }
    pub fn content_fit_issues(&self) -> &[ContentFitIssue] { &self.auto_layout.issues }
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
        self.pointer_to_local(entity, window, false)
    }

    pub(crate) fn window_to_touch_local(&self, entity: Entity, window: [f32; 2]) -> Option<CanvasLocalPoint> {
        self.pointer_to_local(entity, window, true)
    }

    fn pointer_to_local(&self, entity: Entity, window: [f32; 2], touch: bool) -> Option<CanvasLocalPoint> {
        let node = self.node(entity)?;
        let viewport = self.view?.viewport;
        let mut target = viewport.window_to_target_unbounded(window)?;
        let old_target = if touch { contains_pixel(viewport.target_rect(), target).then_some(target) } else { viewport.window_to_target(window) };
        if node.legacy && !node.target_aligned { target = old_target.unwrap_or(target); }
        let sample = self.roots[node.root_index].projection.unproject(target.into())?;
        self.local_at(node, target, old_target, sample)
    }

    pub fn window_to_parent(&self, entity: Entity, window: [f32; 2]) -> Option<[f32; 2]> {
        let node = self.node(entity)?;
        let point = self.window_to_local(entity, window)?;
        Some(node.plane_from_parent.try_inverse()?.transform_point2(point.plane.into()).to_array())
    }

    pub(crate) fn local_at(&self, node: &CanvasNode, target: [f32; 2], old_target: Option<[f32; 2]>, (plane, in_frustum): (Vec2, bool)) -> Option<CanvasLocalPoint> {
        let root = self.roots[node.root_index];
        let projection = root.projection;
        let in_frustum = in_frustum && (!root.is_projected_overlay() || root.local_rect.contains(plane));
        let local = node.local_from_plane?.transform_point2(plane);
        if !local.is_finite() { return None; }
        let (in_view, in_rect, in_clip) = if node.target_aligned {
            let in_clip = if node.legacy { node.clip.is_some_and(|clip| contains_pixel(clip, target)) }
                else { self.clips.contains_at(node.clip_chain, plane, target) };
            (contains_pixel(projection.visible, target), contains_pixel(node.target_rect, target), in_clip)
        } else if node.legacy {
            let pixel = old_target.unwrap_or(target);
            (old_target.is_some(), contains_pixel(node.target_rect, pixel), node.clip.is_some_and(|clip| contains_pixel(clip, pixel)))
        } else {
            (contains_pixel(projection.visible, target), node.local_rect.contains(local), self.clips.contains_at(node.clip_chain, plane, target))
        };
        let in_clip = in_clip && !node.clipped_out && self.masks.contains(node.hit_mask, plane, target.into());
        Some(CanvasLocalPoint { target, plane: plane.to_array(), local: local.to_array(), in_view, in_frustum, in_rect, in_clip })
    }

    pub fn hit_test_detail(&self, window: [f32; 2]) -> Option<CanvasHitDetail> {
        self.hit_test_detail_filtered(window, |_| true)
    }

    pub(crate) fn hit_test_detail_filtered(&self, window: [f32; 2], include: impl Fn(Entity) -> bool) -> Option<CanvasHitDetail> {
        self.hits_filtered(window, include, false)?.next()
    }

    pub(crate) fn hit_test_detail_touch(&self, world: &World, window: [f32; 2]) -> Option<CanvasHitDetail> {
        let modal = crate::canvas_focus::modal_panel(self, world);
        self.hits_filtered(window, |entity| modal.is_none_or(|panel| crate::canvas_focus::within_panel(world, entity, panel)), true)?.next()
    }

    fn hits_filtered(&self, window: [f32; 2], include: impl Fn(Entity) -> bool, touch: bool) -> Option<impl Iterator<Item = CanvasHitDetail>> {
        let viewport = self.view?.viewport;
        let target = viewport.window_to_target_unbounded(window)?;
        let old_target = if touch {
            if !contains_pixel(viewport.target_rect(), target) { return None; }
            Some(target)
        } else { viewport.window_to_target(window) };
        let mut current_root = None;
        let mut sample = None;
        Some(self.nodes.iter().rev().filter(move |node| (node.raycast_candidate() || node.effective_group.effective_blocks_raycasts
            && self.text_raycast_candidate(node.entity)) && !node.clipped_out && self.scrollbar_handle_owner(node.entity).is_none()).filter_map(move |node| {
            if self.scrollbar_ancestor_covers(node, window) { return None; }
            let projection = self.roots[node.root_index].projection;
            let point = if node.legacy {
                let pixel = if node.target_aligned { target } else { old_target? };
                if node.image_hit_rect.is_none() && node.text_hit_rect.is_none() && !contains_pixel(node.target_rect, pixel) { return None; }
                if !node.clip.is_some_and(|clip| contains_pixel(clip, pixel)) { return None; }
                self.local_at(node, pixel, old_target, projection.unproject(pixel.into())?)?
            } else {
                if !contains_pixel(projection.visible, target) { return None; }
                if current_root != Some(node.root_index) {
                    current_root = Some(node.root_index);
                    sample = projection.unproject(target.into());
                }
                self.local_at(node, target, old_target, sample?)?
            };
            if self.outside_scrollbar_hit(node, point) { return None; }
            if !(point.in_view && point.in_frustum && point.in_clip) { return None; }
            let text_inside = node.text_contains(point);
            let image_inside = node.image_raycast_target && node.image_contains(point);
            let control_inside = node.independent_raycast_target && point.in_rect;
            if !(text_inside || image_inside || control_inside) || !include(node.entity) { return None; }
            let text_shields = text_inside && self.text_blocks_control_fallback(node.entity, point);
            (text_shields || control_inside || text_inside && node.text_raycast_target
                || image_inside && self.image_alpha_passes(node, point)
                || text_inside && self.raycast_text_link(node.entity, point).is_some()).then_some(CanvasHitDetail {
                entity: node.entity, canvas: node.canvas, button: node.button.filter(|_| !text_shields), input: node.input.filter(|_| !text_shields),
                interactable: !text_shields && node.effective_group.effective_interactable && node.receiver_interactable == Some(true) && node.receiver_accepts_pointer, point,
            })
        }))
    }

    pub(crate) fn scrollbar_ancestor_covers(&self, node: &CanvasNode, window: [f32; 2]) -> bool {
        node.scrollbar_ancestor.and_then(|entity| self.scrollbar_status(entity)).filter(|status| status.adjustable)
            .is_some_and(|status| self.window_to_local(status.receiver.entity, window).is_some_and(|point| self.scrollbar_contains(status, point)))
    }

    pub(crate) fn outside_scrollbar_hit(&self, node: &CanvasNode, point: CanvasLocalPoint) -> bool {
        self.scrollbar_status(node.entity).is_some_and(|status| status.adjustable && !self.scrollbar_contains(status, point))
    }

    pub(crate) fn hit_shields(&self, entity: Entity) -> bool {
        self.node(entity).is_some_and(|node| !node.effective_group.effective_interactable || node.receiver_interactable == Some(false))
    }

    pub fn hit_test(&self, window: [f32; 2]) -> Option<CanvasHit> {
        self.hit_test_detail(window).map(|hit| CanvasHit { entity: hit.entity, button: hit.button })
    }

    pub(crate) fn rebuild(&mut self, world: &mut World, view: CanvasView, inputs: Option<&CanvasInputFields>) {
        crate::canvas_localization::refresh(world);
        if self.view.is_some_and(|previous| previous.id != view.id) {
            self.fitted_scrolls.clear();
            self.scrollbar_legacy_layouts.clear();
            self.dirty_guard = None;
        }
        let mut active_hierarchy = view.viewport.is_valid().then(|| hierarchy::current_with_epoch(world)).flatten();
        let key = crate::canvas_dirty::RebuildKey::from_frame(
            world, view, active_hierarchy.as_ref().map_or(0, |&(_, e)| e), self.screen.as_ref(), self.fonts.identity(),
            self.scene_ghost_layout, self.scrollbar_visual_subpass, inputs, &self.virtual_contents, self.fitted_scrolls.revision(),
        );
        if let Some(guard) = &self.dirty_guard && guard.is_clean(world, key) {
            self.perf.cache_hit_count = self.perf.cache_hit_count.saturating_add(1);
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let started = std::time::Instant::now();
        let bindings = ScrollbarBindings::collect(world);
        let mut legacy = self.rebuild_geometry(world, view, inputs, &bindings, active_hierarchy.as_ref().map(|(t, _)| std::sync::Arc::clone(t)));
        if !self.scrollbar_visual_subpass && view.world_preview.is_none() && view.overlay_preview.is_none() {
            let mut layouts = std::mem::take(&mut self.scrollbar_legacy_layouts);
            if sync_scrollbar_sizes(self, world, &bindings, &mut layouts) {
                active_hierarchy = view.viewport.is_valid().then(|| hierarchy::current_with_epoch(world)).flatten();
                legacy = self.rebuild_geometry(world, view, inputs, &bindings, active_hierarchy.as_ref().map(|(t, _)| std::sync::Arc::clone(t)));
                layouts.clear();
                sync_scrollbar_sizes(self, world, &bindings, &mut layouts);
            }
            self.scrollbar_legacy_layouts = layouts;
        } else {
            self.scrollbar_legacy_layouts.clear();
        }
        if view.viewport.is_valid() {
            let legacy = legacy.into_iter().filter_map(|owner| crate::canvas_scroll::legacy_scroll_snapshot(self, world, owner).map(|entry| (owner, entry))).collect();
            self.fitted_scrolls.update_legacy(legacy);
        }
        self.rebuild_scrollbars(world, bindings);
        for status in self.scrollbars.values().filter(|status| status.adjustable) {
            let node = &mut self.nodes[self.node_indices[&status.receiver.entity]];
            (node.independent_raycast_target, node.receiver_interactable, node.receiver_accepts_pointer, node.button, node.input) =
                (true, Some(true), node.effective_group.effective_blocks_raycasts, None, None);
        }
        self.invalidate_caches();
        #[cfg(not(target_arch = "wasm32"))]
        let elapsed_us = started.elapsed().as_micros().min(u32::MAX as u128) as u32;
        #[cfg(target_arch = "wasm32")]
        let elapsed_us = 0u32;
        self.frame_generation = self.frame_generation.wrapping_add(1);
        self.perf.rebuild_count = self.perf.rebuild_count.saturating_add(1);
        self.perf.last_layout_us = elapsed_us;
        self.perf.node_count = self.nodes.len() as u32;
        self.perf.root_count = self.roots.len() as u32;
        let final_key = crate::canvas_dirty::RebuildKey::from_frame(
            world, view, active_hierarchy.as_ref().map_or(0, |&(_, e)| e), self.screen.as_ref(), self.fonts.identity(),
            self.scene_ghost_layout, self.scrollbar_visual_subpass, inputs, &self.virtual_contents, self.fitted_scrolls.revision(),
        );
        let final_hierarchy = active_hierarchy.map(|(t, _)| t).unwrap_or_default();
        self.dirty_guard = Some(crate::canvas_dirty::CanvasDirtyGuard::capture(world, final_key, &final_hierarchy, &self.roots));
    }

    pub(crate) fn rebuild_paint_only(&mut self, world: &mut World, view: CanvasView) {
        self.fonts.begin(world);
        self.scrollbar_visual_subpass = true;
        self.rebuild(world, view, None);
        self.scrollbar_visual_subpass = false;
    }

    fn rebuild_geometry(&mut self, world: &mut World, view: CanvasView, inputs: Option<&CanvasInputFields>, scrollbars: &ScrollbarBindings, cached: Option<std::sync::Arc<CanvasHierarchy>>) -> Vec<Entity> {
        let hierarchy = self.prepare_geometry(world, view, cached);
        let slider_rects = crate::canvas_slider::slider_rects(world, &hierarchy);
        let entities = hierarchy.canvas_entities(world, &self.roots);
        self.fonts.resolve_nodes(world, &entities, true);
        let text_inputs = crate::canvas_font::layout_text_inputs(world, &entities, inputs, &self.fonts, None);
        let key = (view.is_main_game() && view.viewport.is_valid() && !self.scrollbar_visual_subpass).then(|| {
            CanvasGeometryKey::new(world, view, &self.roots, &entities, &text_inputs, &slider_rects, &self.virtual_contents, self.fonts.identity())
        });
        let legacy = self.solve_geometry(world, view, &hierarchy, scrollbars, &slider_rects, &text_inputs, false).expect("normal Canvas measurement uses its fallback");
        self.script_geometry_key = key;
        self.validate_control_bindings(world, view.id);
        self.rebuild_text_links(world, text_inputs);
        legacy
    }

    pub(crate) fn prepare_geometry(&mut self, world: &World, view: CanvasView, cached: Option<std::sync::Arc<CanvasHierarchy>>) -> std::sync::Arc<CanvasHierarchy> {
        self.invalidate_caches();
        self.nodes.clear();
        self.roots.clear();
        self.owners.clear();
        self.row_owners.clear();
        self.group_states.clear();
        self.clips.clear();
        self.masks.clear();
        self.image_alpha_hits.clear();
        self.node_indices.clear();
        self.diagnostics.clear();
        self.auto_layout.clear();
        self.control_diagnostics.clear();
        self.input_text_owners.clear();
        self.script_geometry_key = None;
        self.view = Some(view);
        if !view.viewport.is_valid() { self.text_links.clear(); return Default::default(); }
        if cached.is_none() && !crate::canvas_dirty::has_component_entities::<UiCanvas>(world) {
            self.fitted_scrolls.clear();
            self.text_links.clear();
            return Default::default();
        }
        let hierarchy = cached.unwrap_or_else(|| CanvasHierarchy::extract(world).into());
        if crate::canvas_dirty::has_component_entities::<me_scene::VirtualListRowInstance>(world) {
            for &entity in &hierarchy.canvas_subtree_preorder {
                let row = if world.get::<me_scene::VirtualListRowInstance>(entity).is_some_and(|row| row.bound_key.is_some()) { Some(entity) }
                    else { world.get::<ParentEntity>(entity).and_then(|parent| self.row_owners.get(&parent.0)).copied() };
                if let Some(row) = row { self.row_owners.insert(entity, row); }
            }
        }
        crate::canvas_group::resolve_groups_into(world, &hierarchy.canvas_subtree_preorder, &mut self.group_states);
        let mut roots = Vec::new();
        for &entity in &hierarchy.canvases {
            let Some(canvas) = world.get::<UiCanvas>(entity) else { continue; };
            match prepare_root(world, &hierarchy, view, self.screen.as_deref(), entity, *canvas) {
                Ok(Some(root)) => roots.push(root),
                Ok(None) => {}
                Err(reason) => self.report(world, view.id, entity, entity, *canvas, reason),
            }
        }
        me_base::sort::sort_by(&mut roots, |a, b| {
            a.camera_order.cmp(&b.camera_order).then_with(|| mode_order(a.mode).cmp(&mode_order(b.mode))).then_with(|| a.sorting_order.cmp(&b.sorting_order))
                .then_with(|| b.depth.partial_cmp(&a.depth).unwrap_or(std::cmp::Ordering::Equal))
        });
        self.roots = roots;
        hierarchy
    }

    pub(crate) fn solve_geometry(&mut self, world: &World, view: CanvasView, hierarchy: &CanvasHierarchy, scrollbars: &ScrollbarBindings, slider_rects: &HashMap<Entity, RectTransform>, text_inputs: &crate::canvas_font::LayoutTextInputs, preview: bool) -> Result<Vec<Entity>, ()> {
        for index in 0..self.roots.len() {
            self.auto_layout.solve_root(world, hierarchy, &mut self.roots[index], view.id, &self.fonts, text_inputs, slider_rects, preview)?;
        }
        let scrolls = ScrollBindings::collect(world, hierarchy, self, &scrollbars.axes);
        self.fitted_scrolls.begin_frame(scrolls.fitted.keys().copied());
        for index in 0..self.roots.len() {
            self.append_root(world, hierarchy, view, index, &scrolls, scrollbars, slider_rects, preview);
        }
        self.fitted_scrolls.end_frame();
        Ok(scrolls.legacy_owners)
    }

    fn report(&mut self, world: &World, view_id: u64, canvas: Entity, entity: Entity, authored: UiCanvas, reason: CanvasIssue) {
        self.diagnostics.push(CanvasDiagnostic {
            view_id, canvas, entity, mode: authored.render_mode, binding: authored.camera_binding, reason,
            name: world.get::<SceneName>(canvas).map_or_else(String::new, |name| name.0.clone()),
        });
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
    frame.fonts.begin(world);
    frame.rebuild(world, view, None);
    frame
}

/// Compatibility entry point for hosts holding an Editor shell text engine.
pub fn layout_frame_with_text(world: &mut World, view: CanvasView, _text: &mut TextEngine) -> CanvasFrame {
    layout_frame(world, view)
}

fn prepare_root(world: &World, hierarchy: &CanvasHierarchy, view: CanvasView, screen_plan: Option<&crate::canvas_screen::CanvasScreenPlan>, entity: Entity, canvas: UiCanvas) -> Result<Option<CanvasRoot>, CanvasIssue> {
    let viewport = view.viewport;
    let target_size = viewport.target_size;
    let layout_for = |viewport: CanvasViewport| {
        if !view.layout_in_target_pixels { return canvas_layout(world, entity, viewport); }
        let [w, h] = viewport.target_size;
        let mut layout = canvas_layout(world, entity, CanvasViewport::from_target(w, h, viewport.dpi_scale));
        layout.viewport = viewport;
        layout
    };
    let mode = canvas.render_mode;
    if view.id == crate::render_texture::AUX_CANVAS_VIEW {
        match (mode, canvas.camera_binding) {
            (CanvasRenderMode::WorldSpace, RuntimeCanvasCameraBinding::Unassigned) => {}
            (CanvasRenderMode::WorldSpace | CanvasRenderMode::ScreenSpaceCamera, RuntimeCanvasCameraBinding::Entity { entity, .. })
                if Some(entity) == view.presented_camera => {}
            _ => return Ok(None),
        }
    } else if mode != CanvasRenderMode::ScreenSpaceOverlay
        && let RuntimeCanvasCameraBinding::Entity { entity, .. } = canvas.camera_binding
        && world.get::<me_render::CameraTargetTexture>(entity).is_some()
        && view.world_preview.is_none() {
        if crate::render_texture::auxiliary_presented(world, entity) { return Ok(None); }
        return Err(CanvasIssue::CameraNotPresented);
    }
    let mut owner = CanvasOwner::Overlay;
    let mut camera_order = usize::MAX;
    let (layout, local_rect, projection, depth) = if mode == CanvasRenderMode::ScreenSpaceOverlay {
        let layout = layout_for(view.overlay_preview.map_or(viewport, |(reference, _)| reference));
        let screen = ScreenMap { rect: viewport.target_rect(), size: valid_size(layout.logical_size)? };
        let projection = if let Some((reference, camera)) = view.overlay_preview {
            CanvasProjection::scene_overlay(target_size, camera.ok_or(CanvasIssue::InvalidProjection)?, reference, screen.size).ok_or(CanvasIssue::InvalidProjection)?
        } else { CanvasProjection::overlay(target_size, screen) };
        (layout, layout.root(), projection, 0.0)
    } else {
        let camera = if let Some(camera) = view.world_preview.filter(|_| mode == CanvasRenderMode::WorldSpace) {
            owner = CanvasOwner::ScenePreview;
            camera_order = 0;
            camera
        } else {
            let camera_entity = bound_camera_entity(world, hierarchy, view, canvas)?;
            owner = CanvasOwner::Camera(camera_entity);
            if let Some(plan) = screen_plan {
                if plan.is_presented_auxiliary(camera_entity) { return Ok(None); }
                let (order, member) = plan.member(camera_entity).ok_or(CanvasIssue::CameraNotPresented)?;
                camera_order = order;
                if mode == CanvasRenderMode::WorldSpace && !member.includes_layer(world.get::<SceneLayer>(entity).map_or(0, |layer| layer.0)) { return Ok(None); }
                member.frame.ok_or(CanvasIssue::InvalidProjection)?
            } else {
                camera_order = 0;
                if view.presented_camera != Some(camera_entity) { return Err(CanvasIssue::CameraNotPresented); }
                view.camera.filter(|camera| camera.entity == Some(camera_entity)).ok_or(CanvasIssue::InvalidProjection)?
            }
        };
        if camera.visible_rect[2..].contains(&0) || camera.projection_rect[2..].contains(&0) { return Ok(None); }
        if mode == CanvasRenderMode::ScreenSpaceCamera {
            let d = canvas.plane_distance;
            if !d.is_finite() || d <= camera.near || d >= camera.far { return Err(CanvasIssue::InvalidPlaneDistance); }
            let [x, y, w, h] = camera.projection_rect.map(|v| v as f32);
            let mut slot = viewport.window_slot;
            slot.width *= w / target_size[0] as f32;
            slot.height *= h / target_size[1] as f32;
            let layout = layout_for(CanvasViewport { window_slot: slot, target_size: [w as u32, h as u32], ..viewport });
            let screen = ScreenMap { rect: UiRect { x, y, width: w, height: h }, size: valid_size(layout.logical_size)? };
            let projection = CanvasProjection::camera(target_size, camera, screen, d).ok_or(CanvasIssue::InvalidProjection)?;
            (layout, layout.root(), projection, 0.0)
        } else {
            let rect = world.get::<RectTransform>(entity).ok_or(CanvasIssue::InvalidCanvasTransform)?;
            let modes = world.get::<ContentSizeFitter>(entity).map_or([ContentFitMode::Unconstrained; 2], |fit| fit.modes());
            let allows_zero = world.get::<me_scene::AspectRatioFitter>(entity).is_some_and(|fit| {
                matches!(fit.mode, me_scene::AspectRatioFitMode::WidthControlsHeight | me_scene::AspectRatioFitMode::HeightControlsWidth)
            });
            if !rect.size_delta.into_iter().all(f32::is_finite) || (0..2).any(|axis| {
                let size = rect.size_delta[axis];
                modes[axis] == ContentFitMode::Unconstrained && (size < 0.0 || (size == 0.0 && !allows_zero))
            }) {
                return Err(CanvasIssue::InvalidCanvasTransform);
            }
            let size = Vec2::from_array(rect.size_delta).max(Vec2::ZERO);
            let pivot = Vec2::from_array(rect.pivot);
            let ppu = canvas.world_pixels_per_unit;
            if !rect.pivot.into_iter().all(|v| (0.0..=1.0).contains(&v)) || !ppu.is_finite() || ppu <= 0.0 { return Err(CanvasIssue::InvalidCanvasTransform); }
            let authority = world.get::<WorldTransform>(entity).ok_or(CanvasIssue::InvalidCanvasTransform)?;
            let display = view.uses_runtime_display.then(|| world.get_resource::<RuntimeDisplayTransforms>()).flatten();
            let transform = me_render::display_transform(display, entity, authority).to_mat4();
            let world_from_plane = transform * Mat4::from_scale(Vec3::new(ppu.recip(), ppu.recip(), 1.0));
            let projection = CanvasProjection::world(target_size, camera, world_from_plane, None).ok_or(CanvasIssue::InvalidCanvasTransform)?;
            let depth = (transform.w_axis.truncate() - camera.position).dot(camera.forward);
            if !depth.is_finite() { return Err(CanvasIssue::InvalidCanvasTransform); }
            let layout = CanvasLayout { viewport, logical_size: rect.size_delta, scale_factor: 1.0 };
            (layout, CanvasRect { min: (-pivot * size).to_array(), max: ((Vec2::ONE - pivot) * size).to_array() }, projection, depth)
        }
    };
    let safe_area = crate::canvas_safe_area::root_safe_area(view, mode, projection, local_rect);
    Ok(Some(CanvasRoot { entity, mode, sorting_order: canvas.sorting_order, depth, layout, local_rect, owner, camera_order, projection, safe_area }))
}

fn bound_camera_entity(world: &World, hierarchy: &CanvasHierarchy, view: CanvasView, canvas: UiCanvas) -> Result<Entity, CanvasIssue> {
    let entity = match canvas.camera_binding {
        RuntimeCanvasCameraBinding::Unassigned if canvas.render_mode == CanvasRenderMode::ScreenSpaceCamera => return Err(CanvasIssue::CameraRequired),
        RuntimeCanvasCameraBinding::Unassigned => view.presented_camera.ok_or(CanvasIssue::NoPresentedSceneCamera)?,
        RuntimeCanvasCameraBinding::Missing(_) => return Err(CanvasIssue::CameraMissing),
        RuntimeCanvasCameraBinding::Entity { entity, .. } => entity,
    };
    if world.get_entity(entity).is_err() { return Err(CanvasIssue::CameraMissing); }
    let component = world.get::<Camera3D>(entity).ok_or(CanvasIssue::CameraComponentMissing)?;
    if !component.active || !hierarchy.active.contains(&entity) { return Err(CanvasIssue::CameraInactive); }
    Ok(entity)
}

fn valid_size(size: [f32; 2]) -> Result<Vec2, CanvasIssue> {
    let size = Vec2::from_array(size);
    if size.is_finite() && size.min_element() > 0.0 { Ok(size) } else { Err(CanvasIssue::InvalidCanvasTransform) }
}

pub(crate) fn rect_is_finite(rect: &RectTransform) -> bool {
    rect.rotation_degrees.is_finite() && [rect.anchor_min, rect.anchor_max, rect.pivot, rect.anchored_position, rect.size_delta].into_iter().flatten().all(f32::is_finite)
}


#[derive(Default)]
pub(crate) struct CanvasHierarchy {
    children: HashMap<Entity, Vec<Child>>,
    pub(crate) active_preorder: Vec<Entity>,
    pub(crate) canvas_subtree_preorder: Vec<Entity>,
    pub(crate) canvases: Vec<Entity>,
    active: HashSet<Entity>,
}

type Child = ((u32, usize, u32), Entity);

impl CanvasHierarchy {
    pub fn children_of(&self, entity: Entity) -> impl DoubleEndedIterator<Item = Entity> + ExactSizeIterator + '_ {
        self.children.get(&entity).map_or(&[][..], Vec::as_slice).iter().map(|&(_, child)| child)
    }

    pub fn is_active(&self, entity: Entity) -> bool { self.active.contains(&entity) }

    pub fn in_canvas(&self, world: &World, entity: Entity) -> bool { self.is_active(entity) && world.get::<UiCanvas>(entity).is_none() }

    pub(crate) fn canvas_entities(&self, world: &World, roots: &[CanvasRoot]) -> Vec<Entity> {
        let mut entities = Vec::new();
        let mut pending = Vec::new();
        for root in roots {
            pending.push(root.entity);
            while let Some(entity) = pending.pop() {
                entities.push(entity);
                pending.extend(self.children_of(entity).rev().filter(|&child| self.in_canvas(world, child)));
            }
        }
        entities
    }

    pub(crate) fn extract(world: &World) -> Self {
        let mut roots = Vec::new();
        let mut children: HashMap<Entity, Vec<_>> = HashMap::new();
        for node in world.iter_entities() {
            let entity = node.id();
            let (parent, sibling, ordinal) = (node.get::<ParentEntity>(), node.get::<SiblingIndex>(), node.get::<SiblingOrdinal>());
            let entry = (sibling_sort_key(entity, sibling, ordinal), entity);
            if let Some(parent) = parent && world.get_entity(parent.0).is_ok() {
                children.entry(parent.0).or_default().push(entry);
            } else {
                roots.push(entry);
            }
        }
        for siblings in children.values_mut() { me_base::sort::sort_unstable_by_key(siblings, |&(order, _)| order); }
        me_base::sort::sort_unstable_by_key(&mut roots, |&(order, _)| order);
        let mut active_preorder = Vec::new();
        let mut canvas_subtree_preorder = Vec::new();
        let mut active = HashSet::new();
        let mut canvases = Vec::new();
        let mut stack: Vec<_> = roots.into_iter().rev().map(|entry| (entry, false)).collect();
        while let Some(((_, entity), under_canvas)) = stack.pop() {
            if world.get::<SceneActive>(entity).is_some_and(|active| !active.0) || !active.insert(entity) { continue; }
            active_preorder.push(entity);
            let is_canvas = world.get::<UiCanvas>(entity).is_some();
            let in_canvas_tree = under_canvas || is_canvas;
            if is_canvas { canvases.push(entity); }
            if in_canvas_tree { canvas_subtree_preorder.push(entity); }
            if let Some(siblings) = children.get(&entity) {
                stack.extend(siblings.iter().rev().copied().map(|entry| (entry, in_canvas_tree)));
            }
        }
        Self { children, active_preorder, canvas_subtree_preorder, active, canvases }
    }
}

/// The first active Overlay in hierarchy order, including inherited activation.
pub fn first_active_overlay(world: &mut World) -> Option<Entity> {
    hierarchy::first_overlay(world)
}

/// Resolve authored Canvas scaling for a viewport, independently of runtime activation.
pub fn canvas_layout(world: &World, canvas: Entity, viewport: CanvasViewport) -> CanvasLayout {
    let scaler = world.get::<CanvasScaler>(canvas).copied().unwrap_or_default();
    canvas_layout_for_scaler(scaler, viewport)
}

/// Resolve an authored scaler without having to instantiate a preview world.
pub fn canvas_layout_for_scaler(scaler: CanvasScaler, viewport: CanvasViewport) -> CanvasLayout {
    let scale = match scaler.scale_mode {
        CanvasScaleMode::ConstantPixelSize => CanvasScaleSpec::ConstantPixelSize { scale_factor: scaler.scale_factor },
        CanvasScaleMode::ConstantPhysicalSize => CanvasScaleSpec::ConstantPhysicalSize {
            fallback_screen_dpi: scaler.fallback_screen_dpi,
            default_sprite_dpi: scaler.default_sprite_dpi,
            scale_factor: scaler.scale_factor,
        },
        CanvasScaleMode::ScaleWithScreenSize => CanvasScaleSpec::ScaleWithScreenSize { reference_resolution: scaler.reference_resolution, match_width_or_height: scaler.match_width_or_height },
        CanvasScaleMode::Expand => CanvasScaleSpec::Expand { reference_resolution: scaler.reference_resolution },
        CanvasScaleMode::Shrink => CanvasScaleSpec::Shrink { reference_resolution: scaler.reference_resolution },
    };
    scale.solve(viewport)
}

pub fn rect_spec(rect: &RectTransform) -> RectTransformSpec {
    RectTransformSpec { anchor_min: rect.anchor_min, anchor_max: rect.anchor_max, pivot: rect.pivot, anchored_position: rect.anchored_position, size_delta: rect.size_delta }
}
