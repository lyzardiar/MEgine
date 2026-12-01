//! Frame Debugger RenderGraph pane, controls, and compiled-node view.

use super::*;
use crate::tool_state::frame_debugger_graph_actions::{self as actions, FrameDebuggerGraphUiState, GraphFilter, RgFocus, RgMenu, RgSection, RgSelection, RgView, FILTERS, ZOOMS};
use actions::{NodeRow, node_rows};
use me_render::{GraphEdgeKind, GraphNodeRecord, GraphNodeReplayState, GraphNodeStatus, NoGraphReason, RenderGraphCaptureState};

#[path = "frame_debugger_graph_lanes.rs"]
mod lanes;
#[path = "frame_debugger_graph_detail.rs"]
mod detail;

const ROW: f32 = 22.0;
const MIB: f64 = 1_048_576.0;

struct GraphPane<'a> {
    state: &'a EditorState,
    ui: &'a FrameDebuggerGraphUiState,
    data: GraphFilter<'a>,
    event: usize,
    step: Option<u32>,
    narrow: bool,
}

impl GraphPane<'_> {
    fn selection(&self) -> Option<RgSelection> {
        self.ui.selection.filter(|row| row.submit_index() == self.data.graph.submit_index)
    }
}

pub(super) fn graph_tab(fd: &FrameDebuggerUiState, narrow: bool) -> String {
    if narrow { return "Graph".into(); }
    match actions::shared(fd).map(|r| &r.render_graph) {
        Some(RenderGraphCaptureState::NotApplicable { reason: NoGraphReason::PureOrtho2DBypass }) => "RenderGraph (2D Bypass)".into(),
        Some(RenderGraphCaptureState::Captured { .. }) => actions::graph_for_view(fd).map_or_else(|| "RenderGraph".into(),
            |g| format!("RenderGraph ({} Live · {} Slots)", g.live_node_count, g.physical_slot_count)),
        _ => "RenderGraph".into(),
    }
}

pub(super) fn center_bar(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, w: f32, split: bool) {
    let fd = &state.tools.frame_dbg;
    let row = bar(tree, parent, "FdCenterModeBar", 26.0, pk::TITLE_BOX);
    let preview_w = 84.0_f32.min(w * 0.33);
    button(tree, row, "Tab_FdViewPreview", "Preview", preview_w, active(fd.graph.view == RgView::Preview || !split && fd.graph.view == RgView::Split), state);
    button(tree, row, "Tab_FdViewGraph", &graph_tab(fd, false), (w - preview_w - if split { 70.0 } else { 18.0 }).clamp(50.0, 216.0),
        active(fd.graph.view == RgView::Graph), state);
    if split { button(tree, row, "Tab_FdViewSplit", "Split", 48.0, active(fd.graph.view == RgView::Split), state); }
}

pub(super) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, [w, h]: [f32; 2], panel_w: f32) {
    let fd = &state.tools.frame_dbg;
    let root = node(tree, parent, "FdGraphPane", UiStyle { width: Some(w), height: Some(h), gap: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() });
    let Some((report, graph)) = actions::shared(fd).zip(actions::graph_for_view(fd)) else {
        empty(tree, root, state, w, actions::shared(fd).map(|r| &r.render_graph));
        if fd.graph.focus == RgFocus::Graph { line(tree, root, "FdGraphPane::Focus", [0.0, 0.0], [w, 1.0], pk::PINK); }
        return;
    };
    let pane = GraphPane {
        state, ui: &fd.graph, data: GraphFilter::new(graph, report, &fd.graph), event: fd.selected,
        step: actions::active_step(report, graph, fd.selected), narrow: panel_w < 560.0,
    };
    let summary_h = summary(tree, root, &pane, w, panel_w < 860.0);
    filters(tree, root, &pane, w);
    let mut remaining = (h - summary_h - 26.0).max(0.0);
    if fd.graph.focus == RgFocus::Graph { line(tree, root, "FdGraphPane::Focus", [0.0, 0.0], [w, 1.0], pk::PINK); }
    if let Some(pass) = report.events.get(fd.selected).and_then(|e| report.passes.get(e.pass_index as usize)) && pass.graph_node_id.is_none() {
        let row = bar(tree, root, "Badge_FdRgOutsideGraph", 24.0, BLUE);
        let status = if pass.submit_index > graph.submit_index { "Completed" } else { "Showing" };
        let mut text = format!("Step #{} outside RenderGraph · {status} Submit #{}", fd.selected, graph.submit_index);
        if w >= 480.0 { text.push_str(&format!(" · {} (Submit #{})", pass.pass_label, pass.submit_index)); }
        caption(tree, row, "Badge_FdRgOutsideGraph::Label", &text, pk::INFO, None, FontKind::Sans);
        remaining = (remaining - 24.0).max(0.0);
    }
    if pane.narrow {
        let tabs = bar(tree, root, "FdRgSectionTabs", 24.0, pk::TITLE_BOX);
        button(tree, tabs, "Btn_FdRgNodes", "Nodes", 60.0, active(pane.ui.section == RgSection::Nodes), state);
        button(tree, tabs, "Btn_FdRgSlots", "Slots", 60.0, active(pane.ui.section == RgSection::Slots), state);
        if pane.ui.section == RgSection::Slots {
            button(tree, tabs, "Btn_FdRgFollowStep", if pane.ui.follow_step { "Follow: On" } else { "Follow: Off" }, 86.0, active(pane.ui.follow_step), state);
        }
        remaining = (remaining - 24.0).max(0.0);
    }
    let drawer = (remaining * 0.29).clamp(62.0, 112.0).min((remaining - 50.0).max(0.0));
    let body = remaining - drawer;
    if pane.narrow {
        match pane.ui.section {
            RgSection::Nodes => nodes(tree, root, &pane, [w, body]),
            RgSection::Slots => lanes::build(tree, root, &pane, [w, body]),
        }
    } else {
        let node_h = (body * 0.47).round();
        nodes(tree, root, &pane, [w, node_h]);
        lanes::build(tree, root, &pane, [w, body - node_h]);
    }
    if drawer > 0.0 { detail::build(tree, root, &pane, [w, drawer]); }
}

fn summary(tree: &mut UiTree, parent: UiNodeId, pane: &GraphPane<'_>, w: f32, compact: bool) -> f32 {
    let graph = pane.data.graph;
    let row = bar(tree, parent, "FdRgSummaryBar", 28.0, pk::TITLE_BOX);
    let graphs = pane.data.report.render_graph.graphs();
    let submit = format!("Submit #{} · {}", graph.submit_index, graph.encoder_label);
    let live_size = pane.state.tools.frame_dbg.live_size();
    let frozen_size = pane.data.report.target_size;
    let resize = !live_size.contains(&0) && live_size != frozen_size;
    let show_full_pool = !compact && w >= 635.0;
    let pool_w = if show_full_pool { 360.0 } else { (w * 0.55).clamp(80.0, 164.0) };
    if graphs.len() > 1 {
        let drop = button(tree, row, "Drop_FdRgSubmit", &format!("{submit} ▾"), (w - pool_w - 14.0).clamp(62.0, 238.0),
            active(pane.ui.menu == Some(RgMenu::Submit)), pane.state);
        if pane.ui.menu == Some(RgMenu::Submit) {
            let menu = popup(tree, drop, "Drop_FdRgSubmit::Menu", w.min(238.0) - 12.0);
            for item in graphs {
                button(tree, menu, &format!("FdRgSubmit_{}", item.submit_index), &format!("Submit #{} · {}", item.submit_index, item.encoder_label),
                    w.min(238.0) - 18.0, active(item.submit_index == graph.submit_index), pane.state);
            }
        }
    } else { caption(tree, row, "Drop_FdRgSubmit", &submit, pk::INFO, None, FontKind::Mono); }
    let saved = graph.saved_transient_bytes as f64 / MIB;
    let pool = if !show_full_pool { format!("{}N · {} Slots (-{saved:.2}M)", graph.live_node_count, graph.physical_slot_count) }
        else { format!("{} Live · {} Culled · {} Slots · {:.2} MiB (Saved {saved:.2} MiB)", graph.live_node_count,
            graph.culled_node_count, graph.physical_slot_count, graph.aliased_pool_bytes as f64 / MIB) };
    let saving = graph.saved_transient_bytes > 0;
    badge(tree, row, "Badge_FdRgPoolSaved", &pool, pool_w, if saving { GREEN } else { CARD }, if saving { pk::OK } else { pk::MUTED });
    if resize {
        let resize = bar(tree, parent, "FdRgSummaryBar::Resize", 24.0, BLUE);
        caption(tree, resize, "FdRgSummaryBar::FrozenSize", &format!("Frozen {}×{}", frozen_size[0], frozen_size[1]), pk::INFO, None, FontKind::Mono);
        button(tree, resize, "Btn_FdResizeCapture", &format!("Recapture {}×{}", live_size[0], live_size[1]), 122.0, Button::Normal, pane.state);
    }
    if resize { 52.0 } else { 28.0 }
}

fn filters(tree: &mut UiTree, parent: UiNodeId, pane: &GraphPane<'_>, w: f32) {
    let row = bar(tree, parent, "FdRgFilterBar", 26.0, pk::ZEBRA);
    let search = kit::search_box(tree, "Input_FdRgSearch", &pane.ui.search, "Filter node / resource / format…",
        pane.state.focused_input == FocusedInput::FrameDebugGraphSearch, &pane.state.ime_preedit);
    tree.add_child(row, search);
    if pane.narrow || w < 265.0 {
        let drop = button(tree, row, "Drop_FdRgFilter", &format!("Filter: {:?} ▾", pane.ui.filter), 87.0,
            active(pane.ui.menu == Some(RgMenu::Filter)), pane.state);
        if pane.ui.menu == Some(RgMenu::Filter) {
            let menu = popup(tree, drop, "Drop_FdRgFilter::Menu", 86.0);
            for (filter, id, _, _) in FILTERS { button(tree, menu, id, &format!("{filter:?}"), 80.0, active(pane.ui.filter == filter), pane.state); }
        }
    } else {
        for (filter, id, short, width) in FILTERS {
            let (label, width) = if w >= 520.0 { (format!("{filter:?}"), width + 15.0) } else { (short.to_owned(), width) };
            button(tree, row, id, &label, width, active(pane.ui.filter == filter), pane.state);
        }
    }
    for (zoom, id, label) in ZOOMS {
        button(tree, row, id, label, if label == "Std" { 30.0 } else { 18.0 }, active(pane.ui.zoom_at(pane.narrow) == zoom), pane.state);
    }
}

fn popup(tree: &mut UiTree, anchor: UiNodeId, id: &str, w: f32) -> UiNodeId {
    node(tree, anchor, id, UiStyle { absolute_pos: Some([0.0, 23.0]), width: Some(w), popup: true, padding: 3.0,
        gap: 2.0, fill_color: CARD, border_width: 1.0, border_color: pk::INPUT_BORDER, corner_radius: 4.0, ..Default::default() })
}

fn empty(tree: &mut UiTree, root: UiNodeId, state: &EditorState, w: f32, capture: Option<&RenderGraphCaptureState>) {
    let (id, title, body, recapture) = match capture {
        Some(RenderGraphCaptureState::NotApplicable { reason: NoGraphReason::PureOrtho2DBypass }) => (
            "Card_FdRgNotApplicable", "Pure 2D Orthographic Frame — 3D RenderGraph Bypassed",
            "Pure 2D Orthographic frame bypasses 3D RenderGraph (0 graph nodes, 0 transient pool slots).", false),
        Some(RenderGraphCaptureState::NotApplicable { reason: NoGraphReason::NoGraphSubmitted }) => (
            "Card_FdRgNoGraphSubmitted", "No Graph Submitted", "No 3D RenderGraph was submitted in this captured frame (0 graph nodes, 0 transient pool slots).", false),
        _ => ("Card_FdRgNotCaptured", "RenderGraph data unavailable", "RenderGraph inspection data was not recorded in this v1 capture.", true),
    };
    let holder = node(tree, root, "FdGraphPane::Empty", UiStyle { width: Some(w), align_items: Some(Align::Center), pad: Some([0.0, 8.0, 0.0, 0.0]), ..Default::default() });
    let card = node(tree, holder, id, UiStyle { width: Some((w - 20.0).max(1.0).min(520.0)), align_items: Some(Align::Stretch),
        fill_color: BLUE, border_color: pk::INFO, border_width: 1.0, padding: 8.0, gap: 3.0, corner_radius: 4.0, ..Default::default() });
    for (part, text, color, font) in [("Title", title, pk::HI, FontKind::SansSemibold), ("Body", body, pk::INFO, FontKind::Sans)] {
        for (i, text) in wrap_details(&[text.into()], (w - 40.0).min(490.0)).into_iter().enumerate() {
            let row = bar(tree, card, &format!("{id}::{part}{i}"), 16.0, pk::CLEAR);
            caption(tree, row, format!("{id}::{part}{i}::Label"), &text, color, None, font);
        }
    }
    if recapture { button(tree, card, "Btn_FdRgRecaptureV2", "Recapture Frame", 118.0, Button::Normal, state); }
    else {
        let row = bar(tree, card, "FdRgNoGraphActions", 26.0, pk::CLEAR);
        button(tree, row, "Btn_FdRgFocusTree", "Focus 2D Pass Tree", (w * 0.43).min(119.0), Button::Normal, state);
        button(tree, row, "Btn_FdRgBackToPreview", "View Attachment Preview", (w * 0.43).min(147.0), Button::Normal, state);
    }
}

fn nodes(tree: &mut UiTree, parent: UiNodeId, pane: &GraphPane<'_>, [w, h]: [f32; 2]) {
    let group = node(tree, parent, "FdRgNodeSection", section_style(w, h));
    let heading = bar(tree, group, "FdRgNodeSection::Header", 24.0, pk::ZEBRA);
    caption(tree, heading, "FdRgNodeSection::Heading", "Compiled Nodes", pk::HI, None, FontKind::SansSemibold);
    button(tree, heading, "Btn_FdRgFollowStep", if pane.ui.follow_step { "Follow: On" } else { "Follow: Off" }, 83.0, active(pane.ui.follow_step), pane.state);
    let vh = (h - 24.0).max(0.0);
    let view = node(tree, group, "FdRgNodeScroll", section_style(w, vh));
    let rows = node_rows(&pane.data, pane.ui);
    let reveal = pane.ui.follow_step && pane.ui.node_follow.replace(Some(pane.event)) != Some(pane.event);
    let max = (rows.len() as f32 * ROW - vh).max(0.0);
    pane.ui.node_max.set(max);
    let mut scroll = pane.ui.node_scroll.get();
    if let Some(selection) = pane.ui.take_reveal(RgSection::Nodes)
        && let Some(i) = rows.iter().position(|row| row.selection(pane.data.graph.submit_index) == Some(selection)) {
        scroll = reveal_offset(scroll, i, vh);
    } else if reveal && let Some(i) = rows.iter().position(|r| matches!(r, NodeRow::Node(n) if n.replay_state_at(pane.event as u32) == GraphNodeReplayState::ActiveAtStep)) {
        scroll = (i as f32 + 0.5) * ROW - vh * 0.5;
    }
    let scroll = scroll.clamp(0.0, max);
    pane.ui.node_scroll.set(scroll);
    let peak = pane.data.graph.nodes.iter().filter_map(|n| n.gpu_time_ms).fold(0.0, f64::max);
    for (i, row) in rows.into_iter().enumerate() {
        let y = i as f32 * ROW - scroll;
        if y >= vh { break; }
        if y + ROW <= 0.0 { continue; }
        match row {
            NodeRow::Node(n) => node_row(tree, view, pane, [w, y], n, peak),
            NodeRow::Pass(i) => {
                let Some(pass) = pane.data.report.passes.get(i as usize) else { continue };
                let id = format!("FdRgSubPass_{i}");
                let row = positioned_row(tree, view, &id, [w, y], pk::ZEBRA, pk::CLEAR, 0.0);
                caption(tree, row, format!("{id}::Label"), &format!("    Pass #{i}  {}  (#{}–{})", pass.pass_label, pass.event_range.0, pass.event_range.1.saturating_sub(1)),
                    pk::TEXT, None, FontKind::Mono);
            }
            NodeRow::Culled(count) => group_row(tree, view, pane.state, "Btn_FdRgFoldCulled", [w, y],
                pane.selection() == Some(RgSelection::Culled(pane.data.graph.submit_index)), &format!("{} Culled ({count})", if pane.ui.culled_closed { "▸" } else { "▾" })),
            NodeRow::Empty => {
                let row = positioned_row(tree, view, "FdRgNoMatchingNodes", [w, y], pk::EDITOR, pk::CLEAR, 0.0);
                caption(tree, row, "FdRgNoMatchingNodes::Label", "No matching nodes", pk::MUTED, None, FontKind::Sans);
            }
        }
    }
}

fn node_row(tree: &mut UiTree, parent: UiNodeId, pane: &GraphPane<'_>, [w, y]: [f32; 2], n: &GraphNodeRecord, peak: f64) {
    let id = format!("FdRgNodeRow_{}", n.node_id);
    let (mark, bg, fg, border, stroke) = match n.replay_state_at(pane.event as u32) {
        GraphNodeReplayState::ActiveAtStep => ("●", pk::SEL, pk::HI, pk::PINK, 2.0_f32),
        GraphNodeReplayState::CompletedBeforeStep => ("✓", GREEN, pk::OK, pk::CLEAR, 0.0),
        GraphNodeReplayState::PendingAfterStep => ("○", pk::EDITOR, pk::DIM, pk::CLEAR, 0.0),
        GraphNodeReplayState::LiveZeroPasses => ("◇", BLUE, pk::INFO, pk::CLEAR, 0.0),
        GraphNodeReplayState::CulledAtCompile(_) => ("×", AMBER, pk::WARN, pk::CLEAR, 0.0),
    };
    let selected = pane.selection() == Some(RgSelection::Node(pane.data.graph.submit_index, n.node_id)) || pane.state.hovered == id;
    let row = positioned_row(tree, parent, &id, [w, y], bg, if selected && stroke == 0.0 { pk::INFO } else { border }, if selected { stroke.max(1.0) } else { stroke });
    let badge_text = match n.status { GraphNodeStatus::Live { exec_step } => format!("{mark} S{exec_step} · N{}", n.node_id),
        GraphNodeStatus::Culled { .. } => format!("{mark} CULLED · N{}", n.node_id) };
    caption(tree, row, format!("{id}::Identity"), &badge_text, fg, Some(if matches!(n.status, GraphNodeStatus::Culled { .. }) { 91.0 } else { 68.0 }), FontKind::Mono);
    let name = match n.status { GraphNodeStatus::Culled { reason } => format!("{}  [Culled: {reason:?}]", n.name), _ => n.name.clone() };
    caption(tree, row, format!("{id}::Label"), &name, fg, None, FontKind::SansSemibold);
    if matches!(n.status, GraphNodeStatus::Live { .. }) {
        if w >= 402.0 {
            caption(tree, row, format!("{id}::Access"), &format!("R:{} W:{}", n.reads.len(), n.writes.len()), fg, Some(54.0), FontKind::Mono);
        }
        if let Some(RgSelection::Node(_, selected)) = pane.selection() {
            for kind in [GraphEdgeKind::ReadAfterWrite, GraphEdgeKind::WriteAfterWrite] {
                let edge = pane.data.graph.edges.iter().find(|e| e.kind == kind
                    && ((e.from_node == selected && e.to_node == n.node_id) || (e.to_node == selected && e.from_node == n.node_id)));
                if let Some(edge) = edge {
                    let waw = kind == GraphEdgeKind::WriteAfterWrite;
                    let tag = edge_kind(kind);
                    let width = if w >= 430.0 { 70.0 } else { 45.0 };
                    let arrow = if edge.from_node == n.node_id { "→" } else { "←" };
                    let label = if w >= 430.0 { format!("{tag}{arrow} R{}", edge.resource_id) } else { format!("{tag}{arrow}") };
                    let chip = format!("{id}::Edge{tag}");
                    let chip_node = badge(tree, row, &chip, &label, width, if waw { AMBER } else { CARD }, if waw { pk::WARN } else { pk::IC_CANVAS });
                    if waw {
                        for x in (3..width as u32 - 3).step_by(7) {
                            line(tree, chip_node, &format!("{chip}::Dash{x}"), [x as f32, 1.0], [4.0, 1.0], pk::WARN);
                        }
                    }
                }
            }
        }
        if n.pass_indices.len() > 1 {
            let expanded = pane.ui.expanded.contains(&(pane.data.graph.submit_index, n.node_id)) || pane.data.searching();
            button(tree, row, &format!("FdRgExpand_{}", n.node_id), &format!("{} {} Passes", if expanded { "▾" } else { "▸" }, n.pass_indices.len()), 68.0, active(expanded), pane.state);
        } else {
            let passes = n.pass_indices.first().map_or_else(|| "0 Pass".into(), |id| format!("Pass #{id}"));
            caption(tree, row, format!("{id}::Passes"), &passes, fg, Some(54.0), FontKind::Mono);
        }
    }
    if let Some(ms) = n.gpu_time_ms {
        if w >= 360.0 {
            let track = node(tree, row, format!("{id}::GpuTrack"), UiStyle { width: Some(26.0), height: Some(6.0), flex_shrink: 0.0, corner_radius: 0.0, fill_color: CARD, ..Default::default() });
            line(tree, track, &format!("{id}::GpuBar"), [0.0, 0.0], [26.0 * (ms / peak.max(f64::EPSILON)).clamp(0.0, 1.0) as f32, 6.0], fg);
        }
        caption(tree, row, format!("{id}::Gpu"), &format!("{ms:.2} ms"), fg, Some(55.0), FontKind::Mono);
    } else {
        let culled = matches!(n.status, GraphNodeStatus::Culled { .. });
        caption(tree, row, format!("{id}::Gpu"), if culled { "—" } else { "N/A" }, if culled { pk::DIM } else { pk::WARN }, Some(28.0), FontKind::Mono);
    }
}

pub(super) fn section_style(w: f32, h: f32) -> UiStyle {
    UiStyle { width: Some(w), height: Some(h), gap: 0.0, clip_children: true, flex_shrink: 0.0, corner_radius: 0.0, ..Default::default() }
}
fn positioned_row(tree: &mut UiTree, parent: UiNodeId, id: &str, [w, y]: [f32; 2], fill: [f32; 4], border: [f32; 4], stroke: f32) -> UiNodeId {
    node(tree, parent, id, UiStyle { absolute_pos: Some([0.0, y]), direction: FlexDir::Row, align_items: Some(Align::Center),
        pad: Some([5.0, 0.0, 4.0, 0.0]), gap: 4.0, fill_color: fill, border_color: border, border_width: stroke, ..section_style(w, ROW) })
}
fn reveal_offset(offset: f32, row: usize, height: f32) -> f32 {
    let start = row as f32 * ROW;
    if start < offset { start } else if start + ROW > offset + height { start + ROW - height } else { offset }
}

fn group_row(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, [w, y]: [f32; 2], selected: bool, text: &str) {
    let row = positioned_row(tree, parent, id, [w, y], if state.hovered == id { pk::HOVER } else { AMBER }, pk::INFO, if selected { 1.0 } else { 0.0 });
    caption(tree, row, format!("{id}::Label"), text, pk::WARN, None, FontKind::SansSemibold);
}
pub(super) fn line(tree: &mut UiTree, parent: UiNodeId, name: &str, pos: [f32; 2], size: [f32; 2], fill: [f32; 4]) {
    node(tree, parent, name, UiStyle { absolute_pos: Some(pos), width: Some(size[0]), height: Some(size[1]),
        corner_radius: 0.0, hit_test_transparent: true, fill_color: fill, ..Default::default() });
}
fn edge_kind(kind: GraphEdgeKind) -> &'static str { match kind { GraphEdgeKind::ReadAfterWrite => "RAW", GraphEdgeKind::WriteAfterWrite => "WAW" } }

pub(super) use detail::resource_label;

pub(super) fn tooltip(state: &EditorState, id: &str) -> Option<String> {
    detail::tooltip(state, id)
}
