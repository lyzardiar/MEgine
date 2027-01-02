//! GPU pipelines, R32Float mip pyramid resources, and RenderGraph build node for Hi-Z culling.

use super::{CullCandidate, CullParams, DownsampleParams, INDIRECT_ARGS_STRIDE, hiz_base_size, mip_count_for};
use me_gpu::{GpuDevice, GraphResourceId, RenderNode, RenderPassContext, wgpu};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU8, Ordering}};

pub(super) const HIZ_DOWNSAMPLE_WGSL: &str = include_str!("../../shaders/hiz_downsample.wgsl");
pub(super) const HIZ_CULL_WGSL: &str = include_str!("../../shaders/hiz_cull.wgsl");

pub(super) struct HiZPipelines {
    pub(super) from_depth_bgl: wgpu::BindGroupLayout,
    pub(super) from_depth: wgpu::ComputePipeline,
    from_msaa_depth_bgl: wgpu::BindGroupLayout,
    from_msaa_depth: wgpu::ComputePipeline,
    pub(super) downsample_bgl: wgpu::BindGroupLayout,
    pub(super) downsample: wgpu::ComputePipeline,
    pub(super) cull_bgl: wgpu::BindGroupLayout,
    pub(super) cull: wgpu::ComputePipeline,
    pub(super) cull_params_buf: wgpu::Buffer,
    pub(super) stats_buf: wgpu::Buffer,
    pub(super) from_depth_bgs: Mutex<Vec<(bool, wgpu::TextureView, wgpu::TextureView, wgpu::BindGroup)>>,
}

impl HiZPipelines {
    pub(super) fn new(gpu: &GpuDevice, cache: Option<&wgpu::PipelineCache>) -> Self {
        let device = &gpu.device;
        let ds_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-hiz-downsample"),
            source: wgpu::ShaderSource::Wgsl(HIZ_DOWNSAMPLE_WGSL.into()),
        });
        let cull_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-hiz-cull"),
            source: wgpu::ShaderSource::Wgsl(HIZ_CULL_WGSL.into()),
        });
        let dst_storage = wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format: wgpu::TextureFormat::R32Float,
                view_dimension: wgpu::TextureViewDimension::D2,
            },
            count: None,
        };
        let uniform_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let depth_layout = |binding, multisampled| device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-hiz-from-depth-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled },
                    count: None,
                },
                dst_storage,
                uniform_entry(2),
            ],
        });
        let from_depth_bgl = depth_layout(0, false);
        let from_msaa_depth_bgl = depth_layout(4, true);
        let downsample_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-hiz-downsample-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                dst_storage,
                uniform_entry(2),
            ],
        });
        let cull_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-hiz-cull-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                uniform_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
            ],
        });
        let make_pipe = |label, bgl, module, entry| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label), bind_group_layouts: &[Some(bgl)], immediate_size: 0,
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label), layout: Some(&layout), module, entry_point: Some(entry),
                compilation_options: Default::default(), cache,
            })
        };
        let from_depth = make_pipe("me-render-hiz-from-depth", &from_depth_bgl, &ds_mod, "cs_from_depth");
        let from_msaa_depth = make_pipe("me-render-hiz-from-msaa-depth", &from_msaa_depth_bgl, &ds_mod, "cs_from_msaa_depth");
        let downsample = make_pipe("me-render-hiz-downsample", &downsample_bgl, &ds_mod, "cs_downsample");
        let cull = make_pipe("me-render-hiz-cull", &cull_bgl, &cull_mod, "cs_hiz_cull");
        let cull_params_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-hiz-cull-params"),
            size: size_of::<CullParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let stats_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-hiz-stats"),
            size: 8,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            from_depth_bgl, from_depth, from_msaa_depth_bgl, from_msaa_depth, downsample_bgl, downsample,
            cull_bgl, cull, cull_params_buf, stats_buf, from_depth_bgs: Mutex::new(Vec::new()),
        }
    }

    pub(super) fn clear_cached_bgs(&self) {
        self.from_depth_bgs.lock().unwrap().clear();
    }

    fn from_depth_bg(
        &self,
        gpu: &GpuDevice,
        msaa: bool,
        layout: &wgpu::BindGroupLayout,
        binding: u32,
        depth_view: &wgpu::TextureView,
        mip0_view: &wgpu::TextureView,
        mip0_params_buf: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        let mut cache = self.from_depth_bgs.lock().unwrap();
        if let Some(pos) = cache.iter().position(|(m, d, h, _)| *m == msaa && d == depth_view && h == mip0_view) {
            if pos + 1 != cache.len() {
                let entry = cache.remove(pos);
                cache.push(entry);
            }
            return cache.last().unwrap().3.clone();
        }
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-hiz-from-depth-bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(mip0_view) },
                wgpu::BindGroupEntry { binding: 2, resource: mip0_params_buf.as_entire_binding() },
            ],
        });
        if cache.len() >= 4 {
            cache.remove(0);
        }
        cache.push((msaa, depth_view.clone(), mip0_view.clone(), bg.clone()));
        bg
    }
}

pub(super) struct MipLevel {
    dst_size: [u32; 2],
    bind_group: wgpu::BindGroup,
}

pub(super) struct Pyramid {
    pub(super) depth_size: [u32; 2],
    pub(super) hiz_size: [u32; 2],
    pub(super) mip_count: u32,
    pub(super) mip0_view: wgpu::TextureView,
    pub(super) full_view: wgpu::TextureView,
    mip0_params_buf: wgpu::Buffer,
    mips: Vec<MipLevel>,
    pub(super) build_encoded: AtomicBool,
}

impl Pyramid {
    pub(super) fn new(gpu: &GpuDevice, pipelines: &HiZPipelines, depth_size: [u32; 2]) -> Self {
        use wgpu::util::DeviceExt;
        let hiz_size = hiz_base_size(depth_size);
        let mip_count = mip_count_for(hiz_size[0], hiz_size[1]);
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-render-hiz-pyramid"),
            size: wgpu::Extent3d { width: hiz_size[0], height: hiz_size[1], depth_or_array_layers: 1 },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let full_view = tex.create_view(&wgpu::TextureViewDescriptor {
            base_mip_level: 0, mip_level_count: Some(mip_count), ..Default::default()
        });
        let views: Vec<_> = (0..mip_count).map(|level| {
            tex.create_view(&wgpu::TextureViewDescriptor { base_mip_level: level, mip_level_count: Some(1), ..Default::default() })
        }).collect();
        let mip0_params_buf = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("me-render-hiz-mip0-params"),
            contents: bytemuck::bytes_of(&DownsampleParams { src_size: depth_size, dst_size: hiz_size }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut mips = Vec::with_capacity(mip_count.saturating_sub(1) as usize);
        let mut src_size = hiz_size;
        for level in 1..mip_count {
            let dst_size = [(src_size[0] / 2).max(1), (src_size[1] / 2).max(1)];
            let params_buf = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("me-render-hiz-mip-params"),
                contents: bytemuck::bytes_of(&DownsampleParams { src_size, dst_size }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("me-render-hiz-downsample-bg"),
                layout: &pipelines.downsample_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&views[level as usize - 1]) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&views[level as usize]) },
                    wgpu::BindGroupEntry { binding: 2, resource: params_buf.as_entire_binding() },
                ],
            });
            mips.push(MipLevel { dst_size, bind_group });
            src_size = dst_size;
        }
        Self { depth_size, hiz_size, mip_count, mip0_view: views[0].clone(), full_view, mip0_params_buf, mips, build_encoded: AtomicBool::new(false) }
    }
}

pub(super) struct ReadbackSlot {
    pub(super) buffer: wgpu::Buffer,
    pub(super) state: Arc<AtomicU8>, // 0 = idle, 1 = pending, 2 = ready, 3 = failed
    pub(super) generation: u64,
}

impl ReadbackSlot {
    pub(super) fn new(gpu: &GpuDevice) -> Self {
        Self {
            buffer: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("me-render-hiz-readback"),
                size: 8,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            state: Arc::new(AtomicU8::new(0)),
            generation: 0,
        }
    }
}

pub(super) struct CullBuffers {
    pub(super) capacity: usize,
    pub(super) candidates: wgpu::Buffer,
    pub(super) indirect_args: wgpu::Buffer,
    pub(super) bind_group: Option<(wgpu::TextureView, wgpu::BindGroup)>,
}

impl CullBuffers {
    pub(super) fn new(gpu: &GpuDevice, capacity: usize) -> Self {
        let candidates = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-hiz-candidates"),
            size: (capacity * size_of::<CullCandidate>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let indirect_args = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-hiz-indirect-args"),
            size: (capacity * INDIRECT_ARGS_STRIDE) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { capacity, candidates, indirect_args, bind_group: None }
    }

    pub(super) fn ensure_bind_group(&mut self, gpu: &GpuDevice, pipelines: &HiZPipelines, full_view: &wgpu::TextureView) -> wgpu::BindGroup {
        if let Some((view, bg)) = &self.bind_group && view == full_view {
            return bg.clone();
        }
        let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-hiz-cull-bg"),
            layout: &pipelines.cull_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(full_view) },
                wgpu::BindGroupEntry { binding: 1, resource: pipelines.cull_params_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.candidates.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: self.indirect_args.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: pipelines.stats_buf.as_entire_binding() },
            ],
        });
        self.bind_group = Some((full_view.clone(), bg.clone()));
        bg
    }
}

pub(crate) struct HiZBuildPassNode {
    pub(super) pipelines: Arc<HiZPipelines>,
    pub(crate) depth_id: GraphResourceId,
    pub(super) pyramid: Arc<Pyramid>,
}

impl RenderNode<Option<&mut dyn super::super::frame_debug_3d::FrameDebug3d>> for HiZBuildPassNode {
    fn name(&self) -> &str { "hiz_build" }

    fn execute(&self, ctx: &mut RenderPassContext<'_, Option<&mut dyn super::super::frame_debug_3d::FrameDebug3d>>) {
        if ctx.is_stopped() { return; }
        let Some(depth_view) = ctx.view(self.depth_id) else { return; };
        let msaa = depth_view.texture().sample_count() == 4;
        let (layout, pipeline, binding) = if msaa {
            (&self.pipelines.from_msaa_depth_bgl, &self.pipelines.from_msaa_depth, 4)
        } else {
            (&self.pipelines.from_depth_bgl, &self.pipelines.from_depth, 0)
        };
        let bg0 = self.pipelines.from_depth_bg(
            ctx.gpu, msaa, layout, binding, depth_view, &self.pyramid.mip0_view, &self.pyramid.mip0_params_buf,
        );
        {
            let mut pass = ctx.encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("hiz_from_depth"), timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bg0, &[]);
            pass.dispatch_workgroups(self.pyramid.hiz_size[0].div_ceil(8), self.pyramid.hiz_size[1].div_ceil(8), 1);
        }
        for mip in &self.pyramid.mips {
            let mut pass = ctx.encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("hiz_downsample"), timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipelines.downsample);
            pass.set_bind_group(0, &mip.bind_group, &[]);
            pass.dispatch_workgroups(mip.dst_size[0].div_ceil(8), mip.dst_size[1].div_ceil(8), 1);
        }
        self.pyramid.build_encoded.store(true, Ordering::Relaxed);
    }
}

pub(crate) struct PreparedHiZBuild {
    pub(crate) node: HiZBuildPassNode,
    pub(crate) mip0_view: wgpu::TextureView,
}

impl PreparedHiZBuild {
    pub(in crate::pbr_pipeline) fn was_encoded(&self) -> bool { self.node.pyramid.build_encoded.load(Ordering::Relaxed) }

    pub(crate) fn clone_node(&self) -> HiZBuildPassNode {
        HiZBuildPassNode {
            pipelines: Arc::clone(&self.node.pipelines),
            depth_id: self.node.depth_id,
            pyramid: Arc::clone(&self.node.pyramid),
        }
    }
}

pub(crate) struct PreparedHiZCull {
    pub(super) pipelines: Arc<HiZPipelines>,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) stats_dest: Option<wgpu::Buffer>,
    pub(super) candidate_count: u32,
    pub(crate) indirect_args: wgpu::Buffer,
}

impl PreparedHiZCull {
    pub(crate) fn encode(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.clear_buffer(&self.pipelines.stats_buf, 0, None);
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("hiz_cull"), timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipelines.cull);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.dispatch_workgroups(self.candidate_count.div_ceil(64), 1, 1);
        }
        if let Some(dest) = &self.stats_dest {
            encoder.copy_buffer_to_buffer(&self.pipelines.stats_buf, 0, dest, 0, 8);
        }
    }
}
