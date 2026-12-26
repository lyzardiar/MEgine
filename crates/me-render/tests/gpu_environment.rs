use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::{MaterialTextureBank, prepare_environment_hdr_f16_with_sun_exclusion};
use std::f32::consts::{PI, TAU};
use std::time::Duration;
use wgpu::util::DeviceExt;

const SOURCE: &str = concat!(
    include_str!("../src/shaders/pbr_forward.wgsl"), "\n",
    include_str!("../src/shaders/skin_palette.wgsl"), "\n",
    include_str!("../src/shaders/pbr_point_shadow_compare.wgsl"), "\n",
    r#"
@group(1) @binding(0) var<storage, read> directions: array<vec4<f32>>;
@group(1) @binding(1) var<storage, read_write> samples: array<array<vec4<f32>, 3>>;

@compute @workgroup_size(1)
fn cs_sun_mask_probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let probe = directions[id.x];
    let uv = dir_to_equirect_uv(probe.xyz);
    samples[id.x][0] = textureSampleLevel(env_hdr_tex, env_sampler, uv, probe.w);
    samples[id.x][1] = vec4<f32>(sample_env_specular(probe.xyz, probe.w), 0.0);
    samples[id.x][2] = vec4<f32>(uv, sample_env_hdr(probe.xyz, probe.w).r, 0.0);
}
"#,
);

type Texel = [f32; 4];
type Sample = [Texel; 3];

fn probe(gpu: &GpuDevice, pipeline: &wgpu::ComputePipeline, texture: &wgpu::TextureView, sampler: &wgpu::Sampler, probes: &[[f32; 3]]) -> Vec<Sample> {
    let directions: Vec<Texel> = probes.iter().map(|&[u, v, mip]| {
        let (sin_yaw, cos_yaw) = ((u - 0.5) * TAU).sin_cos();
        let (sin_polar, cos_polar) = (v * PI).sin_cos();
        [sin_polar * cos_yaw, cos_polar, sin_polar * sin_yaw, mip]
    }).collect();
    let device = &gpu.device;
    let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Sun mask probe directions"),
        contents: bytemuck::cast_slice(&directions),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let size = (probes.len() * std::mem::size_of::<Sample>()) as u64;
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Sun mask probe output"), size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Sun mask probe readback"), size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    let environment = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Sun mask probe HDR input"), layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(texture) },
            wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    });
    let buffers = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Sun mask probe buffers"), layout: &pipeline.get_bind_group_layout(1),
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: input.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: output.as_entire_binding() },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &environment, &[]);
        pass.set_bind_group(1, &buffers, &[]);
        pass.dispatch_workgroups(probes.len() as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, size);
    let submission = gpu.queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| { let _ = sender.send(result); });
    let timeout = Duration::from_secs(30);
    device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(timeout) }).expect("submit sun mask probe");
    receiver.recv_timeout(timeout).expect("sun mask probe map callback").expect("map sun mask probe");
    let samples = bytemuck::cast_slice(&slice.get_mapped_range().expect("read sun mask samples")).to_vec();
    readback.unmap();
    samples
}

fn fixture_texel(level: u32, x: i32, y: i32) -> Texel {
    let marked = level == 0 && matches!((x, y), (0, 0) | (0, 1) | (2, 1) | (3, 2) | (6, 2) | (7, 3));
    if marked { return [65_504.0, 4096.0, 256.0, 0.0]; }
    let (x, y, level) = (x as f32, y as f32, level as f32);
    [1.0 + x + y * 2.0 + level, 2.0 + x * 2.0 + y + level * 3.0, 3.0 + x + y + level * 2.0, 1.0]
}

fn fixture_texture(gpu: &GpuDevice) -> (wgpu::TextureView, wgpu::Sampler) {
    let extent = |level: u32| wgpu::Extent3d { width: 8 >> level, height: 4 >> level, depth_or_array_layers: 1 };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("HDR sun mask fixture"), size: extent(0), mip_level_count: 3, sample_count: 1,
        dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[],
    });
    for level in 0..3 {
        let size = extent(level);
        let pixels: Vec<[u16; 4]> = (0..size.height as i32).flat_map(|y| (0..size.width as i32).map(move |x| fixture_texel(level, x, y).map(|value| {
            // Fixture channels are zero or exact positive f16 values.
            if value == 0.0 { return 0; }
            let bits = value.to_bits();
            (((bits >> 23) - 112) << 10 | ((bits >> 13) & 0x3ff)) as u16
        }))).collect();
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: level, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            bytemuck::cast_slice(&pixels),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.width * 8), rows_per_image: Some(size.height) },
            size,
        );
    }
    let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("HDR sun mask fixture sampler"), address_mode_u: wgpu::AddressMode::Repeat, address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    (texture.create_view(&wgpu::TextureViewDescriptor::default()), sampler)
}

fn mix(a: Texel, b: Texel, t: f32) -> Texel {
    std::array::from_fn(|c| a[c] * (1.0 - t) + b[c] * t)
}

fn fixture_bilinear(level: u32, [u, v]: [f32; 2], replace: bool) -> Texel {
    let (w, h) = (8_i32 >> level, 4_i32 >> level);
    let (x, y) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
    let (base_x, base_y) = (x.floor(), y.floor());
    let fetch = |dx: i32, dy: i32| {
        let tx = (base_x as i32 + dx).rem_euclid(w);
        let ty = (base_y as i32 + dy).clamp(0, h - 1);
        let texel = fixture_texel(level, tx, ty);
        if replace && texel[3] == 0.0 {
            let center = [(tx as f32 + 0.5) / w as f32, (ty as f32 + 0.5) / h as f32];
            fixture_bilinear(1, center, false)
        } else { texel }
    };
    let row = |dy| mix(fetch(0, dy), fetch(1, dy), x - base_x);
    mix(row(0), row(1), y - base_y)
}

fn assert_rgb(actual: Texel, expected: [f32; 3], tolerance: f32, label: &str) {
    assert!(actual[..3].iter().zip(expected).all(|(&actual, expected)| (actual - expected).abs() <= tolerance),
        "{label}: expected RGB {expected:?} within {tolerance}, got {:?}", &actual[..3]);
}

#[test]
fn sun_mask_low_lod_preserves_bilinear_weights_and_unmarked_samples() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless adapter");
    eprintln!("Sun mask GPU: {:?}", gpu.adapter.get_info());
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Sun mask forward WGSL probe"),
        source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
    });
    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Sun mask forward WGSL probe"), layout: None, module: &shader, entry_point: Some("cs_sun_mask_probe"),
        compilation_options: Default::default(), cache: None,
    });

    let (texture, sampler) = fixture_texture(&gpu);
    let cases = [
        ("four-tap edge", [0.39, 0.47, 0.0], false),
        ("four-tap fractional LOD", [0.39, 0.47, 0.450_495], false),
        ("repeat U left", [0.005, 0.22, 0.30], false),
        ("repeat U right", [0.995, 0.22, 0.30], false),
        ("clamp V north", [0.96, 0.01, 0.40], false),
        ("clamp V south", [0.94, 0.99, 0.40], false),
        ("unmarked mip zero", [0.625, 0.20, 0.0], true),
        ("unmarked fractional LOD", [0.625, 0.20, 0.450_495], true),
        ("below mip one", [0.39, 0.47, 1.0 - 1.0 / 65_536.0], false),
        ("mip one", [0.39, 0.47, 1.0], true),
        ("above mip one", [0.39, 0.47, 1.0 + 1.0 / 65_536.0], true),
        ("fractional LOD above one", [0.39, 0.47, 1.5], true),
    ];
    let inputs = cases.map(|(_, uv_mip, _)| uv_mip);
    for ((label, [_, _, mip], fast_path), [ordinary, reflected, [u, v, sky_red, _]]) in cases.into_iter().zip(probe(&gpu, &pipeline, &texture, &sampler, &inputs)) {
        assert_eq!(sky_red, ordinary[0], "{label}: sky retains the ordinary HDR sample");
        if fast_path {
            assert_eq!(ordinary[3], 1.0, "{label}: fixture must return opaque sampled alpha");
            assert_eq!(reflected[..3], ordinary[..3], "{label}: ordinary HDR RGB must survive exactly");
        } else {
            let expected = mix(fixture_bilinear(0, [u, v], true), fixture_bilinear(1, [u, v], false), mip);
            assert_rgb(reflected, expected[..3].try_into().unwrap(), 0.15, label);
            if mip < 0.9 { assert!(ordinary[3] < 0.95 && ordinary[0] > reflected[0] + 100.0, "{label}: fixture must sample the bright masked texel"); }
        }
    }

    // Vary the 65504-red texel's weight near zero and capture the hardware-filtered alpha.
    let weights = [1.0 / 64.0, 1.0 / 256.0, 1.0 / 1024.0, 0.000_134, 1.0 / 16_384.0, 1.0 / 65_536.0, 1.0 / 1_048_576.0];
    let inputs = weights.map(|weight| [(5.5 + weight) / 8.0, 2.5 / 4.0, 0.0]);
    let mut max_error = 0.0_f32;
    for (weight, [ordinary, reflected, [u, v, _, _]]) in weights.into_iter().zip(probe(&gpu, &pipeline, &texture, &sampler, &inputs)) {
        let expected = fixture_bilinear(0, [u, v], true);
        assert!(reflected[..3].iter().all(|value| value.is_finite()), "nonfinite reflected RGB at disk edge: {reflected:?}");
        let error = reflected[..3].iter().zip(expected).map(|(&a, b)| (a - b).abs()).fold(0.0_f32, f32::max);
        eprintln!("Sun mask edge: weight={weight:.9} uv=({u:.9}, {v:.9}) alpha={:.9} ordinary_r={:.6} reflected_r={:.6} max_rgb_error={error:.6}", ordinary[3], ordinary[0], reflected[0]);
        max_error = max_error.max(error);
    }
    assert!(max_error <= 0.15, "small disk weights leaked into reflection: max RGB error {max_error}");

    // Exercise CPU exclusion, the production texture upload and sampler, and the WGSL reflection entry together.
    let (w, h, x, y) = (2048, 1024, 1024, 511);
    let sky: Texel = [0.5, 1.0, 2.0, 1.0];
    let mut pixels = vec![sky; w * h];
    pixels[y * w + x] = [256.0, 128.0, 64.0, 1.0];
    let center = [(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32];
    let blob = prepare_environment_hdr_f16_with_sun_exclusion(w as u32, h as u32, pixels.as_flattened(), Some((center, 2.0))).expect("prepare HDR with sun exclusion");
    let mut bank = MaterialTextureBank::new(&gpu);
    bank.upload_environment_hdr_f16(&gpu, &blob);
    let cases = [[center[0], center[1], 0.0], [center[0], center[1], 0.45], [center[0] + 32.0 / w as f32, center[1], 0.45]];
    let samples = probe(&gpu, &pipeline, &bank.env_hdr_view, &bank.env_sampler, &cases);
    assert!(samples[0][0][0] > 200.0 && samples[0][0][3] < 0.02, "CPU prepared sky should preserve and mark the disk: {:?}", samples[0][0]);
    assert!(samples[1][0][0] > 100.0, "the fractional LOD fixture must still include the sharp disk");
    assert_eq!(samples[0][2][2], samples[0][0][0], "sky must show the bright disk");
    for (i, sample) in samples.into_iter().enumerate() {
        assert_rgb(sample[1], [0.5, 1.0, 2.0], 0.01, "CPU-excluded HDR reflection");
        if i == 2 { assert_eq!(sample[1][..3], sample[0][..3], "unmarked CPU HDR must use ordinary sampling"); }
    }
}
