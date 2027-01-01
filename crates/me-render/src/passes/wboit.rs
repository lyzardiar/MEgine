//! Weighted Blended Order-Independent Transparency (WBOIT) render graph node.

use super::*;
use crate::passes::geometry::{FORWARD_BINDINGS, bind_mesh_streams};
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPass, DebugPipeline, begin_pass, close_pass, encode_draw};
use me_gpu::GpuDevice;

const WBOIT_COMPOSITE_WGSL: &str = include_str!("../shaders/wboit_composite.wgsl");

pub(crate) struct WboitPipelines {
    comp_bgl: wgpu::BindGroupLayout,
    comp_pipe: DebugPipeline,
}

impl WboitPipelines {
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-wboit-composite"),
            source: wgpu::ShaderSource::Wgsl(WBOIT_COMPOSITE_WGSL.into()),
        });
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let comp_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-wboit-comp-bgl"),
            entries: &[tex_entry(0), tex_entry(1)],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-wboit-comp-pl"),
            bind_group_layouts: &[Some(&comp_bgl)],
            immediate_size: 0,
        });
        let comp_pipe = DebugPipeline::new(gpu, "me-render-wboit-comp-pipe", wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_wboit_composite"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { comp_bgl, comp_pipe }
    }
}

pub(crate) struct WboitPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) bind_group_cache: Arc<std::sync::Mutex<crate::pbr_pipeline::PbrBindGroupCache>>,
    pub(crate) views: SceneTextureViews,
    pub(crate) mega: Arc<MegaBuffer>,
    pub(crate) skin_palette: wgpu::Buffer,
    pub(crate) morph_deltas: wgpu::Buffer,
    pub(crate) morph_weights: wgpu::Buffer,
    pub(crate) draws: Arc<Vec<DrawPacket>>,
    pub(crate) shadow_id: GraphResourceId,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) accum_id: GraphResourceId,
    pub(crate) reveal_id: GraphResourceId,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) counters: Arc<GeometryCounters>,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for WboitPassNode {
    fn name(&self) -> &str {
        "wboit_transparent"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let accum_view = ctx.view(self.accum_id).expect("wboit accum view");
        let reveal_view = ctx.view(self.reveal_id).expect("wboit reveal view");
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");

        let bg = crate::pbr_pipeline::PbrBindGroupCache::forward(
            &self.bind_group_cache,
            ctx.gpu,
            &self.pipelines.pbr_bgl,
            &self.pipelines.globals_buf,
            &self.pipelines.objects_buf,
            &self.pipelines.lights_buf,
            shadow_view,
            &self.pipelines.shadow_sampler,
            &self.views.albedo,
            &self.views.normal,
            &self.views.material_sampler,
            &self.views.orm,
            &self.views.emissive,
            &self.views.env_hdr,
            &self.views.reflection_probe,
            &self.pipelines.env_sampler,
            &self.pipelines.local_shadow_array_view,
            &self.skin_palette,
            &self.pipelines.clustered_lights.grid_buf,
            &self.pipelines.clustered_lights.indices_buf,
            &self.morph_deltas,
            &self.morph_weights,
            &self.views.lightmap_array,
        );

        let accum_desc = wgpu::RenderPassDescriptor {
            label: Some("wboit_accum_pass"),
            color_attachments: &[
                Some(wgpu::RenderPassColorAttachment {
                    view: accum_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                }),
                Some(wgpu::RenderPassColorAttachment {
                    view: reveal_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 }), store: wgpu::StoreOp::Store },
                }),
            ],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        };
        let accum_info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&accum_desc, Some(ctx.node), "wboit_accum", "main_depth", None);
            info.color_graph_id = Some(self.accum_id);
            info
        });
        let mut pass = begin_pass(ctx.encoder, ctx.data, accum_desc, accum_info.as_ref());
        pass.set_bind_group(0, &bg, &[]);
        let mut current = None;
        let mut totals = MeshTotals::default();
        for pkt in self.draws.iter() {
            if !(pkt.color_visible && pkt.cast_shadows != 3 && pkt.transparent && pkt.surface_pipeline.is_none()) {
                continue;
            }
            let skinned = pkt.skin_mesh.is_some();
            let pipeline = self.pipelines.forward.wboit(ctx.gpu, skinned);
            if current != Some(skinned) {
                pass.set_pipeline(&pipeline.raw);
                current = Some(skinned);
            }
            let offsets = bind_mesh_streams(&mut pass, &self.mega, pkt, pkt.mesh, None);
            totals.record(1, pkt.mesh.index_count);
            let mesh = ctx.data.as_ref().is_some_and(|d| d.captures_draw_events()).then(|| crate::pbr_pipeline::frame_debug_3d::DebugMeshDraw {
                mesh_id: pkt.mesh_id,
                entity: pkt.entity,
                obj_idx: pkt.obj_idx,
                vertex_count: pkt.mesh.vertex_count,
                triangle_count: pkt.mesh.index_count / 3,
                vertex_offset_bytes: pkt.mesh.vertex_offset_bytes,
                index_offset_bytes: pkt.mesh.index_offset_bytes,
                skin_stream_offset_bytes: pkt.skin_mesh.map(|s| s.vertex_offset_bytes),
                skin_info: pkt.skin_info,
                double_sided: true,
                transparent: true,
                texture_layers: pkt.texture_layers,
                lod_source: pkt.lod_source,
                #[cfg(feature = "editor-gizmos")]
                geometry_source: pkt.geometry_source,
            });
            let kind = DebugEventKind::DrawIndexed {
                indices: (offsets.0, offsets.0 + pkt.mesh.index_count),
                base_vertex: offsets.1,
                instances: (pkt.obj_idx, pkt.obj_idx + 1),
            };
            if encode_draw(ctx.data, &mut pass, kind, "wboit_transparent", "wboit_accum_pass", Some(pipeline), FORWARD_BINDINGS, mesh) {
                break;
            }
        }
        self.counters.add_transparent(&totals);
        close_pass(pass, accum_info.as_ref());
        finish_pass(ctx, accum_info);
        if ctx.is_stopped() { return; }

        let wp = self.pipelines.wboit(ctx.gpu);
        let comp_bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-wboit-comp-bg"),
            layout: &wp.comp_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(accum_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(reveal_view) },
            ],
        });
        let comp_desc = wgpu::RenderPassDescriptor {
            label: Some("wboit_composite_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        };
        let comp_info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&comp_desc, Some(ctx.node), "hdr_color", "", None);
            info.color_graph_id = Some(self.hdr_id);
            info
        });
        let mut comp_pass = begin_pass(ctx.encoder, ctx.data, comp_desc, comp_info.as_ref());
        comp_pass.set_pipeline(&wp.comp_pipe.raw);
        comp_pass.set_bind_group(0, &comp_bg, &[]);
        encode_draw(
            ctx.data,
            &mut comp_pass,
            DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) },
            "wboit_composite",
            "wboit_composite_pass",
            Some(&wp.comp_pipe),
            &["wboit_accum", "wboit_reveal"],
            None,
        );
        close_pass(comp_pass, comp_info.as_ref());
        finish_pass(ctx, comp_info);
    }
}

#[cfg(test)]
mod tests {
    use super::WBOIT_COMPOSITE_WGSL;
    use me_gpu::wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn wboit_composite_wgsl_validates() {
        let module = wgsl::parse_str(WBOIT_COMPOSITE_WGSL).unwrap_or_else(|e| panic!("{}", e.emit_to_string(WBOIT_COMPOSITE_WGSL)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(WBOIT_COMPOSITE_WGSL)));
    }
}
