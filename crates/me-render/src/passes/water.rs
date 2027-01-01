//! 3D Water Surface render graph node (copies opaque HDR background, then blends water).

use super::*;
use crate::pbr_pipeline::frame_debug_3d::{DebugEventKind, DebugPass, DebugPipeline, begin_pass, close_pass, encode_draw};
use crate::water::{ExtractedWaterSurface, build_water_plane_mesh};
use bytemuck::{Pod, Zeroable};
use me_gpu::GpuDevice;
use std::collections::HashMap;
use std::sync::Mutex;
use wgpu::util::DeviceExt;

const WATER_SURFACE_WGSL: &str = include_str!("../shaders/water_surface.wgsl");
pub(crate) const MAX_WATER_SURFACES: usize = 64;

#[repr(C, align(16))]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GpuWaterSurface {
    model: [[f32; 4]; 4],
    shallow_fade: [f32; 4],
    deep_wave: [f32; 4],
    wave_params: [f32; 4],
    surface_params: [f32; 4],
    foam_color: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<GpuWaterSurface>() == 144);

struct CachedWaterMesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    index_count: u32,
}

pub(crate) struct WaterPipelines {
    bgl: wgpu::BindGroupLayout,
    pipe: DebugPipeline,
    uniform_buf: wgpu::Buffer,
    meshes: Mutex<HashMap<u32, CachedWaterMesh>>,
}

impl WaterPipelines {
    pub(crate) fn new(gpu: &GpuDevice) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-water-surface"),
            source: wgpu::ShaderSource::Wgsl(WATER_SURFACE_WGSL.into()),
        });
        let tex_entry = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let is_gl = gpu.caps.backend == wgpu::Backend::Gl;
        let mut entries = vec![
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
            tex_entry(2, wgpu::TextureSampleType::Float { filterable: true }),
        ];
        if !is_gl {
            entries.push(tex_entry(3, wgpu::TextureSampleType::Depth));
        }
        entries.push(tex_entry(4, wgpu::TextureSampleType::Float { filterable: true }));
        entries.push(sampler_entry(5));
        entries.push(sampler_entry(6));
        let bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-water-bgl"),
            entries: &entries,
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-water-pl"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let fs_entry = if is_gl { "fs_water_gl" } else { "fs_water" };
        let pipe = DebugPipeline::new(gpu, "me-render-water-pipe", wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_water"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 0,
                        shader_location: 0,
                    }],
                })],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: is_gl.then_some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fs_entry),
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
        let uniform_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("me-render-water-buf"),
            size: (MAX_WATER_SURFACES * std::mem::size_of::<GpuWaterSurface>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { bgl, pipe, uniform_buf, meshes: Mutex::new(HashMap::new()) }
    }

    fn ensure_mesh(&self, gpu: &GpuDevice, subdivisions: u32) -> (wgpu::Buffer, wgpu::Buffer, u32) {
        let key = subdivisions.clamp(2, 128);
        let mut cache = self.meshes.lock().expect("water mesh cache lock");
        let entry = cache.entry(key).or_insert_with(|| {
            // Unit 1x1 plane scaled per-instance via model matrix so identical subdivisions share one mesh.
            let (verts, indices) = build_water_plane_mesh([1.0, 1.0], key);
            let vb = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("me-render-water-vb"),
                contents: bytemuck::cast_slice(&verts),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let ib = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("me-render-water-ib"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            CachedWaterMesh { vb, ib, index_count: indices.len() as u32 }
        });
        (entry.vb.clone(), entry.ib.clone(), entry.index_count)
    }
}

pub(crate) struct WaterPassNode {
    pub(crate) pipelines: Arc<SharedPipelines>,
    pub(crate) env_hdr_view: wgpu::TextureView,
    pub(crate) waters: Arc<Vec<ExtractedWaterSurface>>,
    pub(crate) depth_id: GraphResourceId,
    pub(crate) hdr_id: GraphResourceId,
    pub(crate) water_copy_id: GraphResourceId,
}

impl RenderNode<Option<&mut dyn FrameDebug3d>> for WaterPassNode {
    fn name(&self) -> &str {
        "water_surfaces"
    }

    fn execute(&self, ctx: &mut PassContext<'_, '_>) {
        if self.waters.is_empty() {
            return;
        }
        let wp = self.pipelines.water(ctx.gpu);
        let hdr_view = ctx.view(self.hdr_id).expect("hdr view");
        let copy_view = ctx.view(self.water_copy_id).expect("water copy view");
        let depth_view = ctx.view(self.depth_id).expect("depth view");

        let src_tex = hdr_view.texture();
        let dst_tex = copy_view.texture();
        ctx.encoder.copy_texture_to_texture(
            src_tex.as_image_copy(),
            dst_tex.as_image_copy(),
            wgpu::Extent3d {
                width: src_tex.width().min(dst_tex.width()),
                height: src_tex.height().min(dst_tex.height()),
                depth_or_array_layers: 1,
            },
        );

        let gpu_waters: Vec<GpuWaterSurface> = self
            .waters
            .iter()
            .take(MAX_WATER_SURFACES)
            .map(|w| {
                let s = w.settings;
                let sx = s.plane_size[0].abs().max(0.01);
                let sz = s.plane_size[1].abs().max(0.01);
                let scaled_model = w.model * me_base::Mat4::from_scale(me_base::Vec3::new(sx, 1.0, sz));
                GpuWaterSurface {
                    model: scaled_model.to_cols_array_2d(),
                    shallow_fade: [s.shallow_color[0], s.shallow_color[1], s.shallow_color[2], s.depth_fade_distance],
                    deep_wave: [s.deep_color[0], s.deep_color[1], s.deep_color[2], s.wave_speed],
                    wave_params: [s.wave_scale, s.wave_amplitude, s.normal_strength, s.refraction_strength],
                    surface_params: [s.fresnel_power, s.specular_roughness, s.foam_depth, 0.0],
                    foam_color: [s.foam_color[0], s.foam_color[1], s.foam_color[2], 0.0],
                }
            })
            .collect();
        ctx.gpu.queue.write_buffer(&wp.uniform_buf, 0, bytemuck::cast_slice(&gpu_waters));

        let is_gl = ctx.gpu.caps.backend == wgpu::Backend::Gl;
        let mut bg_entries = vec![
            wgpu::BindGroupEntry { binding: 0, resource: self.pipelines.globals_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wp.uniform_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(copy_view) },
        ];
        if !is_gl {
            bg_entries.push(wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(depth_view) });
        }
        bg_entries.push(wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.env_hdr_view) });
        bg_entries.push(wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.pipelines.linear_sampler) });
        bg_entries.push(wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&self.pipelines.env_sampler) });
        let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-water-bg"),
            layout: &wp.bgl,
            entries: &bg_entries,
        });
        let desc = wgpu::RenderPassDescriptor {
            label: Some("water_surfaces_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: hdr_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: is_gl.then_some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
                depth_ops: None,
                stencil_ops: None,
            }),
            ..Default::default()
        };
        let info = ctx.data.is_some().then(|| {
            let mut info = DebugPass::from_descriptor(&desc, Some(ctx.node), "hdr_color", if is_gl { "main_depth" } else { "" }, None);
            info.color_graph_id = Some(self.hdr_id);
            info
        });
        let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
        pass.set_pipeline(&wp.pipe.raw);
        pass.set_bind_group(0, &bg, &[]);
        const BINDINGS_FULL: [&str; 7] = [
            "frame globals",
            "water uniforms",
            "water_opaque_copy",
            "main_depth",
            "environment HDR",
            "linear sampler",
            "environment sampler",
        ];
        const BINDINGS_GL: [&str; 6] = [
            "frame globals",
            "water uniforms",
            "water_opaque_copy",
            "environment HDR",
            "linear sampler",
            "environment sampler",
        ];
        let bindings: &[&str] = if is_gl { &BINDINGS_GL } else { &BINDINGS_FULL };
        for (idx, w) in self.waters.iter().take(MAX_WATER_SURFACES).enumerate() {
            let (vb, ib, index_count) = wp.ensure_mesh(ctx.gpu, w.settings.subdivisions);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            encode_draw(
                ctx.data,
                &mut pass,
                DebugEventKind::DrawIndexed { indices: (0, index_count), base_vertex: 0, instances: (idx as u32, idx as u32 + 1) },
                "water_surface",
                "water_surfaces_pass",
                Some(&wp.pipe),
                bindings,
                None,
            );
        }
        close_pass(pass, info.as_ref());
        finish_pass(ctx, info);
    }
}

#[cfg(test)]
mod tests {
    use super::{GpuWaterSurface, WATER_SURFACE_WGSL};
    use me_gpu::wgpu::naga::{front::wgsl, valid::{Capabilities, ValidationFlags, Validator}};

    #[test]
    fn water_surface_wgsl_validates_and_matches_gpu_layout() {
        let module = wgsl::parse_str(WATER_SURFACE_WGSL).unwrap_or_else(|e| panic!("{}", e.emit_to_string(WATER_SURFACE_WGSL)));
        Validator::new(ValidationFlags::all(), Capabilities::all()).validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(WATER_SURFACE_WGSL)));
        let (_, ty) = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("WaterUniform")).expect("WaterUniform");
        let me_gpu::wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else { panic!("WaterUniform not struct"); };
        assert_eq!(*span as usize, std::mem::size_of::<GpuWaterSurface>());
        let off = |name: &str| members.iter().find(|m| m.name.as_deref() == Some(name)).unwrap().offset as usize;
        assert_eq!(off("shallow_fade"), std::mem::offset_of!(GpuWaterSurface, shallow_fade));
        assert_eq!(off("deep_wave"), std::mem::offset_of!(GpuWaterSurface, deep_wave));
        assert_eq!(off("wave_params"), std::mem::offset_of!(GpuWaterSurface, wave_params));
        assert_eq!(off("surface_params"), std::mem::offset_of!(GpuWaterSurface, surface_params));
        assert_eq!(off("foam_color"), std::mem::offset_of!(GpuWaterSurface, foam_color));
    }
}
