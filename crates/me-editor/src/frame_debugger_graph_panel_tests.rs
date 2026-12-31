use super::*;
use crate::tool_state::frame_debugger_graph_actions::{RgSelection, RgView};
use crate::{controls_ctx::{find_named_rect, hover_name}, theme_ext::{hex, pk}};
use me_render::{CompiledGraphReport, EventSourceSummary, FrameCaptureReport, FrameDebugEvent, FrameDebugTarget, FrameEventKind, GpuTimingMode,
    GraphCullReason, GraphDependencyEdge, GraphEdgeKind, GraphNodeRecord, GraphNodeStatus, GraphResourceDescRecord, GraphResourceKind, GraphResourceRecord,
    NoGraphReason, PassGroupRecord, RenderGraphCaptureState, SlotOccupantSpan, TimestampUnavailable, TransientSlotRecord, UnusedResourceReason};
use me_ui::{UiRect, UiTree};

pub(super) fn captured() -> FrameCaptureReport {
    let mut nodes: Vec<_> = (0..8).map(|step| GraphNodeRecord {
        node_id: step, name: if step == 0 { "bloom".into() } else { format!("node_{step}") }, status: GraphNodeStatus::Live { exec_step: step },
        reads: vec![], writes: vec![], pass_indices: vec![], event_span: None, cpu_encode_us: 0.0, gpu_time_ms: None,
    }).collect();
    nodes[0].writes.push(0);
    nodes[0].pass_indices = vec![0, 1];
    nodes[0].event_span = Some((0, 2));
    nodes[0].gpu_time_ms = Some(0.25);
    nodes[1].reads.push(0);
    nodes[1].writes.push(0);
    nodes[2].writes.push(1);
    nodes.push(GraphNodeRecord { node_id: 8, name: "dead".into(), status: GraphNodeStatus::Culled { reason: GraphCullReason::OutputsUnconsumed },
        reads: vec![], writes: vec![3], pass_indices: vec![], event_span: None, cpu_encode_us: 0.0, gpu_time_ms: None });
    let desc = GraphResourceDescRecord { width: 512, height: 512, format: "Rgba16Float".into(), usage_bits: 20,
        usage_flags: vec!["RENDER_ATTACHMENT".into(), "TEXTURE_BINDING".into()], sample_count: 1, estimated_bytes: 2_097_152 };
    let resources: Vec<_> = [(0, "scratch_a", Some((0, 1))), (1, "scratch_b", Some((2, 4))), (2, "target", Some((0, 3))), (3, "unnamed_resource_3", None)]
        .into_iter().map(|(id, label, span)| GraphResourceRecord {
            resource_id: id, label: label.into(), has_explicit_label: id != 3, kind: if id == 2 { GraphResourceKind::External } else { GraphResourceKind::Transient },
            is_terminal_output: id == 2, desc: desc.clone(), declared_readers: if id == 0 { vec![1] } else { vec![] },
            declared_writers: vec![match id { 1 => 2, 3 => 8, _ => 0 }], live_readers: if id == 0 { vec![1] } else { vec![] },
            live_writers: if id == 3 { vec![] } else if id == 1 { vec![2] } else { vec![0] },
            live_lifetime: span, physical_slot: (id < 2).then_some(0), unused_reason: (id == 3).then_some(UnusedResourceReason::OnlyCulledNodes),
        }).collect();
    let occupants = resources[..2].iter().map(|r| {
        let (first_step, last_step) = r.live_lifetime.unwrap();
        SlotOccupantSpan { resource_id: r.resource_id, label: r.label.clone(), first_step, last_step }
    }).collect();
    let graph = CompiledGraphReport {
        submit_index: 0, encoder_label: "urp".into(), declared_node_count: 9, live_node_count: 8, culled_node_count: 1,
        declared_resource_count: 4, physical_slot_count: 1, nodes, resources,
        edges: [GraphEdgeKind::ReadAfterWrite, GraphEdgeKind::WriteAfterWrite].into_iter()
            .map(|kind| GraphDependencyEdge { from_node: 0, to_node: 1, resource_id: 0, kind }).collect(),
        transient_slots: vec![TransientSlotRecord { slot_index: 0, desc, occupants, reused: true }],
        unaliased_transient_bytes: 4_194_304, aliased_pool_bytes: 2_097_152, saved_transient_bytes: 2_097_152,
    };
    let passes: Vec<_> = ["shadow_csm_pass", "forward_pbr_pass", "canvas_overlay_2d"].into_iter().enumerate().map(|(i, label)| {
        let id = i as u32;
        let key = (i < 2).then_some(0);
        PassGroupRecord { pass_index: id, submit_index: u32::from(i == 2), graph_node: key.map(|_| "bloom".into()),
            graph_submit_index: key, graph_node_id: key, graph_exec_step: key, pass_label: label.into(),
            color_target: None, depth_target: None, stencil_target: None, directional_targets: None, event_range: (id, id + 1),
            gpu_time_ms: key.map(|_| 0.125), cpu_encode_us: 0.0, reads: vec![], writes: vec![] }
    }).collect();
    let events = passes.iter().map(|p| FrameDebugEvent { event_id: p.pass_index, pass_index: p.pass_index, submit_index: p.submit_index,
        kind: FrameEventKind::ClearPass, pipeline_label: "test".into(), stage_tag: "test".into(),
        source: EventSourceSummary::FullscreenOrClear { label: p.pass_label.clone() }, lod_source: None, geometry_source: None, quad_sources: vec![],
        state: Default::default(), inspectable_attachments: vec![], cpu_encode_us: 0.0,
    }).collect();
    FrameCaptureReport {
        schema_version: 2, target_viewport: FrameDebugTarget::GameView, target_size: [640, 360], target_format: "Rgba8Unorm".into(),
        adapter_name: "CPU layout fixture".into(), backend: "test".into(), bindless_slots_per_page: 1,
        gpu_timing_mode: GpuTimingMode::Hardware { timestamp_period_ns: 1.0 },
        total_gpu_time_ms: None, total_cpu_encode_us: 0.0, culled_graph_passes: 1, timestamp_pool_exhausted: false,
        submits: vec!["urp".into(), "2d".into()], passes, events, particle_2d_order: Vec::new(), lod_view: None, geometry_camera: None, occlusion_stats: None,
        render_graph: RenderGraphCaptureState::Captured { graphs: vec![graph] }, unmapped_pass_indices: vec![2],
    }
}

pub(super) fn layout(state: &EditorState, app: &App, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = super::super::super::frame_debugger_panel::build(&mut tree, app, state, width, 700.0);
    tree.set_root(root);
    tree.compute_layout(width, 700.0);
    tree
}
fn rect(tree: &UiTree, name: &str) -> UiRect { find_named_rect(tree, name).unwrap_or_else(|| panic!("missing {name}")) }
fn center(tree: &UiTree, name: &str) -> String {
    let r = rect(tree, name);
    assert!(r.width > 0.0 && r.height > 0.0, "{name}: {r:?}");
    hover_name(tree, r.x + r.width * 0.5, r.y + r.height * 0.5)
}
fn assert_hit(tree: &UiTree, name: &str, decoration: &str) {
    assert_eq!(center(tree, name), name, "{name}: {:?}", rect(tree, name));
    assert_eq!(center(tree, &format!("{name}::{decoration}")), name, "{name}::{decoration}");
}

#[test]
fn frame_debugger_graph_panel_layout_and_hit_targets() {
    let mut state = EditorState::default();
    let mut app = App::new();
    state.tools.frame_dbg.accept(fixture_with_graph(Some(captured()))).unwrap();
    state.tools.frame_dbg.set_step(0);
    for width in [300.0, 559.0, 560.0, 859.0, 860.0, 959.0, 960.0, 1400.0] {
        let graph_tab = if width >= 860.0 { "Tab_FdViewGraph" } else { "Tab_FdGraph" };
        let tree = layout(&state, &app, width);
        assert_hit(&tree, graph_tab, "Label");
        assert_eq!(find_named_rect(&tree, "Tab_FdViewSplit").is_some(), width >= 960.0);
        command(graph_tab, &mut state, &mut app, false);
        command("FdRgNodeRow_0", &mut state, &mut app, false);
        command("Btn_FdRgNodes", &mut state, &mut app, false);
        state.tools.frame_dbg.graph.expanded.insert((0, 0));
        let tree = layout(&state, &app, width);
        let pane = rect(&tree, "FdGraphPane");
        let tree_pane = rect(&tree, "FdTreePane");
        assert!(pane.x >= 0.0 && pane.x + pane.width <= width + 0.5, "width {width}: {pane:?}");
        assert_eq!(find_named_rect(&tree, "FdStatePane").is_some(), width >= 860.0);
        if width < 560.0 { assert!(pane.y >= tree_pane.y + tree_pane.height); }
        else { assert!(pane.x >= tree_pane.x + tree_pane.width); }
        assert!(rect(&tree, "Input_FdRgSearch").width > 20.0);
        for control in ["Drop_FdRgSubmit", "Badge_FdRgPoolSaved", "Input_FdRgSearch", "Btn_FdRgZoomWide"] {
            let child = rect(&tree, control);
            assert!(child.x >= pane.x && child.x + child.width <= pane.x + pane.width + 0.5, "width {width}, {control}: {child:?}");
        }
        assert_hit(&tree, "FdRgNodeRow_0", "Label");
        assert_hit(&tree, "FdRgSubPass_0", "Label");
        let active = tree.iter().find(|(_, n)| n.name == "FdRgNodeRow_0").unwrap().1;
        assert_eq!((active.style.fill_color, active.style.border_color, active.style.border_width), (pk::SEL, pk::PINK, 2.0));
        if width < 560.0 {
            assert_hit(&tree, "Drop_FdRgFilter", "Label");
            assert!(find_named_rect(&tree, "FdRgLifetimeSection").is_none());
            command("Btn_FdRgSlots", &mut state, &mut app, false);
        }
        let tree = layout(&state, &app, width);
        let names = rect(&tree, "FdRgLifetimeNames");
        let timeline = rect(&tree, "FdRgLifetimeScroll");
        assert!(names.x + names.width <= timeline.x + 0.5);
        assert!(timeline.x + timeline.width <= pane.x + pane.width + 0.5);
        assert_eq!(names.width, if width < 560.0 { 112.0 } else if pane.width >= 540.0 { 206.0 } else { 156.0 });
        assert_hit(&tree, "FdRgSlotRow_0", "Label");
        assert_hit(&tree, "FdRgOcc_0", "SpanLabel");
        let occ = tree.iter().find(|(_, n)| n.name == "FdRgOcc_0").unwrap().1;
        let slot = tree.iter().find(|(_, n)| n.name == "FdRgSlotRow_0").unwrap().1;
        assert_eq!((occ.style.corner_radius, occ.style.border_width, slot.style.fill_color), (0.0, 2.0, hex(0x173326)));
        assert!(tree.iter().filter(|(_, n)| n.name.contains("::Grid_") || n.name.ends_with("::Cursor") || n.name.ends_with("::Lifetime"))
            .all(|(_, n)| n.style.corner_radius == 0.0));
        if width < 560.0 { assert!(find_named_rect(&tree, "FdRgNodeSection").is_none()); }
        if width == 300.0 {
            let mut input = crate::controls::EditorInputController::default();
            input.cursor_px = [timeline.x + 5.0, timeline.y + 5.0];
            let old = rect(&tree, "FdRgOcc_0");
            assert!(input.wheel_frame_debugger_graph(&tree, winit::event::MouseScrollDelta::LineDelta(-0.25, 0.0), &mut state));
            let scrolled = layout(&state, &app, width);
            let labels = rect(&scrolled, "FdRgLifetimeNames");
            let updated = rect(&scrolled, "FdRgOcc_0");
            assert_eq!((labels.x, labels.width), (names.x, names.width));
            assert!(updated.x < old.x);
            assert_ne!(hover_name(&scrolled, timeline.x - 2.0, updated.y + updated.height * 0.5), "FdRgOcc_0");
            state.tools.frame_dbg.graph.timeline_scroll.set(0.0);
        }
        state.tools.frame_dbg.graph.view = RgView::Preview;
    }
    command("Tab_FdViewSplit", &mut state, &mut app, false);
    state.tools.frame_dbg.target_size[0] = [960, 540];
    let tree = layout(&state, &app, 1024.0);
    assert_eq!(tree.iter().filter(|(_, n)| n.name == "Btn_FdResizeCapture").count(), 1);
    assert!(rect(&tree, "FdGraphPane").y >= rect(&tree, "FdPreviewPane").y + rect(&tree, "FdPreviewPane").height);
}

#[test]
fn frame_debugger_graph_panel_instances_render_no_graph_and_direct_event_states() {
    let mut state = EditorState::default();
    let app = App::new();
    for (render_graph, card) in [(RenderGraphCaptureState::NotCaptured, "Card_FdRgNotCaptured"),
        (RenderGraphCaptureState::NotApplicable { reason: NoGraphReason::PureOrtho2DBypass }, "Card_FdRgNotApplicable"),
        (RenderGraphCaptureState::NotApplicable { reason: NoGraphReason::NoGraphSubmitted }, "Card_FdRgNoGraphSubmitted")] {
        let schema_version = if matches!(render_graph, RenderGraphCaptureState::NotCaptured) { 1 } else { 2 };
        let report = FrameCaptureReport { schema_version, render_graph, ..captured() };
        state.tools.frame_dbg.accept(fixture_with_graph(Some(report))).unwrap();
        state.tools.frame_dbg.graph.view = RgView::Graph;
        let tree = layout(&state, &app, 300.0);
        assert!(find_named_rect(&tree, card).is_some());
        let action = if card == "Card_FdRgNotCaptured" { "Btn_FdRgRecaptureV2" } else { "Btn_FdRgFocusTree" };
        assert_hit(&tree, action, "Label");
        assert!(find_named_rect(&tree, "FdRgNodeRow_0").is_none());
    }
    state.tools.frame_dbg.accept(fixture_with_graph(Some(captured()))).unwrap();
    let tree = layout(&state, &app, 300.0);
    assert!(tree.iter().any(|(_, n)| n.name == "Badge_FdRgOutsideGraph::Label"
        && matches!(&n.kind, WidgetKind::Label { text, .. } if text == "Step #2 outside RenderGraph · Completed Submit #0")));
    assert!(tree.iter().any(|(_, n)| n.name == "Badge_FdRgPoolSaved::Label"
        && matches!(&n.kind, WidgetKind::Label { text, .. } if text.contains("-2.00M"))));
    state.tools.frame_dbg.graph.selection = Some(RgSelection::Node(0, 1));
    let tree = layout(&state, &app, 1400.0);
    let label = |name: &str| tree.iter().find(|(_, n)| n.name == name).and_then(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()), _ => None,
    }).unwrap();
    assert!(label("Badge_FdRgPoolSaved::Label").contains("2.00 MiB (Saved 2.00 MiB)"));
    assert!(rect(&tree, "Badge_FdRgPoolSaved::Label").width >= 350.0);
    assert!(label("FdRgNodeRow_0::EdgeRAW::Label").contains("RAW"));
    assert!(label("FdRgNodeRow_0::EdgeWAW::Label").contains("WAW"));
    let mut no_timing = captured();
    no_timing.gpu_timing_mode = GpuTimingMode::Unsupported { reason: TimestampUnavailable::DisabledByFlag };
    if let RenderGraphCaptureState::Captured { graphs } = &mut no_timing.render_graph { graphs[0].nodes[0].gpu_time_ms = None; }
    state.tools.frame_dbg.accept(fixture_with_graph(Some(no_timing))).unwrap();
    let tree = layout(&state, &app, 900.0);
    assert!(tree.iter().any(|(_, n)| n.name == "FdRgNodeRow_0::Gpu" && matches!(&n.kind, WidgetKind::Label { text, .. } if text == "N/A")));
    assert!(find_named_rect(&tree, "FdRgNodeRow_0::GpuBar").is_none());
}
