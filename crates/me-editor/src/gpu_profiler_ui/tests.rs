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
    state.frame_timing.profiler_recording = true;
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

fn docked_profiler(app: &me_app::App, state: &EditorState, [x, y, w, h]: [f32; 4], visible_h: f32, scale: f32) -> UiTree {
    let mut tree = UiTree::new();
    tree.set_scale_factor(scale);
    let root = tree.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(w + x), height: Some(h + y), ..Default::default() });
    tree.set_root(root);
    let host = tree.spawn("DockedOrFloating", WidgetKind::Panel, UiStyle { absolute_pos: Some([x, y]), width: Some(w), height: Some(visible_h), clip_children: true, ..Default::default() });
    tree.add_child(root, host);
    let panel = crate::profiler_panel::build_profiler_body(&mut tree, app, state, w, h);
    tree.add_child(host, panel);
    tree.compute_layout(w + x, h + y);
    tree
}

#[test]
fn gpu_profiler_target_popup_follows_toolbar_across_panel_sizes_and_offsets() {
    let app = crate::build_editor_app(true);
    for (w, h, x, y, scale, fallback) in [(260.0, 140.0, 24.0, 14.0, 1.0, false), (260.0, 180.0, 24.0, 14.0, 2.0, true), (350.0, 130.0, 121.0, 43.0, 1.5, true), (480.0, 180.0, 0.0, 0.0, 1.0, false), (880.0, 260.0, 32.0, 70.0, 2.0, false)] {
        let mut state = fixture();
        state.tools.gpu_profiler.actual = Target::Scene;
        state.tools.gpu_profiler.fallback = fallback;
        assert!(command("ProfTargetViewportBtn", &mut state));
        let tree = docked_profiler(&app, &state, [x, y, w, h], h, scale);
        let trigger = rect_for(&tree, "ProfTargetViewportBtn");
        let menu = rect_for(&tree, "ProfPopup");
        let toolbar = rect_for(&tree, "ProfilerBar");
        assert!(trigger.x >= x && trigger.x + trigger.width <= x + w);
        assert_eq!(menu.width, if fallback { 206.0 } else { trigger.width });
        assert_eq!(menu.x, trigger.x.min(x + w - menu.width - 4.0), "width {w}, scale {scale}");
        assert_eq!(menu.y, toolbar.y + toolbar.height + 1.0);
        for id in ["ProfTargetVp_Game", "ProfTargetVp_Scene"] {
            let option = rect_for(&tree, id);
            assert!(option.x >= menu.x && option.x + option.width <= x + w && option.y + option.height <= y + h);
            assert_eq!(hover_name(&tree, option.x + option.width * 0.5, option.y + option.height * 0.5), id);
        }
        assert_eq!(hover_name(&tree, x + 8.0, y + h - 8.0), "ProfPopupBackdrop");
        assert!(command("ProfTargetVp_Scene", &mut state));
        assert_eq!(state.tools.gpu_profiler.requested, Target::Scene);
        assert_eq!(state.tools.gpu_profiler.popup, None);
    }
}

#[test]
fn short_profiler_target_popup_keeps_both_options_inside_the_dock_clip() {
    let mut app = crate::build_editor_app(true);
    let (x, y) = (121.0, 43.0);
    let heights = [(48.0, 39.0), (48.0, 48.0), (52.0, 52.0), (64.0, 64.0), (74.0, 74.0), (80.0, 80.0), (81.0, 81.0), (102.0, 102.0), (103.0, 103.0)];
    for (w, h, visible_h) in [120.0, 260.0, 420.0, 880.0].into_iter().flat_map(|w| heights.map(|(h, visible_h)| (w, h, visible_h))) {
        for (fallback, requested) in [(false, Target::Scene), (true, Target::Game)] {
            let mut state = fixture();
            state.tools.gpu_profiler.fallback = fallback;
            (state.tools.gpu_profiler.actual, state.tools.gpu_profiler.requested) = (Target::Scene, requested);
            let center = |tree: &UiTree, id: &str| {
                let r = rect_for(tree, id);
                assert!(r.x >= x && r.x + r.width <= x + w && r.y >= y && r.y + r.height <= y + visible_h, "{h}/{visible_h} {fallback} {id}: {r:?}");
                let p = [r.x + r.width * 0.5, r.y + r.height * 0.5];
                assert_eq!(hover_name(tree, p[0], p[1]), id);
                p
            };
            let closed = docked_profiler(&app, &state, [x, y, w, h], visible_h, 1.5);
            let trigger = "ProfTargetViewportBtn";
            let point = center(&closed, trigger);
            assert!(press(&closed, point, trigger, &mut state, &mut app));
            let opened = docked_profiler(&app, &state, [x, y, w, h], visible_h, 1.5);
            let close = hover_name(&opened, point[0], point[1]);
            assert!(press(&opened, point, &close, &mut state, &mut app));
            assert_eq!((close.as_str(), state.tools.gpu_profiler.requested, state.tools.gpu_profiler.popup), ("ProfPopupBackdrop", requested, None), "{w}×{h}/{visible_h} fallback {fallback}");
            assert!(press(&closed, point, trigger, &mut state, &mut app));
            center(&opened, "ProfTargetVp_Game");
            let scene = "ProfTargetVp_Scene";
            if fallback && (w >= 260.0 || h >= 67.0) {
                let hint = rect_for(&opened, "ProfTargetFallback");
                assert!(hint.y + hint.height <= y + visible_h, "{h}/{visible_h} {hint:?}");
            }
            assert!(press(&opened, center(&opened, scene), scene, &mut state, &mut app));
            assert_eq!(state.tools.gpu_profiler.requested, Target::Scene);
            assert_eq!(state.tools.gpu_profiler.popup, None);
        }
    }
}

#[test]
fn detached_profiler_toolbar_fits_the_minimum_client_and_selects_a_target() {
    let mut app = crate::build_editor_app(true);
    for (width, height) in [(260.0, 132.0), (260.0, 184.0), (372.0, 180.0), (420.0, 150.0)] {
        let mut state = fixture();
        let build = |state: &EditorState, app: &me_app::App| {
            let mut tree = UiTree::new();
            let panel = crate::profiler_panel::build_profiler_body(&mut tree, app, state, width, height);
            tree.set_root(panel);
            tree.compute_layout(width, height);
            tree
        };
        let tree = build(&state, &app);
        let center = |tree: &UiTree, id: &str| {
            let r = rect_for(tree, id);
            assert!(r.x >= 0.0 && r.x + r.width <= width && r.width >= 20.0, "{width} {id}: {r:?}");
            let p = [r.x + r.width * 0.5, r.y + r.height * 0.5];
            assert_eq!(hover_name(tree, p[0], p[1]), id);
            p
        };
        for id in ["ProfRecordBtn", "ProfClearBtn", "ProfCurrentBtn", "ProfInspectFrameDbgBtn", "ProfPrevFrameBtn", "ProfNextFrameBtn"] { center(&tree, id); }
        if height < 176.0 { center(&tree, "ProfCompactTimeline"); }
        let id = "ProfTargetViewportBtn";
        assert!(press(&tree, center(&tree, id), id, &mut state, &mut app));
        let menu = build(&state, &app);
        let id = "ProfTargetVp_Scene";
        assert!(press(&menu, center(&menu, id), id, &mut state, &mut app));
        assert_eq!(state.tools.gpu_profiler.requested, Target::Scene);
        assert!(state.tools.gpu_profiler.popup.is_none());
    }
}

#[test]
fn compact_profiler_icons_show_the_action_on_hover_and_keyboard_focus() {
    let mut app = crate::build_editor_app(true);
    let mut state = fixture();
    state.focus_panel = FocusPanel::Profiler;
    let check = |tree: &UiTree, action: &str| {
        let tip = tree.iter().find_map(|(_, node)| (node.name == "ProfilerBody::toolbar-tooltip").then_some(node)).unwrap();
        assert!(matches!(&tip.kind, WidgetKind::Label { text, .. } if text == action));
        assert!(tip.style.hit_test_transparent);
        assert!(tip.computed_rect.x >= 0.0 && tip.computed_rect.x + tip.computed_rect.width <= 260.0);
    };
    state.hovered = "ProfClearBtn".into();
    check(&layout(&state, &app, 260.0), "Clear");
    state.hovered.clear();
    for expected in ["ProfTargetViewportBtn", "ProfRecordBtn", "ProfCurrentBtn", "ProfInspectFrameDbgBtn"] {
        assert!(key(KeyCode::Tab, &mut state, &mut app, false));
        assert_eq!(state.tools.gpu_profiler.focus, expected);
    }
    check(&layout(&state, &app, 260.0), "Capture Next");
    state.hovered = "ProfClearBtn".into();
    assert!(command("ProfTargetViewportBtn", &mut state));
    let tree = layout(&state, &app, 260.0);
    assert!(find_named_rect(&tree, "ProfilerBody::toolbar-tooltip").is_none());
    assert!(find_named_rect(&tree, "ProfPopup").is_some());
}

#[test]
fn profiler_keyboard_uses_the_visible_focus_after_resize() {
    let mut app = crate::build_editor_app(true);
    let mut state = fixture();
    state.open_dock_panel("profiler", "Profiler", &["project"]);
    let hidden = "ProfTargetBtn";
    let tree = layout(&state, &app, 880.0);
    let r = rect_for(&tree, hidden);
    assert!(press(&tree, [r.x + r.width * 0.5, r.y + r.height * 0.5], hidden, &mut state, &mut app));
    assert_eq!(state.tools.gpu_profiler.focus, hidden);
    let budget = state.frame_timing.profiler_target_fps;

    let tree = layout(&state, &app, 480.0);
    assert!(find_named_rect(&tree, hidden).is_none());
    let active = tree.get(focused_node(&tree, &state).unwrap()).unwrap();
    assert_eq!(active.name, "ProfDetailTab_Cpu");
    assert_eq!(active.style.border_color, pk::PINK);
    assert!(key(KeyCode::Enter, &mut state, &mut app, false));
    assert_eq!(state.tools.gpu_profiler.focus, "ProfDetailTab_Cpu");
    assert_eq!(state.frame_timing.profiler_target_fps, budget);

    state.tools.gpu_profiler.focus = hidden.into();
    let mut short = UiTree::new();
    let root = crate::profiler_panel::build_profiler_body(&mut short, &app, &state, 260.0, 120.0);
    short.set_root(root);
    short.compute_layout(260.0, 120.0);
    assert!(focused_node(&short, &state).is_none());
    assert!(!key(KeyCode::Enter, &mut state, &mut app, false));
    assert_eq!(state.frame_timing.profiler_target_fps, budget);
    assert!(key(KeyCode::Space, &mut state, &mut app, false));
    assert!(!state.frame_timing.profiler_recording);

    state.tools.gpu_profiler.focus.clear();
    let tree = layout(&state, &app, 480.0);
    assert!(focused_node(&tree, &state).is_none());
    assert!(key(KeyCode::Space, &mut state, &mut app, false));
    assert!(state.frame_timing.profiler_recording);
}

mod cpu_scope;
mod timeline;
mod ui_equivalence;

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
    assert_eq!(sample.times.details.get(Scope::InspectorFocus).unwrap().calls, sample.times.details.get(Scope::Workspace).unwrap().calls);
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
    assert!(!state.frame_timing.profiler_recording);
    assert!(!state.tools.gpu_profiler.complete(epoch, 22, Frame::Ready(ready())));
    let tree = layout(&state, &app, 880.0);
    rect_for(&tree, "ProfCpuEmpty");
    assert!(find_named_rect(&tree, "ProfScope_Redraw").is_none());
    assert!(command("ProfCurrentBtn", &mut state));
    assert!(state.frame_timing.profiler_recording);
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
    let view = &mut state.tools.gpu_profiler;
    assert!(view.complete(view.epoch, 65, data(&[("shade", Some(10.0)), ("dead", None)])));
    let tree = table(&state);
    assert_eq!(window(&tree, "0"), "3.000 ms / 10.000 ms");
    assert_eq!(window(&tree, "5"), "N/A / N/A");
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
    assert!(state.frame_timing.profiler_recording && state.tools.prof_selected_frame_no.is_none());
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
    assert!(!state.frame_timing.profiler_recording);
    assert!(key(KeyCode::ArrowRight, &mut state, &mut app, false));
    assert_eq!(state.tools.prof_selected_frame_no, Some(5));
    assert!(key(KeyCode::Escape, &mut state, &mut app, false));
    assert!(state.frame_timing.profiler_recording);
    assert!(key(KeyCode::KeyC, &mut state, &mut app, false));
    let tree = layout(&state, &app, 880.0);
    hit(&tree, "ProfScope_Redraw", 20.0);
    let mut controls = crate::controls::EditorInputController::default();
    let axis = rect_for(&tree, "ProfSharedFrameAxis");
    controls.cursor_px = [axis.x + axis.width - 2.0, axis.y + axis.height * 0.5];
    controls.handle_mouse_button(winit::event::MouseButton::Left, winit::event::ElementState::Pressed, &tree, &mut state, &mut app, None);
    assert_eq!(state.focus_panel, FocusPanel::Profiler);
    controls.route_key(crate::keyboard::EditorKeyInput { code: Some(KeyCode::Space), pressed: true, repeat: false, text: None }, &mut state, &mut app, None);
    assert!(!state.frame_timing.profiler_recording);
    let tree = layout(&state, &app, 420.0);
    assert!(rect_for(&tree, "ProfMod_Gpu").width >= 20.0);
    println!("GPU-UE-10 880x640/180: lanes 26+26, header 20, data 46, two 22 px rows; centers, scrolling, Esc and step verified");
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
    assert!(!state.frame_timing.profiler_recording);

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
        assert!(!state.frame_timing.profiler_recording);
        let tree = layout(&state, &app, 880.0);
        assert!(find_named_rect(&tree, "ProfPopupBackdrop").is_none());
        hit(&tree, "ProfClearBtn", 20.0);
    }

    escape(&mut controls, &mut state, &mut app);
    assert!(state.frame_timing.profiler_recording);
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

#[test]
fn memory_profiler_narrow_dock_switches_pages_and_scrolls() {
    let mut app = crate::build_editor_app(true);
    let mut state = fixture();
    state.open_dock_panel("profiler", "Profiler", &["project"]);
    let build = |app: &me_app::App, state: &EditorState| docked_profiler(app, state, [24.0, 16.0, 260.0, 132.0], 132.0, 1.0);
    let click = |tree: &UiTree, id: &str, state: &mut EditorState, app: &mut me_app::App| {
        let r = rect_for(tree, id);
        assert!(r.x >= 24.0 && r.x + r.width <= 284.0, "{id}: {r:?}");
        let p = [r.x + r.width / 2.0, r.y + r.height / 2.0];
        assert_eq!(hover_name(tree, p[0], p[1]), id);
        assert!(press(tree, p, id, state, app));
    };
    let timeline = build(&app, &state);
    click(&timeline, "ProfCompactTimeline", &mut state, &mut app);
    let details = build(&app, &state);
    click(&details, "ProfMod_Mem", &mut state, &mut app);
    assert_eq!(state.presented_profiler_page(true, |_| false), "memory");
    let memory = build(&app, &state);
    let body = rect_for(&memory, "ProfMemoryBody");
    assert!(state.tools.gpu_profiler.memory_limit.get() > 0);
    assert!(scroll(&mut state, &memory, [body.x + 12.0, body.y + 29.0], [0.0, -100.0]));
    let end = build(&app, &state);
    let objects = rect_for(&end, "ProfMemory::QuickJsObjects::value");
    assert!(objects.y + objects.height <= body.y + body.height && objects.x + objects.width <= body.x + body.width);
    assert!(key(KeyCode::ArrowUp, &mut state, &mut app, false));
    assert_eq!(state.tools.gpu_profiler.memory_scroll + 1, state.tools.gpu_profiler.memory_limit.get());
    click(&end, "ProfDetailTab_Gpu", &mut state, &mut app);
    assert_eq!(state.presented_profiler_page(true, |_| false), "gpu");
    let gpu = build(&app, &state);
    assert!(rect_for(&gpu, "ProfGpuDetails").x + rect_for(&gpu, "ProfGpuDetails").width <= 284.0);
    assert!(key(KeyCode::KeyM, &mut state, &mut app, false));
    assert!(command("ProfMod_Audio", &mut state));
    assert!(!state.tools.gpu_profiler.memory_tab);
    assert_eq!(state.presented_profiler_page(true, |_| false), "audio");
    assert!(key(KeyCode::KeyC, &mut state, &mut app, false));
    assert_eq!(state.presented_profiler_page(true, |_| false), "cpu");
}

#[test]
fn memory_profiler_shows_independent_live_metrics_while_history_is_frozen() {
    use crate::profiler_panel::memory::Sample;

    let mut app = crate::build_editor_app(true);
    let mut state = fixture();
    assert!(command("ProfCpuBar_8", &mut state));
    let build = |app: &me_app::App, state: &EditorState| docked_profiler(app, state, [0.0, 0.0, 880.0, 520.0], 520.0, 1.0);
    let cpu = build(&app, &state);
    let memory_card = rect_for(&cpu, "ProfMod_Mem");
    assert!(press(&cpu, [memory_card.x + 15.0, memory_card.y + 10.0], "ProfMod_Mem", &mut state, &mut app));
    let read = |tree: &UiTree, key: &str| {
        let name = format!("ProfMemory::{key}::value");
        tree.iter().find_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if node.name == name => Some(text.clone()),
            _ => None,
        }).unwrap()
    };
    let memory = build(&app, &state);
    assert_eq!(read(&memory, "SpriteBytes"), "No sample");
    assert_eq!(read(&memory, "QuickJsAllocated"), "No sample");
    state.tools.gpu_profiler.memory_sample = Some(Sample {
        sprite: me_render::sprite_assets::SpriteMemoryStats { known_payload_bytes: 2048, resident_slots: 3, unknown_payload_slots: 1 },
        render_textures: (1024, 1, 2),
        audio: Some(me_audio::AudioStats { cached_bytes: 1024, stream_pool_reserved_bytes: 4096, ..Default::default() }),
        quickjs: Some(me_script::QuickJsMemorySample { runtime_count: 2, allocated_bytes: 3072, peak_allocated_bytes: 8192, object_count: 17 }),
        ..Default::default()
    });
    let memory = build(&app, &state);
    assert_eq!(read(&memory, "Mesh"), "0 B");
    assert_eq!(read(&memory, "SpriteBytes"), "2.00 KiB");
    assert_eq!(read(&memory, "SpriteSlots"), "3");
    assert_eq!(read(&memory, "SpriteUnknown"), "1");
    assert_eq!(read(&memory, "RtBytes"), "1.00 KiB");
    assert_eq!(read(&memory, "RtActive"), "1");
    assert_eq!(read(&memory, "RtReserved"), "2");
    assert_eq!(read(&memory, "AudioPcm"), "1.00 KiB");
    assert_eq!(read(&memory, "AudioRing"), "0 B");
    assert_eq!(read(&memory, "AudioReserved"), "4.00 KiB");
    assert_eq!(read(&memory, "QuickJsRuntimes"), "2");
    assert_eq!(read(&memory, "QuickJsAllocated"), "3.00 KiB");
    assert_eq!(read(&memory, "QuickJsPeak"), "8.00 KiB");
    assert_eq!(read(&memory, "QuickJsObjects"), "17");
    assert_eq!(read(&memory, "AssetServer"), "No sample");
    state.tools.gpu_profiler.memory_sample.as_mut().unwrap().assets = Some(me_asset::AssetServerStats {
        slots: 2, resident_slots: 2, live_leases: 3, resident_payload_bytes: 1536, ..Default::default()
    });
    state.tools.gpu_profiler.memory_sample.as_mut().unwrap().quickjs = Some(Default::default());
    let memory = build(&app, &state);
    assert_eq!(read(&memory, "AssetSlots"), "2");
    assert_eq!(read(&memory, "AssetLeases"), "3");
    assert_eq!(read(&memory, "AssetServer"), "1.50 KiB");
    assert_eq!(read(&memory, "QuickJsRuntimes"), "0");
    assert_eq!(read(&memory, "QuickJsAllocated"), "0 B");
    assert_eq!(read(&memory, "QuickJsPeak"), "0 B");
    assert_eq!(state.tools.prof_selected_frame_no, Some(8));
    assert!(!state.frame_timing.profiler_recording);
}
