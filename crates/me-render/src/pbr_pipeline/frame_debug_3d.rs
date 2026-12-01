//! Encoding hooks for the shared frame capture and replay session.

use me_ecs::Entity;
use me_gpu::{CompiledGraph, GpuDevice, GraphInspection, RenderGraph, graph::GraphNodeInfo, wgpu};
use std::time::Instant;

#[cfg(test)]
#[path = "frame_debug_3d_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug)]
pub struct DebugPipelineState {
    pub label: &'static str,
    pub blend: Option<wgpu::BlendState>,
    pub depth_compare: Option<wgpu::CompareFunction>,
    pub depth_write: bool,
    pub cull_mode: Option<wgpu::Face>,
    pub topology: wgpu::PrimitiveTopology,
}

pub(crate) struct DebugPipeline {
    pub raw: wgpu::RenderPipeline,
    state: DebugPipelineState,
}

impl DebugPipeline {
    pub(crate) fn new(gpu: &GpuDevice, label: &'static str, mut desc: wgpu::RenderPipelineDescriptor<'_>) -> Self {
        desc.label = Some(label);
        let depth = desc.depth_stencil.as_ref();
        let blend = desc.fragment.as_ref().and_then(|fs| fs.targets.first()?.as_ref()?.blend);
        Self {
            raw: gpu.device.create_render_pipeline(&desc),
            state: DebugPipelineState {
                label,
                blend,
                depth_compare: depth.and_then(|ds| ds.depth_compare),
                depth_write: depth.and_then(|ds| ds.depth_write_enabled).unwrap_or(false),
                cull_mode: desc.primitive.cull_mode,
                topology: desc.primitive.topology,
            },
        }
    }
}

pub struct DebugAttachment<'a, T> {
    pub name: &'static str,
    pub view: &'a wgpu::TextureView,
    /// A physical array layer for depth views; bloom levels use separate one-mip textures.
    pub array_layer: Option<u32>,
    pub ops: wgpu::Operations<T>,
}

impl<T> DebugAttachment<'_, T> {
    pub fn size(&self) -> [u32; 2] {
        let size = self.view.texture().size();
        [size.width, size.height]
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.view.texture().format()
    }

    pub fn can_sample(&self) -> bool {
        let texture = self.view.texture();
        self.ops.store == wgpu::StoreOp::Store && texture.sample_count() == 1 && texture.usage().contains(wgpu::TextureUsages::TEXTURE_BINDING)
    }
}

pub struct DebugStencilAttachment {
    pub name: &'static str,
    pub size: [u32; 2],
    pub format: wgpu::TextureFormat,
    pub ops: wgpu::Operations<u32>,
}

pub struct DebugPass<'a> {
    pub label: &'a str,
    pub graph: Option<GraphNodeInfo<'a>>,
    pub color: Option<DebugAttachment<'a, wgpu::Color>>,
    pub depth: Option<DebugAttachment<'a, f32>>,
    pub stencil: Option<DebugStencilAttachment>,
    pub sampled_lightmap: bool,
}

impl<'a> DebugPass<'a> {
    pub(crate) fn from_descriptor(
        desc: &wgpu::RenderPassDescriptor<'a>,
        graph: Option<GraphNodeInfo<'a>>,
        color_name: &'static str,
        depth_name: &'static str,
        depth_layer: Option<u32>,
    ) -> Self {
        Self {
            label: desc.label.unwrap_or_default(), graph, stencil: None, sampled_lightmap: false,
            color: desc.color_attachments.first().and_then(|color| color.as_ref()).map(|color| DebugAttachment {
                name: color_name, view: color.resolve_target.unwrap_or(color.view), array_layer: None, ops: color.ops,
            }),
            depth: desc.depth_stencil_attachment.as_ref().and_then(|depth| Some(DebugAttachment {
                name: depth_name, view: depth.view, array_layer: depth_layer, ops: depth.depth_ops?,
            })),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum DebugEventKind {
    ClearPass,
    Draw { vertices: (u32, u32), instances: (u32, u32) },
    DrawIndexed { indices: (u32, u32), base_vertex: i32, instances: (u32, u32) },
}

#[derive(Clone, Copy, Debug)]
pub struct DebugMeshDraw {
    pub mesh_id: u32,
    pub entity: Entity,
    pub obj_idx: u32,
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub vertex_offset_bytes: u64,
    pub index_offset_bytes: u64,
    pub skin_stream_offset_bytes: Option<u64>,
    pub skin_info: [u32; 4],
    pub double_sided: bool,
    pub transparent: bool,
    /// Albedo, normal, ORM and emissive layers of the bound material texture arrays.
    pub texture_layers: [u32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct DebugEvent {
    pub kind: DebugEventKind,
    pub stage: &'static str,
    pub source_label: &'static str,
    pub mesh: Option<DebugMeshDraw>,
    pub pipeline: Option<DebugPipelineState>,
    /// Bind group resources in binding order.
    pub bindings: &'static [&'static str],
    pub cpu_encode_us: f64,
}

/// Optional work requested by a frame-debug observer.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FrameDebugFeatures(u8);

impl FrameDebugFeatures {
    pub const GRAPH_INSPECTION: Self = Self(1);
    pub const CULLED_NODE_NAMES: Self = Self(2);

    pub fn contains(self, flags: Self) -> bool { self.0 & flags.0 == flags.0 }
}

/// The caller owns the report, global cursor and timing collector across scene and overlay submits.
pub trait FrameDebug3d {
    fn stopped(&self) -> bool;
    fn captures_draw_events(&self) -> bool { true }
    fn features(&self) -> FrameDebugFeatures { FrameDebugFeatures::default() }
    fn graph_compiled(&mut self, culled_passes: usize);
    fn graph_culled_node(&mut self, _name: &str) {}
    fn graph_inspected(&mut self, _inspection: GraphInspection) {}
    fn begin_submit(&mut self, label: &'static str);
    fn begin_pass(&mut self, pass: &DebugPass<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>>;
    fn begin_compute_pass(&mut self, _label: &str) -> Option<wgpu::ComputePassTimestampWrites<'_>> { None }
    fn event(&mut self, event: DebugEvent);
    fn ordered_draw(&mut self, _stage: &'static str, _draw: me_gpu::OrderedDrawInfo) {}
    /// Called after the render pass closes, while its attachments are still valid for preview.
    fn end_pass(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, pass: &DebugPass<'_>);
    fn end_submit(&mut self, encoder: &mut wgpu::CommandEncoder);
}

pub(crate) fn begin_graph_submit<D>(debug: &mut Option<&mut dyn FrameDebug3d>, label: &'static str, graph: &RenderGraph<D>, compiled: &CompiledGraph) {
    let Some(debug) = debug.as_deref_mut() else { return; };
    debug.graph_compiled(compiled.culled_pass_count);
    debug.begin_submit(label);
    let features = debug.features();
    if compiled.culled_pass_count > 0 && features.contains(FrameDebugFeatures::CULLED_NODE_NAMES) {
        for name in graph.culled_node_names(compiled) { debug.graph_culled_node(name); }
    }
    if features.contains(FrameDebugFeatures::GRAPH_INSPECTION) {
        debug.graph_inspected(graph.inspect(compiled));
    }
}

/// True only for the viewport currently being captured and an enabled editor overlay.
pub fn capture_editor_overlay(target_view_id: u32, view_id: u32, game_show_gizmos: bool) -> bool {
    view_id == target_view_id && (view_id == 0 || (view_id == 2 && game_show_gizmos))
}

pub(crate) fn begin_pass<'enc, 'desc>(
    encoder: &'enc mut wgpu::CommandEncoder, debug: &mut Option<&mut dyn FrameDebug3d>,
    desc: wgpu::RenderPassDescriptor<'desc>, info: Option<&DebugPass<'_>>,
) -> wgpu::RenderPass<'enc> {
    let timestamp_writes = info.and_then(|info| debug.as_deref_mut()?.begin_pass(info));
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { timestamp_writes, ..desc });
    if let Some(info) = info {
        pass.push_debug_group(info.label);
    }
    pass
}

pub(crate) fn close_pass(mut pass: wgpu::RenderPass<'_>, debug: Option<&DebugPass<'_>>) {
    if debug.is_some() {
        pass.pop_debug_group();
    }
}

pub(crate) fn record_clear(debug: &mut Option<&mut dyn FrameDebug3d>, label: &'static str, cpu_encode_us: f64) {
    if let Some(debug) = debug.as_deref_mut().filter(|debug| debug.captures_draw_events()) {
        debug.event(DebugEvent { kind: DebugEventKind::ClearPass, stage: "clear", source_label: label, mesh: None,
            pipeline: None, bindings: &[], cpu_encode_us });
    }
}

pub(crate) fn encode_draw(
    debug: &mut Option<&mut dyn FrameDebug3d>, pass: &mut wgpu::RenderPass<'_>,
    kind: DebugEventKind, stage: &'static str, source_label: &'static str,
    pipeline: Option<&DebugPipeline>, bindings: &'static [&'static str], mesh: Option<DebugMeshDraw>,
) -> bool {
    let trace = debug.as_deref_mut().filter(|debug| debug.captures_draw_events());
    let started = trace.as_ref().map(|_| Instant::now());
    match kind {
        DebugEventKind::ClearPass => unreachable!("attachment clears are encoded at pass begin"),
        DebugEventKind::Draw { vertices: (v0, v1), instances: (i0, i1) } => pass.draw(v0..v1, i0..i1),
        DebugEventKind::DrawIndexed { indices: (i0, i1), base_vertex, instances: (s0, s1) } => pass.draw_indexed(i0..i1, base_vertex, s0..s1),
    }
    if let Some(debug) = trace {
        debug.event(DebugEvent { kind, stage, source_label, mesh, pipeline: pipeline.map(|pipe| pipe.state), bindings, cpu_encode_us: elapsed_us(started) });
        return debug.stopped();
    }
    false
}

pub(crate) fn elapsed_us(started: Option<Instant>) -> f64 {
    started.map_or(0.0, |start| start.elapsed().as_secs_f64() * 1_000_000.0)
}
