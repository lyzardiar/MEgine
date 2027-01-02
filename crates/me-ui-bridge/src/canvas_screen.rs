//! Screen presentation data used by Canvas layout, painting and input.

use crate::{CanvasOwner, CanvasView, CanvasViewport};
use bevy_ecs::{prelude::*, system::SystemState};
use me_ecs::{HierarchyOrder, SceneHierarchy, WorldTransform};
use me_ecs::transform::RuntimeDisplayTransforms;
use me_gpu::{GlyphAtlas, OrderedPrimitive};
use me_render::{Camera3D, CameraFollow2D, CameraStack2D, CameraStackCanvas2D, CameraStackDiagnostics2D, CameraStackDrawInput2D, CameraStackMemberCanvas2D, CameraStackMode2D, CameraStackPlan2D, CameraStackTarget2D,
    ExtractedScene, FrameCamera, RuntimeEntityBinding, ScreenCameraCandidate2D, ScreenCameraTarget2D};
use me_scene::CanvasRenderMode;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasScreenSpan {
    pub owner: CanvasOwner,
    pub mode: CanvasRenderMode,
    pub primitives: Range<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct CanvasScreenCamera {
    pub entity: Option<Entity>,
    pub frame: Option<FrameCamera>,
    pub layer_mask: u32,
}

impl CanvasScreenCamera {
    pub(crate) fn includes_layer(self, layer: u8) -> bool { self.layer_mask & (1_u32 << layer.min(31)) != 0 }
}

static NEXT_SCREEN_PLAN_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The Canvas projection of a shared screen presentation plan, in submission order.
pub struct CanvasScreenPlan {
    id: u64,
    target_size: [u32; 2],
    pub(crate) stacked: bool,
    uses_runtime_display: bool,
    cameras: Vec<CanvasScreenCamera>,
    presented_auxiliary: HashSet<Entity>,
}

impl CanvasScreenPlan {
    pub(crate) fn new(target_size: [u32; 2], stacked: bool, uses_runtime_display: bool, cameras: impl IntoIterator<Item = CanvasScreenCamera>, presented_auxiliary: impl IntoIterator<Item = Entity>) -> Self {
        Self {
            id: NEXT_SCREEN_PLAN_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            target_size, stacked, uses_runtime_display,
            cameras: cameras.into_iter().collect(),
            presented_auxiliary: presented_auxiliary.into_iter().collect(),
        }
    }

    pub(crate) fn plan_id(&self) -> u64 { self.id }

    pub(crate) fn view(&self, id: u64, viewport: CanvasViewport) -> CanvasView {
        let primary = self.cameras.first();
        let mut view = CanvasView::new(id, CanvasViewport { target_size: self.target_size, ..viewport }, primary.and_then(|camera| camera.frame));
        view.presented_camera = primary.and_then(|camera| camera.entity);
        view.uses_runtime_display = self.uses_runtime_display;
        view
    }

    pub(crate) fn member(&self, entity: Entity) -> Option<(usize, CanvasScreenCamera)> {
        self.cameras.iter().copied().enumerate().find(|(_, camera)| camera.entity == Some(entity))
    }

    #[cfg(any(test, feature = "devtools-probes"))]
    pub(crate) fn cameras(&self) -> &[CanvasScreenCamera] { &self.cameras }

    pub(crate) fn is_presented_auxiliary(&self, entity: Entity) -> bool { self.presented_auxiliary.contains(&entity) }
}

pub use me_render::ScreenCameraTargets2D;

/// One shared plan and layer snapshot used by the screen router and the renderer.
pub struct CanvasScreenPresentation {
    pub plan: CameraStackPlan2D,
    layers: HashMap<Entity, u8>,
    canvas: Arc<CanvasScreenPlan>,
}

#[derive(Resource, Default)]
struct ScreenDiagnostics(CameraStackDiagnostics2D);

#[derive(Resource, Default)]
struct PolygonScreenDiagnostics(Option<(Entity, &'static str, bool)>);

impl CanvasScreenPresentation {
    pub fn is_configured(world: &mut World) -> bool {
        world.query::<&CameraStack2D>().iter(world).next().is_some()
            || world.query::<(&Camera3D, &CameraFollow2D)>().iter(world).any(|(camera, follow)| camera.active && follow.uses_polygon())
            || world.query::<&me_render::CameraTargetTexture>().iter(world).next().is_some()
            || world.get_resource::<ScreenCameraTargets2D>().is_some_and(|targets| targets.entities().any(|entity| world.get::<Camera3D>(entity).is_some()))
    }

    /// Return the legacy path when there is no stack or auxiliary classification.
    pub fn build(world: &mut World, scene: &ExtractedScene, target: CameraStackTarget2D) -> Option<Arc<Self>> {
        if !Self::is_configured(world) { return None; }
        let mut cameras = world.query::<(Entity, &Camera3D, &WorldTransform, Option<&CameraFollow2D>)>();
        let mut stacks = world.query::<&CameraStack2D>();
        let references: HashSet<_> = stacks.iter(world).flat_map(|stack| &stack.overlays).filter_map(|entry| match entry.camera {
            RuntimeEntityBinding::Entity { entity, .. } => Some(entity),
            _ => None,
        }).collect();
        let mut hierarchy = SystemState::<SceneHierarchy>::new(world);
        let mut extra = world.query_filtered::<Entity, Or<(With<Camera3D>, With<CameraStack2D>)>>();
        let mut layer_query = world.query::<(Entity, &me_scene::SceneLayer)>();
        let hierarchy = hierarchy.get(world).expect("SceneHierarchy only reads optional components");
        let targets = world.get_resource::<ScreenCameraTargets2D>();
        let display = scene.uses_runtime_display.then(|| world.get_resource::<RuntimeDisplayTransforms>()).flatten();
        let candidate = |entity| ScreenCameraCandidate2D {
            entity, stable_id: me_scene::scene_record_id(world, entity),
            hierarchy_order: world.get::<HierarchyOrder>(entity).map_or(u32::MAX, |order| order.0), hierarchy_active: hierarchy.is_active(entity),
            target: if world.get::<me_render::CameraTargetTexture>(entity).is_some() {
                if crate::render_texture::auxiliary_presented(world, entity) { ScreenCameraTarget2D::AuxiliaryPresented }
                else { ScreenCameraTarget2D::AuxiliaryUnavailable }
            } else { targets.map_or(ScreenCameraTarget2D::Screen, |targets| targets.target(entity)) }, camera: world.get::<Camera3D>(entity),
            transform: world.get::<WorldTransform>(entity).map(|authority| me_render::display_transform(display, entity, authority)),
            follow: world.get::<CameraFollow2D>(entity), stack: world.get::<CameraStack2D>(entity),
            held_polygon_center: display.and_then(|_| world.get::<me_render::CameraFollowRuntimeState2D>(entity)).and_then(|state| state.last_written_center_xy),
        };
        let mut seen = HashSet::new();
        let candidates: Vec<_> = cameras.iter(world).map(|(entity, ..)| entity).chain(extra.iter(world)).chain(references)
            .filter(|&entity| world.get_entity(entity).is_ok()
                && !world.get::<me_render::VirtualCamera2D>(entity).is_some_and(|camera| camera.enabled)
                && seen.insert(entity)).map(candidate).collect();
        let presented_auxiliary = candidates.iter().filter(|candidate| candidate.target == ScreenCameraTarget2D::AuxiliaryPresented).map(|candidate| candidate.entity);
        let virtual_output = display.and_then(|_| world.get_resource::<me_render::VirtualCameraOutput2D>()).copied();
        let plan = CameraStackPlan2D::build_with_virtual(scene, &candidates, target, virtual_output);
        let cameras = plan.members().iter().map(|member| CanvasScreenCamera { entity: member.entity(), frame: member.frame, layer_mask: member.layer_mask });
        let canvas = Arc::new(CanvasScreenPlan::new(plan.target().size, plan.mode() == CameraStackMode2D::Stacked, scene.uses_runtime_display, cameras, presented_auxiliary));
        let layers = layer_query.iter(world).filter(|(_, layer)| layer.0 != 0).map(|(entity, layer)| (entity, layer.0)).collect();
        Some(Arc::new(Self { plan, layers, canvas }))
    }

    pub fn canvas_plan(&self) -> Arc<CanvasScreenPlan> { Arc::clone(&self.canvas) }

    pub fn report_diagnostics(world: &mut World, presentation: Option<&Self>) {
        if let Some(presentation) = presentation.filter(|frame| frame.plan.mode() != CameraStackMode2D::Suspended) {
            let main = presentation.plan.members().first();
            let current = main.and_then(|member| member.entity().map(|entity| (entity,
                member.polygon_status.map_or("", me_render::CameraPolygonStatus2D::code), member.pixel_perfect_suspended_by_polygon)));
            let mut diagnostics = world.get_resource_or_insert_with(PolygonScreenDiagnostics::default);
            if let Some((entity, code, suspended)) = current {
                let previous = diagnostics.0.filter(|(camera, _, _)| *camera == entity);
                if code != "" && code != "Resolved" && previous.is_none_or(|(_, old, _)| old != code) {
                    tracing::warn!(?entity, code, status = ?main.and_then(|member| member.polygon_status), "Camera Follow 2D");
                }
                if suspended && !previous.is_some_and(|(_, _, active)| active) {
                    tracing::warn!(?entity, code = "PixelPerfectSuspendedByPolygon", "Camera Follow 2D");
                }
            }
            diagnostics.0 = current;
        } else if presentation.is_none() { world.remove_resource::<PolygonScreenDiagnostics>(); }
        if let Some(presentation) = presentation {
            let mut diagnostics = world.get_resource_or_insert_with(ScreenDiagnostics::default);
            for issue in diagnostics.0.update(&presentation.plan) {
                tracing::warn!(base = ?issue.base, slot = ?issue.slot, reference = ?issue.reference, reason = ?issue.issue, "2D camera stack member unavailable or paused");
            }
        } else if let Some(mut diagnostics) = world.get_resource_mut::<ScreenDiagnostics>() {
            *diagnostics = ScreenDiagnostics::default();
        }
    }

    pub fn with_draws<'a, R>(&'a self, scene: &'a ExtractedScene, primitives: &'a [OrderedPrimitive], spans: &[CanvasScreenSpan], atlas: Option<&'a GlyphAtlas>,
        draw: impl for<'packet> FnOnce(CameraStackDrawInput2D<'packet>) -> R) -> R
    {
        let band = |owner, mode| spans.iter().find(|span| span.owner == owner && span.mode == mode).map_or(&[][..], |span| &primitives[span.primitives.clone()]);
        let members: Vec<_> = self.plan.members().iter().map(|member| member.entity().map_or_else(CameraStackMemberCanvas2D::default, |entity| {
            let owner = CanvasOwner::Camera(entity);
            CameraStackMemberCanvas2D { world: band(owner, CanvasRenderMode::WorldSpace), camera: band(owner, CanvasRenderMode::ScreenSpaceCamera) }
        })).collect();
        let canvas = CameraStackCanvas2D { members: &members, overlay: band(CanvasOwner::Overlay, CanvasRenderMode::ScreenSpaceOverlay), glyph_atlas: atlas };
        draw(CameraStackDrawInput2D { scene, plan: &self.plan, entity_layers: &self.layers, canvas })
    }
}
