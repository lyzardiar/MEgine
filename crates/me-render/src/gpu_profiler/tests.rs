use super::*;
use crate::pbr_pipeline::frame_debug_3d::{DebugPass, FrameDebug3d};
use me_gpu::{GpuDeviceConfig, MAX_TIMESTAMP_PASSES, OffscreenCaptureTarget};

#[derive(Default)]
struct MockTimestampBackend {
    results: [Option<Result<RawGpuTimestamps, ()>>; LIVE_RING_SLOTS],
    polls: u64,
    cancels: [u32; LIVE_RING_SLOTS],
}

impl Readbacks for MockTimestampBackend {
    fn poll(&mut self) -> bool { self.polls += 1; true }
    fn take(&mut self, index: usize) -> Option<Result<RawGpuTimestamps, ()>> { self.results[index].take() }
    fn cancel(&mut self, index: usize) { self.cancels[index] += 1; self.results[index] = None; }
}

impl MockTimestampBackend {
    fn ready(&mut self, slot: usize, pairs: &[[u64; 2]]) { self.results[slot] = Some(Ok(RawGpuTimestamps::from_pairs(pairs).unwrap())); }
}

fn record(session: &mut Session, frame: u64, period: f32, passes: u32) -> usize {
    let (index, _) = session.reserve(frame, 1, period).unwrap();
    let row = session.history.as_mut().unwrap().frame_mut(frame).unwrap();
    for pass_index in 0..passes {
        row.passes.push(GpuPassSample {
            pass_index, label: GpuPassLabel::new("forward_pbr_pass"), submit_label: "render", graph_node: None,
            category: GpuPassCategory::Opaque3D,
            timing: if pass_index < MAX_TIMESTAMP_PASSES { GpuPassTiming::Pending } else { GpuPassTiming::Truncated },
        });
    }
    index
}

fn frame(session: &Session, frame: u64) -> &ProfilerFrameSample { session.history.as_ref().unwrap().frame(frame).unwrap() }

fn report(session: &Session, frame_no: u64) -> GpuFrameReport {
    let FrameGpuState::Ready(report) = frame(session, frame_no).gpu_state else { panic!("expected Ready for frame {frame_no}"); };
    report
}

fn close_to(actual: Option<f64>, expected: f64) { assert!((actual.unwrap() - expected).abs() < 1e-10, "{actual:?} vs {expected}"); }

#[test]
fn editor_target_change_preserves_completed_and_in_flight_samples() {
    let mut live = LiveGpuProfiler::new();
    live.set_recording(true);
    let mut io = MockTimestampBackend::default();
    let game = record(&mut live.session, 10, 10.0, 1);
    let epoch = live.epoch();
    live.set_target_preserving_history(TargetViewport::Scene);
    let scene = record(&mut live.session, 11, 10.0, 1);
    io.ready(scene, &[[200_000, 300_000]]);
    live.session.harvest(11, &mut io);
    assert_eq!(frame(&live.session, 10).gpu_state, FrameGpuState::Pending);
    io.ready(game, &[[100_000, 150_000]]);
    live.session.harvest(12, &mut io);
    assert_eq!(live.epoch(), epoch);
    assert_eq!(live.frame(10).unwrap().identity.target, TargetViewport::Game);
    assert_eq!(live.frame(11).unwrap().identity.target, TargetViewport::Scene);
    close_to(report(&live.session, 10).gpu_frame_span_ms, 0.5);
    close_to(report(&live.session, 11).gpu_frame_span_ms, 1.0);
    assert_eq!(live.latest_completed_frame(), Some(11));
    assert_eq!(live.counters().late_discarded_frames, 0);

    let pending = record(&mut live.session, 12, 10.0, 1);
    live.clear();
    io.ready(pending, &[[100_000, 150_000]]);
    live.session.harvest(13, &mut io);
    assert_eq!(live.frames().count(), 0);
    assert_eq!(live.counters().late_discarded_frames, 1);
}

#[test]
fn gpu_profiler_ut01_out_of_order_returns_to_original_frame_and_polls_once() {
    let mut session = Session { recording: true, ..Default::default() };
    let mut io = MockTimestampBackend::default();
    let ten = record(&mut session, 10, 10.0, 2);
    record(&mut session, 11, 10.0, 1);
    let twelve = record(&mut session, 12, 10.0, 1);
    io.ready(twelve, &[[200_000, 300_000]]);
    session.harvest(12, &mut io);
    assert_eq!(frame(&session, 10).gpu_state, FrameGpuState::Pending);
    assert_eq!(frame(&session, 11).gpu_state, FrameGpuState::Pending);
    close_to(report(&session, 12).gpu_frame_span_ms, 1.0);
    io.ready(ten, &[[1_000, 51_000], [51_000, 151_000]]);
    session.harvest(12, &mut io);
    assert_eq!(frame(&session, 10).gpu_state, FrameGpuState::Pending);
    session.harvest(13, &mut io);
    assert_eq!(session.latest, Some(12));
    close_to(report(&session, 10).gpu_frame_span_ms, 1.5);
    close_to(frame(&session, 10).passes[0].gpu_ms(), 0.5);
    close_to(frame(&session, 10).passes[1].gpu_ms(), 1.0);
    assert_eq!((io.polls, session.counters.io.polls, session.counters.io.waits), (2, 2, 0));
}

#[test]
fn gpu_profiler_ut02_union_excludes_bubbles_and_preserves_pass_share() {
    let pairs = [[1_000, 101_000], [51_000, 201_000], [251_000, 351_000], [351_000, 401_000]];
    let report = summarize_gpu_frame(&pairs, 10.0, 4).unwrap();
    close_to(report.gpu_pass_sum_ms, 4.0);
    close_to(report.gpu_frame_span_ms, 3.5);
    close_to(report.gpu_envelope_span_ms, 4.0);
    close_to(report.gpu_bubble_ms, 0.5);
    for (pass, share) in pairs.into_iter().zip([25.0, 37.5, 25.0, 12.5]) {
        close_to(report.share_pct(pass_ms(pass, 10.0).unwrap()), share);
    }
    assert_eq!(summarize_gpu_frame(&[], 10.0, 1).unwrap().gpu_frame_span_ms, None);
    let empty = summarize_gpu_frame(&[], 10.0, 0).unwrap();
    assert_eq!(empty.gpu_frame_span_ms, Some(0.0));
    assert_eq!(empty.share_pct(0.0), None);
}

#[test]
fn gpu_profiler_ut03_window_clear_target_and_device_retirement_isolate_old_requests() {
    let mut session = Session { recording: true, ..Default::default() };
    let mut io = MockTimestampBackend::default();
    let one = record(&mut session, 1, 1.0, 1);
    for frame_no in 2..=305 {
        session.push_frame(frame_no, 1, FrameGpuState::NotSampled(GpuNotSampled::NoTargetDraw)).unwrap();
    }
    assert_eq!(session.history.as_ref().unwrap().frames().count(), 300);
    io.ready(one, &[[100, 200]]);
    session.harvest(306, &mut io);
    let first = record(&mut session, 306, 1.0, 1);
    session.clear();
    let second = record(&mut session, 307, 1.0, 1);
    session.set_target(TargetViewport::Scene);
    let live = record(&mut session, 308, 1.0, 1);
    io.ready(first, &[[100, 200]]);
    io.results[second] = Some(Err(()));
    io.ready(live, &[[1_000, 2_000]]);
    session.harvest(309, &mut io);
    assert_eq!(session.latest, Some(308));
    assert_eq!(session.counters.late_discarded_frames, 3);
    assert_eq!(session.counters.completed_gpu_frames, 1);
    assert_eq!(session.counters.aborted_readback_frames, 0);
    assert_eq!(frame(&session, 308).identity.target, TargetViewport::Scene);
    let old = record(&mut session, 309, 1.0, 1);
    session.clear(); // device replacement clears the old generation before retiring the pool
    session.abort(&mut io, Some(309));
    assert_eq!(io.cancels[old], 1);
    let (reused, request) = session.reserve(310, 2, 1.0).unwrap();
    assert_eq!(reused, old);
    assert_eq!(request.identity.device_generation, 2);
    assert_eq!(session.counters.late_discarded_frames, 4);
}

#[test]
fn gpu_profiler_ut04_four_slots_reuse_and_three_tick_stop() {
    let n = LIVE_RING_SLOTS as u64;
    let mut session = Session { recording: true, slot_trace: Some(GpuSlotTrace::new(10)), ..Default::default() };
    let mut io = MockTimestampBackend::default();
    for frame_no in 1..=n {
        assert_eq!(record(&mut session, frame_no, 1.0, 1), frame_no as usize - 1);
        let slot = frame_no as usize - 1;
        session.trace_slot_event(Some(frame_no), SlotEvent::MapRequested { slot, reservation_id: frame_no });
    }
    assert!(session.harvest(n + 1, &mut io));
    assert!(session.reserve(n + 1, 1, 1.0).is_none());
    assert_eq!(frame(&session, n + 1).gpu_state, FrameGpuState::Dropped(GpuDropReason::SlotExhausted));
    assert_eq!(session.counters.dropped_slot_exhausted_frames, 1);
    io.ready(0, &[[100, 200]]);
    session.harvest(n + 2, &mut io);
    assert_eq!(record(&mut session, n + 2, 1.0, 1), 0);
    session.set_recording(false);
    session.harvest(n + 2, &mut io);
    assert_eq!(session.grace, 3);
    session.harvest(n + 3, &mut io);
    io.ready(2, &[[100, 200]]);
    session.harvest(n + 4, &mut io);
    assert_eq!(session.counters.aborted_readback_frames, 0);
    session.harvest(n + 5, &mut io);
    session.harvest(n + 6, &mut io);
    assert_eq!(frame(&session, 3).gpu_state, FrameGpuState::Ready(report(&session, 3)));
    assert_eq!(frame(&session, n + 2).gpu_state, FrameGpuState::Dropped(GpuDropReason::ReadbackAborted));
    assert_eq!(session.counters.aborted_readback_frames, LIVE_RING_SLOTS as u64 - 1);
    let mut expected_cancels = [1u32; LIVE_RING_SLOTS];
    expected_cancels[2] = 0;
    assert_eq!(io.cancels, expected_cancels);
    assert_eq!((io.polls, session.counters.io.waits), (5, 0));

    let trace = session.slot_trace.unwrap();
    assert_eq!(trace.lost_events, 0);
    assert_eq!(trace.slot_exhaustions(), 1);
    let at = |frame_no| trace.events.iter().filter(move |row| row.host_frame == Some(frame_no)).collect::<Vec<_>>();
    let dropped = at(n + 1);
    assert_eq!(dropped.iter().map(|row| row.event).collect::<Vec<_>>(), [
        SlotEvent::BeforePoll, SlotEvent::AfterPoll { succeeded: true },
        SlotEvent::AfterHarvest { readbacks: [ReadbackObservation::NotReady; LIVE_RING_SLOTS] },
        SlotEvent::BeforeAcquire, SlotEvent::SlotExhausted,
    ]);
    assert_eq!(dropped[3].slots, dropped[4].slots);
    for (slot, request) in dropped[4].slots.iter().enumerate() {
        let request = request.unwrap();
        assert_eq!((request.reservation_id, request.frame_no, request.phase),
            (slot as u64 + 1, slot as u64 + 1, slot_trace::SlotPhase::PendingMap));
    }
    let recovered = at(n + 2);
    assert_eq!(recovered.iter().filter(|row| row.event == SlotEvent::BeforePoll).count(), 1);
    assert_eq!(recovered[2].event, SlotEvent::Reclaimed { slot: 0, reservation_id: 1, outcome: ReclaimOutcome::Ready });
    assert!(recovered[2].slots[0].is_none());
    assert_eq!(recovered[5].event, SlotEvent::Acquired { slot: 0, reservation_id: n + 1 });
    assert_eq!(recovered[5].slots[0].unwrap().phase, slot_trace::SlotPhase::Reserved);
}

#[test]
fn gpu_profiler_ut05_wrap_bad_counter_and_truncation_are_independent() {
    let pairs = [[u64::MAX - 399, 600], [400, 1_000]];
    close_to(Some(pass_ms(pairs[0], 8.0).unwrap()), 0.008);
    let wrapped = summarize_gpu_frame(&pairs, 8.0, 2).unwrap();
    close_to(wrapped.gpu_pass_sum_ms, 0.0128);
    close_to(wrapped.gpu_frame_span_ms, 0.0112);
    close_to(wrapped.gpu_envelope_span_ms, 0.0112);
    let mut session = Session::default();
    let bad = record(&mut session, 1, 8.0, 1);
    session.settle(bad, Ok(&[[5_000, 4_900]]), Some(1));
    assert_eq!(frame(&session, 1).gpu_state, FrameGpuState::Dropped(GpuDropReason::AnomalousCounterDelta));
    let truncated = record(&mut session, 2, 8.0, 130);
    session.settle(truncated, Ok(&[[1_000, 2_000]; MAX_TIMESTAMP_PASSES as usize]), Some(2));
    assert_eq!(report(&session, 2).truncated_passes, 2);
    assert_eq!(frame(&session, 2).passes[128].timing, GpuPassTiming::Truncated);
    assert_eq!(frame(&session, 2).passes[129].timing, GpuPassTiming::Truncated);
    assert_eq!((session.counters.anomalous_counter_frames, session.counters.truncated_pass_frames), (1, 1));
}

#[test]
fn gpu_profiler_all_zero_readback_drops_once_and_keeps_frame_and_statistics() {
    let mut session = Session { recording: true, target: TargetViewport::Player, ..Default::default() };
    let mut io = MockTimestampBackend::default();
    let first = record(&mut session, 1, 10.0, 6);
    let second = record(&mut session, 2, 10.0, 2);
    let identity = frame(&session, 1).identity;
    io.ready(first, &[[0, 0]; 6]);
    session.harvest(2, &mut io);
    session.harvest(2, &mut io);

    let dropped = frame(&session, 1);
    assert_eq!(dropped.identity, identity);
    assert_eq!(dropped.gpu_state, FrameGpuState::Dropped(GpuDropReason::AnomalousCounterDelta));
    assert_eq!(dropped.passes.len(), 6);
    assert!(dropped.passes.iter().all(|pass| pass.timing == GpuPassTiming::Unavailable));
    assert_eq!((io.polls, session.counters.anomalous_counter_frames, session.counters.completed_gpu_frames, session.latest), (1, 1, 0, None));
    assert_eq!(frame(&session, 2).gpu_state, FrameGpuState::Pending);

    io.ready(second, &[[0, 0], [100_000, 200_000]]);
    session.harvest(3, &mut io);
    assert_eq!(session.latest, Some(2));
    assert_eq!((session.counters.anomalous_counter_frames, session.counters.completed_gpu_frames), (1, 1));
    close_to(report(&session, 2).gpu_frame_span_ms, 1.0);
    close_to(frame(&session, 2).passes[0].gpu_ms(), 0.0);

    let history = session.history.as_ref().unwrap();
    for stats in [history.window(None), history.window(Some("forward_pbr_pass"))] {
        assert_eq!((stats.valid_count, stats.ready_count, stats.dropped_count), (1, 1, 1));
        for metric in [stats.min, stats.mean, stats.p50, stats.p95, stats.max] { close_to(metric, 1.0); }
    }

    let empty = record(&mut session, 3, 10.0, 0);
    assert_eq!(empty, first);
    session.settle(empty, Ok(&[]), Some(3));
    close_to(report(&session, 3).gpu_frame_span_ms, 0.0);
    let unsupported = record(&mut session, 4, 10.0, 1);
    session.history.as_mut().unwrap().frame_mut(4).unwrap().passes[0].timing = GpuPassTiming::UnsupportedOnBackend;
    session.settle(unsupported, Ok(&[]), Some(4));
    assert_eq!(report(&session, 4).gpu_frame_span_ms, None);
    assert_eq!(frame(&session, 4).passes[0].timing, GpuPassTiming::UnsupportedOnBackend);
    assert_eq!((session.counters.anomalous_counter_frames, session.counters.completed_gpu_frames), (1, 3));
}

#[test]
fn gpu_profiler_uniform_multi_pass_readback_drops_only_that_frame() {
    let mut session = Session { recording: true, ..Default::default() };
    let mut io = MockTimestampBackend::default();
    let first = record(&mut session, 501, 10.0, 7);
    let next = record(&mut session, 504, 10.0, 3);
    for no in [501, 504] {
        let row = session.history.as_mut().unwrap().frame_mut(no).unwrap();
        row.passes[0].timing = GpuPassTiming::UnsupportedOnBackend;
    }
    io.ready(first, &[[10_000, 10_000]; 6]);
    io.ready(next, &[[20_000, 20_000], [30_000, 130_000]]);
    session.harvest(507, &mut io);

    let dropped = frame(&session, 501);
    assert_eq!(dropped.gpu_state, FrameGpuState::Dropped(GpuDropReason::AnomalousCounterDelta));
    assert_eq!(dropped.passes[0].timing, GpuPassTiming::UnsupportedOnBackend);
    assert!(dropped.passes.iter().skip(1).all(|pass| pass.timing == GpuPassTiming::Unavailable));
    assert_eq!((session.counters.anomalous_counter_frames, session.counters.completed_gpu_frames, session.latest), (1, 1, Some(504)));
    assert_eq!(session.history.as_ref().unwrap().window(None).valid_count, 1);
    close_to(report(&session, 504).gpu_frame_span_ms, 1.0);
    let ready = frame(&session, 504);
    assert_eq!(ready.passes[0].timing, GpuPassTiming::UnsupportedOnBackend);
    assert_eq!(ready.passes[1].gpu_ms(), Some(0.0));
    assert_eq!(ready.passes[2].gpu_ms(), Some(1.0));

    let single = summarize_gpu_frame(&[[10_000, 10_000]], 10.0, 1).unwrap();
    let distinct = summarize_gpu_frame(&[[10_000, 10_000], [20_000, 20_000]], 10.0, 2).unwrap();
    assert_eq!(single.gpu_frame_span_ms, Some(0.0));
    assert_eq!(distinct.gpu_frame_span_ms, Some(0.0));
    assert_eq!(distinct.gpu_envelope_span_ms, Some(0.1));
}

#[test]
fn gpu_profiler_ut06_nearest_rank_excludes_missing_samples() {
    let mut session = Session::default();
    for i in 0..20u64 {
        let slot = record(&mut session, i + 1, 1.0, 1);
        let end = if i == 19 { 4_500_000 } else { 1_000_000 + i * 100_000 };
        session.settle(slot, Ok(&[[0, end]]), Some(i + 1));
    }
    record(&mut session, 21, 1.0, 1);
    record(&mut session, 22, 1.0, 1);
    for i in 23..=24 { session.push_frame(i, 1, FrameGpuState::Dropped(GpuDropReason::SlotExhausted)); }
    session.push_frame(25, 1, FrameGpuState::NotSampled(GpuNotSampled::FrameDebuggerCapture));
    let history = session.history.as_ref().unwrap();
    for stats in [history.window(None), history.window(Some("forward_pbr_pass"))] {
        assert_eq!((stats.valid_count, stats.ready_count, stats.dropped_count), (20, 20, 2));
        close_to(stats.drop_rate_pct, 100.0 * 2.0 / 22.0);
        close_to(stats.min, 1.0);
        close_to(stats.mean, 2.03);
        close_to(stats.p50, 1.9);
        close_to(stats.p95, 2.8);
        close_to(stats.max, 4.5);
    }
}

#[test]
fn gpu_profiler_disabled_and_missing_timestamp_feature_allocate_nothing() {
    let mut gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: true, ..Default::default() }).unwrap();
    let mut profiler = LiveGpuProfiler::new();
    assert!(profiler.begin_frame(&gpu, 1, 1, TargetViewport::Game, GpuFrameDisposition::Draw).is_none());
    profiler.set_recording(true);
    for (i, reason) in [TimestampUnavailable::DisabledByFlag, TimestampUnavailable::AdapterFeatureMissing].into_iter().enumerate() {
        std::sync::Arc::get_mut(&mut gpu).unwrap().caps.timestamp_query_disabled_by_config = i == 0;
        assert!(profiler.begin_frame(&gpu, i as u64 + 2, 1, TargetViewport::Game, GpuFrameDisposition::Draw).is_none());
        assert_eq!(profiler.timing_mode(), Some(LiveGpuTimingMode::Unsupported { reason }));
        assert_eq!(profiler.counters(), GpuProfilerCounters::default());
        assert!(!profiler.has_gpu_pool());
        assert_eq!(profiler.frames().count(), 0);
    }
}

#[test]
fn gpu_profiler_headless_render_survives_compute_restriction_and_spans_submits() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    if !gpu.caps.supports_timestamp_query {
        eprintln!("hardware timestamp path unavailable on {} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
        return;
    }
    // Empty render passes may be folded to fast clears, including both timestamps
    // landing on one tick. Measure rasterized work across both submits.
    let target = OffscreenCaptureTarget::new(&gpu, 512, 512);
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("timestamp probe"),
        source: wgpu::ShaderSource::Wgsl(r#"
            @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
                let corner = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
                return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
            }
            @fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
                return vec4<f32>(p.xy / 512.0, 0.5, 1.0);
            }
        "#.into()),
    });
    let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("timestamp probe"), layout: None,
        vertex: wgpu::VertexState {
            module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[],
        },
        primitive: Default::default(), depth_stencil: None, multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader, entry_point: Some("fs"), compilation_options: Default::default(),
            targets: &[Some(target.format.into())],
        }),
        multiview_mask: None, cache: None,
    });
    let mut profiler = LiveGpuProfiler::new();
    assert!(profiler.begin_frame(&gpu, 0, 1, TargetViewport::Player, GpuFrameDisposition::Draw).is_none());
    assert_eq!(profiler.counters(), GpuProfilerCounters::default());
    profiler.set_compute_timestamps_supported(false);
    profiler.set_measure_cpu_overhead(true);
    profiler.set_recording(true);
    // The cold device can return all-zero timestamps on its first frame. Verify recovery on the next frame.
    for frame_no in 1..=2 {
        let mut sink = profiler.begin_frame(&gpu, frame_no, 1, TargetViewport::Player, GpuFrameDisposition::Draw).unwrap();
        assert!(!sink.captures_draw_events());
        for name in ["first", "second"] {
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            sink.begin_submit(name);
            let compute_writes = sink.begin_compute_pass("particle_compute_2d");
            assert!(compute_writes.is_none());
            drop(encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("particle_compute_2d"), timestamp_writes: compute_writes }));
            let pass = DebugPass { label: "forward_pbr_pass", graph: None, color: None, color_graph_id: None, color_link_external: false, color_logical_id: None, color_camera_local: false, color_resolve_source: None, color_full_write: false, directional_colors: None, depth: None, stencil: None, sampled_lightmap: false };
            let mut draw = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                timestamp_writes: sink.begin_pass(&pass),
                ..Default::default()
            });
            draw.set_pipeline(&pipeline);
            draw.draw(0..3, 0..1);
            drop(draw);
            sink.end_submit(&mut encoder);
            gpu.queue.submit(Some(encoder.finish()));
        }
        sink.finish(&gpu);
        assert!(profiler.cpu_overhead_us().unwrap() > 0.0);
    }
    for tick in 3..150 {
        profiler.tick(&gpu, tick, 1);
        if profiler.in_flight_count() == 0 { break; }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let first = profiler.frame(1).unwrap();
    assert!(matches!(first.gpu_state, FrameGpuState::Ready(_) | FrameGpuState::Dropped(GpuDropReason::AnomalousCounterDelta)));
    let frame = profiler.frame(2).unwrap();
    let FrameGpuState::Ready(report) = frame.gpu_state else { panic!("expected timing recovery: {:?}", frame.gpu_state); };
    assert!(report.gpu_frame_span_ms.is_some_and(|ms| ms > 0.0), "span {:?}, passes {:?}", report.gpu_frame_span_ms, frame.passes);
    let rgba = target.readback_rgba8(&gpu).unwrap();
    let center = (256 * 512 + 256) * 4;
    assert!(rgba[center..center + 3].iter().all(|&value| value > 80), "triangle did not cover the center");
    for frame in [first, frame] {
        assert_eq!(frame.passes.len(), 4);
        assert_eq!(frame.passes[0].timing, GpuPassTiming::UnsupportedOnBackend);
        assert_eq!(frame.passes[2].timing, GpuPassTiming::UnsupportedOnBackend);
        if matches!(frame.gpu_state, FrameGpuState::Ready(_)) {
            assert!(frame.passes[1].gpu_ms().is_some());
            assert!(frame.passes[3].gpu_ms().is_some());
        }
    }
    let io = profiler.counters().io;
    assert_eq!((io.query_sets_created, io.buffers_created, io.query_writes_encoded, io.resolves_encoded, io.copies_encoded, io.maps_requested, io.waits),
        (LIVE_RING_SLOTS as u64, LIVE_RING_SLOTS as u64 + 1, 8, 4, 4, 2, 0));
    assert!(profiler.begin_frame(&gpu, 150, 1, TargetViewport::Player, GpuFrameDisposition::FrameDebuggerCapture).is_none());
    assert_eq!(profiler.frame(150).unwrap().gpu_state, FrameGpuState::NotSampled(GpuNotSampled::FrameDebuggerCapture));
    assert!(profiler.begin_frame(&gpu, 151, 1, TargetViewport::Player, GpuFrameDisposition::FrozenReplay).is_none());
    assert!(profiler.frame(151).is_none());
    profiler.close(&gpu);
    assert!(!profiler.has_gpu_pool());
    assert!(profiler.begin_frame(&gpu, 152, 1, TargetViewport::Player, GpuFrameDisposition::Draw).is_none());
    assert_eq!(profiler.counters().io, io);
    eprintln!("live nonblocking timestamp pool checked on {} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
}
