//! Projected decal render graph pass node (executes after opaque and before transparent).

use super::*;
use crate::decal::{ExtractedDecal, MAX_DECALS};
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPass, DebugPipeline, begin_pass, close_pass, encode_draw};
use bytemuck::{Pod, Zeroable};
use me_gpu::GpuDevice;
use wgpu::util::DeviceExt;

pub(crate) const DECAL_RECEIVER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DECAL_BOX_WGSL: &str = include_str!("../shaders/decal_box.wgsl");

fn decal_shader(msaa: bool) -> &'static str {
    // Downlevel devices validate the entire module, including unused sample_index inputs.
    if msaa { DECAL_BOX_WGSL } else { DECAL_BOX_WGSL.split_once("// MSAA only").expect("MSAA shader boundary").0 }
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GpuDecal {
    model: [[f32; 4]; 4],
    inv_model: [[f32; 4]; 4],
    base_color: [f32; 4],
    proj_axis_opacity: [f32; 4],
    /// x=fade_angle, y=normal_strength, z=roughness, w=metallic
    params: [f32; 4],
    /// x=albedo_tex, y=normal_tex, z=orm_tex, w=channel_mask
    tex_layers: [u32; 4],
    /// x=target_layers, y=blend_mode, z=0, w=0
    layers: [u32; 4],
}

const _: () = assert!(std::mem::size_of::<GpuDecal>() == 208);

// Unit cube [-0.5, 0.5]^3, 36 vertices, outward CCW winding.
const UNIT_CUBE_VERTS: [[f32; 3]; 36] = [
    // +Z
    [-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5],
    [-0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5],
    // -Z
    [0.5, -0.5, -0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5],
    [0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5],
    // +X
    [0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5],
    [0.5, -0.5, 0.5], [0.5, 0.5, -0.5], [0.5, 0.5, 0.5],
    // -X
    [-0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5],
    [-0.5, -0.5, -0.5], [-0.5, 0.5, 0.5], [-0.5, 0.5, -0.5],
    // +Y
    [-0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, -0.5],
    [-0.5, 0.5, 0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5],
    // -Y
    [-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, -0.5, 0.5],
    [-0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, 0.5],
];

const BLEND_STATES: [wgpu::BlendState; 3] = [
    // Alpha (premultiplied): supports both albedo decals and PBR-only darkening + specular highlights.
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    },
    // Multiply: dst * (src.rgb + 1 - src.a) = dst * mix(1.0, decal, alpha).
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Dst,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    },
    // Additive: dst + src.rgb * src.a.
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    },
];

pub(crate) struct DecalPipelines {
    bgl: wgpu::BindGroupLayout,
    pipes: [DebugPipeline; 3],
    cube_vb: wgpu::Buffer,
    decals_buf: wgpu::Buffer,
}

fn tex_entry(binding: u32, sample_type: wgpu::TextureSampleType, view_dimension: wgpu::TextureViewDimension, multisampled: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture { sample_type, view_dimension, multisampled },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

impl DecalPipelines {
    pub(crate) fn new(gpu: &GpuDevice, msaa: bool) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-decal-box"),
            source: wgpu::ShaderSource::Wgsl(decal_shader(msaa).into()),
        });
        let depth_binding = if msaa { 6 } else { 2 };
        let receiver_binding = if msaa { 7 } else { 5 };
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-decal-bgl"),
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
                tex_entry(depth_binding, wgpu::TextureSampleType::Depth, wgpu::TextureViewDimension::D2, msaa),
                tex_entry(3, wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D2Array, false),
                sampler_entry(4),
                tex_entry(receiver_binding, wgpu::TextureSampleType::Float { filterable: false }, wgpu::TextureViewDimension::D2, msaa),
                tex_entry(8, wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D2Array, false),
                tex_entry(9, wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D2Array, false),
                tex_entry(10, wgpu::TextureSampleType::Float { filterable: true }, wgpu::TextureViewDimension::D2, false),
                sampler_entry(11),
            ],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-decal-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let entry = if msaa { "fs_decal_msaa" } else { "fs_decal" };
        let labels = ["me-render-decal-alpha-pipe", "me-render-decal-mul-pipe", "me-render-decal-add-pipe"];
        let pipes = std::array::from_fn(|i| {
            DebugPipeline::new(gpu, labels[i], wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_decal"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: 12,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &[wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        }],
                    })],
                },
                // Front-face culling keeps the back faces so decals render even when the camera enters the box.
                primitive: wgpu::PrimitiveState {
                    cull_mode: Some(wgpu::Face::Front),
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState { count: if msaa { 4 } else { 1 }, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        blend: Some(BLEND_STATES[i]),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        });
        let cube_vb = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("me-render-decal-cube-vb"),
            contents: bytemuck::cast_slice(&UNIT_CUBE_VERTS),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let decals_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-decals-buf"),
            size: (MAX_DECALS * std::mem::size_of::<GpuDecal>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { bgl, pipes, cube_vb, decals_buf }
    }
}

pub(crate) struct DecalPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) views: SceneTextureViews,
    pub(crate) decals: Arc<Vec<(ExtractedDecal, u32)>>,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) receiver_layers_id: GraphResourceId,
    pub(crate) hdr_ms_id: Option<GraphResourceId>,
    pub(crate) hdr_id: GraphResourceId,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for DecalPassNode {
    fn name(&self) -> &str {
        "projected_decals"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        if self.decals.is_empty() { return; }
        let depth_view = ctx.view(self.depth_id).expect("depth view");
        let receiver_view = ctx.view(self.receiver_layers_id).expect("decal receiver layers");
        let hdr_ms = self.hdr_ms_id.map(|id| ctx.view(id).expect("hdr msaa view"));
        let msaa = hdr_ms.is_some();
        let dp = self.pipelines.decals(ctx.gpu, msaa);
        let max_albedo = self.views.albedo.texture().size().depth_or_array_layers.saturating_sub(1);
        let max_normal = self.views.normal.texture().size().depth_or_array_layers.saturating_sub(1);
        let max_orm = self.views.orm.texture().size().depth_or_array_layers.saturating_sub(1);
        let gpu_decals: Vec<GpuDecal> = self.decals.iter().take(MAX_DECALS).map(|(d, mask)| GpuDecal {
            model: d.model.to_cols_array_2d(),
            inv_model: d.inv_model.to_cols_array_2d(),
            base_color: d.base_color,
            proj_axis_opacity: [d.proj_axis.x, d.proj_axis.y, d.proj_axis.z, d.opacity],
            params: [d.fade_angle, d.normal_strength, d.roughness, d.metallic],
            tex_layers: [
                d.albedo_tex.min(max_albedo),
                if d.normal_tex == 0 { 0 } else { d.normal_tex.min(max_normal) },
                if d.orm_tex == 0 { 0 } else { d.orm_tex.min(max_orm) },
                u32::from(d.channel_mask),
            ],
            layers: [*mask, d.blend_mode.as_u32(), 0, 0],
        }).collect();
        ctx.gpu.queue.write_buffer(&dp.decals_buf, 0, bytemuck::cast_slice(&gpu_decals));

        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-decal-bg"),
            layout: &dp.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.pipelines.globals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: dp.decals_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: if msaa { 6 } else { 2 }, resource: wgpu::BindingResource::TextureView(depth_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.views.albedo) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.views.material_sampler) },
                wgpu::BindGroupEntry { binding: if msaa { 7 } else { 5 }, resource: wgpu::BindingResource::TextureView(receiver_view) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&self.views.normal) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&self.views.orm) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&self.views.env_hdr) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(&self.pipelines.env_sampler) },
            ],
        });
        let desc = wgpu::RenderPassDescriptor {
            label: Some("projected_decals_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_ms.unwrap_or(hdr_view),
                depth_slice: None,
                resolve_target: hdr_ms.map(|_| hdr_view),
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        };
        let info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&desc, Some(ctx.node), "hdr_color", "", None);
            info.color_graph_id = Some(self.hdr_id);
            info
        });
        let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
        pass.set_bind_group(0, &bg, &[]);
        pass.set_vertex_buffer(0, dp.cube_vb.slice(..));
        const BINDINGS: [&str; 10] = [
            "frame globals",
            "decals",
            "main_depth",
            "albedo texture array",
            "material sampler",
            "decal receiver layers",
            "normal texture array",
            "orm texture array",
            "environment hdr",
            "environment sampler",
        ];
        // Batch consecutive decals sharing a blend mode while preserving strict sort order.
        let mut start = 0usize;
        while start < gpu_decals.len() {
            let mode = (gpu_decals[start].layers[1] as usize).min(dp.pipes.len() - 1);
            let mut end = start + 1;
            while end < gpu_decals.len() && (gpu_decals[end].layers[1] as usize).min(dp.pipes.len() - 1) == mode {
                end += 1;
            }
            let pipe = &dp.pipes[mode];
            pass.set_pipeline(&pipe.raw);
            encode_draw(
                ctx.data,
                &mut pass,
                DebugEventKind::Draw { vertices: (0, UNIT_CUBE_VERTS.len() as u32), instances: (start as u32, end as u32) },
                "projected_decal",
                "projected_decals_pass",
                Some(pipe),
                &BINDINGS,
                None,
            );
            start = end;
        }
        close_pass(pass, info.as_ref());
        finish_pass(ctx, info);
    }
}

#[cfg(test)]
mod tests {
    use super::{GpuDecal, decal_shader};
    use me_gpu::wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn decal_box_wgsl_validates_and_matches_gpu_layout() {
        assert_eq!(std::mem::size_of::<GpuDecal>(), 208);
        assert_eq!(std::mem::size_of::<GpuDecal>() % 16, 0);
        for msaa in [false, true] {
            let source = decal_shader(msaa);
            let module = wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
            let caps = if msaa { Capabilities::all() } else { Capabilities::empty() };
            Validator::new(ValidationFlags::all(), caps).validate(&module).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
            assert_eq!(module.entry_points.iter().any(|entry| entry.name == "fs_decal_msaa"), msaa);
            let (_, ty) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("GpuDecal")).expect("GpuDecal struct");
            let me_gpu::wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else { panic!("GpuDecal not struct"); };
            assert_eq!(*span as usize, std::mem::size_of::<GpuDecal>());
            let off = |name: &str| members.iter().find(|m| m.name.as_deref() == Some(name)).unwrap().offset as usize;
            assert_eq!(off("params"), std::mem::offset_of!(GpuDecal, params));
            assert_eq!(off("tex_layers"), std::mem::offset_of!(GpuDecal, tex_layers));
            assert_eq!(off("layers"), std::mem::offset_of!(GpuDecal, layers));
        }
    }
}
