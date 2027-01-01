use super::{CanvasPaint, Frame2d, FrameTarget, World2dDraw};
use crate::extract::{CameraClearFlags, CameraProjection, ExtractedScene};
use crate::pbr_pipeline::frame_debug_3d::{DebugAttachment, DebugPass, DebugStencilAttachment, FrameDebug3d, elapsed_us, record_clear};
use crate::World2dDrawKind;
use me_gpu::{BindlessTextureTable, CanvasEffectStats, CanvasMaskStencil, GpuDevice, OrderedDrawInfo, OrderedDrawObserver, OrderedPassTrace, OrderedPrimitivePass, OrderedQuadPass, OrderedQuadRenderer, OrderedQuadSpace, OrderedQuadStats, needs_srgb_encoding, wgpu};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

pub(super) fn stack_camera_start(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, debug: &mut Option<&mut dyn FrameDebug3d>, target: &FrameTarget<'_>, load: wgpu::LoadOp<wgpu::Color>) {
    let label = "camera_stack_target_2d";
    let mut info = color_pass(label, "target_color", target.color, load);
    let depth_ops = wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store };
    info.depth = target.depth.map(|view| DebugAttachment { name: "target_depth", view, mip_level: None, array_layer: None, ops: depth_ops });
    let start = me_gpu::time::Instant::now();
    let debug_info = debug.is_some().then_some(&info);
    let pass = crate::pbr_pipeline::frame_debug_3d::begin_pass(encoder, debug, wgpu::RenderPassDescriptor {
        label: Some(label), color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target.color, depth_slice: None, resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
        depth_stencil_attachment: target.depth.map(|view| wgpu::RenderPassDepthStencilAttachment { view, depth_ops: Some(depth_ops), stencil_ops: None }),
        timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
    }, debug_info);
    crate::pbr_pipeline::frame_debug_3d::close_pass(pass, debug_info);
    if target.depth.is_some() || matches!(load, wgpu::LoadOp::Clear(_)) { record_clear(debug, label, elapsed_us(Some(start))); }
    if let Some(debug) = debug { debug.end_pass(gpu, encoder, &info); }
}

pub(crate) fn requires_srgb_world(format: wgpu::TextureFormat, draws: &[World2dDraw<'_>]) -> bool {
    needs_srgb_encoding(format) && draws.iter().any(|item| item.order.kind() == World2dDrawKind::Particle && !item.draw.is_empty())
}

pub(crate) fn bypasses_3d_graph(scene: &ExtractedScene) -> bool {
    scene.camera.projection == CameraProjection::Orthographic
        && scene.camera.clear_flags == CameraClearFlags::SolidColor && !scene.has_3d_draws()
}

impl CanvasPaint<'_> {
    pub(super) fn is_empty(&self) -> bool {
        match self {
            Self::Overlay(canvas) => canvas.quads.is_empty(),
            Self::Ordered(canvas) => canvas.primitives.is_empty(),
        }
    }

    pub(super) fn can_append_to_urp(&self, state: &Frame2d, scene: &ExtractedScene, target: &FrameTarget<'_>) -> bool {
        if state.render_texture_label.is_some() || target.depth.is_some() || scene.draws.is_empty() || scene.debug_mode != crate::DebugViewMode::Lit { return false; }
        #[cfg(feature = "vfx")]
        if !scene.particle_draws_3d.is_empty() { return false; }
        let Self::Ordered(draw) = self else { return false; };
        if draw.primitives.is_empty() || !draw.primitives.iter().all(me_gpu::OrderedPrimitive::is_unmasked_color) { return false; }
        // A bindless page may bind unused slots too, including another view of the output.
        state.textures.as_ref().is_none_or(|table| !table.resident_slots().any(|slot| table.texture_view(slot).texture() == target.color.texture()))
    }
}

pub(crate) fn stopped(debug: &Option<&mut dyn FrameDebug3d>) -> bool { debug.as_ref().is_some_and(|debug| debug.stopped()) }

pub(crate) fn color_pass<'a>(label: &'static str, name: &'static str, view: &'a wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> DebugPass<'a> {
    DebugPass { label, graph: None, depth: None, stencil: None, sampled_lightmap: false, directional_colors: None,
        color_graph_id: None, color_link_external: false, color_logical_id: None, color_resolve_source: None, color_camera_local: false, color_full_write: false,
        color: Some(DebugAttachment { name, view, mip_level: None, array_layer: None,
        ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } }) }
}

pub(super) fn clear_target(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, debug: &mut Option<&mut dyn FrameDebug3d>, label: &'static str,
    view: &wgpu::TextureView, color: wgpu::Color, depth: Option<&wgpu::TextureView>,
) {
    if debug.is_none() {
        OrderedQuadRenderer::clear_target(encoder, view, color, depth);
        return;
    }
    let name = if label == "clear_pixel_perfect_ref" { "pixel-perfect reference color" } else { "target_color" };
    let mut info = color_pass(label, name, view, wgpu::LoadOp::Clear(color));
    info.color_camera_local = label == "clear_pixel_perfect_ref";
    info.depth = depth.map(|view| DebugAttachment { name: "target_depth", view, mip_level: None, array_layer: None,
        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store } });
    let writes = debug.as_deref_mut().and_then(|debug| debug.begin_pass(&info));
    let started = me_gpu::time::Instant::now();
    OrderedQuadRenderer::clear_target_with_timing(encoder, view, color, depth, label, writes);
    record_clear(debug, label, elapsed_us(Some(started)));
    if let Some(debug) = debug { debug.end_pass(gpu, encoder, &info); }
}

struct QuadTrace<'a, 'pass, 'view> { debug: &'a mut dyn FrameDebug3d, info: &'pass DebugPass<'view>, stage: &'static str, began: bool }

impl OrderedDrawObserver for QuadTrace<'_, '_, '_> {
    fn begin_pass(&mut self) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.began = true;
        self.debug.begin_pass(self.info)
    }

    fn captures_draw_events(&self) -> bool { self.debug.captures_draw_events() }
    fn draw(&mut self, draw: OrderedDrawInfo) -> bool {
        self.debug.ordered_draw(self.stage, draw);
        self.debug.stopped()
    }
}

pub(crate) fn ordered_pass(gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, debug: &mut Option<&mut dyn FrameDebug3d>, info: &DebugPass<'_>,
    stage: &'static str, run: &mut dyn for<'a> FnMut(&mut wgpu::CommandEncoder, Option<OrderedPassTrace<'a>>) -> OrderedQuadStats,
) -> OrderedQuadStats {
    let Some(debug) = debug.as_deref_mut() else { return run(encoder, None); };
    let mut trace = QuadTrace { debug, info, stage, began: false };
    let stats = run(encoder, Some(OrderedPassTrace { label: info.label, writes: None, draws: &mut trace }));
    if trace.began { trace.debug.end_pass(gpu, encoder, info); }
    stats
}

pub(crate) fn camera_clear_color(color: [f32; 4], format: wgpu::TextureFormat) -> wgpu::Color {
    let [r, g, b, a] = color.map(|c| f64::from(c.clamp(0.0, 1.0)));
    let [r, g, b] = if needs_srgb_encoding(format) { [r, g, b] } else {
        [r, g, b].map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
    };
    wgpu::Color { r, g, b, a }
}

impl Frame2d {
    pub(crate) fn paint_canvas(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, target: &FrameTarget<'_>, canvas: CanvasPaint<'_>,
        debug: &mut Option<&mut dyn FrameDebug3d>,
    ) -> (OrderedQuadStats, CanvasEffectStats) {
        let textures = self.textures.get_or_insert_with(|| BindlessTextureTable::new(gpu, 128));
        let pipeline = self.pipelines.entry(target.format).or_insert_with(|| OrderedQuadRenderer::new(gpu, target.format, textures));
        let space = OrderedQuadSpace::Screen(target.size);
        let mut info = color_pass("canvas_overlay_2d", "target_color", target.color, wgpu::LoadOp::Load);
        let stencil = match &canvas {
            CanvasPaint::Overlay(_) => None,
            CanvasPaint::Ordered(canvas) => pipeline.acquire_mask_stencil(gpu, target.color, canvas.primitives, debug.is_some()),
        };
        if let Some(stencil) = &stencil {
            info.stencil = Some(DebugStencilAttachment { name: CanvasMaskStencil::NAME, size: target.size,
                format: CanvasMaskStencil::FORMAT, ops: stencil.ops(), view: Some(stencil.view()) });
        }
        let mut effects = CanvasEffectStats::default();
        let mut run = |encoder: &mut wgpu::CommandEncoder, trace: Option<OrderedPassTrace<'_>>| match &canvas {
            CanvasPaint::Overlay(canvas) => pipeline.render_with_trace(gpu, encoder, textures, OrderedQuadPass {
                target: target.color, space, quads: canvas.quads, glyph_atlas: canvas.glyph_atlas, clear: None,
            }, trace),
            CanvasPaint::Ordered(canvas) => {
                let (draws, result) = pipeline.render_canvas_primitives_with_stencil(gpu, encoder, textures, OrderedPrimitivePass {
                    target: target.color, space, primitives: canvas.primitives, glyph_atlas: canvas.glyph_atlas, clear: None,
                }, None, stencil.as_ref(), trace);
                effects = result;
                draws
            }
        };
        let draws = ordered_pass(gpu, encoder, debug, &info, "canvas_quad_batch", &mut run);
        if effects.budget_bypassed_hosts != 0
            && self.canvas_effect_budget_warnings.insert(BuildHasherDefault::<DefaultHasher>::default().hash_one(target.color.texture()))
        {
            tracing::warn!(target: "me_render::canvas_effects", size = ?target.size, hosts = effects.budget_bypassed_hosts,
                samples = effects.coverage_samples, temporary_bytes = effects.temporary_bytes, "Canvas graphic effects budget exceeded");
        }
        (draws, effects)
    }
}
