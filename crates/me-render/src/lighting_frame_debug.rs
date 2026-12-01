//! Adapt the GPU's encoded light-map events to the shared frame capture cursor.

use crate::pbr_pipeline::frame_debug_3d::{DebugAttachment, DebugEvent, DebugEventKind, DebugPass, DebugPipelineState, DebugStencilAttachment, FrameDebug3d};
use me_gpu::{LIGHTMAP_2D_PASS, GpuDevice, LightMap2DEvent, LightMap2DEventKind, LightMap2DObserver, LightMap2DPassInfo, wgpu};

pub(crate) struct LightMapTrace<'a> { pub(crate) debug: &'a mut dyn FrameDebug3d }

fn pass_info<'a>(info: &LightMap2DPassInfo<'a>) -> DebugPass<'a> {
    let size = info.color.texture().size();
    DebugPass {
        label: LIGHTMAP_2D_PASS, graph: None,
        color: Some(DebugAttachment { name: "lightmap_2d", view: info.color, array_layer: Some(info.slice),
            ops: wgpu::Operations { load: info.color_load, store: wgpu::StoreOp::Store } }),
        depth: None, sampled_lightmap: false,
        stencil: Some(DebugStencilAttachment { name: "lightmap_2d_stencil", size: [size.width, size.height],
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
                color: additive, alpha: additive,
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
