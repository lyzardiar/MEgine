//! Real Compute dispatch and Game render with only Compute timestamps gated.

use super::*;
use crate::gpu_profiler_ui::Frame;
use me_render::{CanvasDraw, FrameTarget, Lighting2DPreview, gpu_profiler::{
    FrameGpuState, GpuFrameDisposition, GpuPassTiming, LiveGpuTimingMode, TargetViewport,
}};
use me_render::pbr_pipeline::frame_debug_3d::FrameDebug3d;
use std::time::Duration;

const ATTEMPTS: u64 = 3;
const COMPUTE_PASS: &str = "probe_compute";
const WORKGROUPS: u32 = 64;

pub(super) fn verify(editor: &mut Probe, output: &Path) -> Result<Value> {
    checks::setup(editor, LIGHTING, false)?;
    editor.workspace(FULL, 440.0, false);
    let tree = editor.tree();
    let paint = editor.compositor.collect_ui_paint(&tree);
    let (_, _, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let (scene, _, _) = game.ok_or("GPU-UE-08 missing Game viewport for Compute restriction")?;
    let gpu = &editor.gpu;
    let target = OffscreenCaptureTarget::new(gpu, GAME[0], GAME[1]);
    let (pipeline, group) = dispatch_pipeline(gpu);
    let mut profiler = LiveGpuProfiler::new();
    profiler.set_compute_timestamps_supported(false);
    profiler.set_recording(true);
    let generation = 1;
    let mut tick = editor.state.tools.prof_frame_counter;
    let mut draws = Vec::new();
    for _ in 0..ATTEMPTS {
        let no = tick;
        tick += 1;
        let mut sink = profiler.begin_frame(gpu, no, generation, TargetViewport::Game, GpuFrameDisposition::Draw)
            .ok_or("GPU-UE-08 no Render-capable profiler sink")?;
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("probe-compute-restriction") });
        sink.begin_submit("probe-compute-restriction");
        let timestamp_writes = sink.begin_compute_pass(COMPUTE_PASS);
        require(timestamp_writes.is_none(), "GPU-UE-08 Compute produced timestamp writes")?;
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(COMPUTE_PASS), timestamp_writes });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(WORKGROUPS, 1, 1);
        }
        sink.end_submit(&mut encoder);
        gpu.queue.submit([encoder.finish()]);

        let primitives = editor.compositor.canvas.primitives(2);
        let canvas = CanvasDraw { primitives, glyph_atlas: Some(&editor.compositor.glyph_atlas) };
        let frame = FrameTarget { color: &target.view, depth: None, size: GAME, format: target.format };
        let stats = editor.compositor.scene_renderer.render_frame_with_live_gpu_timings(&scene, frame, canvas, Lighting2DPreview::Enabled, &mut sink);
        sink.finish(gpu);
        require(stats.world.quads > 0 && stats.overlay.quads > 0, format!("GPU-UE-08 frame {no}: no world or Canvas draw work"))?;
        let started = Instant::now();
        while profiler.in_flight_count() != 0 && started.elapsed() < Duration::from_secs(5) {
            profiler.tick(gpu, tick, generation);
            tick += 1;
            if profiler.in_flight_count() != 0 { std::thread::sleep(Duration::from_millis(1)); }
        }
        let in_flight = profiler.in_flight_count();
        // Verification readback is separate from the timestamp ring and its poll budget.
        // Retire this target before submitting another probe frame.
        let rendered = if in_flight == 0 {
            let pixels = target.readback_rgba8(gpu)?;
            pixels.chunks_exact(4).any(|pixel| pixel != &pixels[..4])
        } else { false };
        draws.push(json!({"frame_no": no, "compute_workgroups": WORKGROUPS, "world_quads": stats.world.quads,
            "canvas_quads": stats.overlay.quads, "active_lights": stats.lighting.active_lights, "in_flight": in_flight,
            "drain_ms": started.elapsed().as_secs_f64() * 1000.0, "render_pixels_nonuniform": rendered}));
        if in_flight != 0 { break; }
    }
    let report = checks::evidence(&profiler);
    let mut previous = std::mem::replace(&mut editor.state.tools.live_gpu_profiler, profiler);
    previous.close(gpu);
    editor.state.tools.gpu_profiler.clear();
    crate::gpu_profiler_host::sync(&mut editor.state.tools, gpu);
    let profiler = editor.profiler();
    let view = &editor.state.tools.gpu_profiler;
    let ready = view.frames.values().filter(|frame| matches!(frame.data, Frame::Ready(_))).count();
    let dropped = view.frames.iter().filter_map(|(frame, state)| match &state.data {
        Frame::Dropped(reason) => Some(json!({"frame_no": frame, "reason": reason})),
        _ => None,
    }).collect::<Vec<_>>();
    let mut detail = json!({"attempts": ATTEMPTS, "editor_ready": ready, "editor_dropped": dropped,
        "in_flight": profiler.in_flight_count(), "draws": draws, "report": report});
    let path = output.join("gpu-ue-08-compute.json");
    fs::write(&path, serde_json::to_vec_pretty(&detail)?)?;
    require(profiler.in_flight_count() == 0 && ready as u64 == ATTEMPTS && view.frames.len() as u64 == ATTEMPTS
        && profiler.frames().count() as u64 == ATTEMPTS,
        format!("GPU-UE-08 expected {ATTEMPTS} drained Render Ready frames; got {ready}; gpu-ue-08-compute.json"))?;
    require(profiler.counters().late_discarded_frames == 0, "GPU-UE-08 discarded a readback after its frame identity expired; gpu-ue-08-compute.json")?;
    require(matches!(profiler.timing_mode(), Some(LiveGpuTimingMode::Hardware { supports_compute_timestamps: false, .. })),
        "GPU-UE-08 Render hardware mode was lost")?;
    require(draws.len() as u64 == ATTEMPTS && draws.iter().all(|draw| draw["render_pixels_nonuniform"] == true),
        "GPU-UE-08 offscreen Game color contains no visible draw work")?;
    let mut render_passes = 0;
    let mut render_ticks = std::collections::HashSet::new();
    for row in profiler.frames() {
        let id = row.identity;
        let no = id.frame_no;
        require(id.session_epoch == profiler.epoch() && id.device_generation == generation && id.target == TargetViewport::Game
            && draws.iter().any(|draw| draw["frame_no"].as_u64() == Some(no)) && matches!(view.frame(no), Some(Frame::Ready(_))),
            format!("GPU-UE-08 frame {no}: raw Ready identity did not match the current draw and Editor row; gpu-ue-08-compute.json"))?;
        let computes = row.passes.iter().filter(|pass| pass.label.as_str() == COMPUTE_PASS).collect::<Vec<_>>();
        require(computes.len() == 1 && computes[0].timing == GpuPassTiming::UnsupportedOnBackend && computes[0].gpu_ms().is_none(),
            format!("GPU-UE-08 frame {no}: Compute was not N/A"))?;
        render_passes += row.passes.len() as u64 - 1;
        require(matches!(row.gpu_state, FrameGpuState::Ready(timing) if timing.gpu_frame_span_ms.is_some_and(|ms| ms.is_finite() && ms > 0.0)),
            format!("GPU-UE-08 frame {no}: Ready Render span is not positive"))?;
        let ticks = row.passes.iter().find_map(|pass| match pass.timing {
            GpuPassTiming::Measured { start_tick, end_tick, gpu_ms }
                if pass.label.as_str() == "world_sprites_2d" && start_tick != end_tick && gpu_ms > 0.0 => Some((start_tick, end_tick)),
            _ => None,
        }).ok_or_else(|| format!("GPU-UE-08 frame {no}: no positive world Render work"))?;
        require(render_ticks.insert(ticks), format!("GPU-UE-08 frame {no}: repeated world Render timestamp pair {ticks:?}"))?;
    }
    let io = profiler.counters().io;
    require(io.query_writes_encoded == render_passes * 2 && io.maps_requested == ATTEMPTS && io.waits == 0,
        "GPU-UE-08 query writes must belong to Render only; one nonblocking readback per frame")?;
    editor.click("ProfDetailTab_Gpu")?;
    let tree = editor.tree();
    require(label_contains(&tree, "probe_compute · Unsupported on Backend") && label_contains(&tree, "world_sprites_2d"),
        "GPU-UE-08 GPU table did not show the Compute badge and world Render row")?;
    detail["unique_world_render_pairs"] = json!(render_ticks.len());
    detail["compute_query_writes"] = json!(0);
    detail["ui_compute_na_and_render"] = json!(true);
    fs::write(path, serde_json::to_vec_pretty(&detail)?)?;
    Ok(detail)
}

fn dispatch_pipeline(gpu: &GpuDevice) -> (wgpu::ComputePipeline, wgpu::BindGroup) {
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(COMPUTE_PASS),
        source: wgpu::ShaderSource::Wgsl(r"
            @group(0) @binding(0) var<storage, read_write> result: array<u32>;
            @compute @workgroup_size(64)
            fn main(@builtin(global_invocation_id) id: vec3<u32>) {
                result[id.x] = id.x ^ 0xDEADBEEFu;
            }
        ".into()) });
    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(COMPUTE_PASS), layout: None, module: &shader, entry_point: Some("main"),
        compilation_options: Default::default(), cache: None,
    });
    let result = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe-compute-output"), size: u64::from(WORKGROUPS) * 64 * 4,
        usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false,
    });
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(COMPUTE_PASS), layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: result.as_entire_binding() }],
    });
    (pipeline, group)
}
