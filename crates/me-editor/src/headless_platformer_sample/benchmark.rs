use super::*;
use me_render::frame_debugger::{FrameDebugCaptureInput, FrameDebugTarget};
use std::{process::Command, time::Instant};

const SIZE: [u32; 2] = [2560, 1440];
const WARMUP: u64 = 120;
const SAMPLES: u64 = 600;
const INVENTORY: std::ops::RangeInclusive<u64> = 240..=360;

pub(super) fn run(editor: &mut Editor, output: &Path) -> Result {
    require(!cfg!(debug_assertions), "--bench-1440p requires the Release Editor")?;
    editor.open(BENCH)?;
    let edit = editor.snapshot();
    let hero = editor.entity("Hero")?;
    editor.state.select_entity(Some(hero), &editor.app);
    editor.play(SIZE)?;
    let inventory = [editor.entity("Inventory_Panel")?, editor.entity("Inv_Scroll")?, editor.entity("Inv_GridContent")?];
    let mut last = editor.render()?;
    let camera = editor.camera()?;
    let pixel_perfect_8x = camera.visible_rect == [0, 0, SIZE[0], SIZE[1]]
        && camera.entity.and_then(|id| editor.app.world.get::<me_render::Camera3D>(id)).and_then(|camera| camera.pixel_perfect_2d)
            .is_some_and(|camera| camera.reference_resolution == [320, 180] && camera.assets_pixels_per_unit == 16);
    for _ in 0..WARMUP { editor.step()?; wait(&editor.gpu)?; }

    let mut workload = Workload::default();
    let mut frame_ms = Vec::with_capacity(SAMPLES as usize);
    let start = Instant::now();
    for frame in WARMUP + 1..=WARMUP + SAMPLES {
        let frame_start = Instant::now();
        last = editor.step()?;
        wait(&editor.gpu)?;
        frame_ms.push(ms(frame_start));
        if editor.frame() != frame { return Err(format!("expected benchmark F{frame}, got F{}", editor.frame()).into()); }
        let layout = editor.canvas().frame();
        workload.record(frame, last, inventory.map(|id| layout.node(id).is_some()));
    }
    let elapsed_ms = ms(start);
    let image = editor.pixels()?;
    let mean_luma = report::mean_luma(&image);
    image.save(output.join("editor-1440p-final.png"))?;
    let terminal = report::snapshot(editor)?;
    let stop = editor.stop(&edit, [0, 0], hero);
    let (gpu_passes, timing_ok) = if editor.gpu.caps.supports_timestamp_query {
        match profile(editor, &edit, &terminal) {
            Ok(profile) => (profile, true),
            Err(error) => (json!({"coverage": "incomplete", "reason": error.to_string()}), false),
        }
    } else {
        (json!({"coverage": "unavailable", "reason": "adapter does not expose TIMESTAMP_QUERY"}), true)
    };
    let mut terminal = terminal;
    terminal["render"] = report::render_evidence(last, SIZE, mean_luma);
    let [p50, p95, p99] = percentiles(&frame_ms);
    let wall_avg_ms = elapsed_ms / SAMPLES as f64;
    let fps = 1000.0 / wall_avg_ms;
    let throughput = fps >= 240.0 && p50 <= 4.167 && p95 <= 6.0;
    let draws = (1..=8).contains(&workload.world_draws_max);
    let cache = workload.steady_uploads == 0;
    let scripts = terminal["faulted_script_slots"] == 0 && terminal["script_slots_started"] == 3
        && terminal["script_exceptions"].as_array().is_some_and(Vec::is_empty);
    let terminal_ok = terminal["stage_cleared"] == true && mean_luma > 8.0;
    let full_workload = pixel_perfect_8x && workload.full_draw_frames == SAMPLES && workload.atlas_tilemap_frames == SAMPLES
        && workload.inventory_frames.iter().copied().eq((126..135).chain(INVENTORY)) && workload.inventory_window_frames == 121
        && terminal["auto_replay"] == true;
    let functional = draws && cache && scripts && terminal_ok && full_workload && timing_ok && stop.is_ok();
    let caps = &editor.gpu.caps;
    let status = match (functional, caps.is_software, throughput) {
        (false, _, _) => "failed_functional_or_workload",
        (_, true, _) => "software_only",
        (_, _, false) => "failed_hardware_throughput",
        _ => "passed",
    };
    let path = output.join("bench-1440p.txt");
    report::write(&path, &json!({
        "schema_version": 1, "host": "editor", "scene": BENCH.trim_start_matches("assets/"), "project_scene": BENCH, "release_build": true,
        "target": {"width": SIZE[0], "height": SIZE[1], "format": "Rgba8UnormSrgb", "vsync": false, "pixel_perfect_8x": pixel_perfect_8x},
        "device": {"adapter_name": caps.adapter_name, "backend": format!("{:?}", caps.backend), "is_software": caps.is_software,
            "supports_bindless_textures": caps.supports_bindless_textures, "supports_timestamp_query": caps.supports_timestamp_query},
        "candidate": candidate_metadata(), "warmup_frames": WARMUP, "bench_frames": SAMPLES,
        "sampling": "one fixed step, Editor Game layout and draw, then wait for GPU completion", "max_frames_in_flight": 1,
        "elapsed_ms": elapsed_ms, "wall_avg_ms": wall_avg_ms, "avg_fps": fps, "frame_ms": frame_ms, "p50_ms": p50, "p95_ms": p95, "p99_ms": p99,
        "percentile_method": "median (P50), nearest rank (P95/P99)", "gpu_passes": gpu_passes,
        "workload": {"world_draws_max": workload.world_draws_max, "world_vertices_max": workload.world_vertices_max,
            "canvas_draws_max": workload.canvas_draws_max, "canvas_vertices_max": workload.canvas_vertices_max,
            "first_sample_tilemap_uploaded_chunks": workload.first_uploads, "steady_tilemap_uploaded_chunks": workload.steady_uploads,
            "full_draw_frames": workload.full_draw_frames, "atlas_tilemap_frames": workload.atlas_tilemap_frames,
            "inventory_visible_frames": workload.inventory_frames.len(), "inventory_first_frame": workload.inventory_frames.first(),
            "inventory_last_frame": workload.inventory_frames.last(), "inventory_window_frames_with_content": workload.inventory_window_frames},
        "terminal_state": terminal,
        "thresholds": {"avg_fps_min": 240.0, "p50_ms_max": 4.167, "p95_ms_max": 6.0, "world_draws_max": 8,
            "steady_tilemap_uploaded_chunks": 0, "terminal_mean_luma_gt": 8.0, "faulted_script_slots": 0},
        "gates": {"status": status, "official_sample_window": true, "throughput_thresholds_met": throughput,
            "hardware_throughput_pass": (!caps.is_software).then_some(throughput), "world_draws_pass": draws, "tilemap_steady_uploads_pass": cache,
            "scripts_pass": scripts, "terminal_state_pass": terminal_ok, "full_workload_pass": full_workload, "gpu_timing_coverage_pass": timing_ok,
            "stop_restore_pass": stop.is_ok(), "stop_error": stop.err().map(|error| error.to_string())},
    }))?;
    println!("Platformer Editor 1440p: {status} software={} fps={fps:.3} P50={p50:.3}ms P95={p95:.3}ms P99={p99:.3}ms -> {}",
        caps.is_software, path.display());
    require(functional && (caps.is_software || throughput), format!("Editor benchmark {status}: {}", path.display()))
}

#[derive(Default)]
struct Workload {
    world_draws_max: usize,
    world_vertices_max: usize,
    canvas_draws_max: usize,
    canvas_vertices_max: usize,
    first_uploads: usize,
    steady_uploads: usize,
    full_draw_frames: u64,
    atlas_tilemap_frames: u64,
    inventory_frames: Vec<u64>,
    inventory_window_frames: u64,
}

impl Workload {
    fn record(&mut self, frame: u64, stats: Frame2dStats, [inventory, scroll, grid]: [bool; 3]) {
        self.world_draws_max = self.world_draws_max.max(stats.world.batches);
        self.world_vertices_max = self.world_vertices_max.max(stats.world.quads * 4);
        self.canvas_draws_max = self.canvas_draws_max.max(stats.overlay.batches);
        self.canvas_vertices_max = self.canvas_vertices_max.max(stats.overlay.quads * 4);
        if frame == WARMUP + 1 { self.first_uploads = stats.tilemap.uploaded_chunks; }
        else { self.steady_uploads += stats.tilemap.uploaded_chunks; }
        self.full_draw_frames += u64::from(stats.world.batches > 0 && stats.overlay.batches > 0 && stats.lighting.lightmap_slices > 0
            && stats.tilemap.quads > 0 && stats.world.quads > stats.tilemap.quads);
        let tiles = stats.tilemap.sampling;
        self.atlas_tilemap_frames += u64::from(tiles.atlas > 0 && tiles.source == 0 && tiles.source_fallback == 0 && tiles.missing == 0);
        if inventory {
            self.inventory_frames.push(frame);
            self.inventory_window_frames += u64::from(INVENTORY.contains(&frame) && scroll && grid);
        }
    }
}

fn profile(editor: &mut Editor, edit: &SceneAsset, terminal: &Value) -> Result<Value> {
    // The public Frame Debugger instruments GPU passes and replays its final preview.
    // Replay the fixed simulation separately to keep those submissions out of throughput.
    editor.open(BENCH)?;
    let hero = editor.entity("Hero")?;
    editor.state.select_entity(Some(hero), &editor.app);
    editor.play(SIZE)?;
    let result = (|| -> Result<Value> {
        for _ in 0..WARMUP { editor.step()?; wait(&editor.gpu)?; }
        let mut sums = [0.0; 4];
        let mut samples = Vec::with_capacity(SAMPLES as usize);
        for frame in WARMUP + 1..=WARMUP + SAMPLES {
            editor.advance()?;
            require(editor.frame() == frame, format!("GPU profile advanced to F{} instead of F{frame}", editor.frame()))?;
            let scene = editor.prepare_game()?;
            let canvas = CanvasDraw { primitives: editor.compositor.canvas.primitives(2), glyph_atlas: Some(&editor.compositor.glyph_atlas) };
            let session = editor.compositor.scene_renderer.capture_frame_debug(FrameDebugCaptureInput {
                target: FrameDebugTarget::GameView, size: SIZE, format: editor.target.format, scene: &scene, canvas, overlay: None,
            }, None)?;
            let report = session.report();
            require(!report.timestamp_pool_exhausted && report.passes.iter().all(|pass| pass.gpu_time_ms.is_some()), format!("F{frame}: incomplete GPU timestamps"))?;
            let pass_ms = |label| -> Result<f64> {
                let mut durations = report.passes.iter().filter(|pass| pass.pass_label == label).filter_map(|pass| pass.gpu_time_ms);
                let first = durations.next().ok_or_else(|| format!("F{frame}: missing GPU timestamp for {label}"))?;
                Ok(first + durations.sum::<f64>())
            };
            let [light, world, canvas, total] = [pass_ms("lightmap_2d")?, pass_ms("world_sprites_2d")?, pass_ms("canvas_overlay_2d")?,
                report.total_gpu_time_ms.ok_or_else(|| format!("F{frame}: missing total GPU render-pass time"))?];
            for (sum, value) in sums.iter_mut().zip([light, world, canvas, total]) { *sum += value; }
            samples.push(json!({"frame": frame, "gpu_light2d_ms": light, "gpu_world2d_ms": world, "gpu_canvas_ms": canvas, "gpu_total_ms": total}));
        }
        require(report::snapshot(editor)? == *terminal, "GPU profile replay did not reproduce the sample window terminal state")?;
        let [light, world, canvas, total] = sums.map(|sum| sum / SAMPLES as f64);
        Ok(json!({"coverage": "deterministic_replay_of_sample_window", "frames_timed": SAMPLES, "timestamp_period_ns": editor.gpu.queue.get_timestamp_period(),
            "gpu_light2d_ms": light, "gpu_world2d_ms": world, "gpu_canvas_ms": canvas, "gpu_total_ms": total,
            "averages": "arithmetic means of per-frame hardware timestamps",
            "gpu_total_definition": "sum of GPU render pass durations per frame", "samples": samples}))
    })();
    let stop = editor.stop(edit, [0, 0], hero);
    wait(&editor.gpu)?;
    stop?;
    result
}

fn wait(gpu: &GpuDevice) -> Result {
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    Ok(())
}

fn ms(start: Instant) -> f64 { start.elapsed().as_secs_f64() * 1000.0 }

fn percentiles(frame_ms: &[f64]) -> [f64; 3] {
    let mut sorted = frame_ms.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    [(sorted[(n - 1) / 2] + sorted[n / 2]) * 0.5, sorted[(95 * n).div_ceil(100) - 1], sorted[(99 * n).div_ceil(100) - 1]]
}

fn candidate_metadata() -> Value {
    let git = |args: &[&str]| {
        let output = Command::new("git").args(args).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    json!({
        "working_directory_git_commit": git(&["rev-parse", "HEAD"]),
        "working_directory_git_clean": git(&["status", "--porcelain", "--untracked-files=normal"]).map(|status| status.is_empty()),
        "editor_executable": std::env::current_exe().ok(), "host_os": std::env::consts::OS, "host_arch": std::env::consts::ARCH,
        "logical_cores": std::thread::available_parallelism().ok().map(|count| count.get()), "host_and_binary_details": windows_metadata(),
    })
}

#[cfg(windows)]
fn windows_metadata() -> Value {
    use std::os::windows::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else { return Value::Null; };
    let script = r#"
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$computer = Get-CimInstance Win32_ComputerSystem
$os = Get-CimInstance Win32_OperatingSystem
$bin = Split-Path -Parent $env:ME_EDITOR_BENCH_EXE
$hashes = [ordered]@{}
foreach ($name in 'me-editor.exe','me-player.exe','me-cli.exe') {
    $path = if ($name -eq 'me-editor.exe') { $env:ME_EDITOR_BENCH_EXE } else { Join-Path $bin $name }
    if (![IO.File]::Exists($path)) { $hashes[$name] = $null; continue }
    $stream = [IO.File]::OpenRead($path)
    $sha256 = [Security.Cryptography.SHA256]::Create()
    try { $hashes[$name] = [BitConverter]::ToString($sha256.ComputeHash($stream)).Replace('-', '') }
    finally { $sha256.Dispose(); $stream.Dispose() }
}
[ordered]@{
    os_name = $os.Caption
    os_version = $os.Version
    cpu_model = @(Get-CimInstance Win32_Processor | Select-Object -ExpandProperty Name)
    logical_cores = $computer.NumberOfLogicalProcessors
    memory_bytes = $computer.TotalPhysicalMemory
    sha256 = $hashes
} | ConvertTo-Json -Compress -Depth 5
"#;
    Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("ME_EDITOR_BENCH_EXE", exe).creation_flags(0x08000000).output().ok().filter(|output| output.status.success())
        .and_then(|output| serde_json::from_slice(&output.stdout).ok()).unwrap_or(Value::Null)
}

#[cfg(not(windows))]
fn windows_metadata() -> Value { Value::Null }
