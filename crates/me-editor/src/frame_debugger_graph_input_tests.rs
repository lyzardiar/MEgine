use super::*;
use crate::{controls::EditorInputController, controls_ctx::find_named_rect, keyboard::{EditorKeyInput, push_text}};
use crate::tool_state::frame_debugger_graph_actions::{self as graph, GraphFilter, RgFilter, RgFocus, RgGrouping, RgMenu, RgSection, RgSelection, RgView, RgZoom};
use me_render::{AttachmentLoad, AttachmentMeta, FrameCaptureReport, RenderGraphCaptureState};
use winit::{event::{MouseButton, MouseScrollDelta}, keyboard::ModifiersState};

fn multiple_submits() -> FrameCaptureReport {
    let mut report = graph_panel::captured();
    let mut first = report.render_graph.graphs()[0].clone();
    first.nodes[0].writes.push(2);
    first.nodes[1].name = first.nodes[0].name.clone();
    for node in &mut first.nodes {
        node.pass_indices.clear();
        node.event_span = None;
        node.gpu_time_ms = None;
    }
    let mut second = first.clone();
    second.submit_index = 2;
    second.encoder_label = "second-urp".into();
    let mut graphs = vec![first, second];
    report.submits = vec!["urp".into(), "2d".into(), "second-urp".into(), "overlay".into()];
    let template_pass = report.passes[0].clone();
    let template_event = report.events[0].clone();
    report.passes.clear();
    report.events.clear();
    report.unmapped_pass_indices.clear();
    let desc = |depth| AttachmentMeta {
        name: if depth { "Depth".into() } else { "Color0".into() }, size: [640, 360],
        format: if depth { "Depth32Float".into() } else { "Rgba8Unorm".into() },
        array_layer: None, load: AttachmentLoad::Load, stored: true, inspectable: true,
    };
    for (submit, node, label, len, depth) in [
        (0, Some(0), "repeat", 2, true), (0, Some(0), "subset_B", 2, false), (0, Some(1), "repeat", 1, false),
        (1, None, "world_2d", 1, false),
        (2, Some(0), "repeat", 2, true), (2, Some(0), "subset_B", 2, false), (2, Some(1), "repeat", 2, false),
        (3, None, "editor_overlay", 1, false),
    ] {
        let id = report.passes.len() as u32;
        let first = report.events.len() as u32;
        let end = first + len;
        let pass = me_render::PassGroupRecord {
            pass_index: id, submit_index: submit, graph_node: node.map(|_| "bloom".into()),
            graph_submit_index: node.map(|_| submit), graph_node_id: node, graph_exec_step: node, pass_label: label.into(),
            color_target: (!depth).then(|| desc(false)), depth_target: depth.then(|| desc(true)),
            event_range: (first, end), gpu_time_ms: None, ..template_pass.clone()
        };
        if let Some(node) = node {
            let node = &mut graphs[(submit / 2) as usize].nodes[node as usize];
            node.pass_indices.push(id);
            node.event_span.get_or_insert((first, end)).1 = end;
        } else {
            report.unmapped_pass_indices.push(id);
        }
        report.passes.push(pass);
        for step in first..end {
            report.events.push(me_render::FrameDebugEvent { event_id: step, pass_index: id, submit_index: submit, ..template_event.clone() });
        }
    }
    report.render_graph = RenderGraphCaptureState::Captured { graphs };
    report
}

fn session(shared: FrameCaptureReport) -> Box<dyn FrozenCapture> {
    let attachment = |value: &Option<AttachmentMeta>| value.as_ref().map(|a| AttachmentInfo {
        name: a.name.clone(), size: a.size, format: a.format.clone(), color_note: "test",
    });
    let passes = shared.passes.iter().map(|p| Pass {
        submit: p.submit_index as usize, label: p.pass_label.clone(), graph: p.graph_node.clone(),
        range: p.event_range.0 as usize..p.event_range.1 as usize, gpu_ms: p.gpu_time_ms,
        attachments: [attachment(&p.color_target), attachment(&p.depth_target), None, None, None, None], reads: vec![], writes: vec![],
    }).collect();
    let events = shared.events.iter().map(|e| Event {
        pass: e.pass_index as usize, kind: "Draw".into(), short_name: format!("Event {}", e.event_id),
        stage: "pbr_opaque".into(), pipeline: "test".into(), cpu_us: 1.0, entity: None,
        source_name: "test".into(), source: vec![], pipeline_state: vec![], bindings: vec![],
    }).collect();
    Box::new(Fixture(Report {
        target_size: shared.target_size, adapter: "test".into(), backend: "test".into(), timing: Timing::Unsupported, cpu_us: 0.0,
        culled: 2, slots_per_page: 1, submits: shared.submits.clone(), passes, events,
    }, Some(shared)))
}

fn tap(input: &mut EditorInputController, state: &mut EditorState, app: &mut App, code: KeyCode, modifiers: ModifiersState) {
    input.modifiers = modifiers;
    for pressed in [true, false] {
        input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, state, app, None);
    }
}

fn click(input: &mut EditorInputController, state: &mut EditorState, app: &mut App, name: &str) {
    let tree = graph_panel::layout(state, app, 960.0);
    let r = find_named_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
    input.cursor_px = [r.x + r.width * 0.5, r.y + r.height * 0.5];
    let resolved = crate::controls_ctx::hover_name(&tree, input.cursor_px[0], input.cursor_px[1]);
    assert_eq!(resolved, name);
    assert!(input.press_frame_debugger(MouseButton::Left, &resolved, r, &tree, state, app));
}

fn selected(state: &EditorState) -> (usize, Option<RgSelection>) {
    let fd = &state.tools.frame_dbg;
    (fd.selected, fd.graph.selection)
}

#[test]
fn frame_debugger_graph_input_preserves_submit_identity_and_exact_pass_ranges() {
    let mut state = EditorState::default();
    let mut app = App::new();
    let mut input = EditorInputController::default();
    state.tools.frame_dbg.accept(session(multiple_submits())).unwrap();
    state.tools.frame_dbg.set_step(0);
    let frozen = graph::shared(&state.tools.frame_dbg).unwrap().render_graph.clone();
    command("Tab_FdViewGraph", &mut state, &mut app, false);
    click(&mut input, &mut state, &mut app, "FdRgNodeRow_0");
    // The same row name is visible for submit 2, but it is a different click target.
    command("FdRgSubmit_2", &mut state, &mut app, false);
    click(&mut input, &mut state, &mut app, "FdRgNodeRow_0");
    assert_eq!(selected(&state), (0, Some(RgSelection::Node(2, 0))));
    click(&mut input, &mut state, &mut app, "FdRgNodeRow_0");
    assert_eq!(selected(&state), (9, Some(RgSelection::Node(2, 0))));
    command("FdRgExpand_0", &mut state, &mut app, false);
    command("FdRgSubPass_4", &mut state, &mut app, false);
    assert_eq!(selected(&state), (7, Some(RgSelection::Node(2, 0))));
    assert!(state.tools.frame_dbg.options.attachment == Attachment::Depth);

    command("FdRgSubPass_0", &mut state, &mut app, false);
    assert_eq!(selected(&state), (7, Some(RgSelection::Node(2, 0))));
    command("FdRgNodeRow_1", &mut state, &mut app, false);
    assert_eq!(selected(&state), (7, Some(RgSelection::Node(2, 1))));
    assert!(state.tools.frame_dbg.options.attachment == Attachment::Depth);
    command("Btn_FdRgJumpEnd", &mut state, &mut app, false);
    assert_eq!(selected(&state), (11, Some(RgSelection::Node(2, 1))));
    assert!(state.tools.frame_dbg.options.attachment == Attachment::Color);
    command("Btn_FdRgJumpStart", &mut state, &mut app, false);
    assert_eq!(selected(&state), (10, Some(RgSelection::Node(2, 1))));

    command("FdEventRow_5", &mut state, &mut app, false);
    assert_eq!(selected(&state), (5, Some(RgSelection::Node(2, 1))));
    assert_eq!(graph::graph_for_view(&state.tools.frame_dbg).unwrap().submit_index, 2);
    command("FdPassRow_0", &mut state, &mut app, false);
    assert_eq!(selected(&state), (1, Some(RgSelection::Node(0, 0))));
    assert!(state.tools.frame_dbg.graph.expanded.contains(&(2, 0)));
    assert!(!state.tools.frame_dbg.graph.expanded.contains(&(0, 0)));
    command("Chip_FdRgCulled", &mut state, &mut app, false);
    command("Btn_FdOpenInGraph", &mut state, &mut app, false);
    assert_eq!(selected(&state), (1, Some(RgSelection::Node(0, 0))));
    assert_eq!(state.tools.frame_dbg.graph.filter, RgFilter::All);
    assert_eq!(graph::shared(&state.tools.frame_dbg).unwrap().render_graph, frozen);
}

#[test]
fn frame_debugger_graph_input_keeps_zero_passes_and_culled_nodes_inspectable_and_recaptures() {
    let mut state = EditorState::default();
    let mut app = App::new();
    state.tools.frame_dbg.accept(session(multiple_submits())).unwrap();
    assert_eq!(state.tools.frame_dbg.graph.submit, Some(2));
    state.tools.frame_dbg.set_step(5);
    assert_eq!(state.tools.frame_dbg.graph.submit, Some(2));
    state.tools.frame_dbg.set_step(7);
    state.tools.frame_dbg.graph.view = RgView::Graph;
    state.tools.frame_dbg.pan = [4.0, 8.0];
    state.tools.frame_dbg.preview_dirty = false;
    for id in [2, 8] {
        command(&format!("FdRgNodeRow_{id}"), &mut state, &mut app, true);
        assert!(key(KeyCode::Enter, &mut state, false, false, false));
        assert_eq!(selected(&state), (7, Some(RgSelection::Node(2, id))));
        let fd = &state.tools.frame_dbg;
        assert!(fd.options.attachment == Attachment::Depth);
        assert!(!fd.preview_dirty);
        assert_eq!(fd.pan, [4.0, 8.0]);
    }
    state.tools.frame_dbg.set_step(11);
    let fd = &mut state.tools.frame_dbg;
    fd.graph.node_scroll.set(50.0);
    fd.graph.lane_scroll.set(30.0);
    fd.graph.timeline_scroll.set(40.0);
    fd.graph.detail_scroll.set(20.0);
    command("Input_FdRgSearch", &mut state, &mut app, false);
    state.arm_frame_debugger();
    assert!(state.focused_input == FocusedInput::None);
    let fd = &state.tools.frame_dbg;
    assert_eq!((fd.graph.node_scroll.get(), fd.graph.lane_scroll.get(), fd.graph.timeline_scroll.get(), fd.graph.detail_scroll.get()), (0.0, 0.0, 0.0, 0.0));
    assert!(fd.session.is_none() && fd.graph.selection.is_none() && fd.graph.submit.is_none());
    state.tools.frame_dbg.accept(session(multiple_submits())).unwrap();
    // Pass 'repeat' is the second occurrence in submit 2, and also exists in submit 0.
    assert_eq!(selected(&state), (11, Some(RgSelection::Node(2, 1))));
    state.close_frame_debugger(Some("Render resources changed"));
    assert!(state.tools.frame_dbg.session.is_none() && state.tools.frame_dbg.graph.selection.is_none());
    assert_eq!(state.tools.frame_dbg.notice.as_deref(), Some("Render resources changed"));
    let mut input = EditorInputController::default();
    assert!(find_named_rect(&graph_panel::layout(&state, &app, 300.0), "Banner_FdInvalidated").is_some());
    click(&mut input, &mut state, &mut app, "Btn_FdCaptureAgain");
    assert!(state.tools.frame_dbg.status == Status::Armed && graph::shared(&state.tools.frame_dbg).is_none());
    state.tools.frame_dbg.accept(session(multiple_submits())).unwrap();
    assert_eq!(selected(&state), (12, None));
    state.close_frame_debugger(Some("Render resources changed"));
    // This fixture lays the graph out separately from the workspace. F5 must
    // wait for the real dock tab to become active, even after a pointer click.
    assert!(!state.dock.is_tab_active(PANEL));
    tap(&mut input, &mut state, &mut app, KeyCode::F5, ModifiersState::empty());
    assert!(state.tools.frame_dbg.status == Status::Disabled);
    tap(&mut input, &mut state, &mut app, KeyCode::Digit8, ModifiersState::CONTROL);
    assert!(state.focus_panel == FocusPanel::FrameDebugger && state.dock.is_tab_active(PANEL));
    tap(&mut input, &mut state, &mut app, KeyCode::F5, ModifiersState::empty());
    assert!(state.tools.frame_dbg.status == Status::Armed && state.tools.frame_dbg.graph.selection.is_none());
}

#[test]
fn frame_debugger_graph_input_routes_keyboard_focus_safe_keys_and_filtered_rows() {
    let mut state = EditorState::default();
    let mut app = App::new();
    let mut input = EditorInputController::default();
    let entity = app.world.spawn_empty().id();
    state.selected = Some(entity);
    state.focus_panel = FocusPanel::FrameDebugger;
    state.tools.frame_dbg.accept(session(multiple_submits())).unwrap();
    state.tools.frame_dbg.set_step(0);
    let _ = graph_panel::layout(&state, &app, 300.0);
    let press = |code, input: &mut EditorInputController, state: &mut EditorState, app: &mut App| tap(input, state, app, code, ModifiersState::empty());
    press(KeyCode::KeyG, &mut input, &mut state, &mut app);
    assert!(graph::graph_visible(&state.tools.frame_dbg));
    press(KeyCode::Tab, &mut input, &mut state, &mut app);
    assert!(state.tools.frame_dbg.graph.focus == RgFocus::State && state.tools.frame_dbg.details);
    assert!(find_named_rect(&graph_panel::layout(&state, &app, 300.0), "FdStatePane").is_some());
    tap(&mut input, &mut state, &mut app, KeyCode::Tab, ModifiersState::SHIFT);
    assert!(state.tools.frame_dbg.graph.focus == RgFocus::Graph && !state.tools.frame_dbg.details);
    press(KeyCode::Space, &mut input, &mut state, &mut app);
    assert!(state.tools.frame_dbg.graph.expanded.contains(&(0, 0)));
    press(KeyCode::ArrowDown, &mut input, &mut state, &mut app);
    assert_eq!(selected(&state), (0, Some(RgSelection::Node(0, 1))));
    state.tools.frame_dbg.stage = Stage::TwoD;
    state.tools.frame_dbg.insert_search("misses the PBR pass");
    press(KeyCode::Enter, &mut input, &mut state, &mut app);
    assert_eq!(selected(&state), (4, Some(RgSelection::Node(0, 1))));
    assert_eq!(state.tools.frame_dbg.graph.jumped_event, Some(4));
    let tree = graph_panel::layout(&state, &app, 300.0);
    assert!(find_named_rect(&tree, "FdEventRow_4").is_some());
    assert!(tree.iter().any(|(_, n)| n.name == "Lbl_FdStepCounter::Label" && matches!(&n.kind, WidgetKind::Label { text, .. } if text == "Event #4")));
    assert_eq!(state.tools.frame_dbg.search, "misses the PBR pass");
    press(KeyCode::BracketRight, &mut input, &mut state, &mut app);
    assert_eq!(selected(&state), (5, Some(RgSelection::Node(0, 1))));
    press(KeyCode::PageDown, &mut input, &mut state, &mut app);
    assert_eq!(selected(&state), (7, Some(RgSelection::Node(2, 0))));
    press(KeyCode::End, &mut input, &mut state, &mut app);
    assert_eq!(selected(&state), (12, Some(RgSelection::Node(2, 0))));

    command("Chip_FdRgCulled", &mut state, &mut app, false);
    press(KeyCode::ArrowDown, &mut input, &mut state, &mut app);
    assert_eq!(selected(&state), (12, Some(RgSelection::Culled(2))));
    press(KeyCode::Space, &mut input, &mut state, &mut app);
    assert!(state.tools.frame_dbg.graph.culled_closed);
    command("Btn_FdRgSlots", &mut state, &mut app, false);
    press(KeyCode::ArrowDown, &mut input, &mut state, &mut app);
    assert_eq!(selected(&state), (12, Some(RgSelection::Unused(2))));
    press(KeyCode::Space, &mut input, &mut state, &mut app);
    assert!(state.tools.frame_dbg.graph.unused_closed);

    press(KeyCode::Slash, &mut input, &mut state, &mut app);
    assert!(state.focused_input == FocusedInput::FrameDebugGraphSearch);
    push_text(&mut state, "伦OutputsUnconsumed");
    press(KeyCode::Home, &mut input, &mut state, &mut app);
    press(KeyCode::Delete, &mut input, &mut state, &mut app);
    assert_eq!(&state.tools.frame_dbg.graph.search, "OutputsUnconsumed");
    assert!(find_named_rect(&graph_panel::layout(&state, &app, 300.0), "FdRgResourceRow_3").is_some());
    state.tools.frame_dbg.graph.menu = Some(RgMenu::Filter);
    press(KeyCode::Escape, &mut input, &mut state, &mut app);
    assert!(state.focused_input == FocusedInput::None && state.tools.frame_dbg.graph.search.is_empty());
    assert!(state.tools.frame_dbg.graph.menu.is_some());
    press(KeyCode::Escape, &mut input, &mut state, &mut app);
    press(KeyCode::Escape, &mut input, &mut state, &mut app);
    press(KeyCode::Delete, &mut input, &mut state, &mut app);
    assert!(state.tools.frame_dbg.session.is_some() && state.tools.frame_dbg.graph.menu.is_none());
    assert!(app.world.get_entity(entity).is_ok());
    press(KeyCode::KeyG, &mut input, &mut state, &mut app);
    tap(&mut input, &mut state, &mut app, KeyCode::KeyF, ModifiersState::CONTROL);
    assert!(state.focused_input == FocusedInput::FrameDebugSearch);
    press(KeyCode::Escape, &mut input, &mut state, &mut app);
    press(KeyCode::ArrowUp, &mut input, &mut state, &mut app);
    assert_eq!(selected(&state), (11, Some(RgSelection::Node(2, 1))));
}

#[test]
fn frame_debugger_graph_input_filters_shared_rows_and_reveals_navigation() {
    let mut state = EditorState::default();
    let mut app = App::new();
    let mut input = EditorInputController::default();
    state.focus_panel = FocusPanel::FrameDebugger;
    state.tools.frame_dbg.accept(session(multiple_submits())).unwrap();
    state.tools.frame_dbg.set_step(0);
    command("Tab_FdGraph", &mut state, &mut app, false);
    let resources = |state: &EditorState| {
        let fd = &state.tools.frame_dbg;
        let g = graph::graph_for_view(fd).unwrap();
        let filter = GraphFilter::new(g, graph::shared(fd).unwrap(), &fd.graph);
        g.resources.iter().filter(|r| filter.resource(r)).map(|r| r.resource_id).collect::<Vec<_>>()
    };
    for (chip, ids) in [("Chip_FdRgAll", vec![0, 1, 2, 3]), ("Chip_FdRgLive", vec![0, 1, 2]),
        ("Chip_FdRgCulled", vec![3]), ("Chip_FdRgAliased", vec![0, 1]), ("Chip_FdRgExternal", vec![2])] {
        command(chip, &mut state, &mut app, false);
        assert_eq!(resources(&state), ids);
    }
    command("Chip_FdRgAll", &mut state, &mut app, false);
    for term in ["SuBSET_b", "Rgba16FLOAT", "slot #0", "N0"] {
        let graph = &mut state.tools.frame_dbg.graph;
        graph.search.clear();
        graph.search_cursor = 0;
        graph.insert_search(term);
        let tree = graph_panel::layout(&state, &app, 300.0);
        assert!(find_named_rect(&tree, "FdRgSubPass_1").is_some(), "{term}");
    }
    command("Input_FdRgSearch", &mut state, &mut app, false);
    graph::search_key(Some(KeyCode::Escape), &mut state);
    command("Btn_FdRgFollowStep", &mut state, &mut app, false);
    let _ = graph_panel::layout(&state, &app, 300.0);
    for _ in 0..9 { tap(&mut input, &mut state, &mut app, KeyCode::ArrowDown, ModifiersState::empty()); }
    let tree = graph_panel::layout(&state, &app, 300.0);
    assert_eq!(selected(&state), (0, Some(RgSelection::Node(0, 8))));
    assert!(state.tools.frame_dbg.graph.node_scroll.get() > 0.0);
    assert!(find_named_rect(&tree, "FdRgNodeRow_8").is_some());
    let scroll = state.tools.frame_dbg.graph.node_scroll.get();
    state.tools.frame_dbg.set_step(1);
    let _ = graph_panel::layout(&state, &app, 300.0);
    assert_eq!(state.tools.frame_dbg.graph.node_scroll.get(), scroll);
    command("Btn_FdRgFollowStep", &mut state, &mut app, false);
    let _ = graph_panel::layout(&state, &app, 300.0);
    assert_eq!(state.tools.frame_dbg.graph.node_scroll.get(), 0.0);
    command("Btn_FdRgSlots", &mut state, &mut app, false);
    let tree = graph_panel::layout(&state, &app, 300.0);
    let timeline = find_named_rect(&tree, "FdRgLifetimeScroll").unwrap();
    input.cursor_px = [timeline.x + 4.0, timeline.y + 3.0];
    input.modifiers = ModifiersState::CONTROL;
    assert!(input.wheel_frame_debugger_graph(&tree, MouseScrollDelta::LineDelta(0.0, 1.0), &mut state));
    assert!(state.tools.frame_dbg.graph.zoom == Some(RgZoom::Std));
    command("Btn_FdRgGroupResources", &mut state, &mut app, false);
    assert!(state.tools.frame_dbg.graph.grouping == RgGrouping::Resources && state.tools.frame_dbg.graph.section == RgSection::Slots);
}
