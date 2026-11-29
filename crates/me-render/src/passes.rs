//! `RenderGraph` pass nodes for Shadow (alpha-cutout), Forward+ PBR (opaque + transparent glass
//! + wireframe), Half-Res Depth SSAO + Bilateral Blur, 5-Mip Dual-Kawase Bloom, and AgX ToneMap.

use crate::pbr_resources::{SharedPipelines, MAX_LOCAL_SHADOWS};
use me_asset::CookedVertex;
use me_gpu::{wgpu, GpuDevice, GraphResourceId, MegaBuffer, MeshAllocation, RenderNode, RenderPassContext};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(crate) struct DrawPacket {
    pub obj_idx: u32,
    pub mesh: MeshAllocation,
    pub wire: MeshAllocation,
    pub cast_shadows: u8, // 0=Off, 1=On, 2=TwoSided, 3=ShadowsOnly
    pub double_sided: bool,
    pub transparent: bool,
}

#[derive(Clone)]
pub(crate) struct SceneTextureViews {
    pub albedo: wgpu::TextureView,
    pub normal: wgpu::TextureView,
    pub orm: wgpu::TextureView,
    pub emissive: wgpu::TextureView,
    pub env_hdr: wgpu::TextureView,
}

pub(crate) fn create_aux_bind_group_layouts(
    gpu: &GpuDevice,
) -> (wgpu::BindGroupLayout, wgpu::BindGroupLayout, wgpu::BindGroupLayout, wgpu::BindGroupLayout) {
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
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });

    let post_tex_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("me-render-post-tex-bgl"),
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
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });

    let ssao_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("me-render-ssao-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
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
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 6,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    });
    (shadow_bgl, post_tex_bgl, ssao_bgl, tonemap_bgl)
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
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 12,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        })
}

pub(crate) struct ShadowPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) views: SceneTextureViews,
    pub(crate) mega: Arc<MegaBuffer>,
    pub(crate) draws: Arc<Vec<DrawPacket>>,
    pub(crate) shadow_id: GraphResourceId,
    pub(crate) sun_shadows: bool,
    pub(crate) local_active: [bool; MAX_LOCAL_SHADOWS],
}

impl ShadowPassNode {
    fn render_shadow_target(
        &self,
        ctx: &mut RenderPassContext<'_>,
        target_view: &wgpu::TextureView,
        vp_buf: &wgpu::Buffer,
        draw_casters: bool,
        label: &str,
    ) {
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.pipelines.shadow_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: vp_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.pipelines.objects_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.views.albedo) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.pipelines.mat_sampler) },
            ],
        });
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: target_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if !draw_casters {
            return;
        }
        let mut current_two_sided = false;
        pass.set_pipeline(&self.pipelines.shadow_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        for pkt in self.draws.iter() {
            if pkt.cast_shadows == 0 || pkt.transparent {
                continue;
            }
            let want_two_sided = pkt.cast_shadows == 2 || pkt.double_sided;
            if want_two_sided != current_two_sided {
                pass.set_pipeline(if want_two_sided {
                    &self.pipelines.shadow_double_sided_pipeline
                } else {
                    &self.pipelines.shadow_pipeline
                });
                current_two_sided = want_two_sided;
            }
            let alloc = pkt.mesh;
            let v_bytes = alloc.vertex_count as u64 * std::mem::size_of::<CookedVertex>() as u64;
            let i_bytes = alloc.index_count as u64 * std::mem::size_of::<u32>() as u64;
            pass.set_vertex_buffer(0, self.mega.vertex_buffer.slice(alloc.vertex_offset_bytes..alloc.vertex_offset_bytes + v_bytes));
            pass.set_index_buffer(self.mega.index_buffer.slice(alloc.index_offset_bytes..alloc.index_offset_bytes + i_bytes), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..alloc.index_count, 0, pkt.obj_idx..pkt.obj_idx + 1);
        }
    }
}

impl RenderNode for ShadowPassNode {
    fn name(&self) -> &str {
        "shadow_csm"
    }

    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let shadow_view = ctx.view(self.shadow_id).expect("shadow view");
        self.render_shadow_target(
            ctx,
            shadow_view,
            &self.pipelines.dir_shadow_vp_buf,
            self.sun_shadows,
            "shadow_csm_pass",
        );
        for slot in 0..MAX_LOCAL_SHADOWS {
            if self.local_active[slot] {
                self.render_shadow_target(
                    ctx,
                    &self.pipelines.local_shadow_layer_views[slot],
                    &self.pipelines.local_shadow_vp_bufs[slot],
                    true,
                    "shadow_local_pass",
                );
            }
        }
    }
}

pub(crate) struct ForwardPbrPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) views: SceneTextureViews,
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
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&self.views.albedo) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&self.views.normal) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.pipelines.mat_sampler) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&self.views.orm) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&self.views.emissive) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&self.views.env_hdr) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(&self.pipelines.env_sampler) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&self.pipelines.local_shadow_array_view) },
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
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        let stride = std::mem::size_of::<CookedVertex>() as u64;
        if self.debug_mode != 4 {
            // 1. Opaque & alpha-cutout geometry first (writes depth)
            let mut current_double = false;
            pass.set_pipeline(&self.pipelines.pbr_pipeline);
            pass.set_bind_group(0, &bg, &[]);
            for pkt in self.draws.iter() {
                if pkt.cast_shadows == 3 || pkt.transparent {
                    continue;
                }
                if pkt.double_sided != current_double {
                    pass.set_pipeline(if pkt.double_sided {
                        &self.pipelines.pbr_double_sided_pipeline
                    } else {
                        &self.pipelines.pbr_pipeline
                    });
                    current_double = pkt.double_sided;
                }
                let alloc = pkt.mesh;
                let v_bytes = alloc.vertex_count as u64 * stride;
                let i_bytes = alloc.index_count as u64 * 4;
                pass.set_vertex_buffer(0, self.mega.vertex_buffer.slice(alloc.vertex_offset_bytes..alloc.vertex_offset_bytes + v_bytes));
                pass.set_index_buffer(self.mega.index_buffer.slice(alloc.index_offset_bytes..alloc.index_offset_bytes + i_bytes), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..alloc.index_count, 0, pkt.obj_idx..pkt.obj_idx + 1);
            }

            // 2. Transparent glass & decals second (alpha-blended, depth test on, depth write off)
            let mut bound_trans = false;
            for pkt in self.draws.iter() {
                if pkt.cast_shadows == 3 || !pkt.transparent {
                    continue;
                }
                if !bound_trans {
                    pass.set_pipeline(&self.pipelines.pbr_transparent_pipeline);
                    pass.set_bind_group(0, &bg, &[]);
                    bound_trans = true;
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

pub(crate) struct SsaoPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) ssao_raw_id: GraphResourceId,
}

impl RenderNode for SsaoPassNode {
    fn name(&self) -> &str {
        "ssao_half"
    }

    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let out_view = ctx.view(self.ssao_raw_id).expect("ssao raw view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-ssao-bg"),
            layout: &self.pipelines.ssao_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.point_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ssao_half_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipelines.ssao_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

pub(crate) struct SsaoBlurPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) ssao_raw_id: GraphResourceId,
    pub(crate) ssao_id: GraphResourceId,
}

impl RenderNode for SsaoBlurPassNode {
    fn name(&self) -> &str {
        "ssao_blur"
    }

    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let src_view = ctx.view(self.ssao_raw_id).expect("ssao raw view");
        let out_view = ctx.view(self.ssao_id).expect("ssao blur view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-ssao-blur-bg"),
            layout: &self.pipelines.post_tex_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ssao_blur_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipelines.ssao_blur_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// 5-Mip Jimenez Prefilter + Dual-Kawase Pyramid Bloom pass executing inside one RenderGraph node.
pub(crate) struct BloomPyramidPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) bloom_out_id: GraphResourceId,
    pub(crate) mip_views: Vec<wgpu::TextureView>, // [mip1(1/4), mip2(1/8), mip3(1/16), mip4(1/32)]
}

impl RenderNode for BloomPyramidPassNode {
    fn name(&self) -> &str {
        "bloom_5mip_kawase"
    }

    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let mip0_view = ctx.view(self.bloom_out_id).expect("bloom out view");

        let run_step = |encoder: &mut wgpu::CommandEncoder,
                        pipe: &wgpu::RenderPipeline,
                        src: &wgpu::TextureView,
                        dst: &wgpu::TextureView,
                        additive_load: bool,
                        label: &str| {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.pipelines.post_tex_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.globals_buf.as_entire_binding() },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if additive_load { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(wgpu::Color::BLACK) },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..3, 0..1);
        };

        // 1. Prefilter + downsample HDR -> mip0 (1/2)
        run_step(ctx.encoder, &self.pipelines.bloom_prefilter_pipeline, hdr_view, mip0_view, false, "bloom_prefilter");

        // 2. Downsample chain: mip0 -> mip1 -> mip2 -> mip3 -> mip4
        if self.mip_views.len() == 4 {
            run_step(ctx.encoder, &self.pipelines.bloom_down_pipeline, mip0_view, &self.mip_views[0], false, "bloom_down1");
            run_step(ctx.encoder, &self.pipelines.bloom_down_pipeline, &self.mip_views[0], &self.mip_views[1], false, "bloom_down2");
            run_step(ctx.encoder, &self.pipelines.bloom_down_pipeline, &self.mip_views[1], &self.mip_views[2], false, "bloom_down3");
            run_step(ctx.encoder, &self.pipelines.bloom_down_pipeline, &self.mip_views[2], &self.mip_views[3], false, "bloom_down4");

            // 3. Additive tent upsample chain: mip4 -> mip3 -> mip2 -> mip1 -> mip0
            run_step(ctx.encoder, &self.pipelines.bloom_up_pipeline, &self.mip_views[3], &self.mip_views[2], true, "bloom_up3");
            run_step(ctx.encoder, &self.pipelines.bloom_up_pipeline, &self.mip_views[2], &self.mip_views[1], true, "bloom_up2");
            run_step(ctx.encoder, &self.pipelines.bloom_up_pipeline, &self.mip_views[1], &self.mip_views[0], true, "bloom_up1");
            run_step(ctx.encoder, &self.pipelines.bloom_up_pipeline, &self.mip_views[0], mip0_view, true, "bloom_up0");
        }
    }
}

pub(crate) struct ToneMapPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) env_hdr_view: wgpu::TextureView,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) bloom_id: GraphResourceId,
    pub(crate) ssao_id: GraphResourceId,
    pub(crate) out_id: GraphResourceId,
}

impl RenderNode for ToneMapPassNode {
    fn name(&self) -> &str {
        "tonemap_agx"
    }

    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let bloom_view = ctx.view(self.bloom_id).expect("bloom view");
        let ssao_view = ctx.view(self.ssao_id).expect("ssao view");
        let out_view = ctx.view(self.out_id).expect("out view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-tm-bg"),
            layout: &self.pipelines.tonemap_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(hdr_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.env_hdr_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.pipelines.env_sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(bloom_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(ssao_view) },
            ],
        });
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tonemap_agx_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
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

pub(crate) struct PostResolvePassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) ldr_id: GraphResourceId,
    pub(crate) out_id: GraphResourceId,
}

impl RenderNode for PostResolvePassNode {
    fn name(&self) -> &str {
        "resolve_cas_fxaa"
    }

    fn execute(&self, ctx: &mut RenderPassContext<'_>) {
        let ldr_view = ctx.view(self.ldr_id).expect("ldr view");
        let out_view = ctx.view(self.out_id).expect("out view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-resolve-bg"),
            layout: &self.pipelines.post_tex_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(ldr_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.pipelines.globals_buf.as_entire_binding() },
            ],
        });
        let mut pass = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resolve_cas_fxaa_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipelines.resolve_pipeline);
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

        let mut bright_scene = extracted.clone();
        bright_scene.env.exposure_ev = 2.0;
        bright_scene.env.ambient_intensity = 2.2;
        let (_, bright_stats) = renderer.render_headless_capture(&bright_scene, 320, 180).expect("bright capture");
        assert!(bright_stats.mean_luma > stats.mean_luma + 0.06, "exposure +2 EV must raise GPU luma");

        let mut foggy_scene = extracted.clone();
        foggy_scene.env.fog_enabled = true;
        foggy_scene.env.fog_color = [0.90, 0.94, 1.0];
        foggy_scene.env.fog_density = 0.18;
        let (_, fog_stats) = renderer.render_headless_capture(&foggy_scene, 320, 180).expect("fog capture");
        assert!(fog_stats.mean_luma > stats.mean_luma + 0.05, "dense bright fog must lift distant & sky pixels (base={}, fog={})", stats.mean_luma, fog_stats.mean_luma);
    }
}
