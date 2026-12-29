use super::*;

#[test]
fn gpu_profiler_growing_history_keeps_layout_slots_inert_until_filled() {
    let mut state = fixture();
    let build = |state: &EditorState, width| {
        let mut tree = UiTree::new_reusing_layout();
        tree.set_scale_factor(1.5);
        let root = tree.spawn("ProfilerBody", WidgetKind::Panel, UiStyle { gap: 0.0, width: Some(width), height: Some(100.0), ..Default::default() });
        tree.set_root(root);
        timeline(&mut tree, root, state, width, 100.0, 16.67);
        tree.compute_layout(width, 100.0);
        tree
    };
    let before = build(&state, 880.0);
    state.tools.push_profiler_frame(ProfilerFrameSample::new(15, CpuStageTimes::first_stage(4.0), Default::default()));
    let after = build(&state, 880.0);
    assert_eq!(before.len(), after.len());
    for lane in ["Cpu", "Gpu"] {
        let plot = format!("Prof{lane}ChartPlot");
        let slot = rect_for(&before, &format!("{plot}::slot_15"));
        let x = slot.x + 0.5 * slot.width;
        let y = slot.y + 0.5 * slot.height;
        assert_eq!(before.get(before.hit_test(x, y).unwrap()).unwrap().name, plot);
        assert_eq!(hover_name(&after, x, y), format!("Prof{lane}Bar_1"));
        hit(&after, &format!("Prof{lane}Bar_15"), 3.0);
        assert_eq!(rect_for(&before, &format!("Prof{lane}Bar_14")), rect_for(&after, &format!("Prof{lane}Bar_15")));
    }
    let narrow = build(&state, 38.0);
    assert!(narrow.iter().all(|(_, node)| !node.name.contains("::slot_")));
    assert!(find_named_rect(&narrow, "ProfCpuBar_5").is_none());
    assert!(find_named_rect(&narrow, "ProfCpuBar_6").is_some());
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
fn gpu_profiler_timeline_projects_completed_samples_for_each_scale() {
    let mut view = View::default();
    view.record(14, Target::Game, Frame::Pending);
    assert!(view.frames[&14].timeline_stack().is_none());
    let pass = Pass { label: String::new(), compute: false, ms: Some(2.0), interval_ms: None, reason: None, tint: pk::OK };
    assert!(view.complete(view.epoch, 14, Frame::Ready(Ready { span_ms: Some(4.0), passes: vec![pass.clone()], ..Default::default() })));
    let stack = view.frames[&14].timeline_stack().unwrap();
    let mut bands = Vec::new();
    for (lane_h, plot_h, scale, expected_top) in [(24.0, 12.0, 8.0, 18.0), (24.0, 12.0, 6.0, 16.0), (36.0, 24.0, 8.0, 24.0), (24.0, 12.0, 8.0, 18.0)] {
        bands.clear();
        assert_eq!(stack.append_bands(&mut bands, lane_h, plot_h, scale), expected_top);
        assert_eq!((bands.len(), bands[0].top, bands[0].bottom, bands[0].color), (2, expected_top, lane_h, pk::OK));
    }
    view.record(14, Target::Scene, Frame::Ready(Ready { span_ms: Some(2.0), passes: vec![pass], ..Default::default() }));
    bands.clear();
    assert_eq!(view.frames[&14].timeline_stack().unwrap().append_bands(&mut bands, 24.0, 12.0, 8.0), 21.0);
}

#[test]
#[ignore = "explicit full-history Profiler timeline CPU benchmark"]
fn gpu_profiler_timeline_bands_benchmark() {
    use crate::tool_state::MAX_PROFILER_FRAMES;
    use std::{hint::black_box, time::Duration};

    let mut state = EditorState::default();
    let view = &mut state.tools;
    for index in 0..MAX_PROFILER_FRAMES {
        let no = index as u64 + 1;
        let times = CpuStageTimes::from_stages([Some(2.0); 6], Default::default());
        view.push_profiler_frame(ProfilerFrameSample::new(no, times, Default::default()));
        let passes = (0..128).map(|pass| Pass {
            label: String::new(), compute: false, ms: Some(0.125), interval_ms: None,
            reason: None, tint: if pass / 16 % 2 == 0 { pk::OK } else { pk::INFO },
        }).collect();
        view.gpu_profiler.record(no, Target::Game, Frame::Ready(Ready { span_ms: Some(8.0), passes, ..Default::default() }));
    }
    state.tools.prof_selected_frame_no = Some(150);
    const WIDTH: f32 = 8.0 + 3.0 * MAX_PROFILER_FRAMES as f32;
    const HEIGHT: f32 = 110.0;
    let build = |state: &EditorState, height| {
        let mut tree = UiTree::new_reusing_layout();
        let root = tree.spawn("ProfilerBody", WidgetKind::Panel, UiStyle { gap: 0.0, ..Default::default() });
        tree.set_root(root);
        timeline(&mut tree, root, state, WIDTH, height, 16.67);
        tree
    };
    let paint = |mut tree: UiTree| {
        tree.compute_layout(WIDTH, HEIGHT);
        me_ui::UiPainter::collect(&tree).sdf_rects.into_iter().map(|instance| (instance.bounds, instance.clip_rect, instance.fill_color)).collect::<Vec<_>>()
    };
    let first = paint(build(&state, HEIGHT));
    assert_eq!(paint(build(&state, HEIGHT)), first);
    black_box(build(&state, HEIGHT + 8.0));
    assert_eq!(paint(build(&state, HEIGHT)), first);

    let timed = |state: &EditorState| {
        let start = Instant::now();
        let tree = black_box(build(state, HEIGHT));
        let elapsed = start.elapsed();
        drop(tree);
        elapsed
    };
    let (mut cold, mut warm) = (Vec::new(), Vec::new());
    for _ in 0..40 {
        for row in state.tools.gpu_profiler.frames.values_mut() { row.timeline_stack.take(); }
        cold.push(timed(&state));
        warm.push(timed(&state));
    }
    let median_us = |samples: &mut [Duration]| {
        samples.sort_unstable();
        samples[samples.len() / 2].as_secs_f64() * 1_000_000.0
    };
    eprintln!("GPU timeline build median: cold {:.1} µs, warm {:.1} µs", median_us(&mut cold), median_us(&mut warm));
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
    let focus_plots = timeline(&mut tree, root, &state, width, height, 16.67);
    input::remember_focus(&mut tree, root, &state, focus_plots);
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
fn gpu_profiler_narrow_timeline_keeps_current_focus_between_toolbar_and_details() {
    let mut state = fixture();
    let app = crate::build_editor_app(true);
    for no in 15..=300 {
        state.tools.push_profiler_frame(ProfilerFrameSample::new(no, CpuStageTimes::first_stage(4.0), Default::default()));
    }
    state.focus_panel = FocusPanel::Profiler;
    state.tools.gpu_profiler.focus = "ProfGpuBar_300".into();

    let check = |state: &EditorState, expected: &[&str]| {
        let tree = layout(state, &app, 128.0);
        let order = state.tools.gpu_profiler.focus_order.borrow();
        let bars = order.iter().filter(|name| input::is_timeline(name)).map(String::as_str).collect::<Vec<_>>();
        assert_eq!(bars, expected);
        if let [cpu, gpu] = expected {
            let index = order.iter().position(|name| name.as_str() == *cpu).unwrap();
            assert!(order.iter().position(|name| name == "ProfTargetViewportBtn").unwrap() < index);
            assert_eq!(order[index + 1], *gpu);
            assert!(index + 1 < order.iter().position(|name| name == "ProfDetailTab_Cpu").unwrap());
            let node = tree.iter().find(|(_, node)| node.name == *gpu).unwrap().1;
            assert_eq!(node.style.border_color, pk::PINK);
        }
        tree
    };
    let live = check(&state, &["ProfCpuBar_300", "ProfGpuBar_300"]);
    assert!(!live.iter().any(|(_, node)| node.name == "ProfCpuBar_1"));

    state.tools.prof_selected_frame_no = Some(42);
    state.tools.gpu_profiler.focus = "ProfGpuBar_42".into();
    check(&state, &["ProfCpuBar_42", "ProfGpuBar_42"]);

    state.tools.prof_selected_frame_no = Some(0);
    check(&state, &[]);

    state.tools.prof_selected_frame_no = None;
    assert!(command("ProfTargetViewportBtn", &mut state));
    check(&state, &[]);
    assert_eq!(state.tools.gpu_profiler.focus_order.borrow().as_slice(), &["ProfTargetVp_Game", "ProfTargetVp_Scene"]);
}

#[test]
fn gpu_profiler_history_wheel_keeps_keyboard_focus_on_the_selected_frame() {
    let mut app = crate::build_editor_app(true);
    for (lane, next_focus) in [("Cpu", "ProfGpuBar_11"), ("Gpu", "ProfDetailTab_Cpu")] {
        let mut state = fixture();
        let tree = layout(&state, &app, 880.0);
        let name = format!("Prof{lane}Bar_10");
        let bar = rect_for(&tree, &name);
        let point = [bar.x + bar.width * 0.5, bar.y + bar.height * 0.5];
        assert_eq!(hover_name(&tree, point[0], point[1]), name);
        assert!(press(&tree, point, &name, &mut state, &mut app));
        assert!(scroll(&mut state, &tree, point, [-1.0, 0.0]));
        assert_eq!(state.tools.prof_selected_frame_no, Some(11));
        let name = format!("Prof{lane}Bar_11");
        assert_eq!(state.tools.gpu_profiler.focus(), name);
        let tree = layout(&state, &app, 880.0);
        let node = tree.iter().find(|(_, node)| node.name == name).unwrap().1;
        assert_eq!(node.style.border_color, pk::PINK);
        assert!(key(KeyCode::Enter, &mut state, &mut app, false));
        assert_eq!(state.tools.prof_selected_frame_no, Some(11));
        assert!(key(KeyCode::Tab, &mut state, &mut app, false));
        assert_eq!(state.tools.gpu_profiler.focus(), next_focus);
    }
}

#[test]
fn gpu_profiler_stationary_hover_tracks_clicked_frame_through_history_scroll() {
    use crate::controls::EditorInputController;
    use winit::event::{ElementState, MouseButton};

    let mut state = EditorState::default();
    let mut app = crate::build_editor_app(true);
    let mut controls = EditorInputController::default();
    state.frame_timing.profiler_recording = true;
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
