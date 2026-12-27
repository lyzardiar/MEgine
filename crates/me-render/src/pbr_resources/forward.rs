//! Compile a forward variant on its first visible draw, sharing the module and layout across sample counts.
use super::{DebugPipeline, mesh_vertex_layouts, pbr_forward_wgsl};
use me_gpu::{GpuDevice, wgpu};
use std::sync::OnceLock;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum ForwardMode { Opaque, OpaqueDouble, Cutout, CutoutDouble, Transparent, Wire }

impl ForwardMode {
    pub(crate) fn opaque(double_sided: bool, cutout: bool) -> Self {
        match (double_sided, cutout) {
            (false, false) => Self::Opaque,
            (true, false) => Self::OpaqueDouble,
            (false, true) => Self::Cutout,
            (true, true) => Self::CutoutDouble,
        }
    }

    fn label(self, msaa: bool, skinned: bool) -> &'static str {
        let labels = match (self, msaa) {
            (Self::Opaque, _) | (Self::Cutout, false) => ["me-render-pbr-pipe", "me-render-pbr-skinned-pipe"],
            (Self::OpaqueDouble, _) | (Self::CutoutDouble, false) => ["me-render-pbr-2s-pipe", "me-render-pbr-skinned-2s-pipe"],
            (Self::Cutout, true) => ["me-render-pbr-a2c-pipe", "me-render-pbr-skinned-a2c-pipe"],
            (Self::CutoutDouble, true) => ["me-render-pbr-2s-a2c-pipe", "me-render-pbr-skinned-2s-a2c-pipe"],
            (Self::Transparent, _) => ["me-render-pbr-trans-pipe", "me-render-pbr-skinned-trans-pipe"],
            (Self::Wire, _) => ["me-render-wire-pipe", "me-render-wire-skinned-pipe"],
        };
        labels[usize::from(skinned)]
    }
}

pub(crate) struct ForwardPipelines {
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    variants: [[[OnceLock<DebugPipeline>; 2]; 6]; 2],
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
        Self { shader, layout, variants: Default::default() }
    }

    pub(crate) fn get(&self, gpu: &GpuDevice, msaa: bool, mode: ForwardMode, skinned: bool) -> &DebugPipeline {
        let slot = &self.variants[usize::from(msaa)][mode as usize][usize::from(skinned)];
        slot.get_or_init(|| self.create(gpu, msaa, mode, skinned))
    }

    fn create(&self, gpu: &GpuDevice, msaa: bool, mode: ForwardMode, skinned: bool) -> DebugPipeline {
        use ForwardMode::*;
        let wire = mode == Wire;
        let vertex = match (wire, skinned) {
            (false, false) => "vs_main",
            (false, true) => "vs_main_skinned",
            (true, false) => "vs_wire",
            (true, true) => "vs_wire_skinned",
        };
        // Multisampled cutouts write a sample mask and exact alpha 1.0 on covered samples.
        let fragment = match (mode, msaa) {
            (Wire, _) => "fs_wire",
            (Cutout | CutoutDouble, true) => "fs_main_a2c",
            (Opaque | OpaqueDouble, true) => "fs_opaque_msaa",
            (Opaque | OpaqueDouble, false) => "fs_opaque",
            (Cutout | CutoutDouble | Transparent, _) => "fs_main",
        };
        DebugPipeline::new(gpu, mode.label(msaa, skinned), wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers: mesh_vertex_layouts(skinned),
            },
            primitive: wgpu::PrimitiveState {
                topology: if wire { wgpu::PrimitiveTopology::LineList } else { wgpu::PrimitiveTopology::TriangleList },
                cull_mode: matches!(mode, Opaque | Cutout).then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(mode != Transparent),
                depth_compare: Some(if wire { wgpu::CompareFunction::LessEqual } else { wgpu::CompareFunction::Less }),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: if msaa { 4 } else { 1 }, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: matches!(mode, Transparent | Wire).then_some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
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
        for mode in [Opaque, OpaqueDouble, Cutout, CutoutDouble, Transparent, Wire] {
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
