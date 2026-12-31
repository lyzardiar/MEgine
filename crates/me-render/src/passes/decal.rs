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
    params: [f32; 4],
    layers: [u32; 4],
}

const _: () = assert!(std::mem::size_of::<GpuDecal>() == 192);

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

pub(crate) struct DecalPipelines {
    bgl: wgpu::BindGroupLayout,
    pipe: DebugPipeline,
    cube_vb: wgpu::Buffer,
    decals_buf: wgpu::Buffer,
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
                wgpu::BindGroupLayoutEntry {
                    binding: depth_binding,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: msaa,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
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
                    binding: receiver_binding,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: msaa,
                    },
                    count: None,
                },
            ],
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-decal-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let entry = if msaa { "fs_decal_msaa" } else { "fs_decal" };
        let pipe = DebugPipeline::new(gpu, "me-render-decal-pipe", wgpu::RenderPipelineDescriptor {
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
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::SrcAlpha,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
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
        Self { bgl, pipe, cube_vb, decals_buf }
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
        let max_layer = self.views.albedo.texture().size().depth_or_array_layers.saturating_sub(1);
        let gpu_decals: Vec<GpuDecal> = self.decals.iter().take(MAX_DECALS).map(|(d, mask)| GpuDecal {
            model: d.model.to_cols_array_2d(),
            inv_model: d.inv_model.to_cols_array_2d(),
            base_color: d.base_color,
            proj_axis_opacity: [d.proj_axis.x, d.proj_axis.y, d.proj_axis.z, d.opacity],
            params: [d.albedo_tex.min(max_layer) as f32, d.fade_angle, 0.0, 0.0],
            layers: [*mask, 0, 0, 0],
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
        pass.set_pipeline(&dp.pipe.raw);
        pass.set_bind_group(0, &bg, &[]);
        pass.set_vertex_buffer(0, dp.cube_vb.slice(..));
        encode_draw(
            ctx.data,
            &mut pass,
            DebugEventKind::Draw { vertices: (0, UNIT_CUBE_VERTS.len() as u32), instances: (0, gpu_decals.len() as u32) },
            "projected_decal",
            "projected_decals_pass",
            Some(&dp.pipe),
            &["frame globals", "decals", "main_depth", "albedo texture array", "material sampler", "decal receiver layers"],
            None,
        );
        close_pass(pass, info.as_ref());
        finish_pass(ctx, info);
    }
}

#[cfg(test)]
mod tests {
    use super::decal_shader;
    use me_gpu::wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn decal_box_wgsl_validates() {
        for msaa in [false, true] {
            let source = decal_shader(msaa);
            let module = wgsl::parse_str(source).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
            let caps = if msaa { Capabilities::all() } else { Capabilities::empty() };
            Validator::new(ValidationFlags::all(), caps).validate(&module).unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
            assert_eq!(module.entry_points.iter().any(|entry| entry.name == "fs_decal_msaa"), msaa);
        }
    }
}
