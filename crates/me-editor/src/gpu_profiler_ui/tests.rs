use super::*;
use crate::{controls_ctx::{find_named_rect, hover_name}, state::FocusPanel, tool_state::{CpuStage, CpuStageTimer, CpuStageTimes, ProfilerFrameSample}};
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
        state.tools.push_profiler_frame(ProfilerFrameSample::new(no, CpuStageTimes::first_stage(4.0), Default::default()));
    }
    state.profiler_recording = true;
    state.tools.gpu_profiler.mode = Mode::Hardware;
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

mod cpu_scope;

#[test]
fn profiler_cpu_project_scope_is_measured_and_folds_with_workspace() {
    use crate::profiler_cpu::Scope;
    use std::time::Instant;

    let mut app = crate::build_editor_app(true);
    let mut state = fixture();
    state.open_dock_panel("project", "Project", &["console"]);
    let mut timer = CpuStageTimer::new_native(Instant::now());
    timer.finish_stage(CpuStage::Update, Instant::now());
    for _ in 0..2 {
        let tree = crate::workspace::layout_published_workspace(&mut app, &state, 1200.0, 760.0);
        rect_for(&tree, "ProjectMain");
    }
    timer.finish_stage(CpuStage::Ui, Instant::now());
    let sample = ProfilerFrameSample::new(15, timer.finish(), Default::default());
    assert_eq!(sample.times.details.get(Scope::Workspace).unwrap().calls, 2);
    assert_eq!(sample.times.details.get(Scope::ProjectPanel).unwrap().calls, 2);
    assert!(sample.times.details.get(Scope::WorkspaceLayout).unwrap().calls >= 2);
    assert!(sample.times.details.get(Scope::Paint).is_none());
    state.tools.push_profiler_frame(sample);

    let layout = |state: &EditorState, app: &me_app::App| {
        let mut tree = UiTree::new();
        let root = crate::profiler_panel::build_profiler_body(&mut tree, app, state, 880.0, 500.0);
        tree.set_root(root);
        tree.compute_layout(880.0, 500.0);
        tree
    };
    let tree = layout(&state, &app);
    let workspace = rect_for(&tree, "ProfScope_Workspace");
    let project = rect_for(&tree, "ProfScope_ProjectPanel");
    assert!(workspace.y < project.y);
    assert!(tree.iter().any(|(_, node)| node.name == "ProfScope_ProjectPanel::nm"
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text.ends_with("×2"))));
    assert!(find_named_rect(&tree, "ProfScope_Paint").is_none());

    assert!(crate::tool_actions::handle_tool_command("ProfScope_Workspace", &mut state, &mut app));
    let folded = layout(&state, &app);
    rect_for(&folded, "ProfScope_Workspace");
    assert!(find_named_rect(&folded, "ProfScope_ProjectPanel").is_none());
    assert!(find_named_rect(&folded, "ProfScope_WorkspaceLayout").is_none());
}

#[test]
fn profiler_cpu_records_only_observed_stages_and_clear_leaves_no_sample() {
    use std::time::{Duration, Instant};

    let start = Instant::now();
    let mut timer = CpuStageTimer::new(start);
    timer.finish_stage(CpuStage::Update, start + Duration::from_millis(2));
    timer.finish_stage(CpuStage::Ui, start + Duration::from_millis(5));
    timer.finish_stage(CpuStage::Present, start + Duration::from_millis(9));
    let sample = ProfilerFrameSample::new(22, timer.finish(), Default::default());
    assert_eq!(sample.total_ms, 9.0);
    assert_eq!(sample.times.stages().map(|(stage, ms)| (stage.id(), ms)).collect::<Vec<_>>(),
        [("Update", 2.0), ("Ui", 3.0), ("Present", 4.0)]);

    let mut state = fixture();
    state.tools.push_profiler_frame(sample);
    let app = crate::build_editor_app(true);
    assert!(command("ProfCpuBar_22", &mut state));
    let tree = layout(&state, &app, 880.0);
    rect_for(&tree, "ProfCpuScopeNotice");
    assert!(find_named_rect(&tree, "ProfDeepToggle").is_none());
    assert!(find_named_rect(&tree, "ProfCol_Gc").is_none());

    state.tools.gpu_profiler.record(22, Target::Scene, Frame::Pending);
    let epoch = state.tools.gpu_profiler.epoch;
    assert!(command("ProfClearBtn", &mut state));
    assert!(state.tools.prof_frames.is_empty());
    assert!(state.tools.gpu_profiler.frames.is_empty());
    assert!(state.tools.prof_selected_frame_no.is_none());
    assert!(!state.profiler_recording);
    assert!(!state.tools.gpu_profiler.complete(epoch, 22, Frame::Ready(ready())));
    let tree = layout(&state, &app, 880.0);
    rect_for(&tree, "ProfCpuEmpty");
    assert!(find_named_rect(&tree, "ProfScope_Redraw").is_none());
    assert!(command("ProfCurrentBtn", &mut state));
    assert!(state.profiler_recording);
}

#[test]
fn gpu_profiler_frame_window_excludes_other_targets_and_missing_samples() {
    let mut view = View::default();
    view.record(1, Target::Game, Frame::Ready(ready()));
    view.record(5, Target::Game, Frame::Dropped("AnomalousCounterDelta"));
    view.record(123, Target::Game, Frame::Ready(ready()));
    view.record(124, Target::Game, Frame::Pending);

    let mut scene = ready();
    scene.span_ms = Some(6.0);
    view.record(122, Target::Scene, Frame::Ready(scene));

    let frame = view.window_stats(Target::Game);
    assert_eq!((frame.valid_count, frame.ready_count, frame.dropped_count), (1, 1, 1));
    assert_eq!((frame.mean, frame.p95, frame.drop_rate_pct), (Some(3.5), Some(3.5), Some(50.0)));
    assert_eq!(view.window_stats(Target::Scene).p50, Some(6.0));
}

#[test]
fn gpu_profiler_visible_window_columns_keep_per_frame_pass_totals() {
    let mut state = EditorState::default();
    let view = &mut state.tools.gpu_profiler;
    let data = |passes: &[(&str, Option<f64>)]| Frame::Ready(Ready {
        passes: passes.iter().map(|&(label, ms)| Pass { label: label.into(), ms, compute: false, interval_ms: None, reason: None, tint: pk::INFO }).collect(),
        ..Default::default()
    });
    view.record(3, Target::Game, data(&[("shade", Some(99.0)), ("shade", Some(88.0)), ("bloom_a", Some(11.0)), ("bloom_b", Some(12.0)), ("blit", Some(8.0)), ("dead", None)]));
    view.record(11, Target::Game, data(&[("shade", Some(1_000.0)), ("dead", Some(1.0))]));
    view.record(12, Target::Game, data(&[("shade", Some(1.0)), ("shade", Some(2.0)), ("bloom_a", Some(4.0)), ("bloom_b", Some(5.0))]));
    view.record(30, Target::Scene, data(&[("shade", Some(2_000.0)), ("bloom_b", Some(3_000.0)), ("dead", Some(2.0))]));
    view.record(60, Target::Game, data(&[("shade", Some(1.0)), ("bloom_a", Some(2.0)), ("bloom_b", None), ("blit", Some(0.0))]));
    view.record(65, Target::Game, Frame::Pending);
    view.record(90, Target::Game, Frame::Dropped("ReadbackAborted"));
    view.record(111, Target::Game, Frame::NotSampled("Skipped"));
    view.record(130, Target::Game, data(&[("shade", None), ("bloom_b", Some(7.0)), ("blit", Some(12.0)), ("bloom-unrelated", Some(500.0)), ("dead", None)]));
    view.record(131, Target::Scene, Frame::Pending);
    view.actual = Target::Scene;
    view.expanded.insert("bloom_pyramid".into());
    state.tools.prof_selected_frame_no = Some(3);

    let table = |state: &EditorState| {
        let mut tree = UiTree::new();
        let root = tree.spawn("ProfilerBody", WidgetKind::Panel, UiStyle::default());
        detail::build(&mut tree, root, state, 660.0, 240.0, true);
        tree
    };
    let window = |tree: &UiTree, row: &str| {
        let id = format!("ProfGpuPassRow_{row}::window");
        tree.iter().find_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if node.name == id => Some(text.clone()),
            _ => None,
        }).unwrap()
    };
    let expected = [
        ("0", "1.000 ms / 3.000 ms"), ("1", "1.000 ms / 3.000 ms"),
        ("2", "2.000 ms / 4.000 ms"), ("3", "5.000 ms / 7.000 ms"),
        ("4", "0.000 ms / 12.000 ms"), ("5", "N/A / N/A"),
        ("bloom_pyramid", "7.000 ms / 9.000 ms"),
    ];
    let tree = table(&state);
    for (row, value) in expected { assert_eq!(window(&tree, row), value, "{row}"); }
    state.tools.gpu_profiler.record(250, Target::Scene, Frame::Pending);
    let tree = table(&state);
    for (row, _) in expected { assert_eq!(window(&tree, row), "N/A / N/A", "{row}"); }
}

#[test]
fn gpu_profiler_frozen_frame_survives_out_of_order_completions() {
    let mut state = fixture();
    let app = crate::build_editor_app(true);
    let view = &mut state.tools.gpu_profiler;
    view.record(10, Target::Game, Frame::Pending);
    view.record(12, Target::Scene, Frame::Pending);
    view.actual = Target::Scene;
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
    assert_eq!(view.frame_target(10), Some(Target::Game));
    assert_eq!((state.tools.prof_selected_frame_no, &*view.focus, view.sort, view.table_scroll), (Some(10), "ProfGpuSort_Ms", Sort::Ms, 1));
    let tree = layout(&state, &app, 880.0);
    assert!(tree.iter().any(|(_, node)| node.name == "ProfDetailBar::frame"
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains("Game #10"))));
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
    state.tools.gpu_profiler.record(14, Target::Game, Frame::Ready(ready()));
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
    hit(&tree, "ProfScope_Redraw", 20.0);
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
fn gpu_profiler_timeline_uses_measured_sum_with_pass_fallback() {
    let app = crate::build_editor_app(true);
    let (bottom, top, untimed, culled) = ([0.1, 0.2, 0.3, 1.0], [0.4, 0.5, 0.6, 1.0], [0.7, 0.8, 0.9, 1.0], [0.2, 0.4, 0.6, 1.0]);
    let bands = |sum_ms| {
        let mut state = fixture();
        let passes = [(Some(1.0), bottom, None), (None, untimed, Some("Untimed (>128 cap)")),
            (Some(3.0), top, None), (None, culled, Some("Culled (0 queries)"))].into_iter().map(|(ms, tint, reason)| Pass {
            label: String::new(), compute: false, ms, interval_ms: None, reason, tint,
        }).collect();
        state.tools.gpu_profiler.record(14, Target::Game, Frame::Ready(Ready { span_ms: Some(3.5), sum_ms, truncated: 1, culled: 1, passes, ..Default::default() }));
        let tree = layout(&state, &app, 880.0);
        let gpu = rect_for(&tree, "ProfGpuBar_14");
        me_ui::UiPainter::collect(&tree).sdf_rects.into_iter().filter(|inst| inst.bounds[0] == gpu.x.round()
            && (gpu.y.round()..(gpu.y + gpu.height).round()).contains(&inst.bounds[1]))
            .map(|inst| (inst.fill_color, inst.bounds)).collect::<Vec<_>>()
    };
    let measured = bands(Some(4.0));
    assert_eq!(measured.iter().map(|(color, _)| *color).collect::<Vec<_>>(), [bottom, top, with_alpha(pk::WHITE, 0.25), pk::WARN]);
    for missing in [None, Some(0.0), Some(-1.0), Some(f64::NAN), Some(f64::INFINITY)] {
        assert_eq!(bands(missing), measured);
    }
}

#[test]
fn gpu_profiler_full_timeline_batches_bands_and_preserves_frame_input() {
    use crate::{controls::EditorInputController, tool_state::MAX_PROFILER_FRAMES};
    use me_ui::UiPainter;
    use winit::event::{ElementState, MouseButton};

    let mut state = EditorState::default();
    let mut app = crate::build_editor_app(true);
    let frame_no = |index: usize| 10_000 + 2 * index as u64;
    let selected = frame_no(120);
    let hover = frame_no(121);
    let (bottom, top, tiny) = ([0.1, 0.2, 0.3, 1.0], [0.4, 0.5, 0.6, 1.0], [0.7, 0.8, 0.9, 1.0]);
    for i in 0..MAX_PROFILER_FRAMES {
        let no = frame_no(i);
        let times = CpuStageTimes::from_stages([Some(2.0); 6], Default::default());
        state.tools.push_profiler_frame(ProfilerFrameSample::new(no, times, Default::default()));
        let passes = (0..128).map(|j| Pass { label: String::new(), compute: false, ms: Some(if j == 0 { 0.000_001 } else { 1.0 }),
            interval_ms: None, reason: None, tint: if j == 0 { tiny } else if j < 64 { bottom } else { top } }).collect();
        state.tools.gpu_profiler.record(no, Target::Game, Frame::Ready(Ready { span_ms: Some(6.0), truncated: usize::from(no == selected), passes, ..Default::default() }));
    }
    let cpu_name = format!("ProfCpuBar_{selected}");
    let gpu_name = format!("ProfGpuBar_{selected}");
    let hover_name_id = format!("ProfGpuBar_{hover}");
    state.focus_panel = FocusPanel::Profiler;
    state.tools.prof_selected_frame_no = Some(selected);
    state.tools.gpu_profiler.focus.clone_from(&gpu_name);
    state.hovered.clone_from(&hover_name_id);

    let (width, height) = (8.0 + 3.0 * MAX_PROFILER_FRAMES as f32, 96.0);
    let mut tree = UiTree::new_reusing_layout();
    tree.set_scale_factor(1.5);
    let root = tree.spawn("ProfilerBody", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), gap: 0.0, clip_children: true, ..Default::default() });
    timeline(&mut tree, root, &state, width, height, 16.67);
    finish(&mut tree, root, &state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    let hover_rect = rect_for(&tree, &hover_name_id);
    state.tools.gpu_profiler.set_timeline_pointer([hover_rect.x + hover_rect.width * 0.5, hover_rect.y + hover_rect.height * 0.5]);
    finalize_timeline_hover(&mut tree, &state);

    let bars = tree.iter().filter(|(_, node)| matches!(node.kind, WidgetKind::Button { .. })
        && (node.name.starts_with("ProfCpuBar_") || node.name.starts_with("ProfGpuBar_"))).collect::<Vec<_>>();
    assert_eq!(bars.len(), 2 * MAX_PROFILER_FRAMES);
    assert!(tree.len() <= 2 * MAX_PROFILER_FRAMES + 25, "{} nodes", tree.len());
    assert!(bars.iter().all(|(_, node)| node.children.is_empty() || node.name == cpu_name || node.name == gpu_name));
    assert_eq!(state.tools.gpu_profiler.focus_order.borrow().as_slice(), &[cpu_name.clone(), gpu_name.clone()]);
    let cpu_cursor = rect_for(&tree, &format!("{cpu_name}::cur"));
    let gpu_cursor = rect_for(&tree, &format!("{gpu_name}::cur"));
    assert_eq!((cpu_cursor.x, cpu_cursor.width), (gpu_cursor.x, gpu_cursor.width));

    let paint = UiPainter::collect(&tree);
    let instances = &paint.sdf_rects;
    assert!(instances.len() < 12 * MAX_PROFILER_FRAMES, "{} paint instances", instances.len());
    let count = |color| instances.iter().filter(|inst| inst.fill_color == color).count();
    assert_eq!((count(bottom), count(top), count(tiny)), (MAX_PROFILER_FRAMES, MAX_PROFILER_FRAMES, 0));
    assert_eq!(count(crate::profiler_panel::stage_color(CpuStage::Update)), MAX_PROFILER_FRAMES);
    assert_eq!(count(pk::WARN), 1);
    assert_eq!(count(with_alpha(pk::WHITE, 0.07)), 1);
    let gpu = rect_for(&tree, &gpu_name);
    let pixel = |coord: f32| (coord * tree.scale_factor).round();
    let gpu_y = pixel(gpu.y)..pixel(gpu.y + gpu.height);
    let index = |color| instances.iter().position(|inst| inst.bounds[0] == pixel(gpu.x) && gpu_y.contains(&inst.bounds[1]) && inst.fill_color == color).unwrap();
    let warn = &instances[index(pk::WARN)];
    assert!(index(bottom) < index(top) && index(top) < index(pk::WARN) && index(pk::WARN) < index(with_alpha(pk::WHITE, 0.14)));
    let plot = rect_for(&tree, "ProfGpuChartPlot");
    assert_eq!(warn.clip_rect, [plot.x, plot.y, plot.width, plot.height].map(|v| v * tree.scale_factor));
    assert!(instances.iter().any(|inst| inst.bounds[0] == gpu.x * tree.scale_factor && inst.bounds[1] == gpu.y * tree.scale_factor && inst.border_color == pk::PINK));

    let mut controls = EditorInputController::default();
    let cpu_first = format!("ProfCpuBar_{}", frame_no(0));
    for (name, no, gpu) in [(&hover_name_id, hover, true), (&cpu_first, frame_no(0), false)] {
        let r = rect_for(&tree, name);
        controls.cursor_px = [r.x + r.width * 0.5, r.y + r.height * 0.5];
        assert_eq!(hover_name(&tree, controls.cursor_px[0], controls.cursor_px[1]), name.as_str());
        controls.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert_eq!(state.tools.prof_selected_frame_no, Some(no));
        assert_eq!(state.tools.gpu_profiler.focus(), name.as_str());
        assert_eq!(state.tools.gpu_profiler.gpu_tab, gpu);
    }
    assert!(key(KeyCode::ArrowRight, &mut state, &mut app, false));
    assert_eq!(state.tools.prof_selected_frame_no, Some(frame_no(1)));
    assert_eq!(state.tools.gpu_profiler.focus(), format!("ProfCpuBar_{}", frame_no(1)));
}

#[test]
fn gpu_profiler_stationary_hover_tracks_clicked_frame_through_history_scroll() {
    use crate::controls::EditorInputController;
    use winit::event::{ElementState, MouseButton};

    let mut state = EditorState::default();
    let mut app = crate::build_editor_app(true);
    let mut controls = EditorInputController::default();
    state.profiler_recording = true;
    for no in 1..=300 {
        state.tools.push_profiler_frame(ProfilerFrameSample::new(no, CpuStageTimes::first_stage(4.0), Default::default()));
    }
    let build = |state: &EditorState| {
        let (width, height) = (128.0, 64.0);
        let mut tree = UiTree::new();
        let root = tree.spawn("ProfilerBody", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(height), gap: 0.0, clip_children: true, ..Default::default() });
        timeline(&mut tree, root, state, width, height, 16.67);
        tree.set_root(root);
        tree.compute_layout(width, height);
        finalize_timeline_hover(&mut tree, state);
        tree
    };
    let tree = build(&state);
    let anchor = rect_for(&tree, "ProfCpuBar_299");
    let point = [anchor.x, anchor.y + anchor.height * 0.5];
    let old_hover = hover_name(&tree, point[0], point[1]);
    assert_eq!(old_hover, "ProfCpuBar_299");
    controls.handle_cursor_moved_with_hover(point[0], point[1], Some(&tree), Some(&old_hover), &mut state, &mut app);
    state.hovered = old_hover;

    state.tools.push_profiler_frame(ProfilerFrameSample::new(301, CpuStageTimes::first_stage(4.0), Default::default()));
    let live = build(&state);
    let marker = "ProfCpuChartPlot::hover";
    let live_hover = hover_name(&live, point[0], point[1]);
    assert_eq!(live_hover, "ProfCpuBar_300");
    assert_eq!(rect_for(&live, marker), rect_for(&live, &live_hover));
    assert_eq!(state.hovered, "ProfCpuBar_299");

    assert!(scroll(&mut state, &live, point, [28.0, 0.0]));
    let frozen = build(&state);
    let frozen_hover = hover_name(&frozen, point[0], point[1]);
    assert_ne!(frozen_hover, live_hover);
    assert_eq!(rect_for(&frozen, marker), rect_for(&frozen, &frozen_hover));
    assert!(command("ProfTargetViewportBtn", &mut state));
    assert_eq!(rect_for(&build(&state), marker).width, 0.0);
    assert!(command("ProfPopupBackdrop", &mut state));
    let expected = frozen_hover.strip_prefix("ProfCpuBar_").unwrap().parse().unwrap();
    controls.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &frozen, &mut state, &mut app, None);
    assert_eq!(state.tools.prof_selected_frame_no, Some(expected));
    assert_eq!(state.tools.gpu_profiler.focus(), frozen_hover);
    controls.handle_window_cursor_left(&mut state, &mut app);
    assert!(state.hovered.is_empty());
    assert_eq!(rect_for(&build(&state), marker).width, 0.0);
}

#[test]
fn gpu_profiler_capture_hover_names_a_frame_until_a_pointer_is_available() {
    let mut state = fixture();
    let app = crate::build_editor_app(true);
    for no in 299..=300 {
        state.tools.push_profiler_frame(ProfilerFrameSample::new(no, CpuStageTimes::first_stage(4.0), Default::default()));
    }
    state.hovered = "ProfCpuBar_299".into();
    let build = |state: &EditorState| {
        let mut tree = layout(state, &app, 880.0);
        finalize_timeline_hover(&mut tree, state);
        tree
    };
    let marker = "ProfCpuChartPlot::hover";
    let capture = build(&state);
    assert_eq!(rect_for(&capture, marker), rect_for(&capture, "ProfCpuBar_299"));
    assert_eq!(me_ui::UiPainter::collect(&capture).sdf_rects.iter().filter(|inst| inst.fill_color == with_alpha(pk::WHITE, 0.07)).count(), 1);

    let r = rect_for(&capture, "ProfCpuBar_300");
    state.tools.gpu_profiler.set_timeline_pointer([r.x + r.width * 0.5, r.y + r.height * 0.5]);
    assert_eq!(rect_for(&build(&state), marker), r);
    state.tools.gpu_profiler.set_timeline_pointer([-1.0, -1.0]);
    assert_eq!(rect_for(&build(&state), marker).width, 0.0);
}

#[test]
fn gpu_profiler_timeline_hover_respects_build_settings_backdrop() {
    let mut state = fixture();
    let app = crate::build_editor_app(true);
    let mut tree = layout(&state, &app, 880.0);
    state.hovered = "ProfCpuBar_14".into();
    let r = rect_for(&tree, &state.hovered);
    let [x, y] = [r.x + r.width * 0.5, r.y + r.height * 0.5];
    state.tools.gpu_profiler.set_timeline_pointer([x, y]);
    assert_eq!(hover_name(&tree, x, y), state.hovered);

    state.active_modal = crate::state::ActiveModal::BuildSettings;
    let root = tree.root().unwrap();
    crate::modal_windows::attach_active_modal(&mut tree, root, &app, &state, 880.0, 640.0);
    tree.compute_layout(880.0, 640.0);
    assert_eq!(rect_for(&tree, &state.hovered), r);
    assert_eq!(hover_name(&tree, x, y), "ModalBackdrop");
    finalize_timeline_hover(&mut tree, &state);
    assert_eq!(rect_for(&tree, "ProfCpuChartPlot::hover").width, 0.0);
}

#[test]
fn gpu_profiler_native_escape_closes_popups_before_resuming_frozen_history() {
    use crate::{controls::EditorInputController, keyboard::EditorKeyInput};
    use winit::event::{ElementState, MouseButton};

    let mut state = fixture();
    let mut app = crate::build_editor_app(true);
    let mut controls = EditorInputController::default();
    state.open_dock_panel("profiler", "Profiler", &["project"]);
    state.tools.gpu_profiler.record(14, Target::Game, Frame::Ready(ready()));
    assert!(command("ProfGpuBar_14", &mut state));
    assert!(!state.profiler_recording);

    let escape = |controls: &mut EditorInputController, state: &mut EditorState, app: &mut me_app::App| {
        for (pressed, repeat) in [(true, false), (true, true), (false, false)] {
            controls.route_key(EditorKeyInput { code: Some(KeyCode::Escape), pressed, repeat, text: None }, state, app, None);
        }
    };
    for opener in ["ProfTargetViewportBtn", "ProfGpuDetails"] {
        let tree = layout(&state, &app, 880.0);
        hit(&tree, opener, 20.0);
        let rect = rect_for(&tree, opener);
        controls.cursor_px = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        for edge in [ElementState::Pressed, ElementState::Released] {
            controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut state, &mut app, None);
        }
        assert!(state.tools.gpu_profiler.popup.is_some(), "{opener}");
        assert_eq!(state.focus_panel, FocusPanel::Profiler);
        let tree = layout(&state, &app, 880.0);
        rect_for(&tree, "ProfPopupBackdrop");

        escape(&mut controls, &mut state, &mut app);
        assert!(state.tools.gpu_profiler.popup.is_none(), "{opener}");
        assert_eq!(state.tools.gpu_profiler.focus, opener);
        assert_eq!(state.focus_panel, FocusPanel::Profiler);
        assert_eq!(state.tools.prof_selected_frame_no, Some(14));
        assert!(!state.profiler_recording);
        let tree = layout(&state, &app, 880.0);
        assert!(find_named_rect(&tree, "ProfPopupBackdrop").is_none());
        hit(&tree, "ProfClearBtn", 20.0);
    }

    escape(&mut controls, &mut state, &mut app);
    assert!(state.profiler_recording);
    assert_eq!(state.tools.prof_selected_frame_no, None);
    assert_eq!(state.tools.gpu_profiler.focus, "ProfCurrentBtn");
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
        hit(&tree, "ProfScope_Redraw", 20.0);
    }
    let mut sample = ready();
    sample.passes.truncate(2);
    sample.passes[1].compute = true;
    sample.passes[1].ms = None;
    sample.passes[1].reason = Some("Unsupported on Backend");
    state.tools.gpu_profiler.mode = Mode::Hardware;
    state.tools.gpu_profiler.gpu_tab = true;
    state.tools.gpu_profiler.sort = Sort::Calls;
    state.tools.gpu_profiler.record(14, Target::Game, Frame::Ready(sample));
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
    state.tools.gpu_profiler.record(14, Target::Game, Frame::Ready(frame));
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

#[test]
fn profiler_cpu_self_columns_and_timeline_view_render_all_stages() {
    use crate::profiler_cpu::{Details, Scope};
    use crate::tool_state::{CpuStageTimes, ProfilerFrameSample, ProfilerViewMode};

    let mut app = crate::build_editor_app(true);
    let mut state = fixture();
    let mut details = Details::default();
    details.set(Scope::Workspace, 2.0, 1);
    details.set(Scope::ProjectPanel, 0.8, 2);
    let times = CpuStageTimes::from_stages([Some(1.0), Some(3.0), Some(0.5), Some(0.2), Some(1.3), Some(0.3)], details);
    state.tools.push_profiler_frame(ProfilerFrameSample::new(30, times, Default::default()));
    assert!(command("ProfCpuBar_30", &mut state));

    let build = |s: &EditorState, a: &me_app::App| {
        let mut tree = UiTree::new();
        let root = crate::profiler_panel::build_profiler_body(&mut tree, a, s, 960.0, 460.0);
        tree.set_root(root);
        tree.compute_layout(960.0, 460.0);
        tree
    };
    let hier = build(&state, &app);
    for id in ["ProfCol_SelfPct", "ProfCol_Calls", "ProfCol_SelfTime", "ProfScope_Ui::c_self_ms", "ProfScope_Workspace::c_self_ms"] {
        assert!(find_named_rect(&hier, id).is_some(), "missing {id}");
    }
    assert!(crate::tool_actions::handle_tool_command("ProfView_Timeline", &mut state, &mut app));
    assert_eq!(state.tools.prof_view, ProfilerViewMode::Timeline);
    let tl = build(&state, &app);
    for id in ["ProfTimelineRuler", "ProfTl_Redraw", "ProfTl_Update", "ProfTl_Ui", "ProfTl_Workspace", "ProfTl_ProjectPanel"] {
        let r = find_named_rect(&tl, id).unwrap_or_else(|| panic!("missing {id}"));
        assert!(r.width > 0.0 && r.x + r.width <= 960.1, "{id} {r:?}");
    }
}
