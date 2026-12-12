//! Targeted native-path probe. Run explicitly with
//! cargo test -p me-editor project_thumbnail_scroll_probe -- --ignored --nocapture
use super::*;
use crate::project_panel::{build_project_body, tests::stage};
use crate::state::EditorState;
use image::{Rgba, RgbaImage};
use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget};
use me_ui::UiPainter;
use std::{fs, time::{Duration, Instant}};

const SIZE: [u32; 2] = [1024, 392];
const ASSETS: usize = 1200;

#[test]
#[ignore = "explicit 4K Project queue and atlas coverage probe"]
fn project_dense_grid_native_probe() {
    const GRID: [u32; 2] = [3840, 2160];
    let temp = stage();
    let root = temp.path().join("assets");
    for i in 0..2_160_u32 {
        let pixel = Rgba([i as u8, (i >> 8) as u8, 180, 255]);
        RgbaImage::from_pixel(16, 16, pixel).save(root.join(format!("{i:04}.png"))).unwrap();
    }
    let mut state = EditorState::for_project(temp.path().into(), root);
    state.project_zoom = crate::project_panel::LIST_MODE_ZOOM;
    let mut tree = UiTree::new();
    let [w, h] = GRID.map(|v| v as f32);
    let root = build_project_body(&mut tree, &state, w, h);
    tree.set_root(root);
    tree.compute_layout(w, h);
    let paint = UiPainter::collect(&tree);
    let clips: HashMap<_, _> = paint.viewport_clips.iter().copied().collect();
    let visible = paint.viewports.iter().filter(|v| {
        slot(v.view_id) && crate::compositor::scissor(clips.get(&v.view_id).copied().unwrap_or(v.rect), GRID).is_some()
    }).count();
    assert!(visible > 1024, "expected a dense grid, got {visible} slots");
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let surface = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("dense Project coverage"),
        size: wgpu::Extent3d { width: GRID[0], height: GRID[1], depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
    });
    let view = surface.create_view(&Default::default());
    let mut renderer = Renderer::default();
    renderer.set_project_root(temp.path());
    renderer.collect(&tree, &paint);
    renderer.anticipate(&state);
    assert!(!renderer.ahead.is_empty());
    let start = Instant::now();
    let mut full = None;
    for frame in 1..=400 {
        let tick = Instant::now();
        renderer.prepare(&gpu, surface.format(), &paint, &view, GRID);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        renderer.draw(&mut encoder, &view, super::Layer::Base);
        gpu.queue.submit([encoder.finish()]);
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let (ready, uploads, versions, bytes) = renderer.probe_counters();
        assert!(uploads <= 16 && bytes <= 48 * 1024 * 1024);
        if frame == 1 { assert_eq!(ready, 0, "cold native capture decoded synchronously"); }
        if frame % 50 == 0 || ready == visible && full.is_none() {
            eprintln!("Dense Project {GRID:?} frame={frame} ready={ready}/{visible} versions={versions} uploads={uploads} pixels={bytes} elapsed={:?}", start.elapsed());
        }
        if let Some((first, initial)) = full {
            assert_eq!(ready, visible, "a visible cell was evicted");
            assert_eq!(uploads, 0);
            if frame >= first + 24 {
                assert_eq!(versions, initial, "offscreen prefetch is cycling on a pinned cache");
                return;
            }
        } else if ready == visible {
            full = Some((frame, versions));
        }
        // Limit requests to 60 Hz even on very fast adapters. A pass over this many
        // cells takes longer than the stamp refresh interval on any test machine.
        std::thread::sleep(Duration::from_micros(16_667).saturating_sub(tick.elapsed()));
    }
    panic!("the last visible thumbnails did not settle");
}

struct Sample {
    visible: usize,
    ready: usize,
    uploads: usize,
    cpu: Duration,
    complete: Duration,
}

fn frame(state: &EditorState, renderer: &mut Renderer, gpu: &GpuDevice, target: &wgpu::TextureView) -> Sample {
    let start = Instant::now();
    let [w, h] = SIZE.map(|v| v as f32);
    let mut tree = UiTree::new();
    let root = build_project_body(&mut tree, state, w, h);
    tree.set_root(root);
    tree.compute_layout(w, h);
    let paint = UiPainter::collect(&tree);
    renderer.collect(&tree, &paint);
    renderer.prepare(gpu, target.texture().format(), &paint, target, SIZE);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    renderer.draw(&mut encoder, target, super::Layer::Base);
    gpu.queue.submit([encoder.finish()]);
    let cpu = start.elapsed();
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let complete = start.elapsed();
    let atlas = renderer.atlas.as_ref().expect("visible thumbnails");
    let visible = paint.viewports.iter().filter(|v| slot(v.view_id)).count();
    assert!(visible > 0 && visible <= 54, "unbounded visible node count {visible}");
    assert!(atlas.last_uploads <= 16, "native upload ceiling");
    let ready = atlas.draw_count();
    assert!(ready <= visible);
    Sample { visible, ready, uploads: atlas.last_uploads, cpu, complete }
}

fn settle(state: &EditorState, renderer: &mut Renderer, gpu: &GpuDevice, target: &wgpu::TextureView) -> Sample {
    let start = Instant::now();
    loop {
        let sample = frame(state, renderer, gpu, target);
        if sample.ready == sample.visible { return sample; }
        assert!(start.elapsed() < Duration::from_secs(20), "worker stalled at {}/{}", sample.ready, sample.visible);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[ignore = "explicit GPU and file system scroll probe"]
fn project_thumbnail_scroll_probe() {
    let temp = stage();
    let root = temp.path().join("assets");
    let sample_path = root.join("image_0000.png");
    let expected = [29, 117, 226, 255];
    RgbaImage::from_pixel(160, 96, Rgba(expected)).save(&sample_path).unwrap();
    for i in 1..ASSETS {
        fs::copy(&sample_path, root.join(format!("image_{i:04}.png"))).unwrap();
    }
    let mut state = EditorState::for_project(temp.path().into(), root);
    assert_eq!(state.disk_entries.len(), ASSETS);
    state.project_zoom = 64.0;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let output = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    // The actual window has no sample/readback flags. It must not enter the capture fast path.
    let surface = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("async Project scroll probe"),
        size: output.texture.size(),
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: output.format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[],
    });
    let view = surface.create_view(&Default::default());
    let mut renderer = Renderer::default();
    let start = Instant::now();
    let cold = frame(&state, &mut renderer, &gpu, &view);
    assert_eq!(cold.ready, 0, "a cold frame must not synchronously decode files");
    let shown = settle(&state, &mut renderer, &gpu, &view);
    let initial = start.elapsed();
    let mut warm = Vec::new();
    for _ in 0..48 {
        let cached = frame(&state, &mut renderer, &gpu, &view);
        assert_eq!(cached.uploads, 0);
        assert_eq!(cached.ready, shown.visible);
        warm.push(cached.cpu);
    }
    let max = state.scroll_max.get()[2];
    assert!(max > 5000.0);
    let mut cpu = Vec::new();
    let mut complete = Vec::new();
    let mut peak_uploads = 0;
    let mut peak_pixels = 0;
    for step in 1..=240 {
        state.project_scroll = max * (step as f32 / 240.0);
        let sample = frame(&state, &mut renderer, &gpu, &view);
        cpu.push(sample.cpu);
        complete.push(sample.complete);
        peak_uploads = peak_uploads.max(sample.uploads);
        peak_pixels = peak_pixels.max(renderer.cache.pixel_bytes());
        std::thread::sleep(Duration::from_millis(2));
    }
    let end = settle(&state, &mut renderer, &gpu, &view);
    assert!(peak_pixels <= 48 * 1024 * 1024);
    // Leave a page then return to verify that recently decoded CPU thumbnails outlive GPU slots.
    state.project_scroll = max - 490.0;
    settle(&state, &mut renderer, &gpu, &view);
    state.project_scroll = max;
    let before = renderer.cache.decoded_versions();
    let returned = settle(&state, &mut renderer, &gpu, &view);
    assert_eq!(renderer.cache.decoded_versions(), before, "returning to a warm page decoded again");
    assert_eq!(returned.ready, end.visible);
    // Read back the actual async atlas. No second prepare is allowed to fix a missing preview.
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    renderer.draw(&mut encoder, &output.view, super::Layer::Base);
    gpu.queue.submit([encoder.finish()]);
    let rgba = output.readback_rgba8(&gpu).unwrap();
    assert!(rgba.chunks_exact(4).filter(|p| p.iter().zip(expected).all(|(a,b)| a.abs_diff(b) <= 2)).count() > 1000);
    warm.sort_unstable();
    cpu.sort_unstable();
    complete.sort_unstable();
    eprintln!("Project probe assets={ASSETS} target={SIZE:?} visible={} cold_to_full={initial:?} warm_cpu_p95={:?} scroll_frames={} scroll_cpu_p50={:?} scroll_cpu_p95={:?} submit_and_wait_p95={:?} peak_uploads={peak_uploads} peak_cpu_pixels_bytes={peak_pixels} return_new_decodes=0",
        shown.ready, warm[45], cpu.len(), cpu[119], cpu[227], complete[227]);
}
