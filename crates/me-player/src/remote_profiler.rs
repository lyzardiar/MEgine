//! Optional TCP server streaming live Player Profiler samples to `me-editor`.

use me_base::remote_profiler::{
    PacketReader, REMOTE_PROFILER_PROTOCOL_VERSION, RemoteGpuFrame, RemoteGpuPass, RemoteGpuReady,
    RemoteMemorySample, RemoteProfilerControl, RemoteProfilerCounters, RemoteProfilerFrame,
    RemoteProfilerHello, RemoteProfilerMessage, write_packet,
};
use me_gpu::GpuDevice;
use me_render::gpu_profiler::{
    FrameGpuState, GpuDropReason, GpuNotSampled, GpuPassCategory, GpuPassTiming,
    ProfilerFrameSample,
};
use std::collections::VecDeque;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const FRAME_CHANNEL_CAPACITY: usize = 8;
const MAX_PENDING_GPU_FRAMES: usize = 8;
const MEMORY_SAMPLE_INTERVAL: Duration = Duration::from_millis(250);

struct ServerState {
    shutdown: AtomicBool,
    connected: AtomicBool,
    recording: AtomicBool,
    session_id: AtomicU64,
}

/// Non-blocking single-client TCP server emitting `Hello` and frame snapshots.
///
/// When no client is connected or recording is paused, `is_active()` returns `false`
/// so the Player render loop pays zero sampling overhead.
pub(crate) struct RemoteProfilerServer {
    local_addr: SocketAddr,
    state: Arc<ServerState>,
    tx: SyncSender<RemoteProfilerFrame>,
    thread: Option<JoinHandle<()>>,
}

impl RemoteProfilerServer {
    /// Bind a non-blocking TCP listener at `addr` (supports `"127.0.0.1:0"`).
    pub(crate) fn bind(addr: &str, hello: RemoteProfilerHello) -> std::io::Result<Self> {
        let listener = TcpListener::bind(addr)?;
        listener.set_nonblocking(true)?;
        let local_addr = listener.local_addr()?;
        let state = Arc::new(ServerState {
            shutdown: AtomicBool::new(false),
            connected: AtomicBool::new(false),
            recording: AtomicBool::new(false),
            session_id: AtomicU64::new(0),
        });
        let (tx, rx) = mpsc::sync_channel(FRAME_CHANNEL_CAPACITY);
        let thread_state = Arc::clone(&state);
        let thread = thread::Builder::new()
            .name("me-player-profiler".into())
            .spawn(move || server_loop(listener, hello, thread_state, rx))?;
        Ok(Self { local_addr, state, tx, thread: Some(thread) })
    }

    pub(crate) fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub(crate) fn is_connected(&self) -> bool {
        self.state.connected.load(Ordering::Acquire)
    }

    /// True only while a client is connected and recording is enabled.
    pub(crate) fn is_active(&self) -> bool {
        self.is_connected() && self.state.recording.load(Ordering::Acquire)
    }

    pub(crate) fn session_id(&self) -> u64 {
        self.state.session_id.load(Ordering::Acquire)
    }

    /// Enqueue a frame snapshot without blocking the render thread.
    /// Drops the new frame when the bounded queue is full.
    pub(crate) fn try_send_frame(&self, frame: RemoteProfilerFrame) {
        if self.is_active() {
            let _ = self.tx.try_send(frame);
        }
    }
}

impl Drop for RemoteProfilerServer {
    fn drop(&mut self) {
        self.state.shutdown.store(true, Ordering::Release);
        self.state.recording.store(false, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

fn server_loop(
    listener: TcpListener,
    hello: RemoteProfilerHello,
    state: Arc<ServerState>,
    rx: Receiver<RemoteProfilerFrame>,
) {
    while !state.shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                serve_client(stream, &hello, &state, &rx);
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

fn serve_client(
    mut stream: TcpStream,
    hello: &RemoteProfilerHello,
    state: &ServerState,
    rx: &Receiver<RemoteProfilerFrame>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));

    while rx.try_recv().is_ok() {}
    if write_packet(&mut stream, &RemoteProfilerMessage::Hello(hello.clone())).is_err() {
        return;
    }
    let _ = stream.set_nonblocking(true);
    state.session_id.fetch_add(1, Ordering::Release);
    state.recording.store(true, Ordering::Release);
    state.connected.store(true, Ordering::Release);

    let mut reader = PacketReader::new();
    while !state.shutdown.load(Ordering::Acquire) {
        let mut did_work = false;
        let mut sent = 0usize;
        while sent < FRAME_CHANNEL_CAPACITY {
            match rx.try_recv() {
                Ok(frame) => {
                    did_work = true;
                    sent += 1;
                    if write_packet_nonblocking(&mut stream, &RemoteProfilerMessage::Frame(frame)).is_err() {
                        state.connected.store(false, Ordering::Release);
                        state.recording.store(false, Ordering::Release);
                        return;
                    }
                }
                Err(_) => break,
            }
        }

        loop {
            match reader.try_read_packet::<RemoteProfilerControl, _>(&mut stream) {
                Ok(Some(RemoteProfilerControl::SetRecording(on))) => {
                    state.recording.store(on, Ordering::Release);
                    did_work = true;
                }
                Ok(Some(RemoteProfilerControl::Ping)) => {
                    did_work = true;
                }
                Ok(None) => break,
                Err(_) => {
                    state.connected.store(false, Ordering::Release);
                    state.recording.store(false, Ordering::Release);
                    return;
                }
            }
        }

        if !did_work {
            thread::sleep(Duration::from_millis(2));
        }
    }

    state.connected.store(false, Ordering::Release);
    state.recording.store(false, Ordering::Release);
}

fn write_packet_nonblocking(stream: &mut TcpStream, msg: &RemoteProfilerMessage) -> Result<(), ()> {
    struct RetryWriter<'a> {
        stream: &'a mut TcpStream,
        deadline: Instant,
    }
    impl std::io::Write for RetryWriter<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            loop {
                match self.stream.write(buf) {
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        if Instant::now() >= self.deadline {
                            return Err(err);
                        }
                        thread::sleep(Duration::from_millis(1));
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                    other => return other,
                }
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut writer = RetryWriter { stream, deadline: Instant::now() + Duration::from_millis(250) };
    write_packet(&mut writer, msg).map_err(|_| ())
}

/// Build the `Hello` handshake metadata from the active `GpuDevice`.
pub(crate) fn make_hello(gpu: &GpuDevice, target_name: &str) -> RemoteProfilerHello {
    RemoteProfilerHello {
        protocol_version: REMOTE_PROFILER_PROTOCOL_VERSION,
        target_name: target_name.to_owned(),
        adapter_name: gpu.caps.adapter_name.clone(),
        backend_name: format!("{:?}", gpu.caps.backend),
        gpu_timestamps_enabled: gpu.caps.supports_timestamp_query
            && !gpu.caps.timestamp_query_disabled_by_config,
    }
}

/// Collect per-frame scene/render counters from the live Player world.
pub(crate) fn collect_counters(app: &me_app::App, draw_items: u32, mesh_bytes: u64) -> RemoteProfilerCounters {
    RemoteProfilerCounters {
        draw_items,
        mesh_bytes,
        entities: app.world.entities().len(),
        rigid_bodies_3d: app
            .world
            .get_resource::<me_physics::PhysicsWorld3D>()
            .and_then(|physics| u32::try_from(physics.rigid_body_set.len()).ok()),
    }
}

/// Throttles memory snapshots to at most 4 Hz (250 ms interval).
#[derive(Default)]
pub(crate) struct ThrottledMemorySampler {
    last_sampled: Option<Instant>,
}

impl ThrottledMemorySampler {
    pub(crate) fn maybe_sample(
        &mut self,
        app: &me_app::App,
        renderer: &me_render::SceneRenderer,
        now: Instant,
    ) -> Option<RemoteMemorySample> {
        if self.last_sampled.is_some_and(|prev| now.saturating_duration_since(prev) < MEMORY_SAMPLE_INTERVAL) {
            return None;
        }
        self.last_sampled = Some(now);
        let mesh_bytes = renderer.all_meshes().iter().map(|mesh| mesh.vram_bytes).sum();
        let sprite = renderer.sprite_memory_stats();
        let (rt_bytes, rt_active, rt_reserved) = renderer.render_texture_pool_memory();
        let audio = app.world.get_non_send::<me_audio::AudioEngine>().map(me_audio::AudioEngine::stats);
        let (quickjs_runtimes, quickjs_allocated_bytes, quickjs_peak_bytes, quickjs_objects) = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                app.world
                    .get_non_send::<me_script::ScriptHost>()
                    .map(|host| {
                        let s = host.sample_quickjs_memory(now);
                        (s.runtime_count as u64, s.allocated_bytes, s.peak_allocated_bytes, s.object_count)
                    })
                    .unwrap_or((0, 0, 0, 0))
            }
            #[cfg(target_arch = "wasm32")]
            {
                (0, 0, 0, 0)
            }
        };
        Some(RemoteMemorySample {
            mesh_bytes,
            sprite_known_bytes: sprite.known_payload_bytes,
            sprite_slots: sprite.resident_slots as u64,
            rt_bytes,
            rt_active: rt_active as u64,
            rt_reserved: rt_reserved as u64,
            audio_pcm_bytes: audio.map_or(0, |s| s.cached_bytes as u64),
            audio_compressed_bytes: audio.map_or(0, |s| s.compressed_cached_bytes as u64),
            audio_ring_bytes: audio.map_or(0, |s| s.stream_ring_allocated_bytes as u64),
            quickjs_runtimes,
            quickjs_allocated_bytes,
            quickjs_peak_bytes,
            quickjs_objects,
        })
    }

    pub(crate) fn reset(&mut self) {
        self.last_sampled = None;
    }
}

/// Holds frames waiting for asynchronous GPU timestamp readbacks before emitting them in order.
#[derive(Default)]
pub(crate) struct PendingFrameEmitter {
    pending: VecDeque<RemoteProfilerFrame>,
}

impl PendingFrameEmitter {
    pub(crate) fn push_and_flush(
        &mut self,
        frame: RemoteProfilerFrame,
        live: &me_render::gpu_profiler::LiveGpuProfiler,
        server: &RemoteProfilerServer,
    ) {
        self.pending.push_back(frame);
        while let Some(front) = self.pending.front() {
            let resolved = live.frame(front.frame_no).map(project_gpu_frame);
            match resolved {
                Some(RemoteGpuFrame::Pending) => {
                    if self.pending.len() <= MAX_PENDING_GPU_FRAMES {
                        break;
                    }
                    if let Some(mut item) = self.pending.pop_front() {
                        item.gpu = RemoteGpuFrame::Pending;
                        server.try_send_frame(item);
                    }
                }
                Some(gpu) => {
                    if let Some(mut item) = self.pending.pop_front() {
                        item.gpu = gpu;
                        server.try_send_frame(item);
                    }
                }
                None => {
                    if let Some(item) = self.pending.pop_front() {
                        server.try_send_frame(item);
                    }
                }
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        self.pending.clear();
    }
}

/// Project a `me_render::gpu_profiler::ProfilerFrameSample` into the wire protocol representation.
pub(crate) fn project_gpu_frame(sample: &ProfilerFrameSample) -> RemoteGpuFrame {
    match sample.gpu_state {
        FrameGpuState::Pending => RemoteGpuFrame::Pending,
        FrameGpuState::NotSampled(reason) => RemoteGpuFrame::NotSampled(match reason {
            GpuNotSampled::NoTargetDraw => "NoTargetDraw".into(),
            GpuNotSampled::FrameDebuggerCapture => "FrameDebuggerCapture".into(),
        }),
        FrameGpuState::Dropped(reason) => RemoteGpuFrame::Dropped(match reason {
            GpuDropReason::SlotExhausted => "SlotExhausted".into(),
            GpuDropReason::ReadbackAborted => "ReadbackAborted".into(),
            GpuDropReason::AnomalousCounterDelta => "AnomalousCounterDelta".into(),
        }),
        FrameGpuState::Ready(report) => {
            let anchor = sample
                .passes
                .iter()
                .find_map(|pass| match pass.timing {
                    GpuPassTiming::Measured { start_tick, .. } => Some(start_tick),
                    _ => None,
                })
                .unwrap_or(0);
            let offset = |start: u64| start.wrapping_sub(anchor) as i64;
            let origin = sample
                .passes
                .iter()
                .filter_map(|pass| match pass.timing {
                    GpuPassTiming::Measured { start_tick, .. } => Some(offset(start_tick)),
                    _ => None,
                })
                .min()
                .unwrap_or(0);
            let scale = f64::from(report.timestamp_period_ns) / 1_000_000.0;
            let mut passes: Vec<RemoteGpuPass> = sample
                .passes
                .iter()
                .map(|pass| {
                    let (interval_ms, reason) = match pass.timing {
                        GpuPassTiming::Measured { start_tick, gpu_ms, .. } => {
                            let start = (i128::from(offset(start_tick)) - i128::from(origin)) as f64 * scale;
                            (Some([start, start + gpu_ms]), None)
                        }
                        GpuPassTiming::UnsupportedOnBackend => (None, Some("Unsupported on Backend".into())),
                        GpuPassTiming::Truncated => (None, Some("Untimed (>128 cap)".into())),
                        _ => (None, Some("N/A".into())),
                    };
                    RemoteGpuPass {
                        label: pass.label.as_str().into(),
                        category: category_to_u8(pass.category),
                        compute: pass.category == GpuPassCategory::ComputeVfx,
                        ms: pass.gpu_ms(),
                        interval_ms,
                        reason,
                    }
                })
                .collect();
            passes.extend(sample.culled_nodes.iter().map(|name| RemoteGpuPass {
                label: name.as_str().into(),
                category: category_to_u8(GpuPassCategory::PostFx3D),
                compute: false,
                ms: None,
                interval_ms: None,
                reason: Some("Culled (0 queries)".into()),
            }));
            RemoteGpuFrame::Ready(RemoteGpuReady {
                span_ms: report.gpu_frame_span_ms,
                sum_ms: report.gpu_pass_sum_ms,
                envelope_ms: report.gpu_envelope_span_ms,
                bubble_ms: report.gpu_bubble_ms,
                truncated: report.truncated_passes,
                culled: sample.culled_passes as u32,
                passes,
            })
        }
    }
}

fn category_to_u8(category: GpuPassCategory) -> u8 {
    match category {
        GpuPassCategory::Shadow3D => 0,
        GpuPassCategory::Opaque3D => 1,
        GpuPassCategory::PostFx3D => 2,
        GpuPassCategory::GizmoOverlay => 3,
        GpuPassCategory::ComputeVfx => 4,
        GpuPassCategory::Light2D => 5,
        GpuPassCategory::World2D => 6,
        GpuPassCategory::CanvasUi => 7,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_base::remote_profiler::read_packet;

    fn test_hello() -> RemoteProfilerHello {
        RemoteProfilerHello {
            protocol_version: REMOTE_PROFILER_PROTOCOL_VERSION,
            target_name: "me-player-test".into(),
            adapter_name: "LoopbackAdapter".into(),
            backend_name: "Vulkan".into(),
            gpu_timestamps_enabled: true,
        }
    }

    fn test_frame(frame_no: u64) -> RemoteProfilerFrame {
        RemoteProfilerFrame {
            frame_no,
            total_ms: 8.25,
            cpu_stages: [Some(1.0), Some(1.2), Some(0.8), Some(0.4), Some(4.0), Some(0.85)],
            counters: RemoteProfilerCounters { draw_items: 12, mesh_bytes: 4096, entities: 20, rigid_bodies_3d: Some(3) },
            gpu: RemoteGpuFrame::NotSampled("Unsupported".into()),
            memory: None,
        }
    }

    fn wait_until(mut cond: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !cond() {
            assert!(Instant::now() < deadline, "timed out waiting for server state");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn server_handshake_streaming_recording_toggle_reconnect_and_drop() {
        let server = RemoteProfilerServer::bind("127.0.0.1:0", test_hello()).unwrap();
        assert!(!server.is_active());
        let addr = server.local_addr();

        // First client: verify Hello and Frame stream.
        let mut client = TcpStream::connect(addr).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let hello: RemoteProfilerMessage = read_packet(&mut client).unwrap();
        assert_eq!(hello, RemoteProfilerMessage::Hello(test_hello()));
        wait_until(|| server.is_active());

        server.try_send_frame(test_frame(1));
        server.try_send_frame(test_frame(2));
        assert_eq!(read_packet::<RemoteProfilerMessage, _>(&mut client).unwrap(), RemoteProfilerMessage::Frame(test_frame(1)));
        assert_eq!(read_packet::<RemoteProfilerMessage, _>(&mut client).unwrap(), RemoteProfilerMessage::Frame(test_frame(2)));

        // Pause recording via control packet.
        write_packet(&mut client, &RemoteProfilerControl::SetRecording(false)).unwrap();
        wait_until(|| !server.is_active());
        assert!(server.is_connected());
        server.try_send_frame(test_frame(3));

        // Resume recording.
        write_packet(&mut client, &RemoteProfilerControl::SetRecording(true)).unwrap();
        wait_until(|| server.is_active());
        server.try_send_frame(test_frame(4));
        assert_eq!(read_packet::<RemoteProfilerMessage, _>(&mut client).unwrap(), RemoteProfilerMessage::Frame(test_frame(4)));

        // Disconnect and reconnect: server must emit a fresh Hello.
        drop(client);
        wait_until(|| !server.is_connected());
        let mut client2 = TcpStream::connect(addr).unwrap();
        client2.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        assert_eq!(read_packet::<RemoteProfilerMessage, _>(&mut client2).unwrap(), RemoteProfilerMessage::Hello(test_hello()));
        wait_until(|| server.is_active());
        server.try_send_frame(test_frame(5));
        assert_eq!(read_packet::<RemoteProfilerMessage, _>(&mut client2).unwrap(), RemoteProfilerMessage::Frame(test_frame(5)));

        // Drop shuts down the background listener cleanly.
        drop(server);
        drop(client2);
    }

    #[test]
    fn full_queue_drops_frames_without_blocking() {
        let server = RemoteProfilerServer::bind("127.0.0.1:0", test_hello()).unwrap();
        let addr = server.local_addr();
        let client = TcpStream::connect(addr).unwrap();
        wait_until(|| server.is_active());
        let start = Instant::now();
        for i in 0..64 {
            server.try_send_frame(test_frame(i));
        }
        assert!(start.elapsed() < Duration::from_millis(500));
        drop(client);
        drop(server);
    }
}
