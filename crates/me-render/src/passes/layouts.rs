use super::fullscreen::{sampler_entry, storage_ro_entry, tex_2d_entry, tex_entry, uniform_entry};
use me_gpu::{wgpu, GpuDevice};

pub(crate) fn create_aux_bind_group_layouts(
    gpu: &GpuDevice,
    depth_compare: bool,
) -> (wgpu::BindGroupLayout, wgpu::BindGroupLayout, wgpu::BindGroupLayout, wgpu::BindGroupLayout) {
    let f = wgpu::TextureSampleType::Float { filterable: true };
    let vf = wgpu::ShaderStages::VERTEX_FRAGMENT;
    let frag = wgpu::ShaderStages::FRAGMENT;
    let make_bgl = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
        gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
    };

    let shadow_bgl = make_bgl("me-render-shadow-bgl", &[
        uniform_entry(0, wgpu::ShaderStages::VERTEX),
        storage_ro_entry(1, vf),
        tex_entry(2, f, wgpu::TextureViewDimension::D2Array, false),
        sampler_entry(3, wgpu::SamplerBindingType::Filtering),
        skin_palette_entry(4),
        storage_ro_entry(5, wgpu::ShaderStages::VERTEX),
        storage_ro_entry(6, wgpu::ShaderStages::VERTEX),
    ]);

    let post_tex_bgl = make_bgl("me-render-post-tex-bgl", &[
        tex_2d_entry(0, f, false),
        sampler_entry(1, wgpu::SamplerBindingType::Filtering),
        uniform_entry(2, frag),
    ]);

    let ssao_sampler_ty = if depth_compare {
        wgpu::SamplerBindingType::Comparison
    } else {
        wgpu::SamplerBindingType::NonFiltering
    };
    let ssao_bgl = make_bgl("me-render-ssao-bgl", &[
        tex_2d_entry(0, wgpu::TextureSampleType::Depth, false),
        sampler_entry(1, ssao_sampler_ty),
        uniform_entry(2, frag),
    ]);

    let tonemap_bgl = make_bgl("me-render-tm-bgl", &[
        tex_2d_entry(0, f, false),
        sampler_entry(1, wgpu::SamplerBindingType::Filtering),
        uniform_entry(2, frag),
        tex_2d_entry(3, f, false),
        sampler_entry(4, wgpu::SamplerBindingType::Filtering),
        tex_2d_entry(5, f, false),
        tex_2d_entry(6, f, false),
    ]);

    (shadow_bgl, post_tex_bgl, ssao_bgl, tonemap_bgl)
}

pub(crate) fn create_bloom_prefilter_bind_group_layout(gpu: &GpuDevice) -> wgpu::BindGroupLayout {
    let f = wgpu::TextureSampleType::Float { filterable: true };
    gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("me-render-bloom-prefilter-bgl"),
        entries: &[
            tex_2d_entry(0, f, false),
            sampler_entry(1, wgpu::SamplerBindingType::Filtering),
            uniform_entry(2, wgpu::ShaderStages::FRAGMENT),
            tex_2d_entry(3, f, false),
            sampler_entry(4, wgpu::SamplerBindingType::Filtering),
        ],
    })
}

pub(crate) fn create_pbr_bind_group_layout(gpu: &GpuDevice) -> wgpu::BindGroupLayout {
    let f = wgpu::TextureSampleType::Float { filterable: true };
    let vf = wgpu::ShaderStages::VERTEX_FRAGMENT;
    let frag = wgpu::ShaderStages::FRAGMENT;
    let vert = wgpu::ShaderStages::VERTEX;
    gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("me-render-pbr-bgl"),
        entries: &[
            uniform_entry(0, vf),
            storage_ro_entry(1, vf),
            storage_ro_entry(2, frag),
            tex_2d_entry(3, wgpu::TextureSampleType::Depth, false),
            sampler_entry(4, wgpu::SamplerBindingType::Comparison),
            tex_entry(5, f, wgpu::TextureViewDimension::D2Array, false),
            tex_entry(6, f, wgpu::TextureViewDimension::D2Array, false),
            sampler_entry(7, wgpu::SamplerBindingType::Filtering),
            tex_entry(8, f, wgpu::TextureViewDimension::D2Array, false),
            tex_entry(9, f, wgpu::TextureViewDimension::D2Array, false),
            tex_2d_entry(10, f, false),
            sampler_entry(11, wgpu::SamplerBindingType::Filtering),
            tex_entry(12, wgpu::TextureSampleType::Depth, wgpu::TextureViewDimension::D2Array, false),
            skin_palette_entry(13),
            tex_2d_entry(14, f, false),
            storage_ro_entry(15, frag),
            storage_ro_entry(16, frag),
            storage_ro_entry(17, vert),
            storage_ro_entry(18, vert),
            tex_entry(19, f, wgpu::TextureViewDimension::D2Array, false),
        ],
    })
}

fn skin_palette_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: wgpu::BufferSize::new(64),
        },
        count: None,
    }
}
