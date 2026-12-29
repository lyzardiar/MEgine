use super::*;
use crate::{controls::EditorInputController, profiler_cpu::Scope, tool_state::ProfilerViewMode};
use std::time::Instant;
use winit::event::{ElementState, MouseButton};

fn audit_profiler_layout(state: &EditorState, app: &me_app::App, width: f32, height: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::profiler_panel::build_profiler_body(&mut tree, app, state, width, height);
    tree.set_root(root);
    tree.compute_layout(width, height);
    tree
}

fn audit_profiler_center(tree: &UiTree, id: &str) -> [f32; 2] {
    let rect = rect_for(tree, id);
    [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
}

fn audit_profiler_click(
    tree: &UiTree,
    id: &str,
    input: &mut EditorInputController,
    state: &mut EditorState,
    app: &mut me_app::App,
) {
    let [x, y] = audit_profiler_center(tree, id);
    assert_eq!(hover_name(tree, x, y), id);
    input.cursor_px = [x, y];
    for edge in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, edge, tree, state, app, None);
    }
}

#[test]
fn profiler_cpu_details_separate_history_from_editor_fps() {
    let app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let check = |state: &EditorState, width, expected: &str| {
        let tree = audit_profiler_layout(state, &app, width, 180.0);
        let (_, node) = tree.iter().find(|(_, node)| node.name == "ProfDetailBar::cpu_frame").unwrap();
        let WidgetKind::Label { text, font_size } = &node.kind else { panic!("missing CPU frame label"); };
        assert_eq!(text, expected);
        let rect = node.computed_rect;
        assert!(rect.x + rect.width <= width && rect.width >= kit::measure(text, *font_size, node.style.font), "{width}: {rect:?} {text}");
    };
    check(&state, 880.0, "No frame");
    state.record_frame_timing(8.0, 31.25);
    state.with_frame_status_label(Instant::now(), |label| assert_eq!(label, Some("32 FPS  8.00 ms CPU")));
    check(&state, 880.0, "No frame · Editor 32 FPS");

    for (frame, ms) in [(4, 500.0), (5, 8.0)] {
        state.tools.push_profiler_frame(ProfilerFrameSample::new(frame, CpuStageTimes::first_stage(ms), Default::default()));
    }
    check(&state, 880.0, "Frame #5 · 8.00 ms · Editor 32 FPS");
    assert!(command("ProfRecordBtn", &mut state));
    assert!(!state.frame_timing.profiler_recording);
    check(&state, 880.0, "Paused #5 · 8.00 ms · Editor 32 FPS");

    assert!(command("ProfCpuBar_4", &mut state));
    assert_eq!(state.tools.prof_selected_frame_no, Some(4));
    check(&state, 880.0, "Selected #4 · 500.00 ms · Editor 32 FPS");
    check(&state, 400.0, "#4 · 500.00 ms");
    state.tools.prof_selected_frame_no = Some(99);
    check(&state, 880.0, "No frame · Editor 32 FPS");

    assert!(command("ProfCurrentBtn", &mut state));
    assert!(state.frame_timing.profiler_recording && state.tools.prof_selected_frame_no.is_none());
    check(&state, 880.0, "Frame #5 · 8.00 ms · Editor 32 FPS");
}

#[test]
fn audit_route_profiler_nested_scope_reopens_and_scrolls_in_short_dock() {
    const REDRAW: &str = "ProfScope_Redraw";
    const UI: &str = "ProfScope_Ui";
    const WORKSPACE: &str = "ProfScope_Workspace";
    const PROJECT: &str = "ProfScope_ProjectPanel";
    const LAYOUT: &str = "ProfScope_WorkspaceLayout";
    const INSPECTOR_FOCUS: &str = "ProfScope_InspectorFocus";
    const COMPACT_TOGGLE: &str = "ProfCompactTimeline";

    let mut app = crate::build_editor_app(true);
    let mut state = fixture();
    let mut input = EditorInputController::default();
    state.open_dock_panel("project", "Project", &["console"]);
    state.tools.prof_view = ProfilerViewMode::Hierarchy;
    let mut timer = CpuStageTimer::new_native(Instant::now());
    timer.finish_stage(CpuStage::Update, Instant::now());
    for _ in 0..2 {
        let tree = crate::workspace::layout_published_workspace(&mut app, &state, 1200.0, 760.0);
        rect_for(&tree, "ProjectMain");
    }
    timer.finish_stage(CpuStage::Ui, Instant::now());
    let sample = ProfilerFrameSample::new(15, timer.finish(), Default::default());
    let project = sample.times.details.get(Scope::ProjectPanel).unwrap();
    assert_eq!(project.calls, 2);
    state.tools.push_profiler_frame(sample);
    assert!(command("ProfCpuBar_15", &mut state));

    let full = audit_profiler_layout(&state, &app, 880.0, 500.0);
    let original = [REDRAW, UI, WORKSPACE, PROJECT, LAYOUT, INSPECTOR_FOCUS].map(|id| rect_for(&full, id));
    assert!(original.windows(2).all(|rows| rows[0].y < rows[1].y));
    audit_profiler_click(&full, WORKSPACE, &mut input, &mut state, &mut app);
    let folded = audit_profiler_layout(&state, &app, 880.0, 500.0);
    assert!(find_named_rect(&folded, PROJECT).is_none());
    assert!(find_named_rect(&folded, LAYOUT).is_none());
    assert!(find_named_rect(&folded, INSPECTOR_FOCUS).is_none());

    audit_profiler_click(&folded, UI, &mut input, &mut state, &mut app);
    let ancestor_folded = audit_profiler_layout(&state, &app, 880.0, 500.0);
    assert!(find_named_rect(&ancestor_folded, WORKSPACE).is_none());
    audit_profiler_click(&ancestor_folded, UI, &mut input, &mut state, &mut app);
    let ancestor_open = audit_profiler_layout(&state, &app, 880.0, 500.0);
    assert!(find_named_rect(&ancestor_open, PROJECT).is_none());
    assert!(find_named_rect(&ancestor_open, LAYOUT).is_none());
    assert!(find_named_rect(&ancestor_open, INSPECTOR_FOCUS).is_none());
    audit_profiler_click(&ancestor_open, WORKSPACE, &mut input, &mut state, &mut app);

    let restored = audit_profiler_layout(&state, &app, 880.0, 500.0);
    for (id, previous) in [REDRAW, UI, WORKSPACE, PROJECT, LAYOUT, INSPECTOR_FOCUS].into_iter().zip(original) {
        let rect = rect_for(&restored, id);
        assert_eq!((rect.x, rect.y, rect.width, rect.height), (previous.x, previous.y, previous.width, previous.height));
    }
    assert!(restored.iter().any(|(_, node)| node.name == format!("{PROJECT}::nm")
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text.ends_with("×2"))));
    assert!(restored.iter().any(|(_, node)| node.name == format!("{PROJECT}::c1")
        && matches!(&node.kind, WidgetKind::Label { text, .. } if text == &format!("{:.3}", project.ms))));

    // Start in the short dock's timeline and explicitly open its details.
    let compact = audit_profiler_layout(&state, &app, 420.0, 159.0);
    assert!(find_named_rect(&compact, REDRAW).is_none());
    let toggle = rect_for(&compact, COMPACT_TOGGLE);
    assert!(toggle.x + toggle.width <= 420.0);
    audit_profiler_click(&compact, COMPACT_TOGGLE, &mut input, &mut state, &mut app);
    assert!(!state.tools.gpu_profiler.compact_timeline);
    for (width, height, single_pane) in [
        (420.0, 159.0, true),
        (420.0, 160.0, true),
        (880.0, 175.0, true),
        (880.0, 176.0, false),
        (880.0, 180.0, false),
    ] {
        let mut tree = audit_profiler_layout(&state, &app, width, height);
        assert_eq!(find_named_rect(&tree, COMPACT_TOGGLE).is_some(), single_pane, "{width}×{height}");
        assert!(find_named_rect(&tree, PROJECT).is_none(), "{width}×{height}");
        let root = rect_for(&tree, REDRAW);
        assert!(root.y + root.height <= height, "{width}×{height}: {root:?}");
        let [x, y] = audit_profiler_center(&tree, REDRAW);
        assert_eq!(hover_name(&tree, x, y), REDRAW, "{width}×{height}");

        let at = audit_profiler_center(&tree, "ProfilerCallTree");
        for _ in 0..state.tools.gpu_profiler.row_count.get() {
            if find_named_rect(&tree, WORKSPACE).is_some() { break; }
            assert!(scroll(&mut state, &tree, at, [0.0, -1.0]));
            tree = audit_profiler_layout(&state, &app, width, height);
        }
        audit_profiler_click(&tree, WORKSPACE, &mut input, &mut state, &mut app);
        assert!(state.tools.prof_collapsed.contains("Workspace"));
        let folded = audit_profiler_layout(&state, &app, width, height);
        audit_profiler_click(&folded, WORKSPACE, &mut input, &mut state, &mut app);
        let reopened = audit_profiler_layout(&state, &app, width, height);

        assert!(scroll(&mut state, &reopened, at, [0.0, -100.0]));
        let mut scrolled = audit_profiler_layout(&state, &app, width, height);
        assert!(find_named_rect(&scrolled, REDRAW).is_none());
        let mut reached = [false; 2];
        for _ in 0..=state.tools.gpu_profiler.cpu_scroll {
            for (id, reached) in [LAYOUT, INSPECTOR_FOCUS].into_iter().zip(&mut reached) {
                if let Some(rect) = find_named_rect(&scrolled, id) {
                    assert!(rect.y + rect.height <= height, "{width}×{height}: {id} {rect:?}");
                    let [x, y] = audit_profiler_center(&scrolled, id);
                    assert_eq!(hover_name(&scrolled, x, y), id, "{width}×{height}");
                    *reached = true;
                }
            }
            if reached == [true; 2] { break; }
            assert!(scroll(&mut state, &scrolled, at, [0.0, 1.0]));
            scrolled = audit_profiler_layout(&state, &app, width, height);
        }
        assert_eq!(reached, [true; 2], "{width}×{height}: Layout, Inspector focus");
        assert!(scroll(&mut state, &scrolled, at, [0.0, 100.0]));
        let top = audit_profiler_layout(&state, &app, width, height);
        assert!(find_named_rect(&top, REDRAW).is_some(), "{width}×{height}");
    }
    assert_eq!(state.tools.prof_selected_frame_no, Some(15));
    assert_eq!(state.focus_panel, FocusPanel::Profiler);
}
