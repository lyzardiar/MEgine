//! Detail drawer and contextual diagnostics for the RenderGraph pane.

use super::*;
use me_render::{GraphCullReason, GraphResourceDescRecord, GraphResourceKind, GraphResourceRecord};

pub(super) fn build(tree: &mut UiTree, parent: UiNodeId, pane: &GraphPane<'_>, [w, h]: [f32; 2]) {
    let graph = pane.data.graph;
    let root = node(tree, parent, "FdRgDetailCard", UiStyle { fill_color: CARD, ..section_style(w, h) });
    let header = bar(tree, root, "FdRgDetailCard::Header", 20.0, pk::TITLE_BOX);
    let mut lines = Vec::new();
    let mut commands = Vec::new();
    let title = match pane.selection() {
        Some(RgSelection::Node(_, id)) => graph.node(id).map(|n| {
            let progress = n.replay_state_at(pane.event as u32);
            let detail = match n.status {
                GraphNodeStatus::Live { exec_step } => format!("S{exec_step} · {progress:?}"),
                GraphNodeStatus::Culled { reason } => diagnose(reason).into(),
            };
            lines.push(detail);
            if progress == GraphNodeReplayState::LiveZeroPasses { lines.push("This live node encoded no GPU RenderPass.".into()); }
            if let Some((start, end)) = n.event_span {
                commands.push(("Btn_FdRgJumpStart".into(), format!("First Event #{start}"), true));
                commands.push(("Btn_FdRgJumpEnd".into(), format!("Output Event #{}", end - 1), true));
                lines.push(format!("Passes: {:?} · Events: [{start}, {end})", n.pass_indices));
            } else {
                commands.push(("Btn_FdRgJumpStart".into(), "First Event".into(), false));
                commands.push(("Btn_FdRgJumpEnd".into(), "Output Event".into(), false));
            }
            lines.push(format!("CPU {:.1} µs · GPU {}", n.cpu_encode_us, n.gpu_time_ms.map_or("N/A".into(), |ms| format!("{ms:.2} ms"))));
            for (label, ids) in [("Reads", &n.reads), ("Writes", &n.writes)] {
                lines.push(format!("{label}: {}", ids.iter().filter_map(|&i| graph.resources.get(i as usize)).map(resource_label).collect::<Vec<_>>().join(" · ")));
            }
            for edge in graph.edges.iter().filter(|edge| edge.from_node == id || edge.to_node == id) {
                lines.push(format!("{} N{} → N{} via R{}", edge_kind(edge.kind), edge.from_node, edge.to_node, edge.resource_id));
            }
            format!("Node N{id} · {}", n.name)
        }),
        Some(RgSelection::Resource(_, id)) => graph.resources.get(id as usize).map(|r| {
            lines.push(spec(&r.desc));
            lines.push(format!("{} · {}", r.live_lifetime.map_or_else(|| format!("Unused: {:?}", r.unused_reason), |(first, last)| format!("Lifetime [{first}..{last}]")),
                r.physical_slot.map_or("Slot: None (0 B allocated)".into(), |s| format!("Slot #{s}"))));
            for (part, label, ids) in [("Writer", "Producer", &r.live_writers), ("Reader", "Last Reader", &r.live_readers)] {
                if let Some(n) = ids.last().and_then(|&n| graph.node(n)) && let GraphNodeStatus::Live { exec_step } = n.status {
                    commands.push((format!("Btn_FdRg{part}_{}", n.node_id), format!("{label} S{exec_step}"), n.event_span.is_some()));
                }
            }
            format!("Resource R{id} · {}", r.label)
        }),
        Some(RgSelection::Slot(_, id)) => graph.transient_slots.get(id as usize).map(|slot| {
            lines.push(spec(&slot.desc));
            lines.push(format!("{} occupants · {:.2} MiB saved", slot.occupants.len(),
                slot.occupants.len().saturating_sub(1) as f64 * slot.desc.estimated_bytes as f64 / MIB));
            if let Some(resident) = pane.step.and_then(|step| slot.occupant_at(step)) {
                lines.push(format!("Resident @ Step #{} · {}", pane.event, resident.label));
            }
            for span in &slot.occupants { lines.push(format!("R{} {} [{}, {}]", span.resource_id, span.label, span.first_step, span.last_step)); }
            format!("Physical Slot #{id}")
        }),
        Some(RgSelection::Culled(_)) => Some("Culled Nodes".into()),
        Some(RgSelection::Unused(_)) => Some("Unused Resources".into()),
        None => None,
    }.unwrap_or_else(|| {
        lines.push("Select a node, resource, or slot to inspect its details.".into());
        "Graph Details".into()
    });
    caption(tree, header, "FdRgDetailCard::Title", &title, pk::HI, None, FontKind::SansSemibold);
    let vw = (w - 8.0).max(1.0);
    let vh = (h - 20.0).max(0.0);
    let view = node(tree, root, "FdRgDetailScroll", section_style(w, vh));
    let lines = wrap_details(&lines, (vw - 16.0).max(1.0));
    let groups = if pane.narrow { 1 } else { 2 };
    let total = lines.len() as f32 * 16.0 + commands.len().div_ceil(groups) as f32 * 24.0 + 4.0;
    let max = (total - vh).max(0.0);
    pane.ui.detail_max.set(max);
    let content = node(tree, view, "FdRgDetailCard::Content", UiStyle { absolute_pos: Some([4.0, 2.0 - pane.ui.detail_scroll.get().min(max)]),
        width: Some(vw), gap: 0.0, ..Default::default() });
    for (i, commands) in commands.chunks(groups).enumerate() {
        let row = bar(tree, content, &format!("FdRgDetailCard::Actions{i}"), 24.0, pk::CLEAR);
        for (id, label, enabled) in commands {
            let width = (vw / commands.len() as f32 - 12.0).clamp(25.0, 137.0);
            button(tree, row, id, label, width, super::enabled(*enabled), pane.state);
        }
    }
    for (i, text) in lines.iter().enumerate() {
        let row = bar(tree, content, &format!("FdRgDetailCard::Row{i}"), 16.0, pk::CLEAR);
        let color = if text.starts_with("RAW ") { pk::IC_CANVAS } else if text.starts_with("WAW ") { pk::WARN } else { pk::TEXT };
        caption(tree, row, format!("FdRgDetailCard::Row{i}::Label"), text, color, None, FontKind::Sans);
    }
}

pub(in super::super) fn resource_label(r: &GraphResourceRecord) -> String {
    let slot = r.physical_slot.map(|slot| format!("Slot #{slot}"))
        .unwrap_or_else(|| if r.kind == GraphResourceKind::External { "External".into() } else { "Slot: None".into() });
    format!("R{} {} [{slot}]", r.resource_id, r.label)
}

fn spec(d: &GraphResourceDescRecord) -> String {
    format!("{}×{} {} · {} sample(s) · {:.2} MiB · {}", d.width, d.height, d.format, d.sample_count,
        d.estimated_bytes as f64 / MIB, d.usage_flags.join(" | "))
}

fn diagnose(reason: GraphCullReason) -> &'static str {
    match reason {
        GraphCullReason::NoDeclaredWrites => "Node declared 0 PassAccess::Write outputs",
        GraphCullReason::OutputsUnconsumed => "Written transient outputs have 0 readers and are not marked terminal",
        GraphCullReason::DownstreamCulled => "All downstream consumer nodes were pruned before reaching any terminal output",
    }
}

pub(super) fn tooltip(state: &EditorState, id: &str) -> Option<String> {
    let fd = &state.tools.frame_dbg;
    let g = actions::graph_for_view(fd)?;
    let index = |prefix| id.strip_prefix(prefix)?.parse::<usize>().ok();
    if id == "Badge_FdRgPoolSaved" {
        return Some(format!("{} live · {} culled · {} slots · {:.2} MiB allocated · {:.2} MiB saved", g.live_node_count, g.culled_node_count,
            g.physical_slot_count, g.aliased_pool_bytes as f64 / MIB, g.saved_transient_bytes as f64 / MIB));
    }
    if let Some(n) = index("FdRgNodeRow_").and_then(|i| g.nodes.get(i)) {
        return Some(match n.status {
            GraphNodeStatus::Culled { reason } => format!("N{} {} · {reason:?} · {}", n.node_id, n.name, diagnose(reason)),
            GraphNodeStatus::Live { exec_step } => format!("S{exec_step} · N{} {} · {:?} · {} Passes", n.node_id, n.name, n.replay_state_at(fd.selected as u32), n.pass_indices.len()),
        });
    }
    if let Some(i) = index("FdRgResourceRow_").or_else(|| index("FdRgOcc_")) && let Some(r) = g.resources.get(i) {
        let timing = r.live_lifetime.map_or_else(|| format!("{:?} · Slot: None (0 B allocated)", r.unused_reason),
            |(first, last)| format!("[{first}..{last}]"));
        return Some(format!("{} · {} · {timing}", resource_label(r), spec(&r.desc)));
    }
    if let Some(slot) = index("FdRgSlotRow_").and_then(|i| g.transient_slots.get(i)) {
        return Some(format!("Slot #{} · {} occupants · {}", slot.slot_index, slot.occupants.len(), spec(&slot.desc)));
    }
    if let Some(i) = index("FdRgAliasTick_") {
        let pair = g.transient_slots.iter().flat_map(|s| s.occupants.windows(2)).find(|spans| spans[1].resource_id as usize == i)?;
        return Some(format!("Safe alias handoff: last_step {} < first_step {} · Identical 5-tuple ResourceDesc", pair[0].last_step, pair[1].first_step));
    }
    None
}
