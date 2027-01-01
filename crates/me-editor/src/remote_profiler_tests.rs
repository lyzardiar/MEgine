//! End-to-end loopback tests for the remote Profiler client and Profiler panel integration.

use crate::gpu_profiler_ui::{self, Frame, Mode};
use crate::state::EditorState;
use crate::tool_state::remote_profiler_client::{self, ConnectionState};
use me_base::remote_profiler::{
    REMOTE_PROFILER_PROTOCOL_VERSION, RemoteGpuFrame, RemoteGpuPass, RemoteGpuReady,
    RemoteMemorySample, RemoteProfilerControl, RemoteProfilerCounters, RemoteProfilerFrame,
    RemoteProfilerHello, RemoteProfilerMessage, read_packet, write_packet,
};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

fn mock_hello() -> RemoteProfilerHello {
    RemoteProfilerHello {
        protocol_version: REMOTE_PROFILER_PROTOCOL_VERSION,
        target_name: "TestPlayer".into(),
        adapter_name: "MockAdapter".into(),
        backend_name: "Vulkan".into(),
        gpu_timestamps_enabled: true,
    }
}

fn mock_frame(frame_no: u64, with_mem: bool) -> RemoteProfilerFrame {
    RemoteProfilerFrame {
        frame_no,
        total_ms: 9.5,
        cpu_stages: [Some(2.0), Some(1.5), Some(1.0), Some(0.5), Some(3.5), Some(1.0)],
        counters: RemoteProfilerCounters {
            draw_items: 44,
            mesh_bytes: 65_536,
            entities: 120,
            rigid_bodies_3d: Some(8),
        },
        gpu: RemoteGpuFrame::Ready(RemoteGpuReady {
            span_ms: Some(4.25),
            sum_ms: Some(4.75),
            envelope_ms: Some(4.5),
            bubble_ms: Some(0.25),
            truncated: 0,
            culled: 1,
            passes: vec![RemoteGpuPass {
                label: "forward_pbr_pass".into(),
                category: 1,
                compute: false,
                ms: Some(3.5),
                interval_ms: Some([0.0, 3.5]),
                reason: None,
            }],
        }),
        memory: with_mem.then_some(RemoteMemorySample {
            mesh_bytes: 65_536,
            sprite_known_bytes: 2048,
            sprite_slots: 6,
            rt_bytes: 4096,
            rt_active: 1,
            rt_reserved: 2,
            audio_pcm_bytes: 512,
            audio_compressed_bytes: 256,
            audio_ring_bytes: 1024,
            quickjs_runtimes: 2,
            quickjs_allocated_bytes: 16_384,
            quickjs_peak_bytes: 32_768,
            quickjs_objects: 77,
        }),
    }
}

fn wait_poll(state: &mut EditorState, mut cond: impl FnMut(&EditorState) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !cond(state) {
        remote_profiler_client::poll(state);
        assert!(Instant::now() < deadline, "timed out waiting for remote profiler state: {:?}", state.tools.remote_profiler.state);
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn remote_profiler_client_receives_hello_frames_freezes_and_falls_back_on_disconnect() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server_thread = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let initial_ctrl: RemoteProfilerControl = read_packet(&mut stream).unwrap();
        assert_eq!(initial_ctrl, RemoteProfilerControl::SetRecording(true));

        write_packet(&mut stream, &RemoteProfilerMessage::Hello(mock_hello())).unwrap();
        write_packet(&mut stream, &RemoteProfilerMessage::Frame(mock_frame(101, true))).unwrap();
        write_packet(&mut stream, &RemoteProfilerMessage::Frame(mock_frame(102, false))).unwrap();

        let paused_ctrl: RemoteProfilerControl = read_packet(&mut stream).unwrap();
        assert_eq!(paused_ctrl, RemoteProfilerControl::SetRecording(false));
        drop(stream);
    });

    let mut state = EditorState::default();
    // Seed a local frame so we can confirm Hello clears stale history.
    state.tools.push_profiler_frame(crate::tool_state::ProfilerFrameSample::new(
        1,
        crate::tool_state::CpuStageTimes::first_stage(5.0),
        Default::default(),
    ));
    assert_eq!(state.tools.prof_frames.len(), 1);

    assert!(gpu_profiler_ui::command(&format!("ProfRemoteAddr:{addr}"), &mut state));
    assert_eq!(state.tools.remote_profiler.addr, addr.to_string());
    assert!(gpu_profiler_ui::command("ProfRemoteConnectBtn", &mut state));
    assert!(state.tools.remote_profiler.is_active());

    wait_poll(&mut state, |s| s.tools.prof_frames.len() == 2);
    assert_eq!(state.tools.remote_profiler.state, ConnectionState::Connected(mock_hello()));
    assert_eq!(state.tools.gpu_profiler.mode, Mode::Hardware);
    assert_eq!(state.tools.gpu_profiler.adapter, "MockAdapter (Vulkan)");
    assert_eq!(state.tools.prof_frames[0].frame_no, 101);
    assert_eq!(state.tools.prof_frames[1].frame_no, 102);
    assert_eq!(state.tools.prof_frames[0].counters.draw_items, 44);
    assert_eq!(state.tools.prof_frames[0].counters.entities, 120);
    assert_eq!(state.tools.prof_frames[0].counters.rigid_bodies_3d, Some(8));

    // Local pushes must be suppressed while connected to a remote Player.
    state.tools.push_profiler_frame(crate::tool_state::ProfilerFrameSample::new(
        999,
        crate::tool_state::CpuStageTimes::first_stage(1.0),
        Default::default(),
    ));
    assert_eq!(state.tools.prof_frames.len(), 2);

    // GPU and Memory samples projected accurately.
    assert!(matches!(state.tools.gpu_profiler.frame(101), Some(Frame::Ready(r)) if r.span_ms == Some(4.25) && r.passes.len() == 1));
    let mem = state.tools.gpu_profiler.memory_sample.expect("memory sample populated");
    assert_eq!(mem.mesh_bytes, 65_536);
    assert_eq!(mem.sprite.resident_slots, 6);
    assert_eq!(mem.render_textures, (4096, 1, 2));
    assert_eq!(mem.quickjs.unwrap().allocated_bytes, 16_384);

    // Freezing frame 101 pauses recording and syncs SetRecording(false) to the server.
    assert!(gpu_profiler_ui::command("ProfCpuBar_101", &mut state));
    assert_eq!(state.tools.prof_selected_frame_no, Some(101));
    assert!(!state.frame_timing.profiler_recording);

    // Server disconnects after reading SetRecording(false); client falls back to Local.
    wait_poll(&mut state, |s| !s.tools.remote_profiler.is_connected());
    assert_eq!(state.tools.remote_profiler.state, ConnectionState::Disconnected);
    assert_eq!(state.tools.gpu_profiler.mode, Mode::Unknown);
    assert!(state.tools.gpu_profiler.adapter.is_empty());
    assert!(state.tools.gpu_profiler.memory_sample.is_none());
    assert!(state.tools.prof_frames.is_empty());
    assert!(state.status_message.contains("resumed local sampling"));
    server_thread.join().unwrap();

    // Once disconnected, local pushes work again immediately.
    state.tools.push_profiler_frame(crate::tool_state::ProfilerFrameSample::new(
        200,
        crate::tool_state::CpuStageTimes::first_stage(3.0),
        Default::default(),
    ));
    assert!(state.tools.prof_frames.iter().any(|f| f.frame_no == 200));
}

#[test]
fn disconnect_clears_overlapping_and_higher_remote_frames_for_local_resume() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server_thread = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _: RemoteProfilerControl = read_packet(&mut stream).unwrap();
        write_packet(&mut stream, &RemoteProfilerMessage::Hello(mock_hello())).unwrap();
        // Frame 1 overlaps local prof_frame_counter; frame 50 is higher than it.
        write_packet(&mut stream, &RemoteProfilerMessage::Frame(mock_frame(1, true))).unwrap();
        write_packet(&mut stream, &RemoteProfilerMessage::Frame(mock_frame(50, false))).unwrap();
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
        let _ = read_packet::<RemoteProfilerControl, _>(&mut stream);
    });

    let mut state = EditorState::default();
    state.tools.prof_frame_counter = 1;
    assert!(gpu_profiler_ui::command(&format!("ProfRemoteAddr:{addr}"), &mut state));
    assert!(gpu_profiler_ui::command("ProfRemoteConnectBtn", &mut state));
    wait_poll(&mut state, |s| s.tools.prof_frames.len() == 2);
    assert!(state.tools.gpu_profiler.frame(50).is_some());
    assert!(state.tools.gpu_profiler.memory_sample.is_some());

    // Manual disconnect resets CPU, GPU, and memory history cleanly.
    assert!(gpu_profiler_ui::command("ProfRemoteConnectBtn", &mut state));
    assert!(!state.tools.remote_profiler.is_active());
    assert!(state.tools.prof_frames.is_empty());
    assert!(state.tools.gpu_profiler.frame(1).is_none());
    assert!(state.tools.gpu_profiler.frame(50).is_none());
    assert!(state.tools.gpu_profiler.memory_sample.is_none());
    assert_eq!(state.tools.gpu_profiler.mode, Mode::Unknown);
    assert!(state.tools.gpu_profiler.adapter.is_empty());
    server_thread.join().unwrap();

    // Local frame using the overlapping frame_no is immediately visible with zero conflict.
    let local_no = state.tools.prof_frame_counter;
    state.tools.push_profiler_frame(crate::tool_state::ProfilerFrameSample::new(
        local_no,
        crate::tool_state::CpuStageTimes::first_stage(4.25),
        Default::default(),
    ));
    state.tools.gpu_profiler.record(local_no, crate::tool_state::frame_debugger_actions::Target::Scene, Frame::Pending);
    assert_eq!(state.tools.prof_frames.len(), 1);
    assert_eq!(state.tools.prof_frames[0].frame_no, local_no);
    assert!((state.tools.prof_frames[0].total_ms - 4.25).abs() < 1e-4);
    assert!(matches!(state.tools.gpu_profiler.frame(local_no), Some(Frame::Pending)));
}

#[test]
fn prof_remote_addr_accepts_typing_backspace_and_enter_commit() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    let server_thread = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _: RemoteProfilerControl = read_packet(&mut stream).unwrap();
        write_packet(&mut stream, &RemoteProfilerMessage::Hello(mock_hello())).unwrap();
        let _ = done_rx.recv_timeout(Duration::from_secs(3));
    });

    let mut state = EditorState::default();
    assert!(gpu_profiler_ui::command("ProfRemoteAddr", &mut state));
    assert_eq!(state.focused_input, crate::tool_state::FocusedInput::ProfRemoteAddr);
    for _ in 0..remote_profiler_client::DEFAULT_REMOTE_ADDR.len() {
        assert!(remote_profiler_client::addr_key(Some(winit::keyboard::KeyCode::Backspace), false, &mut state));
    }
    crate::keyboard::push_text(&mut state, &format!("{addr}x"));
    assert!(remote_profiler_client::addr_key(Some(winit::keyboard::KeyCode::Backspace), false, &mut state));
    assert_eq!(state.tools.remote_profiler.addr_draft.as_deref(), Some(addr.to_string().as_str()));

    assert!(remote_profiler_client::addr_key(Some(winit::keyboard::KeyCode::Enter), false, &mut state));
    assert_eq!(state.focused_input, crate::tool_state::FocusedInput::None);
    assert_eq!(state.tools.remote_profiler.addr_draft, None);
    assert_eq!(state.tools.remote_profiler.addr, addr.to_string());
    assert!(state.tools.remote_profiler.is_active());

    wait_poll(&mut state, |s| s.tools.remote_profiler.is_connected());
    assert!(gpu_profiler_ui::command("ProfRemoteConnectBtn", &mut state));
    let _ = done_tx.send(());
    server_thread.join().unwrap();
}

#[test]
fn remote_bar_renders_controls_and_compact_disconnect_visibility() {
    let app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let mut tree = me_ui::UiTree::new();
    let root = crate::profiler_panel::build_profiler_body(&mut tree, &app, &state, 960.0, 420.0);
    tree.set_root(root);
    tree.compute_layout(960.0, 420.0);

    for name in ["ProfRemoteBar", "ProfRemoteAddr", "ProfRemoteConnectBtn", "ProfRemoteStatus"] {
        assert!(tree.iter().any(|(_, node)| node.name == name), "missing {name}");
    }
    assert!(gpu_profiler_ui::command("ProfRemoteAddr", &mut state));
    assert_eq!(state.focused_input, crate::tool_state::FocusedInput::ProfRemoteAddr);
    assert!(state.status_message.contains(remote_profiler_client::DEFAULT_REMOTE_ADDR));

    // Short window (215..237) hides the full remote strip and keeps a compact disconnect button while active.
    state.tools.remote_profiler.state = ConnectionState::Connecting("127.0.0.1:19870".into());
    let mut short_tree = me_ui::UiTree::new();
    let short_root = crate::profiler_panel::build_profiler_body(&mut short_tree, &app, &state, 960.0, 220.0);
    short_tree.set_root(short_root);
    short_tree.compute_layout(960.0, 220.0);
    assert!(!short_tree.iter().any(|(_, node)| node.name == "ProfRemoteBar"));
    assert!(short_tree.iter().any(|(_, node)| node.name == "ProfRemoteConnectBtn"));
    assert!(short_tree.iter().any(|(_, node)| node.name == "ProfRemoteStatus"));
}
