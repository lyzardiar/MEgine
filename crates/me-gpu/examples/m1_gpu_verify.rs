//! M1 Prerequisite + Hardware GPU Verification Benchmark (RX 6800 XT DX12):
//! 1. Upstream `wgpu 30.0.2` DX12 Bindless + `CoreRenderBundle` drop/lifetime regression check.
//! 2. 200,000 × 48B `QuadInstance` single-draw-call GPU FPS benchmark (target >= 120 FPS).
//! 3. 100-texture BC7 parallel cooking throughput (target >= 80 MB/s) & warm `rkyv` mmap load.

use me_asset::{cook_texture_bc7, load_cooked_texture, CookCache, CookKey};
use me_gpu::{
    BindlessTextureTable, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, QuadBatchRenderer,
    QuadInstance, SdfRectInstance, SdfUiRenderer,
};
use me_jobs::{init_task_pools, par_chunks_mut, TaskPoolConfig};
use std::time::Instant;

fn main() {
    init_task_pools(TaskPoolConfig::default());
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("DX12 GPU adapter");
    println!("=== M1 Hardware GPU Verification ===");
    println!("Adapter      : {} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
    println!("Bindless     : {} (non_uniform={}, max_elems={})", gpu.caps.supports_bindless_textures, gpu.caps.supports_non_uniform_indexing, gpu.caps.max_binding_array_elements);
    println!("BC7 / TS /MDI: bc={}, ts={}, mdi={}", gpu.caps.supports_bc_compression, gpu.caps.supports_timestamp_query, gpu.caps.supports_multi_draw_indirect);

    // 1. Upstream wgpu 30 CoreRenderBundle drop/lifetime regression check
    {
        let mut table = BindlessTextureTable::new(&gpu, 64);
        let _bg = table.bind_group(&gpu);
        for _ in 0..64 {
            let bundle_enc = gpu
                .device
                .create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
                    label: Some("bundle-drop-test"),
                    color_formats: &[Some(wgpu::TextureFormat::Rgba8UnormSrgb)],
                    depth_stencil: None,
                    sample_count: 1,
                    multiview: None,
                });
            let bundle = bundle_enc.finish(&wgpu::RenderBundleDescriptor {
                label: Some("bundle-drop-finish"),
            });
            drop(bundle);
        }
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        println!("wgpu 30 CoreRenderBundle drop check: PASS");
    }

    // 2. 200,000 × 48B QuadInstance single-draw-call GPU benchmark (2560x1440)
    let capture = OffscreenCaptureTarget::new(&gpu, 2560, 1440);
    let quad_renderer = QuadBatchRenderer::new(&gpu, capture.format, 200_000);
    let mut quads = Vec::with_capacity(200_000);
    for i in 0..200_000u32 {
        quads.push(QuadInstance {
            pos: [(i % 500) as f32 * 5.0, (i / 500) as f32 * 3.5],
            anchor: [0.5, 0.5],
            scale: [4.0, 4.0],
            radians: (i as f32) * 0.01,
            color_plus: 1.0,
            color: [(i & 255) as u8, ((i >> 4) & 255) as u8, 200, 255],
            uv_rect: [0, 0, u16::MAX, u16::MAX],
            tex_index: 0,
            flags: 0,
        });
    }
    // Warmup
    {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        quad_renderer.render(&gpu, &mut enc, &capture.view, [2560, 1440], &quads, Some(wgpu::Color::BLACK));
        gpu.queue.submit(Some(enc.finish()));
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    }
    let frames = 30u32;
    let t_q = Instant::now();
    for _ in 0..frames {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        quad_renderer.render(&gpu, &mut enc, &capture.view, [2560, 1440], &quads, Some(wgpu::Color::BLACK));
        gpu.queue.submit(Some(enc.finish()));
    }
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let quad_ms = t_q.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    let quad_fps = 1000.0 / quad_ms;
    println!("200k QuadInstance @1440p     : {:.3} ms/frame ({:.1} FPS, target >= 120 FPS)", quad_ms, quad_fps);

    // Quick SDF UI smoke render + readback pixel verification
    let sdf_renderer = SdfUiRenderer::new(&gpu, capture.format, 64);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    sdf_renderer.render(
        &gpu,
        &mut enc,
        &capture.view,
        [2560, 1440],
        &[SdfRectInstance {
            bounds: [100.0, 100.0, 300.0, 160.0],
            corner_radii: [12.0; 4],
            fill_color: [0.2, 0.5, 0.95, 1.0],
            border_color: [1.0, 1.0, 1.0, 1.0],
            clip_rect: [0.0; 4],
            border_width: 2.0,
            shadow_blur: 10.0,
            shadow_offset_x: 0.0,
            shadow_offset_y: 4.0,
            ..Default::default()
        }],
        Some(wgpu::Color::BLACK),
    );
    gpu.queue.submit(Some(enc.finish()));
    let rgba = capture.readback_rgba8(&gpu).expect("sdf capture");
    let center_idx = ((180 * 2560 + 250) * 4) as usize;
    assert!(rgba[center_idx + 2] > 200, "expected blue SDF UI fill pixel");
    println!("SDF UI GPU render & capture  : PASS");

    // 3. 100-texture 512x512 (100 MB raw RGBA) parallel BC7 cold cook + warm rkyv mmap load
    let cache_dir = std::path::PathBuf::from("tmp/docs-artifacts/M1/cook_cache_bench");
    let _ = std::fs::remove_dir_all(&cache_dir);
    let cache = CookCache::new(&cache_dir, 512 * 1024 * 1024).unwrap();
    let tex_count = 100usize;
    let raw_rgba = vec![140u8; 512 * 512 * 4]; // 1 MB each => 100 MB raw
    let mut keys: Vec<(usize, CookKey)> = (0..tex_count)
        .map(|i| (i, CookKey::compute(&raw_rgba, &[], format!("t{i}").as_bytes())))
        .collect();

    let t_cold = Instant::now();
    par_chunks_mut(&mut keys, 4, |chunk| {
        for &(_, key) in chunk.iter() {
            let _ = cook_texture_bc7(&cache, key, 512, 512, &raw_rgba, true, true).unwrap();
        }
    });
    let cold_s = t_cold.elapsed().as_secs_f64();
    let throughput_mb_s = (tex_count as f64) / cold_s;

    let t_warm = Instant::now();
    for &(_, key) in &keys {
        let _ = load_cooked_texture(&cache.path_for(key)).unwrap();
    }
    let warm_ms = t_warm.elapsed().as_secs_f64() * 1000.0;
    println!("100x512 BC7 parallel cook    : {:.2} s ({:.1} MB/s, target >= 80 MB/s)", cold_s, throughput_mb_s);
    println!("100x512 warm rkyv mmap load  : {:.2} ms (target < 300 ms)", warm_ms);

    let report = format!(
        "{{\n  \"adapter\": \"{}\",\n  \"backend\": \"{:?}\",\n  \"bindless\": {},\n  \"quad_200k_ms\": {:.3},\n  \"quad_200k_fps\": {:.1},\n  \"bc7_cold_s\": {:.3},\n  \"bc7_throughput_mb_s\": {:.1},\n  \"warm_100tex_ms\": {:.2}\n}}\n",
        gpu.caps.adapter_name,
        gpu.caps.backend,
        gpu.caps.supports_bindless_textures,
        quad_ms,
        quad_fps,
        cold_s,
        throughput_mb_s,
        warm_ms
    );
    let _ = std::fs::write("tmp/docs-artifacts/M1/m1_gpu_verify.json", report);
    let _ = std::fs::remove_dir_all(&cache_dir);
}
