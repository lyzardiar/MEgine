//! Adapt the GPU's encoded light-map events to the shared frame capture cursor.

use crate::pbr_pipeline::frame_debug_3d::{DebugAttachment, DebugEvent, DebugEventKind, DebugPass, DebugPipelineState, DebugStencilAttachment, FrameDebug3d};
use me_gpu::{LIGHTMAP_2D_PASS, GpuDevice, LightMap2DEvent, LightMap2DEventKind, LightMap2DObserver, LightMap2DPassInfo, wgpu};

pub(crate) struct LightMapTrace<'a> { pub(crate) debug: &'a mut dyn FrameDebug3d }

fn pass_info<'a>(info: &LightMap2DPassInfo<'a>) -> DebugPass<'a> {
    let size = info.color.texture().size();
    let base = if info.directional_colors.is_some() { info.slice * 4 } else { info.slice };
    let target = |name, view, layer, load| DebugAttachment { name, view, mip_level: None, array_layer: Some(layer),
        ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } };
    DebugPass {
        label: LIGHTMAP_2D_PASS, graph: None, color_graph_id: None, color_link_external: false, color_logical_id: None, color_camera_local: true,
        color_resolve_source: None, color_full_write: false,
        color: Some(target("lightmap_2d", info.color, base, info.color_load)),
        directional_colors: info.directional_colors.map(|views| std::array::from_fn(|i| {
            let load = match info.color_load {
                wgpu::LoadOp::Clear(_) => {
                    let c = info.basis_clear.map_or([0.0; 3], |b| b[i]);
                    wgpu::LoadOp::Clear(wgpu::Color { r: c[0], g: c[1], b: c[2], a: 1.0 })
                }
                load => load,
            };
            target(["E_B0", "E_B1", "E_B2"][i], views[i], base + i as u32 + 1, load)
        })),
        depth: None, sampled_lightmap: false,
        stencil: Some(DebugStencilAttachment { name: "lightmap_2d_stencil", size: [size.width, size.height], view: None,
            format: wgpu::TextureFormat::Depth24PlusStencil8, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard } }),
    }
}

impl LightMap2DObserver for LightMapTrace<'_> {
    fn captures_draw_events(&self) -> bool { self.debug.captures_draw_events() }

    fn begin_pass(&mut self, info: &LightMap2DPassInfo<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.debug.begin_pass(&pass_info(info))
    }

    fn event(&mut self, event: LightMap2DEvent) -> bool {
        let (kind, pipeline, bindings): (_, _, &[_]) = if event.kind == LightMap2DEventKind::Clear {
            (DebugEventKind::ClearPass, None, &[])
        } else {
            let stencil = event.kind == LightMap2DEventKind::ShadowStencil;
            let additive = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
            let pipeline = DebugPipelineState { label: event.kind.label(), blend: (!stencil).then_some(wgpu::BlendState {
                color: additive, alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            }), depth_compare: None, depth_write: false, cull_mode: None,
                topology: if stencil { wgpu::PrimitiveTopology::TriangleList } else { wgpu::PrimitiveTopology::TriangleStrip } };
            let kind = DebugEventKind::Draw { vertices: (event.vertices.start, event.vertices.end), instances: (event.instances.start, event.instances.end) };
            (kind, Some(pipeline), &["World 2D view projection"])
        };
        self.debug.event(DebugEvent { kind, stage: event.kind.label(), source_label: event.kind.label(), mesh: None,
            pipeline, bindings, cpu_encode_us: event.cpu_encode_us });
        self.debug.stopped()
    }

    fn end_pass(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, info: &LightMap2DPassInfo<'_>) {
        self.debug.end_pass(gpu, encoder, &pass_info(info));
    }
}

pub(crate) struct StoppingLightMapObserver<'a> {
    pub(crate) observer: &'a mut dyn LightMap2DObserver,
    pub(crate) stopped: &'a mut bool,
}

impl LightMap2DObserver for StoppingLightMapObserver<'_> {
    fn captures_draw_events(&self) -> bool { self.observer.captures_draw_events() }

    fn begin_pass(&mut self, info: &LightMap2DPassInfo<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.observer.begin_pass(info)
    }

    fn event(&mut self, event: LightMap2DEvent) -> bool {
        *self.stopped = self.observer.event(event);
        *self.stopped
    }

    fn end_pass(&mut self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, info: &LightMap2DPassInfo<'_>) {
        self.observer.end_pass(gpu, encoder, info);
    }
}
