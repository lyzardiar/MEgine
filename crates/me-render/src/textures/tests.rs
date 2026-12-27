use super::*;

fn f16_bits_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1f) as i32;
    let frac = (bits & 0x03ff) as u32;
    if exp == 0 {
        if frac == 0 {
            return f32::from_bits(sign);
        }
        let mut m = frac;
        let mut e = -14i32;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        let f = (m & 0x03ff) << 13;
        let new_exp = ((e + 127) as u32) << 23;
        f32::from_bits(sign | new_exp | f)
    } else if exp == 31 {
        f32::from_bits(sign | 0x7f80_0000 | (frac << 13))
    } else {
        let new_exp = ((exp - 15 + 127) as u32) << 23;
        f32::from_bits(sign | new_exp | (frac << 13))
    }
}

fn env_mip_offset(target_mip: u32) -> (usize, u32, u32) {
    let mut lw = ENV_HDR_WIDTH;
    let mut lh = ENV_HDR_HEIGHT;
    let mut off = 0usize;
    for _ in 0..target_mip {
        off += (lw * lh * 8) as usize;
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
    }
    (off, lw, lh)
}

fn sample_f16_rgb(blob: &[u8], off: usize, w: u32, x: u32, y: u32) -> [f32; 3] {
    let i = off + ((y * w + x) * 8) as usize;
    [
        f16_bits_to_f32(u16::from_le_bytes([blob[i], blob[i + 1]])),
        f16_bits_to_f32(u16::from_le_bytes([blob[i + 2], blob[i + 3]])),
        f16_bits_to_f32(u16::from_le_bytes([blob[i + 4], blob[i + 5]])),
    ]
}

#[test]
fn byte_quantization_matches_round_at_bounds_and_half_steps() {
    let check = |value: f32| {
        assert_eq!(prepare::round_to_u8(value), value.round().clamp(0.0, 255.0) as u8, "{value:?}");
    };
    for i in 0..=255 {
        let half = i as f32 + 0.5;
        for value in [half.next_down(), half, half.next_up()] { check(value); }
    }
    for value in [f32::NEG_INFINITY, -1.0, -0.0, 0.0, f32::INFINITY, f32::NAN] { check(value); }
}

#[test]
fn prepared_chains_keep_odd_strides_and_alpha_thresholds() {
    let pixels: Vec<u8> = (0..25).flat_map(|i| [4 * i; 4]).collect();
    let linear = prepare_texture_mips_rgba(5, 5, &pixels, 5, false, false);
    assert_eq!(linear.len(), prepared_mip_chain_byte_len(5));
    assert_eq!(&linear[..100], pixels);
    assert_eq!(&linear[100..], [[12; 4], [20; 4], [52; 4], [60; 4], [36; 4]].concat());

    let red = [255, 0, 0, 15];
    let green = [0, 255, 0, 16];
    let edge = [0, 255, 0, 15];
    let cutout = prepare_texture_mips_rgba(2, 2, &[red, green, red, green].concat(), 2, true, false);
    assert_eq!(cutout, [edge, green, edge, green, green].concat());
    let transparent = prepare_texture_mips_rgba(1, 2, &[red, red].concat(), 2, true, false);
    assert_eq!(transparent, red.repeat(5));
    let normals = prepare_texture_mips_rgba(2, 1, &[128, 128, 255, 0].repeat(2), 4, false, true);
    assert_eq!(normals, [128, 128, 255, 255].repeat(21));
}

#[test]
fn base_level_color_resize_filters_srgb_in_linear_light() {
    let black = [0, 0, 0, 255];
    let white = [255; 4];
    let rgba = [black, white, black, white].concat();
    let shrunk = prepare_texture_mips_rgba(2, 2, &rgba, 1, true, false);
    assert_eq!(shrunk, [188, 188, 188, 255]);
    let expanded = prepare_texture_mips_rgba(2, 2, &rgba, 4, true, false);
    assert_eq!(&expanded[4..8], &[137, 137, 137, 255]);
    let linear = prepare_texture_mips_rgba(2, 2, &rgba, 1, false, false);
    assert_eq!(linear, [128, 128, 128, 255]);

    // A large uniform block loses a code value if weighted sums accumulate in f32.
    let uniform = [251, 251, 251, 255];
    let reduced = prepare_texture_mips_rgba(1024, 1024, &uniform.repeat(1024 * 1024), 1, true, false);
    assert_eq!(reduced, uniform);

    let transparent = [255, 0, 0, 0];
    let opaque = [0, 180, 0, 255];
    let cutout = [transparent, opaque, transparent, opaque].concat();
    let shrunk = prepare_texture_mips_rgba(2, 2, &cutout, 1, true, false);
    assert_eq!(shrunk, [0, 180, 0, 128]);
    let expanded = prepare_texture_mips_rgba(2, 2, &cutout, 4, true, false);
    assert_eq!(&expanded[4..8], &[0, 180, 0, 64]);
}

#[test]
fn alpha_dilation_and_weighted_srgb_mips_preserve_foliage_color() {
    const SIZE: u32 = 8;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    for y in 0..SIZE {
        for x in 0..4 {
            let i = ((y * SIZE + x) * 4) as usize;
            rgba[i] = 20;
            rgba[i + 1] = 220;
            rgba[i + 2] = 30;
            rgba[i + 3] = 255;
        }
    }
    let mips = prepare_texture_mips_rgba(SIZE, SIZE, &rgba, SIZE, true, false);
    let adj = ((3 * SIZE + 4) * 4) as usize;
    assert_eq!(mips[adj + 3], 0, "transparent alpha must remain 0");
    assert!(mips[adj + 1] >= 200, "expected dilated green RGB, got {}", mips[adj + 1]);
    assert!(mips[adj] <= 40 && mips[adj + 2] <= 50, "expected green hue, got {:?}", &mips[adj..adj + 3]);

    let mip1_off = (SIZE * SIZE * 4) as usize;
    for y in 0..4u32 {
        for x in 0..4u32 {
            let i = mip1_off + ((y * 4 + x) * 4) as usize;
            assert!(
                mips[i + 1] >= 200,
                "mip 1 texel ({x},{y}) green channel darkened to {}",
                mips[i + 1]
            );
        }
    }
}

#[test]
fn sh9_energy_conservation_uniform_and_upper_hemisphere() {
    const W: u32 = 128;
    const H: u32 = 64;

    let uniform = vec![1.0f32; (W * H * 4) as usize];
    let blob_u = prepare_environment_hdr_f16(W, H, &uniform).expect("uniform HDR pyramid");
    for mip in 0..=6 {
        let (offset, width, height) = env_mip_offset(mip);
        for y in [0, height / 2, height - 1] {
            for x in [0, width / 2, width - 1] {
                let rgb = sample_f16_rgb(&blob_u, offset, width, x, y);
                assert!(rgb.iter().all(|v| (0.99..=1.01).contains(v)), "uniform specular mip {mip} ({x},{y}) = {rgb:?}");
            }
        }
    }
    let (off7, w7, h7) = env_mip_offset(7);
    assert_eq!((w7, h7), (16, 8));
    for y in 0..h7 {
        for x in 0..w7 {
            let rgb = sample_f16_rgb(&blob_u, off7, w7, x, y);
            for (c, &v) in rgb.iter().enumerate() {
                assert!(
                    (0.98..=1.02).contains(&v),
                    "uniform mip7 ({x},{y}) ch{c} = {v} out of [0.98, 1.02]"
                );
            }
        }
    }

    let mut hemi = vec![0.0f32; (W * H * 4) as usize];
    for y in 0..H {
        let theta = (y as f32 + 0.5) / H as f32 * std::f32::consts::PI;
        let val = if theta.cos() > 0.0 { 1.0 } else { 0.0 };
        for x in 0..W {
            let i = ((y * W + x) * 4) as usize;
            hemi[i] = val;
            hemi[i + 1] = val;
            hemi[i + 2] = val;
            hemi[i + 3] = 1.0;
        }
    }
    let blob_h = prepare_environment_hdr_f16(W, H, &hemi).expect("hemisphere HDR pyramid");
    let zenith = sample_f16_rgb(&blob_h, off7, w7, 4, 0);
    let eq_top = sample_f16_rgb(&blob_h, off7, w7, 4, 3);
    let eq_bot = sample_f16_rgb(&blob_h, off7, w7, 4, 4);
    let eq_avg = (eq_top[0] + eq_bot[0]) * 0.5;
    let nadir = sample_f16_rgb(&blob_h, off7, w7, 4, h7 - 1);

    assert!((0.94..=1.02).contains(&zenith[0]), "zenith = {}", zenith[0]);
    assert!((0.46..=0.54).contains(&eq_avg), "equator avg = {}", eq_avg);
    assert!(nadir[0] <= 0.04, "nadir = {}", nadir[0]);
}

#[test]
fn hdr_highlight_integrals_remain_linear_until_half_float_upload() {
    const W: u32 = 128;
    const H: u32 = 64;
    const CAP_ROWS: u32 = 6;
    const DARK: f32 = 2.0;
    const BRIGHT: f32 = 4096.0;
    const POINT: f32 = 1_000_000.0;
    let mut hdr = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let point = (67..=68).contains(&x) && (27..=28).contains(&y);
            hdr.extend_from_slice(&[
                if y < CAP_ROWS { BRIGHT } else { DARK },
                if point { POINT } else { 0.0 },
                if point { f32::NAN } else { 4.0 },
                1.0,
            ]);
        }
    }
    let blob = prepare_environment_hdr_f16(W, H, &hdr).expect("high dynamic range pyramid");
    let (offset, width, height) = env_mip_offset(0);
    assert_eq!(sample_f16_rgb(&blob, offset, width, width / 2, 0), [BRIGHT, 0.0, 4.0]);
    assert_eq!(sample_f16_rgb(&blob, offset, width, width * 68 / W, height * 28 / H), [DARK, 65504.0, 0.0]);

    // Each of the four green source cells contributes L * solid_angle * K(N dot L),
    // with K(u) = (1 + 2u + 1.25 P2(u)) / (4 pi) for normalized cosine SH9.
    let (offset, width, _) = env_mip_offset(7);
    let sh = sample_f16_rgb(&blob, offset, width, 8, 3)[1];
    let sh_reference = 3193.24;
    assert!((sh - sh_reference).abs() <= 0.05 * sh_reference, "unclipped green SH9 point = {sh}, expected {sh_reference}");

    // For N=V at the pole, the reflected-direction density is proportional to D_GGX.
    // Integrate D_GGX * (N dot L) over solid angle, using mu = N dot L
    // and (N dot H)^2 = (1 + mu) / 2. The azimuth factor cancels in the normalization.
    let cap_min_mu = (std::f64::consts::PI * f64::from(CAP_ROWS) / f64::from(H)).cos();
    let reference = |roughness: f64| {
        let alpha_sq = roughness.powi(4);
        let integral = |min_mu: f64| {
            const STEPS: u32 = 8192;
            let step = (1.0 - min_mu) / f64::from(STEPS);
            (0..STEPS).map(|i| {
                let mu = min_mu + (f64::from(i) + 0.5) * step;
                let ndoth_sq = (1.0 + mu) * 0.5;
                let d = 1.0 + (alpha_sq - 1.0) * ndoth_sq;
                mu * alpha_sq / (d * d)
            }).sum::<f64>() * step
        };
        f64::from(DARK) + f64::from(BRIGHT - DARK) * integral(cap_min_mu) / integral(0.0)
    };
    let roughness_at_mip = |mip| (1.7 - (2.89 - 2.8 * f64::from(mip) / 6.0).sqrt()) / 1.4;
    let sample_at_mip = |mip| {
        let (offset, width, height) = env_mip_offset(mip);
        [
            f64::from(sample_f16_rgb(&blob, offset, width, width / 2, 0)[0]),
            f64::from(sample_f16_rgb(&blob, offset, width, width / 2, height - 1)[0]),
        ]
    };
    for (roughness, tolerance) in [(0.32_f64, 0.10), (0.64, 0.12)] {
        let lod = roughness * (1.7 - 0.7 * roughness) * 6.0;
        let base = lod.floor() as u32;
        let fraction = lod.fract();
        let lo = sample_at_mip(base);
        let hi = sample_at_mip(base + 1);
        let actual = lo[0] + fraction * (hi[0] - lo[0]);
        let dark = lo[1] + fraction * (hi[1] - lo[1]);
        let expected_lo = reference(roughness_at_mip(base));
        let expected = expected_lo + fraction * (reference(roughness_at_mip(base + 1)) - expected_lo);
        assert!((actual - expected).abs() <= tolerance * expected,
            "GGX cap at R={roughness}, LOD={lod}: {actual}, expected {expected}");
        assert!((dark - f64::from(DARK)).abs() <= 0.05, "GGX dark pole at R={roughness}, LOD={lod}: {dark}");
    }
}

#[test]
fn alpha_weighted_resampling_preserves_cutout_edge_color() {
    const SRC: u32 = 16;
    const DST: u32 = 8;
    let mut rgba = vec![0u8; (SRC * SRC * 4) as usize];
    for y in 0..SRC {
        for x in 0..SRC {
            // Left column of each 2x2 block is opaque green, rest transparent black.
            if x % 2 == 0 {
                let i = ((y * SRC + x) * 4) as usize;
                rgba[i] = 20;
                rgba[i + 1] = 220;
                rgba[i + 2] = 30;
                rgba[i + 3] = 255;
            }
        }
    }
    let mips_box = prepare_texture_mips_rgba(SRC, SRC, &rgba, DST, true, false);
    assert!(mips_box[1] >= 215, "box downsample darkened green to {}", mips_box[1]);
    assert!(mips_box[0] <= 25 && mips_box[2] <= 35, "box downsample shifted hue: {:?}", &mips_box[0..3]);
    assert_eq!(mips_box[3], 128);

    // Non-multiple target exercises bilinear path.
    let mips_bilin = prepare_texture_mips_rgba(SRC, SRC, &rgba, 12, true, false);
    assert!(mips_bilin[1] >= 215, "bilinear resample darkened green to {}", mips_bilin[1]);
    assert!(mips_bilin[0] <= 25 && mips_bilin[2] <= 35, "bilinear resample shifted hue: {:?}", &mips_bilin[0..3]);
}

#[test]
fn decode_radiance_hdr_accepts_rgbe_header_and_rejects_invalid() {
    let mut hdr = b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n".to_vec();
    hdr.extend_from_slice(&[128, 64, 32, 129]);
    let (w, h, px) = decode_radiance_hdr_rgba32f(&hdr).expect("valid #?RGBE hdr");
    assert_eq!((w, h), (1, 1));
    assert_eq!(px.len(), 4);
    assert!((px[0] - 1.0).abs() < 0.02, "r = {}", px[0]);
    assert!((px[1] - 0.5).abs() < 0.02, "g = {}", px[1]);
    assert!((px[2] - 0.25).abs() < 0.02, "b = {}", px[2]);
    assert_eq!(px[3], 1.0);

    let mut hdr_crlf = b"#?RGBE\r\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 1\n".to_vec();
    hdr_crlf.extend_from_slice(&[128, 64, 32, 129]);
    let (cw, ch, cpx) = decode_radiance_hdr_rgba32f(&hdr_crlf).expect("valid #?RGBE CRLF hdr");
    assert_eq!((cw, ch), (1, 1));
    assert!((cpx[0] - 1.0).abs() < 0.02, "crlf r = {}", cpx[0]);

    assert!(decode_radiance_hdr_rgba32f(b"not an hdr file").is_err());
}

#[test]
fn decode_radiance_hdr_rejects_zero_dimensions() {
    let zero_height = b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 0 +X 1\n";
    let zero_width = b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 0\n";
    assert!(decode_radiance_hdr_rgba32f(zero_height).is_err());
    assert!(decode_radiance_hdr_rgba32f(zero_width).is_err());
}

fn assert_layer_zero_mips(gpu: &GpuDevice, pipeline: &wgpu::ComputePipeline, texture: &wgpu::Texture, expected: [u8; 4]) {
    let device = &gpu.device;
    let mip_count = texture.mip_level_count();
    assert_eq!(mip_count, texture.width().ilog2() + 1);
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array), array_layer_count: Some(1), ..Default::default()
    });
    let size = u64::from(mip_count) * std::mem::size_of::<[f32; 4]>() as u64;
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Material fallback samples"), size, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Material fallback readback"), size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None, layout: &pipeline.get_bind_group_layout(0), entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: output.as_entire_binding() },
        ],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bindings, &[]);
        pass.dispatch_workgroups(mip_count, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, size);
    let submission = gpu.queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| { let _ = sender.send(result); });
    let timeout = std::time::Duration::from_secs(30);
    device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(timeout) }).expect("submit material fallback probe");
    receiver.recv_timeout(timeout).expect("material fallback probe map callback").expect("map material fallback samples");
    let mapped = slice.get_mapped_range().expect("read material fallback samples");
    let samples: &[[f32; 4]] = bytemuck::cast_slice(&mapped);
    assert_eq!(samples.len(), mip_count as usize);
    let expected = expected.map(|channel| f32::from(channel) / 255.0);
    for (mip, sample) in samples.iter().enumerate() {
        assert!(sample.iter().zip(expected).all(|(&actual, expected)| (actual - expected).abs() <= 0.001), "layer zero mip {mip} = {sample:?}, expected {expected:?}");
    }
}

#[test]
fn web_compact_plan_reserves_layer_zero_and_rejects_oversized_budgets() {
    let plan = TextureLayout::web_compact([15, 8, 0, 2], 256).unwrap();
    assert_eq!(plan, TextureLayout { sizes: [512, 512, 512, 256], layers: [16, 9, 1, 3] });
    assert_eq!(TextureLayout::web_compact([0, 0, 0, 255], 256).unwrap().layers, [1, 1, 1, 256]);
    assert!(TextureLayout::web_compact([0, 0, 256, 0], 256).unwrap_err().contains("ORM needs 257 texture layers"));
    assert!(TextureLayout::web_compact([u32::MAX, 0, 0, 0], 256).is_err());
}

#[test]
fn web_startup_uses_prepared_hdr_or_a_deferred_studio_environment() {
    let gpu = GpuDevice::new_headless(Default::default()).expect("headless adapter");
    assert!(MaterialTextureBank::with_web_startup(&gpu, Some([0; 4]), Some(&[0])).is_err());
    let mut bank = MaterialTextureBank::with_web_startup(&gpu, Some([1, 0, 0, 0]), None).unwrap();
    assert!(bank.environment_is_deferred());
    assert!(!bank.has_custom_environment_hdr);
    assert_eq!(bank.remaining_layers(), [1, 0, 0, 0]);
    assert_eq!(bank.upload_project_texture_slot(&gpu, 0, [1; 32], 1, 1, &[255; 4]), Ok(1));
    assert_eq!(bank.upload_project_texture_slot(&gpu, 0, [1; 32], 1, 1, &[255; 4]), Ok(1));
    assert!(bank.upload_project_texture_slot(&gpu, 0, [2; 32], 1, 1, &[255; 4]).unwrap_err().contains("Base map texture array is full"));

    let prepared = vec![0; prepared_env_hdr_byte_len()];
    let direct = MaterialTextureBank::with_web_startup(&gpu, Some([0; 4]), Some(&prepared)).unwrap();
    assert!(direct.has_custom_environment_hdr);
    assert_eq!(direct.env_hdr_texture.width(), ENV_HDR_WIDTH);
    assert_eq!(direct.env_hdr_texture.mip_level_count(), ENV_HDR_MIPS);
    bank.upload_environment_hdr_f16(&gpu, &prepared);
    assert!(bank.has_custom_environment_hdr);
    assert!(!bank.environment_is_deferred());
}

#[test]
fn initial_material_plan_matches_scene_layout_and_default_capacity() {
    let counts = [7, 8, 7, 1];
    for (software, cap, sizes, layers) in [
        (false, 1024, [1024; 4], [16, 16, 16, 8]),
        (false, 2048, [2048, 2048, 2048, 1024], [16, 16, 16, 8]),
        (false, 512, [512; 4], [64, 64, 64, 8]),
        (true, 2048, [256, 256, 256, 128], [64, 64, 64, 32]),
        (true, 64, [64; 4], [16, 16, 16, 8]),
    ] {
        let defaults = TextureLayout::defaults(software, 256);
        let initial = MaterialTexturePlan::new(counts, cap).layout(software, 256).keep_same_size_capacity(defaults);
        assert_eq!(initial, TextureLayout { sizes, layers });
    }
}

#[test]
fn first_configuration_reuses_planned_arrays_and_resets_project_layers() {
    let gpu = GpuDevice::new_headless(Default::default()).expect("headless adapter");
    let plan = MaterialTexturePlan::new([7, 8, 7, 1], 8);
    let mut bank = MaterialTextureBank::with_initial_plan(&gpu, Some(plan));
    let original = [bank.albedo_texture.clone(), bank.normal_texture.clone(), bank.orm_texture.clone(), bank.emissive_texture.clone()];
    assert_eq!(original.each_ref().map(wgpu::Texture::width), [8; 4]);
    assert_eq!(original.each_ref().map(wgpu::Texture::depth_or_array_layers), [16, 16, 16, 8]);
    let digest = [1; 32];
    assert_eq!(bank.upload_project_texture_slot(&gpu, 0, digest, 1, 1, &[255; 4]), Ok(1));
    let generation = bank.project_texture_generation();

    bank.configure_for_scene(&gpu, 7, 8, 7, 1, plan.target_sizes(&gpu));
    assert_eq!([&bank.albedo_texture, &bank.normal_texture, &bank.orm_texture, &bank.emissive_texture], original.each_ref());
    assert_ne!(bank.project_texture_generation(), generation);
    assert_eq!(bank.project_texture_layer_slot(0, digest), None);
    assert_eq!(bank.upload_project_texture_slot(&gpu, 0, digest, 1, 1, &[255; 4]), Ok(1));

    let defaults = TextureLayout::defaults(gpu.caps.is_software, gpu.device.limits().max_texture_array_layers);
    let [a, n, o, e] = defaults.sizes;
    let mut stale_bank = MaterialTextureBank::with_initial_plan(&gpu, Some(plan));
    stale_bank.configure_for_scene(&gpu, 1, 1, 1, 1, (a, n, o, e));
    let fallback = [&stale_bank.albedo_texture, &stale_bank.normal_texture, &stale_bank.orm_texture, &stale_bank.emissive_texture];
    assert_eq!(fallback.map(wgpu::Texture::width), defaults.sizes);
    assert_eq!(fallback.map(wgpu::Texture::depth_or_array_layers), defaults.layers);
}

#[test]
fn first_configuration_shrinks_stale_same_size_capacity_then_keeps_later_growth() {
    let gpu = GpuDevice::new_headless(Default::default()).expect("headless adapter");
    let plan = MaterialTexturePlan::new([18, 18, 18, 10], 8);
    let sizes = plan.target_sizes(&gpu);
    let mut bank = MaterialTextureBank::with_initial_plan(&gpu, Some(plan));
    assert_eq!(bank.remaining_layers(), [21, 21, 21, 13]);

    bank.configure_for_scene(&gpu, 1, 1, 1, 1, sizes);
    assert_eq!(bank.remaining_layers(), [15, 15, 15, 7]);
    bank.configure_for_scene(&gpu, 18, 18, 18, 10, sizes);
    assert_eq!(bank.remaining_layers(), [21, 21, 21, 13]);
    bank.configure_for_scene(&gpu, 1, 1, 1, 1, sizes);
    assert_eq!(bank.remaining_layers(), [21, 21, 21, 13]);

    for slot in 0..4 {
        assert_eq!(bank.upload_project_texture_slot(&gpu, slot, [1; 32], 1, 1, &[255; 4]), Ok(1));
    }
    assert_eq!(bank.remaining_layers(), [20, 20, 20, 12]);
}

#[test]
fn material_fallback_mips_initialize_on_create_and_survive_reuse() {
    let gpu = GpuDevice::new_headless(Default::default()).expect("headless adapter");
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Material fallback probe"), source: wgpu::ShaderSource::Wgsl(r#"
@group(0) @binding(0) var source_tex: texture_2d_array<f32>;
@group(0) @binding(1) var<storage, read_write> samples: array<vec4<f32>>;

@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    let mip = i32(id.x);
    let last_texel = vec2<i32>(textureDimensions(source_tex, mip)) - vec2<i32>(1);
    samples[id.x] = textureLoad(source_tex, last_texel, 0, mip);
}
"#.into()),
    });
    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Material fallback probe"), layout: None, module: &shader, entry_point: Some("probe"),
        compilation_options: Default::default(), cache: None,
    });
    let mut bank = MaterialTextureBank::new(&gpu);
    let white = [255; 4];
    let normal = [128, 128, 255, 255];
    let defaults = [white, normal, white, white];
    let sentinel = [0; 4];
    let read = |texture: &wgpu::Texture, expected| assert_layer_zero_mips(&gpu, &pipeline, texture, expected);
    let assert_defaults = |bank: &MaterialTextureBank| {
        let textures = [&bank.albedo_texture, &bank.normal_texture, &bank.orm_texture, &bank.emissive_texture];
        for (texture, expected) in textures.into_iter().zip(defaults) { read(texture, expected); }
    };
    assert_defaults(&bank);

    let sizes = (8, 8, 4, 4);
    bank.configure_for_scene(&gpu, 0, 0, 0, 0, sizes);
    assert_defaults(&bank);
    let digest = [1; 32];
    for slot in 0..4 { assert_eq!(bank.upload_project_texture_slot(&gpu, slot, digest, 1, 1, &white).unwrap(), 1); }
    let generation = bank.project_texture_generation();

    for texture in [&bank.albedo_texture, &bank.normal_texture, &bank.orm_texture, &bank.emissive_texture] {
        upload_solid_layer_with_mips(&gpu, texture, 0, texture.width(), sentinel);
    }
    bank.configure_for_scene(&gpu, 0, 0, 0, 0, sizes);
    for texture in [&bank.albedo_texture, &bank.normal_texture, &bank.orm_texture, &bank.emissive_texture] { read(texture, sentinel); }
    assert_ne!(bank.project_texture_generation(), generation);
    assert_eq!(bank.albedo_max_alpha, [255]);
    assert_eq!(bank.albedo_pick_alpha, [None]);
    for slot in 0..4 {
        assert_eq!(bank.project_texture_layer_slot(slot, digest), None);
        assert_eq!(bank.upload_project_texture_slot(&gpu, slot, digest, 1, 1, &white).unwrap(), 1);
    }

    bank.configure_for_scene(&gpu, 0, 16, 0, 0, (16, 8, 4, 4));
    assert_eq!(bank.albedo_texture.width(), 16);
    assert_eq!(bank.normal_texture.depth_or_array_layers(), 20);
    read(&bank.albedo_texture, white);
    read(&bank.normal_texture, normal);
    read(&bank.orm_texture, sentinel);
    read(&bank.emissive_texture, sentinel);
}
