//! Single-viewport capture and inclusive replay shared by Editor and Player.

use crate::frame_2d::{CanvasPaint, bypasses_3d_graph};
pub use crate::frame_debug_preview::FrameDebugPreview;
use crate::pbr_pipeline::frame_debug_3d::{DebugAttachment, DebugPass, FrameDebug3d};
#[cfg(test)]
use crate::pbr_pipeline::frame_debug_3d::{DebugEvent, DebugEventKind};
#[cfg(test)]
use crate::OverlayDrawDesc;
use crate::{CameraStackCanvas2D, CameraStackDrawInput2D, CameraStackMemberCanvas2D, CameraStackMode2D, CameraStackPlan2D, CanvasDraw, EditorOverlayRenderer, ExtractedScene, FrameTarget, LodViewPlan, SceneRenderer};
use me_base::AssetGuid;
#[cfg(test)]
use me_base::{Mat4, Vec4};
use me_gpu::{DrawTruncateCursor, GlyphAtlas, GpuDevice, OrderedPrimitive, wgpu};
use std::{collections::HashMap, sync::Arc};

mod graph_report;
pub use graph_report::*;
mod ordered;
mod pixel_history;
pub use pixel_history::*;
use pixel_history::{OutputTracker, PixelBatch, PixelHistoryCapture};
mod render_texture;
mod timing;
pub use timing::{GpuTimingMode, TimestampUnavailable};
use timing::PassTiming;
mod trace;
use trace::{CaptureRun, FrameTrace};
mod types;
pub use types::{
    AttachmentLoad, AttachmentMeta, CANVAS_STENCIL_PALETTE, DepthMapping,
    EventSourceSummary, FrameCaptureInput, FrameCaptureReport, FrameDebugCaptureInput,
    FrameDebugChannel, FrameDebugError, FrameDebugEvent, FrameDebugOverlay,
    FrameDebugPreviewOptions, FrameDebugTarget, FrameEventKind, InspectAttachmentKind,
    LodDrawEvidence, LodLevelEvidence, LodPassEvidence, LodScenePreviewEvidence,
    LodSelectionEvidence, LodViewEvidence, LodWorldSphereEvidence, Particle2dDrawEvidence,
    PassGroupRecord, PipelineStateSummary, PreviewOptions, QuadSourceSpan,
    StencilAttachmentMeta, WorldSpriteMaskEvent,
};

#[cfg(test)]
mod graph_tests;

#[cfg(test)]
#[path = "frame_debugger_tests.rs"]
mod tests;

pub struct FrozenFrameSession {
    report: FrameCaptureReport,
    capture_id: u64,
    pixel_history: PixelHistoryCapture,
    resources: Arc<()>,
    sprite_revision: u64,
    inputs: FrozenFrameInputs,
    preview: FrameDebugPreview,
    last_preview: Option<(u32, FrameDebugPreviewOptions)>,
    auxiliary: Option<Box<FrozenFrameSession>>,
    preview_is_auxiliary: bool,
}

struct FrozenFrameInputs {
    target: FrameDebugTarget,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    scene: ExtractedScene,
    lod_plan: Option<Arc<LodViewPlan>>,
    lighting_preview: crate::Lighting2DPreview,
    primitives: Vec<OrderedPrimitive>,
    glyphs: Option<GlyphAtlas>,
    overlay: Option<FrameDebugOverlay>,
    color: wgpu::TextureView,
    depth: Option<wgpu::TextureView>,
    stack: Option<FrozenCameraStack2D>,
    sprites: Option<std::cell::RefCell<FrozenSpriteBindings>>,
    textures: Option<std::cell::RefCell<me_gpu::BindlessTextureTable>>,
    auxiliary_label: Option<String>,
}

struct FrozenSpriteBindings {
    _lease: Arc<()>,
    sprites: std::collections::HashMap<(AssetGuid, u32), crate::SpriteTexture>,
    normals: std::collections::HashMap<(AssetGuid, u32), crate::SpriteTexture>,
    masks: std::collections::HashMap<crate::sprite_assets::SpriteReference, crate::sprite_mask::MaskSample>,
    tiles: crate::tilemap::TilemapCache,
}

impl FrozenSpriteBindings {
    fn new(state: &crate::frame_2d::Frame2d) -> Self {
        Self { _lease: state.sprite_debug_lease.clone(), sprites: state.sprites.clone(), normals: state.sprite_normals.clone(),
            masks: state.mask_assets.samples.clone(), tiles: state.tilemaps.freeze_bindings() }
    }

    fn swap(&mut self, state: &mut crate::frame_2d::Frame2d) {
        std::mem::swap(&mut self.sprites, &mut state.sprites);
        std::mem::swap(&mut self.normals, &mut state.sprite_normals);
        std::mem::swap(&mut self.masks, &mut state.mask_assets.samples);
        std::mem::swap(&mut self.tiles, &mut state.tilemaps);
    }
}

struct FrozenCameraStack2D {
    plan: CameraStackPlan2D,
    layers: HashMap<me_ecs::Entity, u8>,
    members: Vec<(Vec<OrderedPrimitive>, Vec<OrderedPrimitive>)>,
    overlay: Vec<OrderedPrimitive>,
    glyphs: Option<GlyphAtlas>,
}

impl FrozenFrameSession {
    pub fn capture(input: FrameCaptureInput<'_>) -> Result<Self, String> {
        let preview = input.target.lighting_preview();
        Self::capture_with_lighting(input, preview)
    }

    pub fn capture_with_lighting(input: FrameCaptureInput<'_>, preview: crate::Lighting2DPreview) -> Result<Self, String> {
        let FrameCaptureInput { gpu, renderer, overlay_renderer, overlay, scene, canvas, target, size, format } = input;
        if gpu.device != renderer.gpu.device { return Err("Frame Debugger GPU does not match the scene renderer".into()); }
        renderer.capture_frame_debug_with_lighting(FrameDebugCaptureInput { target, size, format, scene, canvas, overlay }, overlay_renderer.as_deref(), preview)
            .map_err(|error| error.to_string())
    }

    pub fn replay(&mut self, gpu: &GpuDevice, renderer: &mut SceneRenderer, overlay_renderer: Option<&mut EditorOverlayRenderer>,
        step: usize, options: PreviewOptions) -> Result<wgpu::TextureView, String> {
        if gpu.device != renderer.gpu.device { return Err("Frame Debugger GPU does not match the scene renderer".into()); }
        let step = u32::try_from(step).map_err(|_| format!("Frame Debugger replay step {step} is outside 0..={}", self.last_step()))?;
        renderer.replay_frame_debug(self, overlay_renderer.as_deref(), step, options)
            .map(|preview| preview.view().clone()).map_err(|error| error.to_string())
    }

    pub fn report(&self) -> &FrameCaptureReport { &self.report }
    pub fn lod_plan(&self) -> Option<&LodViewPlan> { self.inputs.lod_plan.as_deref() }
    pub fn last_step(&self) -> u32 { self.report.events.len().saturating_sub(1) as u32 }
    pub fn preview(&self) -> &FrameDebugPreview {
        match self.auxiliary.as_deref() {
            Some(auxiliary) if self.preview_is_auxiliary => auxiliary.preview(),
            _ => &self.preview,
        }
    }
    /// This capture retains its 2D sampling inputs across Sprite and Tile asset refreshes.
    pub fn retains_sprite_bindings(&self) -> bool { self.inputs.sprites.is_some() }
    pub fn resources_valid(&self, renderer: &SceneRenderer) -> bool {
        Arc::ptr_eq(&self.resources, &renderer.frame_debug_resources)
            && (self.retains_sprite_bindings() || self.sprite_revision == renderer.frame_2d.sprite_debug_revision)
    }
}

impl FrozenFrameInputs {
    fn encode(&self, renderer: &mut SceneRenderer, overlay_renderer: Option<&EditorOverlayRenderer>, run: CaptureRun<'_, '_>) {
        let cursor = match &run { CaptureRun::Replay { step, .. } => DrawTruncateCursor::through(*step), _ => DrawTruncateCursor::default() };
        let mut trace = FrameTrace::new(run, cursor, self.lod_plan.as_ref().map_or(self.scene.camera.proj, |plan| plan.camera.proj));
        trace.lod_plan = self.lod_plan.clone();
        trace.shared_color = Some(self.color.texture());
        let target = FrameTarget { color: &self.color, depth: self.depth.as_ref(), size: self.size, format: self.format };
        let mut sprites = self.sprites.as_ref().map(std::cell::RefCell::borrow_mut);
        if let Some(sprites) = &mut sprites { sprites.swap(&mut renderer.frame_2d); }
        let mut textures = self.textures.as_ref().map(std::cell::RefCell::borrow_mut);
        if let Some(textures) = &mut textures { std::mem::swap(&mut **textures, renderer.frame_2d.textures.as_mut().expect("frozen texture table")); }
        if let Some(label) = &self.auxiliary_label {
            renderer.swap_auxiliary_render_caches();
            renderer.frame_2d.render_texture_label = Some(label.clone());
        }
        let resolved_msaa_depth = if let Some(stack) = &self.stack {
            let members: Vec<_> = stack.members.iter().map(|(world, camera)| CameraStackMemberCanvas2D { world, camera }).collect();
            let canvas = CameraStackCanvas2D { members: &members, overlay: &stack.overlay, glyph_atlas: stack.glyphs.as_ref() };
            renderer.render_camera_stack_2d_inner(CameraStackDrawInput2D { scene: &self.scene, plan: &stack.plan, entity_layers: &stack.layers, canvas }, target, Some(&mut trace), None)
                .expect("validated frozen camera stack inputs");
            false
        } else {
            let canvas = CanvasDraw { primitives: &self.primitives, glyph_atlas: self.glyphs.as_ref() };
            renderer.render_composed_frame_with_debug_lighting(&self.scene, target, CanvasPaint::Ordered(canvas), self.lighting_preview, &mut trace)
                .geometry.is_some_and(|geometry| geometry.resolved_msaa_depth)
        };
        if let Some(sprites) = &mut sprites { sprites.swap(&mut renderer.frame_2d); }
        if let Some(textures) = &mut textures { std::mem::swap(&mut **textures, renderer.frame_2d.textures.as_mut().expect("frozen texture table")); }
        if self.auxiliary_label.is_some() {
            renderer.frame_2d.render_texture_label = None;
            renderer.swap_auxiliary_render_caches();
        }
        if let (Some(overlay), Some(overlay_renderer)) = (self.overlay.as_ref(), overlay_renderer) && !trace.stopped()
            && !matches!(&trace.run, CaptureRun::History { .. }) {
            trace.include_history = false;
            let target = self.target.view_id();
            let mut desc = overlay.desc.clone();
            desc.resolved_msaa_depth = resolved_msaa_depth;
            overlay_renderer.render_desc_with_debug(&renderer.gpu, &self.color, self.depth.as_ref().filter(|_| overlay.depth),
                overlay.projection, desc, target, target, true, &mut trace);
        }
    }
}

impl SceneRenderer {
    pub(crate) fn invalidate_frame_debug_resources(&mut self) {
        if Arc::strong_count(&self.frame_debug_resources) > 1 { self.frame_debug_resources = Arc::new(()); }
    }

    pub fn capture_frame_debug(&mut self, input: FrameDebugCaptureInput<'_>, overlay: Option<&EditorOverlayRenderer>) -> Result<FrozenFrameSession, FrameDebugError> {
        let preview = input.target.lighting_preview();
        self.capture_frame_debug_with_lighting(input, overlay, preview)
    }

    pub fn capture_frame_debug_with_lighting(&mut self, input: FrameDebugCaptureInput<'_>, overlay: Option<&EditorOverlayRenderer>,
        lighting_preview: crate::Lighting2DPreview,
    ) -> Result<FrozenFrameSession, FrameDebugError> {
        self.capture_frame_debug_inputs(input, overlay, lighting_preview, None, None, None)
    }

    /// Capture an existing viewport plan, including a Scene-only preview override.
    pub fn capture_frame_debug_with_lod_plan(&mut self, input: FrameDebugCaptureInput<'_>, overlay: Option<&EditorOverlayRenderer>,
        lighting_preview: crate::Lighting2DPreview, plan: LodViewPlan,
    ) -> Result<FrozenFrameSession, FrameDebugError> {
        self.capture_frame_debug_inputs(input, overlay, lighting_preview, None, Some(plan), None)
    }

    /// Capture the same main-screen packets supplied to `render_camera_stack_2d`.
    pub fn capture_camera_stack_2d(&mut self, input: CameraStackDrawInput2D<'_>, format: wgpu::TextureFormat) -> Result<FrozenFrameSession, FrameDebugError> {
        self.capture_camera_stack_2d_with_lod_plan(input, format, None)
    }

    pub fn capture_camera_stack_2d_with_lod_plan(&mut self, input: CameraStackDrawInput2D<'_>, format: wgpu::TextureFormat, lod_plan: Option<LodViewPlan>) -> Result<FrozenFrameSession, FrameDebugError> {
        let CameraStackDrawInput2D { scene, plan, canvas, entity_layers } = input;
        let size = plan.target().size;
        if plan.mode() == CameraStackMode2D::Suspended { return Err(FrameDebugError::TargetViewportUnavailable(size)); }
        input.validate_canvas().map_err(FrameDebugError::CameraStack)?;
        let glyphs = canvas.glyph_atlas.filter(|_| canvas.overlay.iter().chain(canvas.members.iter().flat_map(|member| member.world.iter().chain(member.camera)))
            .any(OrderedPrimitive::uses_glyph_atlas)).map(|atlas| atlas.snapshot(&self.gpu));
        let stack = FrozenCameraStack2D { plan: plan.clone(), layers: entity_layers.clone(), glyphs,
            members: canvas.members.iter().map(|member| (member.world.to_vec(), member.camera.to_vec())).collect(), overlay: canvas.overlay.to_vec() };
        self.capture_frame_debug_inputs(FrameDebugCaptureInput { target: FrameDebugTarget::GameView, size, format, scene, canvas: CanvasDraw::default(), overlay: None },
            None, crate::Lighting2DPreview::Enabled, Some(stack), lod_plan, None)
    }

    fn capture_frame_debug_inputs(&mut self, input: FrameDebugCaptureInput<'_>, overlay: Option<&EditorOverlayRenderer>,
        lighting_preview: crate::Lighting2DPreview, stack: Option<FrozenCameraStack2D>, lod_plan: Option<LodViewPlan>, offscreen: Option<(bool, String)>,
    ) -> Result<FrozenFrameSession, FrameDebugError> {
        let FrameDebugCaptureInput { target, size, format, scene, canvas, overlay: frozen_overlay } = input;
        let gpu = Arc::clone(&self.gpu);
        if size.contains(&0) || size.into_iter().max().unwrap() > gpu.device.limits().max_texture_dimension_2d {
            return Err(FrameDebugError::TargetViewportUnavailable(size));
        }
        if !matches!(format, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb
            | wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Rgba16Float) {
            return Err(FrameDebugError::UnsupportedTargetFormat(format));
        }
        if frozen_overlay.is_some() && overlay.is_none() { return Err(FrameDebugError::OverlayRendererMissing); }
        let mut frozen_scene = scene.clone();
        let allows_3d = stack.as_ref().is_none_or(|stack| stack.plan.mode() == CameraStackMode2D::Single);
        if let Some(stack) = &stack && allows_3d {
            let member = &stack.plan.members()[0];
            frozen_scene.camera = member.camera;
            frozen_scene.active_camera = member.entity();
        }
        if let Some(plan) = &lod_plan {
            if !Arc::ptr_eq(&plan.resources.generation, &self.frame_debug_resources) { return Err(FrameDebugError::ResourcesChanged); }
            // The plan may have adjusted the horizontal projection for the target aspect.
            let mut camera = frozen_scene.camera;
            camera.proj.x_axis.x = plan.camera.proj.x_axis.x;
            if !allows_3d || plan.target_size() != size || plan.camera != camera
                || plan.frame_camera().is_some_and(|camera| camera.entity != frozen_scene.active_camera)
                || (target != FrameDebugTarget::SceneView && plan.selections().iter().any(|selection| selection.preview.is_some())) {
                return Err(FrameDebugError::LodPlanTargetMismatch);
            }
        }
        let lod_plan = lod_plan.or_else(|| (allows_3d && !scene.lod_groups.is_empty()).then(|| self.build_lod_view_plan(&frozen_scene, size, None)));
        let mut collector = None;
        let mut timing = PassTiming::begin(&gpu, &mut collector).map_err(FrameDebugError::Timing)?;
        let gpu_timing_mode = timing.mode();
        let mut report = FrameCaptureReport { schema_version: 2, target_viewport: target, target_size: size, target_format: format!("{format:?}"),
            adapter_name: gpu.caps.adapter_name.clone(), backend: format!("{:?}", gpu.caps.backend), bindless_slots_per_page: 1,
            gpu_timing_mode, total_gpu_time_ms: None, total_cpu_encode_us: 0.0, culled_graph_passes: 0, timestamp_pool_exhausted: false,
            submits: Vec::new(), passes: Vec::new(), events: Vec::new(), lod_view: lod_plan.as_ref().map(|plan| LodViewEvidence::from_plan(plan, &frozen_scene)),
            particle_2d_order: Vec::new(), geometry_camera: None, occlusion_stats: None, render_graph: RenderGraphCaptureState::default(), unmapped_pass_indices: Vec::new() };
        let target_view = |label, format, copy| gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label), size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | copy, view_formats: &[],
        }).create_view(&Default::default());
        let glyphs = canvas.glyph_atlas.filter(|_| canvas.primitives.iter().any(OrderedPrimitive::uses_glyph_atlas)).map(|atlas| atlas.snapshot(&gpu));
        let textures = self.freeze_render_texture_bindings().map(std::cell::RefCell::new);
        let sprites = (textures.is_some() || !scene.sprite_mask_receivers.is_empty() || !scene.trails_2d.is_empty() || !scene.lines_2d.is_empty()).then(|| std::cell::RefCell::new(FrozenSpriteBindings::new(&self.frame_2d)));
        let has_depth = offscreen.as_ref().map_or_else(|| stack.as_ref().is_none_or(|stack| stack.plan.target().has_depth), |(depth, _)| *depth);
        let is_auxiliary = offscreen.is_some();
        let inputs = FrozenFrameInputs { target, size, format, scene: frozen_scene, lod_plan: lod_plan.map(Arc::new), lighting_preview, stack,
            primitives: canvas.primitives.to_vec(), glyphs, overlay: frozen_overlay, sprites, textures, auxiliary_label: offscreen.map(|(_, label)| label),
            color: target_view("Frame Debugger frozen scene color", format, wgpu::TextureUsages::COPY_SRC),
            depth: has_depth.then(|| target_view("Frame Debugger frozen scene depth", wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::empty())) };
        let mut graphs = Vec::new();
        let mut pixel_history = PixelHistoryCapture::default();
        inputs.encode(self, overlay, CaptureRun::Capture { report: &mut report, timing: &mut timing, graphs: &mut graphs, pixel_history: Some(&mut pixel_history) });
        if allows_3d { report.occlusion_stats = Some(self.occlusion_stats()); }
        pixel_history.seal();
        if report.events.is_empty() { return Err(FrameDebugError::EmptyCapture); }
        if !inputs.scene.trails_2d.is_empty() || !inputs.scene.lines_2d.is_empty() || !inputs.scene.sorting_groups_2d.is_empty() || inputs.scene.particle_draws_2d.trail_segments() != 0 {
            use crate::{World2dDrawKind, World2dOrder};
            let line_ids: std::collections::HashMap<_, _> = inputs.scene.lines_2d.iter().filter_map(|line| Some((line.order.entity_bits(), line.scene_record_id?))).collect();
            let particles: std::collections::HashSet<_> = report.particle_2d_order.iter().map(|draw| (draw.event_id, draw.instances)).collect();
            let world_spans = report.events.iter_mut().filter(|event| event.stage_tag == "world_sprite_batch").flat_map(|event| {
                let id = event.event_id;
                event.quad_sources.iter_mut().map(move |span| (id, span))
            });
            for (event_id, span) in world_spans {
                if let Some(key) = span.sprite_sort_key {
                    let kind = if particles.contains(&(event_id, span.instances)) { World2dDrawKind::Particle }
                    else if span.kind == "LineRenderer2D" {
                        span.scene_record_id = line_ids.get(&span.entity_bits).copied();
                        World2dDrawKind::LineRenderer2D
                    } else if span.kind == "Trail" { World2dDrawKind::Trail } else {
                        let entity = me_ecs::Entity::from_bits(span.entity_bits);
                        if inputs.scene.sprites.iter().any(|item| item.entity == entity && item.sort_key == key) { World2dDrawKind::Sprite }
                        else if inputs.scene.tilemaps.layers.iter().any(|item| item.entity == entity && item.sort_key == key) { World2dDrawKind::Tilemap }
                        else { World2dDrawKind::Particle }
                    };
                    let order = World2dOrder::new(key, me_ecs::Entity::from_bits(span.entity_bits), kind);
                    span.world_sort_path = inputs.scene.sorting_groups_2d.path(order).collect();
                }
            }
        }
        if report.lod_view.is_some() {
            let triangles = report.passes.iter().filter(|pass| matches!(pass.graph_node.as_deref(), Some("shadow_csm" | "forward_pbr")))
                .map(|pass| LodPassEvidence { pass_index: pass.pass_index, triangles: report.lod_triangles_in_pass(pass.pass_index) }).collect();
            report.lod_view.as_mut().unwrap().pass_triangles = triangles;
        }
        report.bindless_slots_per_page = self.frame_2d.textures.as_ref().map_or(1, |table| table.slots_per_page());
        report.timestamp_pool_exhausted = timing.pool_exhausted();
        let timing_result = timing.finish(&gpu);
        let gpu_timing_valid = timing_result.is_ok() && matches!(gpu_timing_mode, GpuTimingMode::Hardware { .. });
        match timing_result {
            Ok(durations) => {
                for pass in &mut report.passes { pass.gpu_time_ms = durations.gpu_time_ms(pass.pass_index); }
                report.total_gpu_time_ms = durations.total_gpu_time_ms();
            }
            Err(error) => tracing::warn!(%error, "Frame Debugger timestamp readback failed"),
        }
        let pure_2d = is_auxiliary && !has_depth || inputs.stack.as_ref().is_some_and(|stack| stack.plan.mode() == CameraStackMode2D::Stacked) || bypasses_3d_graph(&inputs.scene);
        let no_graph = if pure_2d { NoGraphReason::PureOrtho2DBypass } else { NoGraphReason::NoGraphSubmitted };
        report.finish_graph_capture(graphs, no_graph, gpu_timing_valid);
        let mut session = FrozenFrameSession { report, capture_id: pixel_history::next_capture_id(), pixel_history,
            resources: Arc::clone(&self.frame_debug_resources), sprite_revision: self.frame_2d.sprite_debug_revision, inputs,
            preview: FrameDebugPreview::new(&gpu, size), last_preview: None, auxiliary: None, preview_is_auxiliary: false };
        if !is_auxiliary && target == FrameDebugTarget::GameView && let Some(aux) = self.render_textures.auxiliary.take() {
            let result = self.capture_frame_debug_inputs(FrameDebugCaptureInput { target, size: aux.size, format: wgpu::TextureFormat::Rgba8UnormSrgb,
                scene: &aux.scene, canvas: CanvasDraw { primitives: &aux.primitives, glyph_atlas: aux.glyphs.as_ref() }, overlay: None },
                None, crate::Lighting2DPreview::Enabled, None, None, Some((aux.has_depth, format!("me-render-offscreen-rt:{}", aux.name))));
            let mut captured = match result {
                Ok(captured) => captured,
                Err(error) => {
                    self.render_textures.auxiliary = Some(aux);
                    return Err(error);
                }
            };
            render_texture::prepend(&mut session.report, &mut captured.report, &aux);
            self.render_textures.auxiliary = Some(aux);
            session.auxiliary = Some(Box::new(captured));
        }
        let last = session.last_step();
        self.replay_frame_debug(&mut session, overlay, last, FrameDebugPreviewOptions::default())?;
        Ok(session)
    }

    pub fn replay_frame_debug<'a>(&mut self, session: &'a mut FrozenFrameSession, overlay: Option<&EditorOverlayRenderer>, step: u32,
        options: FrameDebugPreviewOptions,
    ) -> Result<&'a FrameDebugPreview, FrameDebugError> {
        if !session.resources_valid(self) { return Err(FrameDebugError::ResourcesChanged); }
        if session.inputs.overlay.is_some() && overlay.is_none() { return Err(FrameDebugError::OverlayRendererMissing); }
        let prefix = session.auxiliary.as_ref().map_or(0, |aux| aux.report.events.len() as u32);
        if step < prefix {
            session.preview_is_auxiliary = true;
            return self.replay_frame_debug(session.auxiliary.as_mut().unwrap(), None, step, options);
        }
        session.preview_is_auxiliary = false;
        let event = session.report.events.get(step as usize).ok_or(FrameDebugError::StepOutOfRange { step, last: session.last_step() })?;
        let kind = if options.attachment == InspectAttachmentKind::Stencil && session.report.canvas_mask_stencil().is_some() { Some(InspectAttachmentKind::Stencil) }
            else { event.preferred_attachment(options.attachment) }.ok_or(FrameDebugError::MissingAttachment(step))?;
        let options = options.effective(kind);
        if session.last_preview != Some((step, options)) {
            session.last_preview = None;
            session.preview.attachment = None;
            session.preview.error = None;
            session.inputs.encode(self, overlay, CaptureRun::Replay { step: step - prefix, options, preview: &mut session.preview });
            if let Some(error) = session.preview.error.take() { return Err(FrameDebugError::InvalidPreview(error)); }
            if kind == InspectAttachmentKind::Stencil && session.preview.attachment().is_none() { session.preview.clear_stencil(&self.gpu); }
            if session.preview.attachment().is_none() { return Err(FrameDebugError::MissingAttachment(step)); }
            session.last_preview = Some((step, options));
        }
        Ok(&session.preview)
    }
}
