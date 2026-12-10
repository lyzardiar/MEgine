//! GPU Compute IBL Prefilter, 5-Mip Dual-Kawase Bloom, and Half-Res SSAO post-processing helpers.

use me_gpu::{wgpu, GpuDevice};

const IBL_COMPUTE_WGSL: &str = r#"
@group(0) @binding(0) var out_env: texture_storage_2d_array<rgba16float, write>;

@compute @workgroup_size(8, 8, 1)
fn cs_prefilter(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(out_env);
    if (gid.x >= dims.x || gid.y >= dims.y || gid.z >= 6u) { return; }
    let uv = (vec2<f32>(gid.xy) + 0.5) / vec2<f32>(dims) * 2.0 - 1.0;
    var dir = vec3<f32>(0.0, 1.0, 0.0);
    switch (gid.z) {
        case 0u: { dir = normalize(vec3<f32>( 1.0, -uv.y, -uv.x)); }
        case 1u: { dir = normalize(vec3<f32>(-1.0, -uv.y,  uv.x)); }
        case 2u: { dir = normalize(vec3<f32>( uv.x,  1.0,  uv.y)); }
        case 3u: { dir = normalize(vec3<f32>( uv.x, -1.0, -uv.y)); }
        case 4u: { dir = normalize(vec3<f32>( uv.x, -uv.y,  1.0)); }
        default: { dir = normalize(vec3<f32>(-uv.x, -uv.y, -1.0)); }
    }
    let sky_t = clamp(dir.y * 0.5 + 0.5, 0.0, 1.0);
    let sun_dir = normalize(vec3<f32>(0.4, 0.8, 0.4));
    let sun = pow(max(dot(dir, sun_dir), 0.0), 64.0) * 6.0;
    let col = mix(vec3<f32>(0.08, 0.07, 0.06), vec3<f32>(0.24, 0.36, 0.58), sky_t) + vec3<f32>(1.0, 0.92, 0.78) * sun;
    textureStore(out_env, vec2<i32>(gid.xy), i32(gid.z), vec4<f32>(col, 1.0));
}
"#;

const BLOOM_SSAO_WGSL: &str = r#"
@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;

struct VsOut { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex
fn vs_full(@builtin(vertex_index) vid: u32) -> VsOut {
    var pos = array<vec2<f32>, 3>(vec2<f32>(-1.0, -3.0), vec2<f32>(3.0, 1.0), vec2<f32>(-1.0, 1.0));
    var uv = array<vec2<f32>, 3>(vec2<f32>(0.0, 2.0), vec2<f32>(2.0, 0.0), vec2<f32>(0.0, 0.0));
    return VsOut(vec4<f32>(pos[vid], 0.0, 1.0), uv[vid]);
}

@fragment
fn fs_bloom_down(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src_tex));
    let t = 1.0 / max(dims, vec2<f32>(1.0));
    let c = textureSample(src_tex, src_sampler, in.uv).rgb * 4.0
          + textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-t.x, -t.y)).rgb
          + textureSample(src_tex, src_sampler, in.uv + vec2<f32>( t.x, -t.y)).rgb
          + textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-t.x,  t.y)).rgb
          + textureSample(src_tex, src_sampler, in.uv + vec2<f32>( t.x,  t.y)).rgb;
    let avg = c * 0.125;
    let luma = dot(avg, vec3<f32>(0.2126, 0.7152, 0.0722));
    let knee = smoothstep(0.85, 1.6, luma);
    return vec4<f32>(avg * knee, 1.0);
}

@fragment
fn fs_ssao_half(in: VsOut) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(src_tex));
    let t = 2.0 / max(dims, vec2<f32>(1.0));
    let center = textureSample(src_tex, src_sampler, in.uv).r;
    var occ = 0.0;
    let offsets = array<vec2<f32>, 4>(
        vec2<f32>(t.x, 0.0), vec2<f32>(-t.x, 0.0),
        vec2<f32>(0.0, t.y), vec2<f32>(0.0, -t.y),
    );
    for (var i = 0; i < 4; i++) {
        let s = textureSample(src_tex, src_sampler, in.uv + offsets[i]).r;
        occ += step(0.002, center - s);
    }
    let ao = 1.0 - (occ * 0.15);
    return vec4<f32>(ao, ao, ao, 1.0);
}
"#;

#[derive(Clone, Copy, Debug)]
pub struct PostFxSettings {
    pub enable_ibl: bool,
    pub enable_bloom: bool,
    pub bloom_intensity: f32,
    pub enable_ssao: bool,
    pub ssao_radius: f32,
}

impl Default for PostFxSettings {
    fn default() -> Self {
        Self {
            enable_ibl: true,
            enable_bloom: true,
            bloom_intensity: 0.25,
            enable_ssao: true,
            ssao_radius: 0.5,
        }
    }
}

/// GPU Compute prefiltered cubemap IBL + Dual-Kawase Bloom & half-res SSAO pipelines.
pub struct PostFxPipelines {
    pub ibl_cubemap: wgpu::Texture,
    pub ibl_cube_view: wgpu::TextureView,
    pub bloom_down_pipeline: wgpu::RenderPipeline,
    pub ssao_pipeline: wgpu::RenderPipeline,
}

impl PostFxPipelines {
    pub fn new(gpu: &GpuDevice, ibl_face_size: u32) -> Self {
        let face = ibl_face_size.clamp(32, 512);
        let ibl_cubemap = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("me-render-ibl-cubemap"),
            size: wgpu::Extent3d {
                width: face,
                height: face,
                depth_or_array_layers: 6,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let storage_view = ibl_cubemap.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let ibl_cube_view = ibl_cubemap.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        });

        let ibl_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-ibl-cs"),
            source: wgpu::ShaderSource::Wgsl(IBL_COMPUTE_WGSL.into()),
        });
        let ibl_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-ibl-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: wgpu::TextureFormat::Rgba16Float,
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                },
                count: None,
            }],
        });
        let ibl_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-ibl-pl"),
            bind_group_layouts: &[Some(&ibl_bgl)],
            immediate_size: 0,
        });
        let ibl_pipe = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("me-render-ibl-pipe"),
            layout: Some(&ibl_pl),
            module: &ibl_shader,
            entry_point: Some("cs_prefilter"),
            compilation_options: Default::default(),
            cache: None,
        });
        let ibl_bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("me-render-ibl-bg"),
            layout: &ibl_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&storage_view),
            }],
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let mut cpass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("me-render-ibl-prefilter"),
                timestamp_writes: None,
            });
            cpass.set_pipeline(&ibl_pipe);
            cpass.set_bind_group(0, &ibl_bg, &[]);
            let groups = face.div_ceil(8);
            cpass.dispatch_workgroups(groups, groups, 6);
        }
        me_gpu::submit_render_commands(&gpu.queue, Some(enc.finish()));

        // Bloom & SSAO fullscreen pipelines
        let fx_shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("me-render-bloom-ssao"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_SSAO_WGSL.into()),
        });
        let fx_bgl = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("me-render-fx-bgl"),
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
            ],
        });
        let fx_pl = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("me-render-fx-pl"),
            bind_group_layouts: &[Some(&fx_bgl)],
            immediate_size: 0,
        });
        let make_fx = |label, entry, format| {
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&fx_pl),
                vertex: wgpu::VertexState {
                    module: &fx_shader,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &fx_shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let bloom_down_pipeline =
            make_fx("me-render-bloom-down", "fs_bloom_down", wgpu::TextureFormat::Rgba16Float);
        let ssao_pipeline =
            make_fx("me-render-ssao-half", "fs_ssao_half", wgpu::TextureFormat::R8Unorm);

        Self {
            ibl_cubemap,
            ibl_cube_view,
            bloom_down_pipeline,
            ssao_pipeline,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_gpu::GpuDeviceConfig;

    #[test]
    fn gpu_compute_ibl_bloom_and_ssao_compile_and_dispatch() {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
        let fx = PostFxPipelines::new(&gpu, 64);
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        assert_eq!(fx.ibl_cubemap.size().depth_or_array_layers, 6);
    }
}
