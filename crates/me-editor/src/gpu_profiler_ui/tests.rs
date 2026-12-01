use super::*;
use crate::{controls_ctx::{find_named_rect, hover_name}, state::FocusPanel, tool_state::ProfilerFrameSample};
use me_ui::UiRect;
use winit::keyboard::KeyCode;

fn ready() -> Ready {
    Ready { span_ms: Some(3.5), sum_ms: Some(4.0), bubble_ms: Some(0.5), envelope_ms: Some(4.0),
        passes: (0..5).map(|i| Pass { label: format!("viewport_pass_{i}"), compute: false, ms: Some(0.8),
            interval_ms: Some([0.0, 0.8]), reason: None, tint: pk::INFO }).collect(), ..Default::default() }
}

fn fixture() -> EditorState {
    let mut state = EditorState::default();
    for no in 1..=14 {
        state.tools.prof_frames.push_back(ProfilerFrameSample::from_live(no, 4.0, 1.0, 3, 3, 0.0, 3, 0, false));
    }
    state.profiler_recording = true;
    state.tools.gpu_profiler.mode = Mode::Hardware;
    state.tools.gpu_profiler.period_ns = 1.0;
    state
}

fn layout(state: &EditorState, app: &me_app::App, w: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::profiler_panel::build_profiler_body(&mut tree, app, state, w, 180.0);
    tree.set_root(root);
    tree.compute_layout(w, 640.0);
    tree
}

fn rect_for(tree: &UiTree, name: &str) -> UiRect {
    find_named_rect(tree, name).unwrap_or_else(|| panic!("missing control {name}"))
}

fn hit(tree: &UiTree, id: &str, min_width: f32) {
    let r = rect_for(tree, id);
    assert!(r.width >= min_width && r.height >= 20.0 && r.x >= 0.0 && r.y >= 0.0 && r.x + r.width <= 880.0 && r.y + r.height <= 180.0, "{id}: {r:?}");
    assert_eq!(hover_name(tree, r.x + r.width * 0.5, r.y + r.height * 0.5), id);
}

#[test]
fn gpu_profiler_window_excludes_dropped_frames_and_unsupported_compute() {
    let mut view = View::default();
    view.record(1, Frame::Ready(ready()));
    view.record(5, Frame::Dropped("AnomalousCounterDelta"));
    let mut frame = ready();
    frame.passes.push(Pass { label: "particle_compute_2d".into(), compute: true, ms: None,
        interval_ms: None, reason: Some("Unsupported on Backend"), tint: pk::WARN });
    view.record(123, Frame::Ready(frame));
    view.record(124, Frame::Pending);

    let frame = view.window_stats(None);
    assert_eq!((frame.valid_count, frame.ready_count, frame.dropped_count), (1, 1, 1));
    assert_eq!((frame.mean, frame.p95, frame.drop_rate_pct), (Some(3.5), Some(3.5), Some(50.0)));
    assert_eq!(view.window_stats(Some(("viewport_pass_1", false))).p50, Some(0.8));
    assert_eq!(view.window_stats(Some(("viewport_pass_", true))).p50, Some(4.0));
    assert_eq!(view.window_stats(Some(("particle_compute_2d", false))).valid_count, 0);
}

#[test]
fn gpu_profiler_frozen_frame_survives_out_of_order_completions() {
    let mut state = fixture();
    let app = crate::build_editor_app(true);
    let view = &mut state.tools.gpu_profiler;
    view.record(10, Frame::Pending);
    view.record(12, Frame::Pending);
    let epoch = view.epoch;
    assert!(command("ProfGpuBar_10", &mut state));
    let waiting = layout(&state, &app, 880.0);
    rect_for(&waiting, "ProfGpuPendingCard");
    let view = &mut state.tools.gpu_profiler;
    view.focus = "ProfGpuSort_Ms".into();
    view.sort = Sort::Ms;
    view.table_scroll = 1;
    assert!(view.complete(epoch, 12, Frame::Ready(ready())));
    assert!(matches!(view.selected(Some(10)), Some((10, Frame::Pending))));
    assert!(view.complete(epoch, 10, Frame::Ready(ready())));
    assert_eq!(view.latest_ready, Some(12));
    assert_eq!((state.tools.prof_selected_frame_no, &*view.focus, view.sort, view.table_scroll), (Some(10), "ProfGpuSort_Ms", Sort::Ms, 1));
    let tree = layout(&state, &app, 880.0);
    let cpu = rect_for(&tree, "ProfCpuBar_10::cur");
    let gpu = rect_for(&tree, "ProfGpuBar_10::cur");
    assert_eq!(cpu.x, gpu.x);
    assert!((cpu.width - gpu.width).abs() < f32::EPSILON);
    assert!(command("ProfClearBtn", &mut state));
    assert!(!state.tools.gpu_profiler.complete(epoch, 10, Frame::Ready(ready())));
    assert!(state.tools.gpu_profiler.frames.is_empty());
    println!("GPU-UE-02 logical frame 10 remains frozen through F12->F10, latest=12; old epoch discarded");
}

#[test]
fn gpu_profiler_narrow_dock_hit_testing_and_keyboard() {
    let mut state = fixture();
    let mut app = crate::build_editor_app(true);
    state.open_dock_panel("profiler", "Profiler", &["project"]);
    state.focus_panel = FocusPanel::Profiler;
    state.tools.gpu_profiler.record(14, Frame::Ready(ready()));
    assert!(key(KeyCode::KeyG, &mut state, &mut app, false));
    assert!(command("ProfNextFrameBtn", &mut state));
    assert!(state.profiler_recording && state.tools.prof_selected_frame_no.is_none());
    let tree = layout(&state, &app, 880.0);
    for id in ["ProfRecordBtn", "ProfPrevFrameBtn", "ProfNextFrameBtn", "ProfCurrentBtn", "ProfClearBtn",
        "ProfTargetViewportBtn", "ProfInspectFrameDbgBtn", "ProfMod_Gpu", "ProfGpuSort_Calls", "ProfGpuSort_Share", "ProfGpuSort_Ms",
        "ProfGpuPassRow_0", "ProfGpuPassRow_1"] { hit(&tree, id, 20.0); }
    for id in ["ProfCpuBar_14", "ProfGpuBar_14"] { hit(&tree, id, 3.0); }
    assert_eq!(rect_for(&tree, "ProfCpuChartPlot").height, 26.0);
    assert_eq!(rect_for(&tree, "ProfGpuChartPlot").height, 26.0);
    assert_eq!(rect_for(&tree, "ProfGpuColHdr").height, 20.0);
    assert_eq!(rect_for(&tree, "ProfGpuTableBody").height, 46.0);

    for _ in 0..3 { assert!(key(KeyCode::ArrowDown, &mut state, &mut app, false)); }
    assert_eq!(state.tools.gpu_profiler.focus, "ProfGpuPassRow_2");
    assert_eq!(state.tools.gpu_profiler.table_scroll, 1);
    assert!(command("ProfTargetViewportBtn", &mut state));
    let tree = layout(&state, &app, 880.0);
    hit(&tree, "ProfTargetVp_Scene", 20.0);
    assert!(key(KeyCode::Tab, &mut state, &mut app, false));
    assert_eq!(state.tools.gpu_profiler.focus, "ProfTargetVp_Game");
    assert!(key(KeyCode::Escape, &mut state, &mut app, false));
    assert_eq!(state.tools.gpu_profiler.focus, "ProfTargetViewportBtn");
    assert!(key(KeyCode::ArrowLeft, &mut state, &mut app, true));
    assert_eq!(state.tools.prof_selected_frame_no, Some(4));
    assert!(!state.profiler_recording);
    assert!(key(KeyCode::ArrowRight, &mut state, &mut app, false));
    assert_eq!(state.tools.prof_selected_frame_no, Some(5));
    assert!(key(KeyCode::Escape, &mut state, &mut app, false));
    assert!(state.profiler_recording);
    assert!(key(KeyCode::KeyC, &mut state, &mut app, false));
    let tree = layout(&state, &app, 880.0);
    hit(&tree, "ProfScope_PlayerLoop", 20.0);
    let mut controls = crate::controls::EditorInputController::default();
    let axis = rect_for(&tree, "ProfSharedFrameAxis");
    controls.cursor_px = [axis.x + axis.width - 2.0, axis.y + axis.height * 0.5];
    controls.handle_mouse_button(winit::event::MouseButton::Left, winit::event::ElementState::Pressed, &tree, &mut state, &mut app, None);
    assert_eq!(state.focus_panel, FocusPanel::Profiler);
    controls.route_key(crate::keyboard::EditorKeyInput { code: Some(KeyCode::Space), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert!(!state.profiler_recording);
    let tree = layout(&state, &app, 420.0);
    assert!(rect_for(&tree, "ProfMod_Gpu").width >= 20.0);
    println!("GPU-UE-10 880x640/180: lanes 26+26, header 20, data 46, two 22 px rows; centers, scrolling, Esc and step verified");
}

#[test]
fn gpu_profiler_support_banners_distinguish_global_and_compute_modes() {
    let app = crate::build_editor_app(true);
    let mut state = fixture();
    for (mode, id) in [(Mode::Disabled, "ProfDisabledBanner"), (Mode::Unsupported, "ProfUnsupportedBanner")] {
        state.tools.gpu_profiler.mode = mode;
        let tree = layout(&state, &app, 880.0);
        rect_for(&tree, id);
        assert!(find_named_rect(&tree, "ProfGpuChartPlot").is_none());
        hit(&tree, "ProfScope_PlayerLoop", 20.0);
    }
    let mut sample = ready();
    sample.passes.truncate(2);
    sample.passes[1].compute = true;
    sample.passes[1].ms = None;
    sample.passes[1].reason = Some("Unsupported on Backend");
    state.tools.gpu_profiler.mode = Mode::Hardware;
    state.tools.gpu_profiler.gpu_tab = true;
    state.tools.gpu_profiler.sort = Sort::Calls;
    state.tools.gpu_profiler.record(14, Frame::Ready(sample));
    let tree = layout(&state, &app, 880.0);
    let text = |name: &str| tree.iter().find(|(_, n)| n.name == name).and_then(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()), _ => None,
    }).unwrap();
    assert_eq!(text("ProfGpuPassRow_0::ms"), "0.800 ms");
    assert_eq!(text("ProfGpuPassRow_1::ms"), "N/A");
    assert!(text("ProfGpuPassRow_1::name").contains("Unsupported on Backend"));
    println!("GPU-UE-08 UI: disabled, unsupported and render 0.800 ms / compute N/A");
}

#[test]
fn gpu_profiler_groups_real_bloom_labels_and_keeps_culled_nodes_separate() {
    let app = crate::build_editor_app(true);
    let mut state = fixture();
    let mut frame = ready();
    frame.passes.truncate(2);
    frame.passes[0].label = "bloom_prefilter".into();
    frame.passes[1].label = "bloom_down1".into();
    frame.passes.push(Pass { label: "bloom_5mip_kawase".into(), compute: false, ms: None, interval_ms: None,
        reason: Some("Culled (0 queries)"), tint: pk::DIM });
    state.tools.gpu_profiler.record(14, Frame::Ready(frame));
    assert!(command("ProfDetailTab_Gpu", &mut state));
    let tree = layout(&state, &app, 880.0);
    hit(&tree, "ProfGpuPassRow_bloom_pyramid", 20.0);
    assert!(find_named_rect(&tree, "ProfGpuPassRow_2").is_none());
    assert!(command("ProfShowCulledToggle", &mut state));
    let tree = layout(&state, &app, 880.0);
    hit(&tree, "ProfGpuPassRow_2", 20.0);
    assert!(command("ProfGpuPassRow_bloom_pyramid", &mut state));
    let tree = layout(&state, &app, 880.0);
    hit(&tree, "ProfGpuPassRow_0", 20.0);
    assert!(command("ProfGpuView_Intervals", &mut state));
    let tree = layout(&state, &app, 880.0);
    assert!(find_named_rect(&tree, "ProfGpuPassRow_0::interval").is_some());
    assert!(find_named_rect(&tree, "ProfGpuPassRow_bloom_pyramid").is_none());
    println!("GPU-UE-03/04 UI: interval view and real Bloom labels, culled row separated");
}
