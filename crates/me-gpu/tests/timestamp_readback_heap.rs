//! Counts only allocations on the thread issuing a production timestamp map request.

#![cfg(not(target_arch = "wasm32"))]

use me_gpu::{GpuDevice, GpuDeviceConfig, GpuTimestampRing, LIVE_RING_SLOTS, OffscreenCaptureTarget, wgpu};
use std::{alloc::{GlobalAlloc, Layout, System}, cell::Cell, thread, time::{Duration, Instant}};

struct CountingAllocator;

thread_local! {
    static METER: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

fn record(size: usize) {
    let _ = METER.try_with(|meter| {
        if let Some((calls, bytes)) = meter.get() { meter.set(Some((calls + 1, bytes + size))); }
    });
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() { record(layout.size()); }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() { record(layout.size()); }
        ptr
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let ptr = unsafe { System.realloc(ptr, layout, size) };
        if !ptr.is_null() { record(size); }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout); }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn measure_request(ring: &mut GpuTimestampRing, slot: usize, reservation: u64) -> (usize, usize) {
    METER.with(|meter| meter.set(Some((0, 0))));
    ring.request_readback(slot, reservation, 1);
    METER.with(|meter| meter.replace(None).unwrap())
}

fn submit_queries(gpu: &GpuDevice, ring: &GpuTimestampRing, slot: usize, target: &OffscreenCaptureTarget, passes: u32) -> wgpu::SubmissionIndex {
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for pass in 0..passes {
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            timestamp_writes: Some(ring.render_writes(slot, pass)),
            ..Default::default()
        }));
    }
    ring.resolve_and_copy(&mut encoder, slot, 0, passes);
    gpu.queue.submit(Some(encoder.finish()))
}

fn harvest(gpu: &GpuDevice, ring: &mut GpuTimestampRing, mut pending: u32, expected_passes: usize) -> usize {
    let mut nonzero = 0;
    let deadline = Instant::now() + Duration::from_secs(5);
    while pending != 0 {
        assert!(Instant::now() < deadline, "timestamp mapping did not complete");
        gpu.device.poll(wgpu::PollType::Poll).unwrap();
        for slot in 0..LIVE_RING_SLOTS {
            let bit = 1u32 << slot;
            if pending & bit == 0 { continue; }
            if let Some(mapped) = ring.try_take(slot) {
                let mapped = mapped.unwrap();
                assert_eq!(mapped.as_slice().len(), expected_passes);
                nonzero += usize::from(mapped.as_slice().iter().any(|ticks| *ticks != [0; 2]));
                pending &= !bit;
            }
        }
        // Model separate host ticks so an instrumented fence stall cannot fill the trace.
        if pending != 0 { thread::sleep(Duration::from_millis(1)); }
    }
    nonzero
}

#[test]
#[ignore = "requires a native timestamp-capable GPU"]
fn timestamp_requests_do_not_allocate() {
    const WARMUP: usize = 16;
    const SAMPLES: usize = 64;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let info = gpu.adapter.get_info();
    println!("timestamp_heap adapter={:?} backend={:?}", info.name, info.backend);
    let mut ring = GpuTimestampRing::new(&gpu).expect("hardware timestamp queries required");
    let target = OffscreenCaptureTarget::new(&gpu, 16, 16);

    // Match the original idle probe, then issue four independent, measured GPU submissions.
    // The second run also covers per-submission bookkeeping while slots are in flight.
    let mut results = [(0, 0); 2 * SAMPLES];
    for (workload, batch_size) in [("idle", 1), ("submitted", LIVE_RING_SLOTS)] {
        let submitted = batch_size > 1;
        let offset = if submitted { SAMPLES } else { 0 };
        let observations = &mut results[offset..offset + SAMPLES];
        let mut nonzero = 0;
        for batch in (0..WARMUP + SAMPLES).step_by(batch_size) {
            let mut pending = 0u32;
            for index in batch..batch + batch_size {
                let slot = index % LIVE_RING_SLOTS;
                if submitted { submit_queries(&gpu, &ring, slot, &target, 1); }
                pending |= 1u32 << slot;
                let measured = measure_request(&mut ring, slot, 1 + (offset + index) as u64);
                if index >= WARMUP { observations[index - WARMUP] = measured; }
            }
            let drained = harvest(&gpu, &mut ring, pending, 1);
            if batch >= WARMUP { nonzero += drained; }
        }
        let (min_calls, min_bytes) = observations.iter().min().copied().unwrap();
        let (max_calls, max_bytes) = observations.iter().max().copied().unwrap();
        println!("timestamp_heap workload={workload} requests={SAMPLES} min_calls={min_calls} min_bytes={min_bytes} max_calls={max_calls} max_bytes={max_bytes} nonzero_results={nonzero}");
        if submitted { assert_ne!(nonzero, 0, "no GPU timestamps observed"); }
    }

    submit_queries(&gpu, &ring, 0, &target, 1);
    ring.request_readback(0, 1000, 1);
    ring.cancel(0);
    assert!(ring.try_take(0).is_none());
    submit_queries(&gpu, &ring, 0, &target, 1);
    ring.request_readback(0, 1001, 1);
    harvest(&gpu, &mut ring, 1, 1);
    assert!(ring.try_take(0).is_none());
    println!("timestamp_heap four_slots=pass cancel_reuse=pass waits=0 polls_per_tick<=1");
    assert!(results.iter().all(|&counts| counts == (0, 0)), "map request allocated after warmup");
}

#[test]
#[ignore = "requires the GP-07 native Vulkan device"]
fn gp07_readback_trace_correlates_submissions_fences_and_signals() {
    use wgpu::wgc::readback_trace::ReadbackEventKind::*;

    const PASSES: u32 = 6;
    const REQUESTS: usize = 64;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).unwrap();
    let info = gpu.adapter.get_info();
    assert_eq!(info.backend, wgpu::Backend::Vulkan);
    assert_eq!(info.name, "AMD Radeon RX 6800 XT");
    let mut ring = GpuTimestampRing::new(&gpu).expect("hardware timestamp queries required");
    let trace = ring.enable_readback_trace(16_384).expect("native readback trace");
    let target = OffscreenCaptureTarget::new(&gpu, 1280, 720);
    let mut indexes = [0; REQUESTS];
    let mut nonzero_timestamps = 0;
    for batch in (0..REQUESTS).step_by(LIVE_RING_SLOTS) {
        for (slot, index) in indexes[batch..batch + LIVE_RING_SLOTS].iter_mut().enumerate() {
            *index = submit_queries(&gpu, &ring, slot, &target, PASSES).raw_index();
            // Later unrelated work must not replace the buffer's actual submission.
            assert!(gpu.queue.submit(std::iter::empty()).raw_index() > *index);
            ring.request_readback(slot, (batch + slot + 1) as u64, PASSES);
        }
        nonzero_timestamps += harvest(&gpu, &mut ring, (1u32 << LIVE_RING_SLOTS) - 1, PASSES as usize);
    }
    assert!(nonzero_timestamps > 0, "no timestamp work was observed");

    // Cancel a pending reservation and reuse its slot. An aborted callback cannot publish.
    submit_queries(&gpu, &ring, 0, &target, PASSES);
    ring.request_readback(0, 1000, PASSES);
    ring.cancel(0);
    submit_queries(&gpu, &ring, 0, &target, PASSES);
    ring.request_readback(0, 1001, PASSES);
    harvest(&gpu, &mut ring, 1, PASSES as usize);

    // Force the already-triaged path using nonblocking polls before registration.
    let triaged_submission = submit_queries(&gpu, &ring, 0, &target, PASSES).raw_index();
    let deadline = Instant::now() + Duration::from_secs(5);
    while gpu.device.poll(wgpu::PollType::Poll).unwrap() != wgpu::PollStatus::QueueEmpty {
        assert!(Instant::now() < deadline, "GPU submission did not finish");
        thread::sleep(Duration::from_millis(1));
    }
    ring.request_readback(0, 1002, PASSES);
    harvest(&gpu, &mut ring, 1, PASSES as usize);

    let (events, dropped) = trace.snapshot();
    assert_eq!(dropped, 0, "readback evidence is incomplete");
    let triaged = events.iter().find(|event| {
        event.reservation == 1002 && event.kind == (Registered { wait_for: 0 })
    }).expect("the mapping registered after the submission left the pending queue");
    assert_eq!(triaged.submission, triaged_submission);
    assert!(triaged.fence >= triaged_submission);
    let mut inflight = 0;
    let mut completed_pending = 0;
    let mut already_triaged = 0;
    for (offset, submission) in indexes.into_iter().enumerate() {
        let reservation = (offset + 1) as u64;
        let (registered_at, registered) = events.iter().enumerate().find(|(_, event)| {
            event.reservation == reservation && matches!(event.kind, Registered { .. })
        }).expect("mapping registration");
        assert_eq!(registered.submission, submission);
        let Registered { wait_for } = registered.kind else { unreachable!() };
        assert!(wait_for == 0 || wait_for == submission);
        already_triaged += usize::from(wait_for == 0);
        let submitted_at = events[..registered_at].iter().rposition(|event| {
            event.kind == Submitted && event.buffer_id == registered.buffer_id && event.submission == submission
        }).expect("HAL submission evidence");
        let published_at = events.iter().position(|event| {
            event.reservation == reservation && event.kind == (SignalPublished { success: true })
        }).expect("mapping signal publication");
        assert!(registered_at < published_at);
        assert_eq!(events[published_at].buffer_id, registered.buffer_id);
        inflight += usize::from(events[submitted_at..published_at].iter().any(|event| event.kind == Fence && event.fence < submission));
        completed_pending += usize::from(registered.fence >= submission
            || events[registered_at..published_at].iter().any(|event| event.kind == Fence && event.fence >= submission));
    }
    assert!(inflight > 0, "no in-flight fence observation");
    assert_eq!(completed_pending, REQUESTS, "fence completion must precede publication");
    assert!(events.iter().any(|event| event.reservation == 1000 && event.kind == Retired));
    assert!(!events.iter().any(|event| event.reservation == 1000 && matches!(event.kind, SignalPublished { .. })));
    assert!(events.iter().any(|event| event.reservation == 1001 && event.kind == (SignalPublished { success: true })));
    println!("gp07_readback adapter={:?} backend={:?} driver={:?} size=1280x720 passes={PASSES} requests={REQUESTS} nonzero_timestamp_frames={nonzero_timestamps} events={} event_drops={dropped} gpu_in_flight={inflight} completed_without_signal={completed_pending} signal_published={REQUESTS} map_wait_index_zero={already_triaged} canceled_publish=0 explicit_triaged_wait_index=0",
        info.name, info.backend, info.driver_info, events.len());
}
