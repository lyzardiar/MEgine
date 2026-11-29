//! `RenderGraph` pass nodes for Shadow CSM, Forward+ PBR/Toon/Wireframe, and AgX ToneMap.

use crate::pbr_pipeline::SharedPipelines;
use me_asset::CookedVertex;
use me_gpu::{wgpu, GpuDevice, GraphResourceId, MegaBuffer, MeshAllocation, RenderNode, RenderPassContext};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(crate) struct DrawPacket {
    pub obj_idx: u32,
    pub mesh: MeshAllocation,
    pub wire: MeshAllocation,
    pub cast_shadows: u8, // 0=Off, 1=On, 2=TwoSided, 3=ShadowsOnly
}

pub(crate) fn create_aux_bind_group_layouts(gpu: &GpuDevice) -> (wgpu::BindGroupLayout, wgpu::BindGroupLayout) {
    let shadow_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("me-render-shadow-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
        ],
    });
    let tonemap_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("me-render-tm-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    (shadow_bgl, tonemap_bgl)
}

pub(crate) fn create_pbr_bind_group_layout(gpu: &GpuDevice) -> wgpu::BindGroupLayout {
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-pbr-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        })
}

pub(crate) struct ShadowPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) mega: Arc<MegaBuffer>,
    pub(crate) draws: Arc<Vec<DrawPacket>>,
    pub(crate) shadow_id: GraphResourceId,
    pub(crate) sun_shadows: bool,
}

impl RenderNode for ShadowPassNode {
    fn name(&self) -> &str {
        "shadow_csm"
    }

    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-shadow-bg"),
            layout: &self.pipelines.shadow_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.pipelines.globals_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.pipelines.objects_buf.as_entire_binding(),
                },
            ],
        });
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow_csm_pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: shadow_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if !self.sun_shadows {
            return;
        }
        pass.set_pipeline(&self.pipelines.shadow_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        for pkt in self.draws.iter() {
            if pkt.cast_shadows == 0 {
                continue;
            }
            let alloc = pkt.mesh;
            let v_bytes = alloc.vertex_count as u64 * std::mem::size_of::<CookedVertex>() as u64;
            let i_bytes = alloc.index_count as u64 * std::mem::size_of::<u32>() as u64;
            pass.set_vertex_buffer(
                0,
                self.mega.vertex_buffer.slice(alloc.vertex_offset_bytes..alloc.vertex_offset_bytes + v_bytes),
            );
            pass.set_index_buffer(
                self.mega.index_buffer.slice(alloc.index_offset_bytes..alloc.index_offset_bytes + i_bytes),
                wgpu::IndexFormat::Uint32,
            );
            pass.draw_indexed(0..alloc.index_count, 0, pkt.obj_idx..pkt.obj_idx + 1);
        }
    }
}

pub(crate) struct ForwardPbrPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) mega: Arc<MegaBuffer>,
    pub(crate) draws: Arc<Vec<DrawPacket>>,
    pub(crate) shadow_id: GraphResourceId,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) clear: [f32; 4],
    pub(crate) debug_mode: u32,
}

impl RenderNode for ForwardPbrPassNode {
    fn name(&self) -> &str {
        "forward_pbr"
    }

    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-pbr-bg"),
            layout: &self.pipelines.pbr_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.pipelines.globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.objects_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.lights_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(shadow_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.pipelines.shadow_sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&self.pipelines.albedo_array_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&self.pipelines.normal_array_view) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.pipelines.mat_sampler) },
            ],
        });
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forward_pbr_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: self.clear[0] as f64,
                        g: self.clear[1] as f64,
                        b: self.clear[2] as f64,
                        a: self.clear[3] as f64,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        let stride = std::mem::size_of::<CookedVertex>() as u64;
        if self.debug_mode != 4 {
            pass.set_pipeline(&self.pipelines.pbr_pipeline);
            pass.set_bind_group(0, &bg, &[]);
            for pkt in self.draws.iter() {
                if pkt.cast_shadows == 3 {
                    continue;
                }
                let alloc = pkt.mesh;
                let v_bytes = alloc.vertex_count as u64 * stride;
                let i_bytes = alloc.index_count as u64 * 4;
                pass.set_vertex_buffer(0, self.mega.vertex_buffer.slice(alloc.vertex_offset_bytes..alloc.vertex_offset_bytes + v_bytes));
                pass.set_index_buffer(self.mega.index_buffer.slice(alloc.index_offset_bytes..alloc.index_offset_bytes + i_bytes), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..alloc.index_count, 0, pkt.obj_idx..pkt.obj_idx + 1);
            }
        }

        if self.debug_mode == 4 || self.debug_mode == 6 {
            pass.set_pipeline(&self.pipelines.wire_pipeline);
            pass.set_bind_group(0, &bg, &[]);
            for pkt in self.draws.iter() {
                if pkt.cast_shadows == 3 || pkt.wire.index_count == 0 {
                    continue;
                }
                let v_bytes = pkt.mesh.vertex_count as u64 * stride;
                let w_bytes = pkt.wire.index_count as u64 * 4;
                pass.set_vertex_buffer(0, self.mega.vertex_buffer.slice(pkt.mesh.vertex_offset_bytes..pkt.mesh.vertex_offset_bytes + v_bytes));
                pass.set_index_buffer(self.mega.index_buffer.slice(pkt.wire.index_offset_bytes..pkt.wire.index_offset_bytes + w_bytes), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..pkt.wire.index_count, 0, pkt.obj_idx..pkt.obj_idx + 1);
            }
        }
    }
}

pub(crate) struct ToneMapPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) out_id: GraphResourceId,
}

impl RenderNode for ToneMapPassNode {
    fn name(&self) -> &str {
        "tonemap_agx"
    }

    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let out_view = ctx.view(self.out_id).expect("out view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-tm-bg"),
            layout: &self.pipelines.tonemap_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
            ],
        });
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tonemap_agx_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipelines.tonemap_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use crate::extract::{Camera3D, DirectionalLight, ExtractedScene, MeshRenderer};
    use crate::pbr_pipeline::SceneRenderer;
    use crate::RenderPlugin;
    use me_app::{App, CorePlugin};
    use me_base::Vec3;
    use me_ecs::{LocalTransform, WorldTransform};
    use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};

    #[test]
    fn real_gpu_pbr_shadow_and_agx_tonemap_renders_lit_frame() {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
        let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        assert_eq!(renderer.all_meshes().len(), 6);

        let mut app = App::new();
        app.add_plugin(CorePlugin).add_plugin(RenderPlugin);
        app.world.spawn((
            Camera3D::default(),
            LocalTransform::from_translation(Vec3::new(0.0, 2.5, 5.0)),
            WorldTransform::IDENTITY,
        ));
        app.world.spawn((
            DirectionalLight::default(),
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));
        app.world.spawn((
            MeshRenderer {
                mesh_id: 1,
                base_color: [0.9, 0.35, 0.2, 1.0],
                metallic: 0.2,
                roughness: 0.3,
                ..Default::default()
            },
            LocalTransform::from_translation(Vec3::new(0.0, 0.5, 0.0)),
            WorldTransform::IDENTITY,
        ));
        app.world.spawn((
            MeshRenderer {
                mesh_id: 2,
                base_color: [0.5, 0.52, 0.55, 1.0],
                ..Default::default()
            },
            LocalTransform::IDENTITY,
            WorldTransform::IDENTITY,
        ));

        app.tick(1.0 / 60.0);
        let extracted = app.world.resource::<ExtractedScene>();
        let (rgba, stats) = renderer.render_headless_capture(extracted, 320, 180).expect("capture");
        assert_eq!(rgba.len(), 320 * 180 * 4);
        assert_eq!(stats.draw_count, 2);
        assert!(stats.mean_luma > 0.05, "expected non-black lit PBR frame, got luma={}", stats.mean_luma);
    }
}
