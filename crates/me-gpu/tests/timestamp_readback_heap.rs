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

fn submit_query(gpu: &GpuDevice, ring: &GpuTimestampRing, slot: usize, target: &OffscreenCaptureTarget) {
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &target.view, depth_slice: None, resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
        })],
        timestamp_writes: Some(ring.render_writes(slot, 0)),
        ..Default::default()
    }));
    ring.resolve_and_copy(&mut encoder, slot, 0, 1);
    gpu.queue.submit(Some(encoder.finish()));
}

fn harvest(gpu: &GpuDevice, ring: &mut GpuTimestampRing, mut pending: u8) -> usize {
    let mut nonzero = 0;
    let deadline = Instant::now() + Duration::from_secs(5);
    while pending != 0 {
        assert!(Instant::now() < deadline, "timestamp mapping did not complete");
        gpu.device.poll(wgpu::PollType::Poll).unwrap();
        for slot in 0..LIVE_RING_SLOTS {
            let bit = 1 << slot;
            if pending & bit == 0 { continue; }
            if let Some(mapped) = ring.try_take(slot) {
                let mapped = mapped.unwrap();
                let [ticks] = mapped.as_slice() else { panic!("unexpected timestamp pair count") };
                nonzero += usize::from(*ticks != [0; 2]);
                pending &= !bit;
            }
        }
        if pending != 0 { thread::yield_now(); }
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
            let mut pending = 0;
            for index in batch..batch + batch_size {
                let slot = index % LIVE_RING_SLOTS;
                if submitted { submit_query(&gpu, &ring, slot, &target); }
                pending |= 1 << slot;
                let measured = measure_request(&mut ring, slot, 1 + (offset + index) as u64);
                if index >= WARMUP { observations[index - WARMUP] = measured; }
            }
            let drained = harvest(&gpu, &mut ring, pending);
            if batch >= WARMUP { nonzero += drained; }
        }
        let (min_calls, min_bytes) = observations.iter().min().copied().unwrap();
        let (max_calls, max_bytes) = observations.iter().max().copied().unwrap();
        println!("timestamp_heap workload={workload} requests={SAMPLES} min_calls={min_calls} min_bytes={min_bytes} max_calls={max_calls} max_bytes={max_bytes} nonzero_results={nonzero}");
        if submitted { assert_ne!(nonzero, 0, "no GPU timestamps observed"); }
    }

    submit_query(&gpu, &ring, 0, &target);
    ring.request_readback(0, 1000, 1);
    ring.cancel(0);
    assert!(ring.try_take(0).is_none());
    submit_query(&gpu, &ring, 0, &target);
    ring.request_readback(0, 1001, 1);
    harvest(&gpu, &mut ring, 1);
    assert!(ring.try_take(0).is_none());
    println!("timestamp_heap four_slots=pass cancel_reuse=pass waits=0 polls_per_tick<=1");
    assert!(results.iter().all(|&counts| counts == (0, 0)), "map request allocated after warmup");
}
