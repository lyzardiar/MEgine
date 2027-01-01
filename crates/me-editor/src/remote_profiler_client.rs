//! TCP client connecting the Editor Profiler panel to a live `me-player --profiler-listen` target.

use crate::gpu_profiler_ui::{self, Frame, Mode, Pass, Ready};
use crate::kit;
use crate::profiler_panel::memory;
use crate::state::EditorState;
use crate::theme_ext::pk;
use crate::tool_state::{
    CpuStageTimes, FocusedInput, ProfilerCounters, ProfilerFrameSample,
    frame_debugger_actions::Target,
};
use me_base::remote_profiler::{
    PacketReader, REMOTE_PROFILER_PROTOCOL_VERSION, RemoteGpuFrame, RemoteMemorySample,
    RemoteProfilerControl, RemoteProfilerFrame, RemoteProfilerHello, RemoteProfilerMessage,
    write_packet,
};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree};
use std::collections::VecDeque;
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use winit::keyboard::KeyCode;

/// Default loopback endpoint matching `me-player --profiler-listen 127.0.0.1:19870`.
pub(crate) const DEFAULT_REMOTE_ADDR: &str = "127.0.0.1:19870";
/// Fixed height of the remote connection strip (bar + 1 px bottom divider).
pub(crate) const REMOTE_BAR_HEIGHT: f32 = 23.0;
const EVENT_QUEUE_CAPACITY: usize = 64;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// Observable connection state shown in the Profiler remote toolbar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum ConnectionState {
    #[default]
    Disconnected,
    Connecting(String),
    Connected(RemoteProfilerHello),
    Error(String),
}

enum ClientEvent {
    Hello(RemoteProfilerHello),
    Frame(RemoteProfilerFrame),
    Disconnected(Option<String>),
}

type EventQueue = Arc<Mutex<VecDeque<ClientEvent>>>;

struct ActiveSession {
    cmd_tx: Sender<RemoteProfilerControl>,
    event_queue: Option<EventQueue>,
    active_stream: Arc<Mutex<Option<TcpStream>>>,
    stop: Arc<AtomicBool>,
}

impl Drop for ActiveSession {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = self.active_stream.lock()
            && let Some(stream) = guard.take()
        {
            let _ = stream.shutdown(Shutdown::Both);
        }
        // Release our queue handle immediately; never join the background thread on the UI thread.
        self.event_queue.take();
    }
}

/// Manages a background TCP session streaming `RemoteProfilerMessage` packets.
pub(crate) struct RemoteProfilerClient {
    pub(crate) addr: String,
    pub(crate) addr_draft: Option<String>,
    pub(crate) state: ConnectionState,
    session: Option<ActiveSession>,
    last_recording_sent: Option<bool>,
}

impl Default for RemoteProfilerClient {
    fn default() -> Self {
        Self {
            addr: DEFAULT_REMOTE_ADDR.to_owned(),
            addr_draft: None,
            state: ConnectionState::Disconnected,
            session: None,
            last_recording_sent: None,
        }
    }
}

impl RemoteProfilerClient {
    pub(crate) fn is_connected(&self) -> bool {
        matches!(self.state, ConnectionState::Connected(_))
    }

    pub(crate) fn is_active(&self) -> bool {
        matches!(self.state, ConnectionState::Connecting(_) | ConnectionState::Connected(_))
    }

    pub(crate) fn connect(&mut self, addr: &str, recording: bool) {
        let trimmed = addr.trim();
        if trimmed.is_empty() {
            self.state = ConnectionState::Error("Empty target address".into());
            return;
        }
        self.disconnect();
        self.addr = trimmed.to_owned();
        self.state = ConnectionState::Connecting(self.addr.clone());
        self.last_recording_sent = Some(recording);

        let target = self.addr.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let active_stream = Arc::new(Mutex::new(None));
        let stream_bg = Arc::clone(&active_stream);
        let event_queue: EventQueue = Arc::new(Mutex::new(VecDeque::with_capacity(EVENT_QUEUE_CAPACITY)));
        let queue_bg = Arc::clone(&event_queue);
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("me-editor-profiler-client".into())
            .spawn(move || client_loop(target, recording, stop_bg, stream_bg, cmd_rx, queue_bg));
        match spawned {
            Ok(_) => {
                self.session = Some(ActiveSession {
                    cmd_tx,
                    event_queue: Some(event_queue),
                    active_stream,
                    stop,
                });
            }
            Err(err) => {
                self.last_recording_sent = None;
                self.state = ConnectionState::Error(format!("Thread spawn failed: {err}"));
            }
        }
    }

    pub(crate) fn disconnect(&mut self) {
        self.session = None;
        self.last_recording_sent = None;
        self.state = ConnectionState::Disconnected;
    }

    pub(crate) fn set_recording(&mut self, recording: bool) {
        if self.last_recording_sent == Some(recording) {
            return;
        }
        if let Some(session) = &self.session {
            if session.cmd_tx.send(RemoteProfilerControl::SetRecording(recording)).is_ok() {
                self.last_recording_sent = Some(recording);
            }
        }
    }

    pub(crate) fn status_label(&self) -> String {
        match &self.state {
            ConnectionState::Disconnected => "Local".into(),
            ConnectionState::Connecting(addr) => format!("Connecting {addr}…"),
            ConnectionState::Connected(hello) => {
                format!("Remote: {} · {} ({})", hello.target_name, hello.adapter_name, hello.backend_name)
            }
            ConnectionState::Error(err) => format!("Local (remote error: {err})"),
        }
    }
}

fn push_event(queue: &EventQueue, stop: &AtomicBool, event: ClientEvent) {
    if stop.load(Ordering::Relaxed) { return; }
    let Ok(mut q) = queue.lock() else { return; };
    if q.len() >= EVENT_QUEUE_CAPACITY {
        if let Some(pos) = q.iter().position(|e| matches!(e, ClientEvent::Frame(_))) {
            q.remove(pos);
        } else if matches!(event, ClientEvent::Frame(_)) {
            return;
        } else {
            q.pop_front();
        }
    }
    q.push_back(event);
}

fn disconnect_event(events: &EventQueue, stop: &AtomicBool, stream: &Mutex<Option<TcpStream>>, msg: Option<String>) {
    push_event(events, stop, ClientEvent::Disconnected(msg));
    clear_stream(stream);
}

fn client_loop(
    addr: String,
    initial_recording: bool,
    stop: Arc<AtomicBool>,
    active_stream: Arc<Mutex<Option<TcpStream>>>,
    cmd_rx: Receiver<RemoteProfilerControl>,
    events: EventQueue,
) {
    if stop.load(Ordering::Relaxed) { return; }
    let Some(socket_addr) = addr.to_socket_addrs().ok().and_then(|mut iter| iter.next()) else {
        push_event(&events, &stop, ClientEvent::Disconnected(Some(format!("Invalid address {addr}"))));
        return;
    };
    let mut stream = match TcpStream::connect_timeout(&socket_addr, CONNECT_TIMEOUT) {
        Ok(stream) => stream,
        Err(err) => {
            push_event(&events, &stop, ClientEvent::Disconnected(Some(format!("Connect failed: {err}"))));
            return;
        }
    };
    if let Ok(clone) = stream.try_clone() && let Ok(mut guard) = active_stream.lock() {
        *guard = Some(clone);
    }
    if stop.load(Ordering::Relaxed) {
        let _ = stream.shutdown(Shutdown::Both);
        clear_stream(&active_stream);
        return;
    }
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));

    if let Err(err) = write_packet(&mut stream, &RemoteProfilerControl::SetRecording(initial_recording)) {
        disconnect_event(&events, &stop, &active_stream, Some(err.to_string()));
        return;
    }

    let mut reader = PacketReader::new();
    while !stop.load(Ordering::Acquire) {
        let mut did_work = false;
        while let Ok(cmd) = cmd_rx.try_recv() {
            did_work = true;
            if let Err(err) = write_packet(&mut stream, &cmd) {
                disconnect_event(&events, &stop, &active_stream, Some(err.to_string()));
                return;
            }
        }
        loop {
            match reader.try_read_packet::<RemoteProfilerMessage, _>(&mut stream) {
                Ok(Some(RemoteProfilerMessage::Hello(hello))) => {
                    did_work = true;
                    if hello.protocol_version != REMOTE_PROFILER_PROTOCOL_VERSION {
                        let msg = format!(
                            "Protocol mismatch (server v{}, client v{REMOTE_PROFILER_PROTOCOL_VERSION})",
                            hello.protocol_version
                        );
                        disconnect_event(&events, &stop, &active_stream, Some(msg));
                        return;
                    }
                    push_event(&events, &stop, ClientEvent::Hello(hello));
                }
                Ok(Some(RemoteProfilerMessage::Frame(frame))) => {
                    did_work = true;
                    push_event(&events, &stop, ClientEvent::Frame(frame));
                }
                Ok(None) => break,
                Err(me_base::remote_profiler::RemoteProfilerError::Io(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    disconnect_event(&events, &stop, &active_stream, None);
                    return;
                }
                Err(err) => {
                    disconnect_event(&events, &stop, &active_stream, Some(err.to_string()));
                    return;
                }
            }
        }
        if !did_work { thread::sleep(Duration::from_millis(2)); }
    }
    clear_stream(&active_stream);
}

fn clear_stream(active_stream: &Mutex<Option<TcpStream>>) {
    if let Ok(mut guard) = active_stream.lock() { guard.take(); }
}

fn reset_for_local(state: &mut EditorState) {
    gpu_profiler_ui::clear_history(state);
    let view = &mut state.tools.gpu_profiler;
    view.mode = Mode::Unknown;
    view.adapter.clear();
    view.memory_sample = None;
}

/// Drain pending remote events into `EditorState`. Returns `true` when UI state changed.
pub(crate) fn poll(state: &mut EditorState) -> bool {
    let mut events = VecDeque::new();
    if let Some(queue) = state.tools.remote_profiler.session.as_ref().and_then(|s| s.event_queue.as_ref())
        && let Ok(mut guard) = queue.lock()
    {
        std::mem::swap(&mut *guard, &mut events);
    }
    if events.is_empty() {
        return false;
    }
    if events.iter().any(|e| matches!(e, ClientEvent::Disconnected(_))) {
        state.tools.remote_profiler.session = None;
        state.tools.remote_profiler.last_recording_sent = None;
    }

    let mut changed = false;
    for event in events {
        match event {
            ClientEvent::Hello(hello) => {
                gpu_profiler_ui::clear_history(state);
                let view = &mut state.tools.gpu_profiler;
                view.adapter = format!("{} ({})", hello.adapter_name, hello.backend_name);
                view.mode = if hello.gpu_timestamps_enabled { Mode::Hardware } else { Mode::Unsupported };
                view.memory_sample = None;
                let target = hello.target_name.clone();
                state.tools.remote_profiler.state = ConnectionState::Connected(hello);
                state.status_message = format!("Remote Profiler connected: {target}");
                sync_recording(state);
                changed = true;
            }
            ClientEvent::Frame(frame) => {
                if !state.frame_timing.profiler_recording {
                    continue;
                }
                apply_remote_frame(state, frame);
                changed = true;
            }
            ClientEvent::Disconnected(reason) => {
                reset_for_local(state);
                match reason {
                    Some(err) => {
                        state.status_message = format!("Remote Profiler disconnected ({err}); resumed local sampling");
                        state.tools.remote_profiler.state = ConnectionState::Error(err);
                    }
                    None => {
                        state.status_message = "Remote Profiler disconnected; resumed local sampling".into();
                        state.tools.remote_profiler.state = ConnectionState::Disconnected;
                    }
                }
                changed = true;
            }
        }
    }
    changed
}

fn apply_remote_frame(state: &mut EditorState, mut frame: RemoteProfilerFrame) {
    frame.sanitize();
    let times = CpuStageTimes::from_stages(frame.cpu_stages, Default::default());
    let counters = ProfilerCounters {
        draw_items: frame.counters.draw_items as usize,
        mesh_bytes: frame.counters.mesh_bytes,
        entities: frame.counters.entities,
        rigid_bodies_3d: frame.counters.rigid_bodies_3d.map(|n| n as usize),
    };
    let sample = ProfilerFrameSample {
        frame_no: frame.frame_no,
        total_ms: frame.total_ms,
        times,
        counters,
        demo: false,
    };
    state.tools.push_remote_profiler_frame(sample);
    state.tools.gpu_profiler.record(frame.frame_no, Target::Game, project_gpu_frame(frame.gpu));
    if let Some(mem) = frame.memory {
        state.tools.gpu_profiler.memory_sample = Some(project_memory(mem));
    }
}

fn project_gpu_frame(gpu: RemoteGpuFrame) -> Frame {
    match gpu {
        RemoteGpuFrame::Pending => Frame::Pending,
        RemoteGpuFrame::NotSampled(reason) => Frame::NotSampled(intern_reason(&reason)),
        RemoteGpuFrame::Dropped(reason) => Frame::Dropped(intern_reason(&reason)),
        RemoteGpuFrame::Ready(ready) => {
            let passes = ready
                .passes
                .into_iter()
                .map(|pass| Pass {
                    tint: category_tint(pass.category, &pass.label),
                    reason: pass.reason.as_deref().map(intern_reason),
                    label: pass.label,
                    compute: pass.compute,
                    ms: pass.ms,
                    interval_ms: pass.interval_ms,
                })
                .collect();
            Frame::Ready(Ready {
                span_ms: ready.span_ms,
                sum_ms: ready.sum_ms,
                envelope_ms: ready.envelope_ms,
                bubble_ms: ready.bubble_ms,
                truncated: ready.truncated as usize,
                culled: ready.culled as usize,
                passes,
            })
        }
    }
}

fn project_memory(mem: RemoteMemorySample) -> memory::Sample {
    memory::Sample {
        mesh_bytes: mem.mesh_bytes,
        sprite: me_render::sprite_assets::SpriteMemoryStats {
            resident_slots: mem.sprite_slots as usize,
            known_payload_bytes: mem.sprite_known_bytes,
            unknown_payload_slots: 0,
        },
        render_textures: (mem.rt_bytes, mem.rt_active as usize, mem.rt_reserved as usize),
        audio: Some(me_audio::AudioStats {
            cached_bytes: mem.audio_pcm_bytes as usize,
            compressed_cached_bytes: mem.audio_compressed_bytes as usize,
            stream_ring_allocated_bytes: mem.audio_ring_bytes as usize,
            ..Default::default()
        }),
        assets: None,
        quickjs: Some(me_script::QuickJsMemorySample {
            runtime_count: mem.quickjs_runtimes as usize,
            allocated_bytes: mem.quickjs_allocated_bytes,
            peak_allocated_bytes: mem.quickjs_peak_bytes,
            object_count: mem.quickjs_objects,
        }),
    }
}

fn intern_reason(raw: &str) -> &'static str {
    match raw {
        "NoTargetDraw" => "NoTargetDraw",
        "FrameDebuggerCapture" => "FrameDebuggerCapture",
        "SlotExhausted" => "SlotExhausted",
        "ReadbackAborted" => "ReadbackAborted",
        "AnomalousCounterDelta" => "AnomalousCounterDelta",
        "Unsupported on Backend" => "Unsupported on Backend",
        "Untimed (>128 cap)" => "Untimed (>128 cap)",
        "Culled (0 queries)" => "Culled (0 queries)",
        "DisabledByFlag" => "DisabledByFlag",
        "Unsupported" => "Unsupported",
        "N/A" => "N/A",
        _ => "Remote",
    }
}

fn category_tint(category: u8, label: &str) -> [f32; 4] {
    if matches!(label, "pixel_perfect_upscale" | "srgb_world_resolve") {
        return pk::INFO;
    }
    match category {
        0 => [0.557, 0.486, 0.765, 1.0],
        1 => [0.220, 0.741, 0.973, 1.0],
        2 => pk::IC_MESH,
        3 => pk::PINK,
        4 => pk::WARN,
        5 => pk::IC_LIGHT,
        6 => pk::IC_PHYSICS,
        _ => pk::PINK,
    }
}

/// Forward the Editor recording toggle to the connected remote Player.
pub(crate) fn sync_recording(state: &mut EditorState) {
    let recording = state.frame_timing.profiler_recording;
    state.tools.remote_profiler.set_recording(recording);
}

pub(crate) fn begin_addr_edit(state: &mut EditorState) {
    let client = &mut state.tools.remote_profiler;
    client.addr_draft.get_or_insert_with(|| client.addr.clone());
    state.focused_input = FocusedInput::ProfRemoteAddr;
}

pub(crate) fn addr_insert(state: &mut EditorState, text: &str) {
    let client = &mut state.tools.remote_profiler;
    let draft = client.addr_draft.get_or_insert_with(|| client.addr.clone());
    draft.extend(text.chars().filter(|ch| !ch.is_control()));
}

pub(crate) fn addr_cancel(state: &mut EditorState) {
    state.tools.remote_profiler.addr_draft = None;
    if state.focused_input == FocusedInput::ProfRemoteAddr {
        state.focused_input = FocusedInput::None;
    }
}

fn take_addr_or_draft(client: &mut RemoteProfilerClient) -> String {
    client
        .addr_draft
        .take()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| client.addr.clone())
}

pub(crate) fn addr_commit(state: &mut EditorState) {
    let addr = take_addr_or_draft(&mut state.tools.remote_profiler);
    if state.focused_input == FocusedInput::ProfRemoteAddr {
        state.focused_input = FocusedInput::None;
    }
    let recording = state.frame_timing.profiler_recording;
    state.tools.remote_profiler.connect(&addr, recording);
}

pub(crate) fn addr_key(code: Option<KeyCode>, ctrl: bool, state: &mut EditorState) -> bool {
    match code {
        Some(KeyCode::Backspace) => {
            if let Some(draft) = &mut state.tools.remote_profiler.addr_draft { draft.pop(); }
            true
        }
        Some(KeyCode::Enter | KeyCode::NumpadEnter) => { addr_commit(state); true }
        Some(KeyCode::Escape) => { addr_cancel(state); true }
        Some(KeyCode::KeyV) if ctrl => {
            let pasted = crate::inspector_panel::script_console::paste_text()
                .unwrap_or_else(|| state.clipboard_text.clone());
            addr_insert(state, &pasted);
            true
        }
        _ => false,
    }
}

/// Render the compact remote Profiler connection strip under the main toolbar.
pub(crate) fn build_remote_bar(tree: &mut UiTree, state: &EditorState, parent: UiNodeId) {
    let client = &state.tools.remote_profiler;
    let bar = kit::row(tree, "ProfRemoteBar", REMOTE_BAR_HEIGHT - 1.0, 4.0, [4.0, 4.0]);
    tree.set_style(bar, UiStyle { fill_color: pk::SUB_BAR, ..tree.get(bar).unwrap().style });
    let tag = kit::text(tree, "ProfRemoteBar::lbl", "Target", 10.0, pk::MUTED, FontKind::Sans, Some(38.0));
    tree.add_child(bar, tag);
    let editing = state.focused_input == FocusedInput::ProfRemoteAddr;
    let shown = if editing { format!("{}|", client.addr_draft.as_deref().unwrap_or(&client.addr)) } else { client.addr.clone() };
    gpu_profiler_ui::button(tree, bar, state, "ProfRemoteAddr", &shown, 152.0, 18.0, editing);
    let addr_id = editing.then(|| tree.iter().find_map(|(id, n)| (n.name == "ProfRemoteAddr").then_some(id))).flatten();
    if let Some(id) = addr_id {
        let style = tree.get(id).unwrap().style.clone();
        tree.set_style(id, UiStyle { border_width: 1.0, border_color: pk::SEL_BORDER, fill_color: pk::EDITOR, ..style });
    }
    let active = client.is_active();
    gpu_profiler_ui::button(tree, bar, state, "ProfRemoteConnectBtn", if active { "Disconnect" } else { "Connect" }, 76.0, 18.0, active);
    let tint = match &client.state {
        ConnectionState::Connected(_) => pk::OK,
        ConnectionState::Connecting(_) => pk::WARN,
        ConnectionState::Error(_) => pk::ERR,
        ConnectionState::Disconnected => pk::MUTED,
    };
    let status = kit::text_grow(tree, "ProfRemoteStatus", &client.status_label(), 10.0, tint, FontKind::Mono);
    tree.set_style(status, UiStyle { ellipsis: true, text_align: TextAlign::Right, ..tree.get(status).unwrap().style });
    tree.add_child(bar, status);
    tree.add_child(parent, bar);
    let line = kit::hline(tree, "ProfRemoteBar::line");
    tree.add_child(parent, line);
}

/// Render a compact remote status and disconnect button inside the main toolbar.
pub(crate) fn build_compact_controls(tree: &mut UiTree, bar: UiNodeId, state: &EditorState) {
    let (label, tint) = match &state.tools.remote_profiler.state {
        ConnectionState::Connecting(_) => ("Connecting…", pk::WARN),
        ConnectionState::Connected(_) => ("Remote", pk::OK),
        _ => return,
    };
    let dot = kit::text(tree, "ProfRemoteStatus", label, 9.5, tint, FontKind::Mono, None);
    tree.add_child(bar, dot);
    gpu_profiler_ui::button(tree, bar, state, "ProfRemoteConnectBtn", "Disconnect", 66.0, 22.0, true);
}

/// Handle remote Profiler toolbar commands. Returns `true` if handled.
pub(crate) fn handle_command(name: &str, state: &mut EditorState) -> bool {
    if name == "ProfRemoteConnectBtn" {
        if state.tools.remote_profiler.is_active() {
            state.tools.remote_profiler.addr_draft = None;
            state.tools.remote_profiler.disconnect();
            reset_for_local(state);
            state.status_message = "Remote Profiler disconnected; resumed local sampling".into();
        } else {
            let addr = take_addr_or_draft(&mut state.tools.remote_profiler);
            let recording = state.frame_timing.profiler_recording;
            state.tools.remote_profiler.connect(&addr, recording);
        }
        return true;
    }
    if let Some(addr) = name.strip_prefix("ProfRemoteAddr:") {
        let trimmed = addr.trim();
        if !trimmed.is_empty() {
            state.tools.remote_profiler.addr = trimmed.to_owned();
            state.tools.remote_profiler.addr_draft = None;
            state.status_message = format!("Remote Profiler target set to {trimmed}");
        }
        return true;
    }
    if name == "ProfRemoteAddr" {
        begin_addr_edit(state);
        state.status_message = format!("Editing Remote Profiler target: {} (Enter to connect, Esc to cancel)", state.tools.remote_profiler.addr);
        return true;
    }
    false
}
