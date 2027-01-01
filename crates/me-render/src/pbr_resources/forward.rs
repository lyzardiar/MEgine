//! Compile a forward variant on its first visible draw, sharing the module and layout across sample counts.
use super::{DebugPipeline, mesh_vertex_layouts, mesh_vertex_layouts_uv2, pbr_forward_wgsl};
use crate::render_cpu_profile::Phase;
use me_gpu::{GpuDevice, wgpu};
use std::sync::OnceLock;
#[cfg(feature = "surface-shader")]
#[path = "surface_shader.rs"]
mod surface_shader;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum ForwardMode { Opaque, OpaqueDouble, Cutout, CutoutDouble, Dithered, DitheredDouble, Transparent, Wire }

impl ForwardMode {
    pub(crate) fn opaque(double_sided: bool, coverage: bool) -> Self {
        match (double_sided, coverage) {
            (false, false) => Self::Opaque,
            (true, false) => Self::OpaqueDouble,
            (false, true) => Self::Cutout,
            (true, true) => Self::CutoutDouble,
        }
    }

    pub(crate) fn dithered(double_sided: bool) -> Self {
        if double_sided { Self::DitheredDouble } else { Self::Dithered }
    }

    fn label(self, skinned: bool) -> &'static str {
        let labels = match self {
            Self::Opaque => ["me-render-pbr-pipe", "me-render-pbr-skinned-pipe"],
            Self::OpaqueDouble => ["me-render-pbr-2s-pipe", "me-render-pbr-skinned-2s-pipe"],
            Self::Cutout => ["me-render-pbr-a2c-pipe", "me-render-pbr-skinned-a2c-pipe"],
            Self::CutoutDouble => ["me-render-pbr-2s-a2c-pipe", "me-render-pbr-skinned-2s-a2c-pipe"],
            Self::Dithered => ["me-render-pbr-dither-pipe", "me-render-pbr-skinned-dither-pipe"],
            Self::DitheredDouble => ["me-render-pbr-dither-2s-pipe", "me-render-pbr-skinned-dither-2s-pipe"],
            Self::Transparent => ["me-render-pbr-trans-pipe", "me-render-pbr-skinned-trans-pipe"],
            Self::Wire => ["me-render-wire-pipe", "me-render-wire-skinned-pipe"],
        };
        labels[usize::from(skinned)]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ForwardStateOverride {
    pub(crate) blend: Option<Option<wgpu::BlendState>>,
    pub(crate) cull: Option<Option<wgpu::Face>>,
    pub(crate) depth_write: Option<bool>,
    pub(crate) depth_compare: Option<wgpu::CompareFunction>,
    pub(crate) color_write_mask: Option<wgpu::ColorWrites>,
    pub(crate) depth_bias: Option<wgpu::DepthBiasState>,
}

pub(crate) struct ForwardPipelines {
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pipeline_cache: Option<wgpu::PipelineCache>,
    variants: [[[OnceLock<DebugPipeline>; 2]; 8]; 2],
    receiver_variants: [[[OnceLock<DebugPipeline>; 2]; 8]; 2],
    lightmapped_variants: [[[OnceLock<DebugPipeline>; 8]; 2]; 2],
    wboit_variants: [OnceLock<DebugPipeline>; 2],
    #[cfg(feature = "surface-shader")]
    pub(crate) surfaces: surface_shader::SurfacePipelines,
    #[cfg(feature = "surface-shader")]
    pub(super) preview: bool,
}

impl ForwardPipelines {
    #[cfg(test)]
    pub(crate) fn initialized_count(&self) -> usize {
        self.variants.iter().flatten().flatten().filter(|slot| slot.get().is_some()).count()
    }

    pub(super) fn new(gpu: &GpuDevice, bgl: &wgpu::BindGroupLayout) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-pbr"),
            source: wgpu::ShaderSource::Wgsl(pbr_forward_wgsl(gpu.caps.backend).into()),
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-pbr-pl"),
            bind_group_layouts: &[Some(bgl)],
            immediate_size: 0,
        });
        let pipeline_cache = gpu.device.features().contains(wgpu::Features::PIPELINE_CACHE).then(|| {
            // SAFETY: Creating an empty cache with `data: None` passes no untrusted bytes.
            unsafe {
                gpu.device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                    label: Some("me-render-forward-pipeline-cache"),
                    data: None,
                    fallback: true,
                })
            }
        });
        Self {
            shader, layout, pipeline_cache, variants: Default::default(), receiver_variants: Default::default(),
            lightmapped_variants: Default::default(),
            wboit_variants: Default::default(),
            #[cfg(feature = "surface-shader")]
            surfaces: Default::default(),
            #[cfg(feature = "surface-shader")]
            preview: false,
        }
    }

    pub(crate) fn get(&self, gpu: &GpuDevice, msaa: bool, mode: ForwardMode, skinned: bool) -> &DebugPipeline {
        self.get_with_receiver(gpu, msaa, mode, skinned, false)
    }

    pub(crate) fn get_with_receiver(&self, gpu: &GpuDevice, msaa: bool, mode: ForwardMode, skinned: bool, receiver: bool) -> &DebugPipeline {
        let slot = if receiver { &self.receiver_variants[usize::from(msaa)][mode as usize][usize::from(skinned)] } else { self.slot(msaa, mode, skinned) };
        slot.get_or_init(|| Phase::UrpForwardPsoCreate.measure(|| self.create(gpu, &self.shader, msaa, mode, skinned, receiver, mode.label(skinned))))
    }

    pub(crate) fn get_lightmapped_with_receiver(&self, gpu: &GpuDevice, msaa: bool, mode: ForwardMode, receiver: bool) -> &DebugPipeline {
        let slot = &self.lightmapped_variants[usize::from(msaa)][usize::from(receiver)][mode as usize];
        slot.get_or_init(|| Phase::UrpForwardPsoCreate.measure(|| self.create_lightmapped(gpu, msaa, mode, receiver)))
    }

    fn create_lightmapped(&self, gpu: &GpuDevice, msaa: bool, mode: ForwardMode, receiver: bool) -> DebugPipeline {
        use ForwardMode::*;
        let fragment = match mode {
            Wire => "fs_wire",
            Cutout | CutoutDouble if receiver => "fs_main_a2c_receiver",
            Cutout | CutoutDouble => "fs_main_a2c",
            Opaque | OpaqueDouble if msaa && receiver => "fs_opaque_msaa_receiver",
            Opaque | OpaqueDouble if msaa => "fs_opaque_msaa",
            Opaque | OpaqueDouble | Dithered | DitheredDouble if receiver => "fs_main_receiver",
            _ => "fs_main",
        };
        let mut targets = vec![Some(wgpu::ColorTargetState {
            format: wgpu::TextureFormat::Rgba16Float,
            blend: matches!(mode, Transparent | Wire).then_some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        if receiver { targets.push(Some(wgpu::ColorTargetState { format: crate::passes::DECAL_RECEIVER_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })); }
        DebugPipeline::new(gpu, "me-render-pbr-lightmapped-pipe", wgpu::RenderPipelineDescriptor {
            label: None, layout: Some(&self.layout),
            vertex: wgpu::VertexState { module: &self.shader, entry_point: Some("vs_main_lightmapped"), compilation_options: Default::default(), buffers: mesh_vertex_layouts_uv2() },
            primitive: wgpu::PrimitiveState {
                topology: if mode == Wire { wgpu::PrimitiveTopology::LineList } else { wgpu::PrimitiveTopology::TriangleList },
                cull_mode: matches!(mode, Opaque | Cutout | Dithered).then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(mode != Transparent),
                depth_compare: Some(if mode == Wire { wgpu::CompareFunction::LessEqual } else { wgpu::CompareFunction::Less }),
                stencil: Default::default(), bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: if msaa { 4 } else { 1 }, ..Default::default() },
            fragment: Some(wgpu::FragmentState { module: &self.shader, entry_point: Some(fragment), compilation_options: Default::default(), targets: &targets }),
            multiview_mask: None, cache: self.pipeline_cache.as_ref(),
        })
    }

    pub(crate) fn wboit(&self, gpu: &GpuDevice, skinned: bool) -> &DebugPipeline {
        self.wboit_variants[usize::from(skinned)].get_or_init(|| {
            Phase::UrpForwardPsoCreate.measure(|| {
                let label = if skinned { "me-render-wboit-skinned-pipe" } else { "me-render-wboit-pipe" };
                let accum_blend = wgpu::BlendState {
                    color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                    alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                };
                let reveal_blend = wgpu::BlendState {
                    color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::OneMinusSrc, operation: wgpu::BlendOperation::Add },
                    alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
                };
                DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
                    label: None,
                    layout: Some(&self.layout),
                    vertex: wgpu::VertexState {
                        module: &self.shader,
                        entry_point: Some(if skinned { "vs_main_skinned" } else { "vs_main" }),
                        compilation_options: Default::default(),
                        buffers: mesh_vertex_layouts(skinned),
                    },
                    primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(wgpu::CompareFunction::LessEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &self.shader,
                        entry_point: Some("fs_wboit"),
                        compilation_options: Default::default(),
                        targets: &[
                            Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: Some(accum_blend), write_mask: wgpu::ColorWrites::ALL }),
                            Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::R8Unorm, blend: Some(reveal_blend), write_mask: wgpu::ColorWrites::ALL }),
                        ],
                    }),
                    multiview_mask: None,
                    cache: self.pipeline_cache.as_ref(),
                })
            })
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn needs_variant(&self, msaa: bool, mode: ForwardMode, skinned: bool) -> bool { self.slot(msaa, mode, skinned).get().is_none() }

    fn slot(&self, msaa: bool, mode: ForwardMode, skinned: bool) -> &OnceLock<DebugPipeline> {
        &self.variants[usize::from(msaa)][mode as usize][usize::from(skinned)]
    }

    #[allow(clippy::too_many_arguments)]
    fn create(&self, gpu: &GpuDevice, shader: &wgpu::ShaderModule, msaa: bool, mode: ForwardMode, skinned: bool, receiver: bool, label: &'static str) -> DebugPipeline {
        self.create_with_override(gpu, shader, msaa, mode, skinned, receiver, label, ForwardStateOverride::default())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create_with_override(
        &self,
        gpu: &GpuDevice,
        shader: &wgpu::ShaderModule,
        msaa: bool,
        mode: ForwardMode,
        skinned: bool,
        receiver: bool,
        label: &'static str,
        state: ForwardStateOverride,
    ) -> DebugPipeline {
        use ForwardMode::*;
        let wire = mode == Wire;
        let vertex = match (wire, skinned) {
            (false, false) => "vs_main",
            (false, true) => "vs_main_skinned",
            (true, false) => "vs_wire",
            (true, true) => "vs_wire_skinned",
        };
        // Cutouts write a sample mask and exact alpha 1.0 on covered samples to prevent sky halos.
        let fragment = match mode {
            Wire => "fs_wire",
            Cutout | CutoutDouble if receiver => "fs_main_a2c_receiver",
            Cutout | CutoutDouble => "fs_main_a2c",
            Opaque | OpaqueDouble if msaa && receiver => "fs_opaque_msaa_receiver",
            Opaque | OpaqueDouble if msaa => "fs_opaque_msaa",
            Opaque | OpaqueDouble | Dithered | DitheredDouble if receiver => "fs_main_receiver",
            _ => "fs_main",
        };
        let default_blend = matches!(mode, Transparent | Wire).then_some(wgpu::BlendState::ALPHA_BLENDING);
        let default_cull = matches!(mode, Opaque | Cutout | Dithered).then_some(wgpu::Face::Back);
        let default_depth_write = mode != Transparent;
        let mut targets = vec![Some(wgpu::ColorTargetState {
            format: wgpu::TextureFormat::Rgba16Float,
            blend: state.blend.unwrap_or(default_blend),
            write_mask: state.color_write_mask.unwrap_or(wgpu::ColorWrites::ALL),
        })];
        if receiver { targets.push(Some(wgpu::ColorTargetState { format: crate::passes::DECAL_RECEIVER_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })); }
        DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers: mesh_vertex_layouts(skinned),
            },
            primitive: wgpu::PrimitiveState {
                topology: if wire { wgpu::PrimitiveTopology::LineList } else { wgpu::PrimitiveTopology::TriangleList },
                cull_mode: state.cull.unwrap_or(default_cull),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(state.depth_write.unwrap_or(default_depth_write)),
                depth_compare: Some(state.depth_compare.unwrap_or(if wire { wgpu::CompareFunction::LessEqual } else { wgpu::CompareFunction::Less })),
                stencil: Default::default(),
                bias: state.depth_bias.unwrap_or_default(),
            }),
            multisample: wgpu::MultisampleState { count: if msaa { 4 } else { 1 }, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: self.pipeline_cache.as_ref(),
        })
    }
}

#[test]
fn forward_variants_compile_once_per_visible_mode_and_vertex_stream() {
    use ForwardMode::*;
    let gpu = GpuDevice::new_headless(Default::default()).expect("headless device");
    let bank = ForwardPipelines::new(&gpu, &super::create_pbr_bind_group_layout(&gpu));
    assert_eq!(bank.initialized_count(), 0);
    let mut created = 0;
    for msaa in [false, true] {
        if msaa && (!gpu.caps.supports_msaa_4x || gpu.caps.is_software) { continue; }
        for mode in [Opaque, OpaqueDouble, Cutout, CutoutDouble, Dithered, DitheredDouble, Transparent, Wire] {
            if !msaa && matches!(mode, Cutout | CutoutDouble) { continue; }
            for skinned in [false, true] {
                let first = bank.get(&gpu, msaa, mode, skinned);
                created += 1;
                assert!(std::ptr::eq(first, bank.get(&gpu, msaa, mode, skinned)));
                assert_eq!(bank.initialized_count(), created);
            }
        }
    }
    eprintln!("Forward pipeline variants validated: {created}");
}
