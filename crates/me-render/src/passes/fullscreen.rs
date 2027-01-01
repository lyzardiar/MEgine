//! Shared bind-group-layout entry builders and fullscreen render-pass helpers.

use super::*;
use me_gpu::GpuDevice;

#[inline]
pub(super) fn tex_2d_entry(
    binding: u32,
    sample_type: wgpu::TextureSampleType,
    multisampled: bool,
) -> wgpu::BindGroupLayoutEntry {
    tex_entry(binding, sample_type, wgpu::TextureViewDimension::D2, multisampled)
}

#[inline]
pub(super) fn tex_entry(
    binding: u32,
    sample_type: wgpu::TextureSampleType,
    view_dimension: wgpu::TextureViewDimension,
    multisampled: bool,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled,
        },
        count: None,
    }
}

#[inline]
pub(super) fn sampler_entry(binding: u32, ty: wgpu::SamplerBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(ty),
        count: None,
    }
}

#[inline]
pub(super) fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

#[inline]
pub(super) fn storage_ro_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

#[inline]
pub(super) fn dont_care_color() -> wgpu::LoadOp<wgpu::Color> {
    // SAFETY: Fullscreen post passes (`vs_full`) overwrite every target pixel with blending disabled and no discards.
    wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() })
}

pub(super) fn make_fullscreen_pipe(
    gpu: &GpuDevice,
    label: &'static str,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    entry: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> DebugPipeline {
    DebugPipeline::new(gpu, label, wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_full"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_fullscreen_pass(
    ctx: &mut PassContext<'_, '_>,
    label: &'static str,
    target_name: &'static str,
    target_id: GraphResourceId,
    link_external: bool,
    pipeline: &DebugPipeline,
    bind_group: &wgpu::BindGroup,
    load: wgpu::LoadOp<wgpu::Color>,
    bindings: &'static [&'static str],
) {
    let view = ctx.view(target_id).expect("fullscreen output view");
    let desc = wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    };
    let info = ctx.data.is_some().then(|| {
        let mut info = DebugPass::from_descriptor(&desc, Some(ctx.node), target_name, "", None);
        info.color_graph_id = Some(target_id);
        info.color_link_external = link_external;
        info.color_full_write = !matches!(load, wgpu::LoadOp::Load);
        info
    });
    let mut pass = begin_pass(ctx.encoder, ctx.data, desc, info.as_ref());
    pass.set_pipeline(&pipeline.raw);
    pass.set_bind_group(0, bind_group, &[]);
    encode_draw(
        ctx.data,
        &mut pass,
        DebugEventKind::Draw { vertices: (0, 3), instances: (0, 1) },
        "post_fullscreen",
        label,
        Some(pipeline),
        bindings,
        None,
    );
    close_pass(pass, info.as_ref());
    finish_pass(ctx, info);
}
