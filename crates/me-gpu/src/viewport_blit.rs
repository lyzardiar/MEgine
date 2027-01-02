//! Zero-copy GPU viewport texture blitter compositing 3D `RenderTarget`s directly into
//! arbitrary pixel rects on the Swapchain with ZERO CPU pixel readback.

use crate::{GpuDevice, LruCache};
use bytemuck::{Pod, Zeroable};
use std::sync::Arc;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlitUniforms {
    rect_px: [f32; 4], // x, y, w, h
    viewport_inv: [f32; 2],
    corner_radius: f32,
    preview_background: f32,
}

const VIEWPORT_BLIT_WGSL: &str = r#"
struct Uniforms {
    rect_px: vec4<f32>,
    viewport_inv: vec2<f32>,
    corner_radius: f32,
    preview_background: f32,
};
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var src_sampler: sampler;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local_px: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var corners = array<vec2<f32>, 4>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 1.0),
    );
    let c = corners[vid];
    let px = u.rect_px.xy + c * u.rect_px.zw;
    let ndc = vec2<f32>(px.x * u.viewport_inv.x * 2.0 - 1.0, 1.0 - px.y * u.viewport_inv.y * 2.0);
    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = c;
    out.local_px = c * u.rect_px.zw;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let half = u.rect_px.zw * 0.5;
    let p = in.local_px - half;
    let r = u.corner_radius;
    let q = abs(p) - half + vec2<f32>(r, r);
    let d = min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - r;
    if (d > 0.5) { discard; }
    let col = textureSample(src_tex, src_sampler, in.uv);
    let alpha = 1.0 - smoothstep(-0.5, 0.5, d);
    if (u.preview_background > 0.0) {
        let tile = vec2<u32>(floor(in.local_px / 8.0));
        var bg = 0.0;
        if (u.preview_background > 1.0) { bg = select(0.035, 0.083, (tile.x + tile.y) % 2u == 0u); }
        return vec4<f32>(mix(vec3<f32>(bg), col.rgb, col.a), alpha);
    }
    return vec4<f32>(col.rgb, alpha);
}
"#;

const BLIT_BG_CACHE_CAP: usize = 16;

pub struct ViewportBlitRenderer {
    pipeline: Arc<wgpu::RenderPipeline>,
    bind_group_layout: Arc<wgpu::BindGroupLayout>,
    uniform_buf: wgpu::Buffer,
    sampler: Arc<wgpu::Sampler>,
    min_extent: f32,
    bg_cache: std::sync::Mutex<LruCache<wgpu::TextureView, wgpu::BindGroup>>,
    extra_slots: Vec<(wgpu::Buffer, LruCache<wgpu::TextureView, wgpu::BindGroup>)>,
    next_slot: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct BlitParams {
    pub dst_size: [u32; 2],
    pub rect_px: [f32; 4],
    pub corner_radius: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct BlitPreviewOptions {
    pub scissor: [u32; 4],
    /// None uses the source color directly; Some composites its alpha over black or a checkerboard.
    pub checker: Option<bool>,
}

impl ViewportBlitRenderer {
    pub fn new(gpu: &GpuDevice, target_format: wgpu::TextureFormat) -> Self {
        Self::with_filter(gpu, target_format, wgpu::FilterMode::Linear)
    }

    pub fn new_nearest(gpu: &GpuDevice, target_format: wgpu::TextureFormat) -> Self {
        Self::with_filter(gpu, target_format, wgpu::FilterMode::Nearest)
    }

    /// Creates a separate blitter sharing the compiled pipeline, layout, and sampler
    /// with an independent uniform buffer and bind-group cache.
    pub fn clone_shared(&self, gpu: &GpuDevice) -> Self {
        Self {
            pipeline: Arc::clone(&self.pipeline),
            bind_group_layout: Arc::clone(&self.bind_group_layout),
            uniform_buf: Self::uniform_buffer(gpu),
            sampler: Arc::clone(&self.sampler),
            min_extent: self.min_extent,
            bg_cache: std::sync::Mutex::new(LruCache::new(BLIT_BG_CACHE_CAP)),
            extra_slots: Vec::new(),
            next_slot: 0,
        }
    }

    pub fn with_separate_uniform(&self, gpu: &GpuDevice) -> Self {
        self.clone_shared(gpu)
    }

    fn with_filter(gpu: &GpuDevice, target_format: wgpu::TextureFormat, filter: wgpu::FilterMode) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-gpu-viewport-blit-wgsl"),
            source: wgpu::ShaderSource::Wgsl(VIEWPORT_BLIT_WGSL.into()),
        });
        let bind_group_layout = Arc::new(gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-gpu-viewport-blit-bgl"),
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
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        }));
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-gpu-viewport-blit-layout"),
            bind_group_layouts: &[Some(&*bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = Arc::new(gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("me-gpu-viewport-blit-pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        }));

        let sampler = Arc::new(gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("me-gpu-viewport-blit-sampler"),
            mag_filter: filter,
            min_filter: filter,
            ..Default::default()
        }));
        Self {
            pipeline,
            bind_group_layout,
            uniform_buf: Self::uniform_buffer(gpu),
            sampler,
            min_extent: if filter == wgpu::FilterMode::Nearest { 1.0 } else { 2.0 },
            bg_cache: std::sync::Mutex::new(LruCache::new(BLIT_BG_CACHE_CAP)),
            extra_slots: Vec::new(),
            next_slot: 0,
        }
    }

    fn cached_bind_group(
        gpu: &GpuDevice,
        bgl: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        uniform_buf: &wgpu::Buffer,
        cache: &mut LruCache<wgpu::TextureView, wgpu::BindGroup>,
        src_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        cache
            .get_or_insert_by(
                |view| view == src_view,
                || {
                    let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("me-gpu-viewport-blit-bg"),
                        layout: bgl,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: uniform_buf.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::TextureView(src_view),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: wgpu::BindingResource::Sampler(sampler),
                            },
                        ],
                    });
                    (src_view.clone(), bg)
                },
            )
            .clone()
    }

    fn source_bind_group(&self, gpu: &GpuDevice, src_view: &wgpu::TextureView) -> wgpu::BindGroup {
        let mut cache = self.bg_cache.lock().unwrap_or_else(|e| e.into_inner());
        Self::cached_bind_group(
            gpu,
            &self.bind_group_layout,
            &self.sampler,
            &self.uniform_buf,
            &mut cache,
            src_view,
        )
    }

    fn uniform_buffer(gpu: &GpuDevice) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-gpu-viewport-blit-uniforms"),
            size: std::mem::size_of::<BlitUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn uniforms_for(params: BlitParams, preview: Option<BlitPreviewOptions>) -> BlitUniforms {
        BlitUniforms {
            rect_px: params.rect_px,
            viewport_inv: [
                1.0 / (params.dst_size[0].max(1) as f32),
                1.0 / (params.dst_size[1].max(1) as f32),
            ],
            corner_radius: params.corner_radius,
            preview_background: preview
                .and_then(|options| options.checker)
                .map_or(0.0, |on| if on { 2.0 } else { 1.0 }),
        }
    }

    /// Resets the per-frame uniform slot cursor before preparing blits for a new pass.
    pub fn reset_prepared(&mut self) {
        self.next_slot = 0;
    }

    /// Uploads blit uniforms into an isolated slot buffer and returns its bind group and scissor.
    pub fn prepare_blit(
        &mut self,
        gpu: &GpuDevice,
        src_view: &wgpu::TextureView,
        params: BlitParams,
        preview: Option<BlitPreviewOptions>,
    ) -> Option<(wgpu::BindGroup, Option<[u32; 4]>)> {
        if params.rect_px[2] < self.min_extent || params.rect_px[3] < self.min_extent {
            return None;
        }
        let uniforms = Self::uniforms_for(params, preview);
        let slot = self.next_slot;
        self.next_slot += 1;
        let bg = if slot == 0 {
            gpu.queue
                .write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));
            self.source_bind_group(gpu, src_view)
        } else {
            let extra_idx = slot - 1;
            while self.extra_slots.len() <= extra_idx {
                self.extra_slots
                    .push((Self::uniform_buffer(gpu), LruCache::new(BLIT_BG_CACHE_CAP)));
            }
            let (buf, cache) = &mut self.extra_slots[extra_idx];
            gpu.queue
                .write_buffer(buf, 0, bytemuck::bytes_of(&uniforms));
            Self::cached_bind_group(
                gpu,
                &self.bind_group_layout,
                &self.sampler,
                buf,
                cache,
                src_view,
            )
        };
        Some((bg, preview.map(|options| options.scissor)))
    }

    pub fn draw_into_pass<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        bind_group: &'a wgpu::BindGroup,
        scissor: Option<[u32; 4]>,
    ) {
        if let Some([x, y, width, height]) = scissor {
            pass.set_scissor_rect(x, y, width, height);
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..4, 0..1);
    }

    pub fn blit(
        &self,
        gpu: &GpuDevice,
        encoder: &mut wgpu::CommandEncoder,
        src_view: &wgpu::TextureView,
        dst_view: &wgpu::TextureView,
        params: BlitParams,
    ) {
        self.blit_region(gpu, encoder, src_view, dst_view, params, None);
    }

    pub fn blit_preview(
        &self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, src_view: &wgpu::TextureView, dst_view: &wgpu::TextureView,
        params: BlitParams, preview: BlitPreviewOptions,
    ) {
        self.blit_region(gpu, encoder, src_view, dst_view, params, Some(preview));
    }

    fn blit_region(
        &self, gpu: &GpuDevice, encoder: &mut wgpu::CommandEncoder, src_view: &wgpu::TextureView, dst_view: &wgpu::TextureView,
        params: BlitParams, preview: Option<BlitPreviewOptions>,
    ) {
        if params.rect_px[2] < self.min_extent || params.rect_px[3] < self.min_extent {
            return;
        }
        let uniforms = Self::uniforms_for(params, preview);
        gpu.queue.write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        let bg = self.source_bind_group(gpu, src_view);

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("me-gpu-viewport-blit-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        self.draw_into_pass(&mut pass, &bg, preview.map(|options| options.scissor));
    }
}
