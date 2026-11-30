//! Uncapped, GPU-complete Player sampling for the authored BenchmarkRun scene.

use crate::{args::{BenchmarkFrames, Options}, canvas::PlayerCanvas, platformer_capture, presentation::Presentation};
use me_app::{App, Time};
use me_gpu::{GpuDevice, OffscreenCaptureTarget, wgpu};
use me_render::{ExtractedScene, Frame2dStats, FrameTarget};
use me_scene::{LayoutGroupKind, SceneName, ScrollRect, UiImage, UiLayoutGroup};
use me_ui_bridge::CanvasRuntime;
use serde_json::{Value, json};
use std::{process::Command, time::Instant};

const SIZE: [u32; 2] = [2560, 1440];
const INVENTORY_START: u32 = 240;
const INVENTORY_END: u32 = 360;

pub fn run(app: &mut App, canvas: &PlayerCanvas, presentation: &mut Presentation, gpu: &GpuDevice, options: &Options, frames: BenchmarkFrames,
    replay: impl FnOnce() -> Result<(App, PlayerCanvas, Presentation), String>,
) -> Result<(), String> {
    let png = options.capture.as_deref().ok_or("benchmark requires a PNG output")?;
    let default_report = png.with_file_name("bench-1440p.txt");
    let report_path = options.platformer_state_report.as_deref().unwrap_or(&default_report);
    if report_path == png { return Err("benchmark report and PNG require distinct output paths".into()); }
    let mut named = app.world.query::<(me_ecs::Entity, &SceneName)>();
    let inventory = ["Inventory_Panel", "Inv_Scroll", "Inv_GridContent"].map(|name| {
        named.iter(&app.world).find(|(_, item)| item.0 == name).map(|(entity, _)| entity)
    });
    let inventory_sliced = inventory[0].and_then(|entity| app.world.get::<UiImage>(entity))
        .is_some_and(|image| image.draw_mode == me_base::SpriteDrawMode::Sliced);
    let inventory_scroll = inventory[1].is_some_and(|entity| app.world.get::<ScrollRect>(entity).is_some());
    let inventory_grid = inventory[2].and_then(|entity| app.world.get::<UiLayoutGroup>(entity))
        .is_some_and(|layout| layout.enabled && matches!(layout.kind, LayoutGroupKind::Grid(_)));
    let [width, height] = SIZE;
    let target = OffscreenCaptureTarget::new(gpu, width, height);
    let mut exceptions = Vec::new();
    platformer_capture::take_script_exceptions(app, &mut exceptions);
    canvas.refresh(app);
    let layout = app.world.resource::<ExtractedScene>().pixel_perfect_layout(SIZE, gpu.device.limits().max_texture_dimension_2d)?;
    let pixel_perfect_8x = layout.is_some_and(|layout| layout.reference_resolution == [320, 180] && layout.scale == 8);
    for _ in 0..frames.warmup {
        render_step(app, canvas, presentation, gpu, &target)?;
        platformer_capture::take_script_exceptions(app, &mut exceptions);
    }
    wait_for_gpu(gpu)?;

    let mut workload = Workload::default();
    let mut frame_ms = Vec::new();
    let mut final_stats = Frame2dStats::default();
    let total_start = Instant::now();
    for index in 0..frames.samples {
        let frame_start = Instant::now();
        final_stats = render_step(app, canvas, presentation, gpu, &target)?;
        platformer_capture::take_script_exceptions(app, &mut exceptions);
        let frame = app.world.resource::<Time>().frame_count;
        if frame != u64::from(frames.warmup + index + 1) { return Err(format!("benchmark fixed step {} advanced to F{frame}", index + 1)); }
        let canvas_frame = app.world.resource::<CanvasRuntime>().frame();
        let inventory_visible = inventory[0].is_some_and(|entity| canvas_frame.node(entity).is_some());
        let inventory_content = inventory.iter().all(|id| id.is_some_and(|entity| canvas_frame.node(entity).is_some()));
        workload.record(index, frame as u32, final_stats, inventory_visible, inventory_content);
        frame_ms.push(milliseconds(frame_start));
    }
    let elapsed_ms = milliseconds(total_start);

    let rgba = target.readback_rgba8(gpu).map_err(|err| format!("read benchmark terminal frame: {err}"))?;
    let mean_luma = rgba.chunks_exact(4).map(|px| 0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2])).sum::<f64>() / f64::from(width * height);
    crate::write_png(png, &rgba, width, height)?;

    let mut final_state = platformer_capture::snapshot(app)?;
    // The public debugger freezes and replays inputs. Collect matching fixed-frame timestamps
    // in a fresh session so its copies and diagnostic submissions stay outside throughput timings.
    let (gpu_passes, timing_coverage_ok) = if gpu.caps.supports_timestamp_query {
        match profile_passes(gpu, frames, &final_state, replay) {
            Ok(report) => (report, true),
            Err(reason) => (json!({ "coverage": "incomplete", "reason": reason }), false),
        }
    } else {
        (json!({ "coverage": "unavailable", "reason": "adapter does not expose TIMESTAMP_QUERY" }), true)
    };
    final_state["script_exceptions"] = json!(exceptions);
    platformer_capture::add_render_evidence(&mut final_state, final_stats, width, height, mean_luma);
    let timing = SampleSummary::new(elapsed_ms, &frame_ms);
    let official_window = frames == (BenchmarkFrames { warmup: 120, samples: 600 });
    let throughput = timing.avg_fps >= 240.0 && timing.p50_ms <= 4.167 && timing.p95_ms <= 5.50;
    let draws_ok = (1..=8).contains(&workload.world_draws_max);
    let cache_ok = workload.steady_uploaded_chunks == 0;
    let scripts_ok = final_state["faulted_script_slots"] == 0 && exceptions.is_empty() && final_state["script_slots_started"].as_u64().is_some_and(|count| count >= 3);
    let terminal_ok = final_state["stage_cleared"] == true && mean_luma > 8.0;
    let full_workload = final_state["auto_replay"] == true && final_state["hud"]["overlay_unlit"] == true && pixel_perfect_8x
        && workload.full_draw_frames == frames.samples && workload.atlas_tilemap_frames == frames.samples
        && inventory_sliced && inventory_scroll && inventory_grid && workload.inventory_window_frames == INVENTORY_END - INVENTORY_START + 1;
    let functional = draws_ok && cache_ok && scripts_ok && terminal_ok && full_workload;
    let release = !cfg!(debug_assertions);
    let status = match (official_window, release, functional, timing_coverage_ok, gpu.caps.is_software, throughput) {
        (false, _, _, _, _, _) => "non_candidate_frame_counts",
        (_, _, false, _, _, _) => "failed_functional_or_workload",
        (_, _, _, false, _, _) => "failed_gpu_timing",
        (_, false, _, _, _, _) => "non_release_build",
        (_, _, _, _, true, _) => "software_only",
        (_, _, _, _, _, false) => "failed_hardware_throughput",
        _ => "passed",
    };
    let report = json!({
        "schema_version": 1, "scene": platformer_capture::BENCHMARK_SCENE, "release_build": release,
        "target": { "width": width, "height": height, "format": "Rgba8UnormSrgb", "vsync": false, "pixel_perfect_8x": pixel_perfect_8x },
        "device": { "adapter_name": gpu.caps.adapter_name, "backend": format!("{:?}", gpu.caps.backend), "is_software": gpu.caps.is_software,
            "supports_bindless_textures": gpu.caps.supports_bindless_textures, "supports_timestamp_query": gpu.caps.supports_timestamp_query },
        "candidate": candidate_metadata(),
        "warmup_frames": frames.warmup, "bench_frames": frames.samples, "sampling": "one fixed step, normal draw, then wait for GPU completion",
        "max_frames_in_flight": 1, "elapsed_ms": elapsed_ms, "wall_avg_ms": timing.wall_avg_ms, "avg_fps": timing.avg_fps,
        "frame_ms": frame_ms, "p50_ms": timing.p50_ms, "p95_ms": timing.p95_ms, "p99_ms": timing.p99_ms,
        "percentile_method": "median (P50), nearest rank (P95/P99)",
        "gpu_passes": gpu_passes,
        "workload": { "world_draws_max": workload.world_draws_max, "world_vertices_max": workload.world_vertices_max,
            "canvas_draws_max": workload.canvas_draws_max, "canvas_vertices_max": workload.canvas_vertices_max,
            "first_sample_tilemap_uploaded_chunks": workload.first_uploaded_chunks,
            "steady_tilemap_uploaded_chunks": workload.steady_uploaded_chunks,
            "full_draw_frames": workload.full_draw_frames, "inventory_visible_frames": workload.inventory_frames,
            "inventory_first_frame": workload.inventory_first_frame, "inventory_last_frame": workload.inventory_last_frame,
            "inventory_window_frames_with_content": workload.inventory_window_frames, "inventory_sliced": inventory_sliced,
            "inventory_scroll_rect": inventory_scroll, "inventory_grid_layout": inventory_grid, "atlas_tilemap_frames": workload.atlas_tilemap_frames },
        "terminal_state": final_state,
        "gates": { "status": status, "official_sample_window": official_window, "throughput_thresholds_met": throughput,
            "hardware_throughput_pass": (release && official_window && !gpu.caps.is_software).then_some(throughput),
            "world_draws_pass": draws_ok, "tilemap_steady_uploads_pass": cache_ok, "scripts_pass": scripts_ok,
            "terminal_state_pass": terminal_ok, "full_workload_pass": full_workload, "gpu_timing_coverage_pass": timing_coverage_ok },
    });
    platformer_capture::write_json(report_path, &report)?;
    println!("Platformer Player benchmark: {} / {:?} software={} status={status} frames={}+{} avg_fps={:.3} P50={:.3}ms P95={:.3}ms P99={:.3}ms world_draws_max={} steady_tilemap_uploads={} mean_luma={mean_luma:.3} -> {}",
        gpu.caps.adapter_name, gpu.caps.backend, gpu.caps.is_software, frames.warmup, frames.samples, timing.avg_fps, timing.p50_ms, timing.p95_ms, timing.p99_ms,
        workload.world_draws_max, workload.steady_uploaded_chunks, report_path.display());
    if official_window && (!functional || !timing_coverage_ok || (release && !gpu.caps.is_software && !throughput)) {
        return Err(format!("platformer benchmark {status}: {}", report_path.display()));
    }
    Ok(())
}

fn render_step(app: &mut App, canvas: &PlayerCanvas, presentation: &mut Presentation, gpu: &GpuDevice, target: &OffscreenCaptureTarget) -> Result<Frame2dStats, String> {
    if !canvas.tick_fixed(app) { return Err("benchmark has no active viewport".into()); }
    let stats = presentation.render_with_stats(app, gpu, FrameTarget { color: &target.view, depth: None, size: SIZE, format: target.format })?;
    wait_for_gpu(gpu)?;
    Ok(stats)
}

fn wait_for_gpu(gpu: &GpuDevice) -> Result<(), String> {
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).map(|_| ()).map_err(|err| format!("wait for benchmark GPU work: {err}"))
}

fn milliseconds(start: Instant) -> f64 { start.elapsed().as_secs_f64() * 1000.0 }

#[derive(Default)]
struct Workload {
    world_draws_max: usize,
    world_vertices_max: usize,
    canvas_draws_max: usize,
    canvas_vertices_max: usize,
    first_uploaded_chunks: usize,
    steady_uploaded_chunks: u64,
    full_draw_frames: u32,
    atlas_tilemap_frames: u32,
    inventory_frames: u32,
    inventory_first_frame: Option<u32>,
    inventory_last_frame: Option<u32>,
    inventory_window_frames: u32,
}

impl Workload {
    fn record(&mut self, index: u32, frame: u32, stats: Frame2dStats, inventory_visible: bool, inventory_content: bool) {
        self.world_draws_max = self.world_draws_max.max(stats.world.batches);
        self.world_vertices_max = self.world_vertices_max.max(stats.world.quads * 4);
        self.canvas_draws_max = self.canvas_draws_max.max(stats.overlay.batches);
        self.canvas_vertices_max = self.canvas_vertices_max.max(stats.overlay.quads * 4);
        if index == 0 { self.first_uploaded_chunks = stats.tilemap.uploaded_chunks; }
        else { self.steady_uploaded_chunks += stats.tilemap.uploaded_chunks as u64; }
        if stats.world.batches > 0 && stats.overlay.batches > 0 && stats.tilemap.quads > 0 && stats.lighting.lightmap_slices > 0 {
            self.full_draw_frames += 1;
        }
        let tile_samples = stats.tilemap.sampling;
        if tile_samples.atlas > 0 && tile_samples.source == 0 && tile_samples.source_fallback == 0 && tile_samples.missing == 0 {
            self.atlas_tilemap_frames += 1;
        }
        if inventory_visible {
            self.inventory_frames += 1;
            self.inventory_first_frame.get_or_insert(frame);
            self.inventory_last_frame = Some(frame);
        }
        if (INVENTORY_START..=INVENTORY_END).contains(&frame) && inventory_content {
            self.inventory_window_frames += 1;
        }
    }
}

struct SampleSummary { wall_avg_ms: f64, avg_fps: f64, p50_ms: f64, p95_ms: f64, p99_ms: f64 }

impl SampleSummary {
    fn new(elapsed_ms: f64, samples: &[f64]) -> Self {
        let mut sorted = samples.to_vec();
        sorted.sort_unstable_by(f64::total_cmp);
        let n = sorted.len();
        let wall_avg_ms = elapsed_ms / n as f64;
        let p50_ms = (sorted[(n - 1) / 2] + sorted[n / 2]) / 2.0;
        let percentile = |pct: usize| sorted[(n as u64 * pct as u64).div_ceil(100) as usize - 1];
        Self { wall_avg_ms, avg_fps: 1000.0 / wall_avg_ms, p50_ms, p95_ms: percentile(95), p99_ms: percentile(99) }
    }
}

fn profile_passes(gpu: &GpuDevice, frames: BenchmarkFrames, expected_terminal_state: &Value,
    replay: impl FnOnce() -> Result<(App, PlayerCanvas, Presentation), String>,
) -> Result<Value, String> {
    let (mut app, canvas, mut presentation) = replay()?;
    let result = (|| {
        let [width, height] = SIZE;
        let target = OffscreenCaptureTarget::new(gpu, width, height);
        canvas.refresh(&mut app);
        for _ in 0..frames.warmup { render_step(&mut app, &canvas, &mut presentation, gpu, &target)?; }
        let mut samples = Vec::new();
        let mut totals = [0.0; 4];
        for index in 0..frames.samples {
            if !canvas.tick_fixed(&mut app) { return Err("GPU timing replay has no active viewport".into()); }
            let frame = app.world.resource::<Time>().frame_count;
            if frame != u64::from(frames.warmup + index + 1) { return Err(format!("GPU timing replay advanced to unexpected F{frame}")); }
            let session = presentation.freeze_frame(&mut app, gpu, SIZE).map_err(|err| format!("GPU timings F{frame}: {err}"))?;
            let report = session.report();
            if report.timestamp_pool_exhausted || report.passes.iter().any(|pass| pass.gpu_time_ms.is_none()) {
                return Err(format!("GPU timings F{frame}: missing render pass timestamps"));
            }
            let pass_sum = |label| {
                let mut passes = report.passes.iter().filter(|pass| pass.pass_label == label).peekable();
                passes.peek().ok_or_else(|| format!("GPU timings F{frame}: missing {label} pass"))?;
                Ok::<f64, String>(passes.filter_map(|pass| pass.gpu_time_ms).sum())
            };
            let light = pass_sum("lightmap_2d")?;
            let world = pass_sum("world_sprites_2d")?;
            let canvas = pass_sum("canvas_overlay_2d")?;
            let total = report.total_gpu_time_ms.ok_or_else(|| format!("GPU timings F{frame}: missing total"))?;
            for (sum, value) in totals.iter_mut().zip([light, world, canvas, total]) { *sum += value; }
            samples.push(json!({ "frame": frame, "gpu_light2d_ms": light, "gpu_world2d_ms": world,
                "gpu_canvas_ms": canvas, "gpu_total_ms": total }));
        }
        if &platformer_capture::snapshot(&mut app)? != expected_terminal_state {
            return Err("GPU timing replay terminal state differs from throughput run".into());
        }
        let [light, world, canvas, total] = totals.map(|value| value / f64::from(frames.samples));
        Ok(json!({
            "coverage": "deterministic_replay_of_sample_window",
            "timestamp_period_ns": gpu.queue.get_timestamp_period(), "frames_timed": frames.samples,
            "gpu_light2d_ms": light, "gpu_world2d_ms": world, "gpu_canvas_ms": canvas, "gpu_total_ms": total,
            "averages": "arithmetic means of per-frame hardware timestamps",
            "gpu_total_definition": "sum of GPU render pass durations per frame",
            "samples": samples,
        }))
    })();
    me_script::end_play_session(&mut app.world);
    wait_for_gpu(gpu)?;
    result
}

fn candidate_metadata() -> Value {
    let git = |args: &[&str]| {
        let out = Command::new("git").args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    let commit = git(&["rev-parse", "HEAD"]);
    let clean = git(&["status", "--porcelain", "--untracked-files=normal"]).map(|status| status.is_empty());
    json!({
        "working_directory_git_commit": commit, "working_directory_git_clean": clean,
        "player_executable": std::env::current_exe().ok(),
        "host_os": std::env::consts::OS, "host_arch": std::env::consts::ARCH,
        "logical_cores": std::thread::available_parallelism().ok().map(|count| count.get()),
        "host_and_binary_details": windows_host_and_binary_details(),
    })
}

#[cfg(windows)]
fn windows_host_and_binary_details() -> Value {
    use std::os::windows::process::CommandExt;
    let Ok(executable) = std::env::current_exe() else { return Value::Null; };
    let script = r#"
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$computer = Get-CimInstance Win32_ComputerSystem
$os = Get-CimInstance Win32_OperatingSystem
$bin = Split-Path -Parent $env:ME_PLAYER_BENCH_EXE
$hashes = [ordered]@{}
foreach ($name in 'me-player.exe', 'me-editor.exe', 'me-cli.exe') {
    $path = if ($name -eq 'me-player.exe') { $env:ME_PLAYER_BENCH_EXE } else { Join-Path $bin $name }
    if (![IO.File]::Exists($path)) { $hashes[$name] = $null; continue }
    $stream = [IO.File]::OpenRead($path)
    $sha256 = [Security.Cryptography.SHA256]::Create()
    try { $hashes[$name] = [BitConverter]::ToString($sha256.ComputeHash($stream)).Replace('-', '') }
    finally { $sha256.Dispose(); $stream.Dispose() }
}
[ordered]@{
    os_version = $os.Version
    os_name = $os.Caption
    cpu_model = @(Get-CimInstance Win32_Processor | Select-Object -ExpandProperty Name)
    logical_cores = $computer.NumberOfLogicalProcessors
    memory_bytes = $computer.TotalPhysicalMemory
    sha256 = $hashes
} | ConvertTo-Json -Compress -Depth 5
"#;
    Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("ME_PLAYER_BENCH_EXE", executable).creation_flags(0x08000000).output().ok()
        .filter(|output| output.status.success()).and_then(|output| serde_json::from_slice(&output.stdout).ok()).unwrap_or(Value::Null)
}

#[cfg(not(windows))]
fn windows_host_and_binary_details() -> Value { Value::Null }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platformer_summary_uses_wall_time_and_sorted_samples() {
        let summary = SampleSummary::new(24.0, &[9.0, 1.0, 3.0, 2.0]);
        assert_eq!(summary.wall_avg_ms, 6.0);
        assert_eq!(summary.avg_fps, 1000.0 / 6.0);
        assert_eq!((summary.p50_ms, summary.p95_ms, summary.p99_ms), (2.5, 9.0, 9.0));
        let samples: Vec<_> = (1..=600).rev().map(f64::from).collect();
        let summary = SampleSummary::new(600.0, &samples);
        assert_eq!((summary.p50_ms, summary.p95_ms, summary.p99_ms), (300.5, 570.0, 594.0));
    }

    #[test]
    fn platformer_workload_keeps_first_upload_and_steady_uploads_separate() {
        let mut stats = Frame2dStats::default();
        stats.tilemap.uploaded_chunks = 4;
        let mut workload = Workload::default();
        workload.record(0, 120, stats, false, false);
        workload.record(1, INVENTORY_START, stats, true, true);
        workload.record(2, INVENTORY_END, stats, true, true);
        workload.record(3, INVENTORY_END + 1, stats, true, true);
        assert_eq!((workload.first_uploaded_chunks, workload.steady_uploaded_chunks), (4, 12));
        assert_eq!((workload.inventory_frames, workload.inventory_window_frames), (3, 2));
    }
}
