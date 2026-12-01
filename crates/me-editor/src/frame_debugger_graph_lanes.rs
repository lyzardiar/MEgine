//! Frozen resource labels and independently scrollable topology columns.

use super::*;
use crate::tool_state::frame_debugger_graph_actions::{RgGrouping, RgZoom};
use me_render::{GraphResourceKind, GraphResourceRecord, TransientSlotRecord};

enum Lane<'a> { Slot(&'a TransientSlotRecord), Resource(&'a GraphResourceRecord), Unused(usize), Empty }

pub(super) fn build(tree: &mut UiTree, parent: UiNodeId, pane: &GraphPane<'_>, [w, h]: [f32; 2]) {
    let root = node(tree, parent, "FdRgLifetimeSection", section_style(w, h));
    let header = bar(tree, root, "FdRgLifetimeSection::Header", 24.0, pk::ZEBRA);
    caption(tree, header, "FdRgLifetimeSection::Title", "Resource Lifetimes", pk::HI, None, FontKind::SansSemibold);
    let compact = w < 355.0;
    button(tree, header, "Btn_FdRgGroupSlots", if compact { "By Slot" } else { "By Pool Slot" }, if compact { 57.0 } else { 83.0 },
        active(pane.ui.grouping == RgGrouping::Slots), pane.state);
    button(tree, header, "Btn_FdRgGroupResources", if compact { "By ID" } else { "By Resource ID" }, if compact { 54.0 } else { 97.0 },
        active(pane.ui.grouping == RgGrouping::Resources), pane.state);
    let height = (h - 24.0).max(0.0);
    let body = node(tree, root, "FdRgLifetimeBody", UiStyle { direction: FlexDir::Row, ..section_style(w, height) });
    let left_w = (if pane.narrow { 112.0_f32 } else if w >= 540.0 { 206.0 } else { 156.0 }).min(w * 0.55);
    let width = (w - left_w).max(0.0);
    let names = node(tree, body, "FdRgLifetimeNames", section_style(left_w, height));
    let time = node(tree, body, "FdRgLifetimeScroll", section_style(width, height));
    let name_header = bar(tree, names, "FdRgLifetimeNames::Header", ROW, CARD);
    caption(tree, name_header, "FdRgLifetimeNames::Label", "Slot / Resource", pk::HI, None, FontKind::SansSemibold);
    let labels = node(tree, names, "FdRgLifetimeNames::Rows", section_style(left_w, (height - ROW).max(0.0)));
    let section = node(tree, time, "FdRgLifetimeScroll::Rows", UiStyle { absolute_pos: Some([0.0, ROW]), ..section_style(width, (height - ROW).max(0.0)) });
    let columns = pane.ui.zoom_at(pane.narrow).pixels();
    let steps = pane.data.graph.live_node_count;
    let max_x = (steps as f32 * columns - width).max(0.0);
    pane.ui.timeline_max.set(max_x);
    let mut x = pane.ui.timeline_scroll.get();
    let reveal = pane.ui.follow_step && pane.ui.timeline_follow.replace(Some(pane.event)) != Some(pane.event);
    if reveal && let Some(step) = pane.step { x = (step as f32 + 0.5) * columns - width * 0.5; }
    let x = x.clamp(0.0, max_x);
    pane.ui.timeline_scroll.set(x);
    let timeline_header = node(tree, time, "FdRgLifetimeScroll::Header", UiStyle { absolute_pos: Some([0.0, 0.0]), fill_color: CARD, ..section_style(width, ROW) });
    let first = (x / columns).floor() as u32;
    let end = (((x + width) / columns).ceil() as u32).min(steps);
    for step in first..end {
        let left = step as f32 * columns - x;
        let cell = node(tree, timeline_header, format!("FdRgLifetimeScroll::S{step}"), UiStyle { absolute_pos: Some([left, 0.0]),
            fill_color: if pane.step == Some(step) { pk::SEL } else { CARD }, ..section_style(columns, ROW) });
        caption(tree, cell, format!("FdRgLifetimeScroll::S{step}::Label"), &format!("S{step}"), pk::HI, None, FontKind::Mono);
        line(tree, section, &format!("FdRgLifetimeScroll::Grid_{step}"), [left, 0.0], [1.0, (height - ROW).max(0.0)], pk::LINE);
    }

    let rows = rows(pane);
    let viewport = (height - ROW).max(0.0);
    let max = (rows.len() as f32 * ROW - viewport).max(0.0);
    pane.ui.lane_max.set(max);
    let offset = pane.ui.lane_scroll.get().clamp(0.0, max);
    pane.ui.lane_scroll.set(offset);
    for (index, lane) in rows.into_iter().enumerate() {
        let y = index as f32 * ROW - offset;
        if y >= viewport { break; }
        if y + ROW <= 0.0 { continue; }
        match lane {
            Lane::Slot(slot) => {
                slot_row(tree, labels, pane, [left_w, y], slot);
                for span in slot.occupants.iter() {
                    if let Some(r) = pane.data.graph.resources.get(span.resource_id as usize) {
                        occupant(tree, section, pane, r, [x, width, y, columns]);
                    }
                }
                for pair in slot.occupants.windows(2) {
                    let left = (pair[0].last_step + 1) as f32 * columns - x;
                    if left >= 0.0 && left < width {
                        node(tree, section, format!("FdRgAliasTick_{}", pair[1].resource_id), UiStyle { absolute_pos: Some([left, y + 1.0]),
                            width: Some(1.0), height: Some(ROW - 2.0), fill_color: pk::OK, corner_radius: 0.0, ..Default::default() });
                    }
                }
            }
            Lane::Resource(r) => {
                resource_row(tree, labels, pane, [left_w, y], r);
                occupant(tree, section, pane, r, [x, width, y, columns]);
            }
            Lane::Unused(count) => group_row(tree, labels, pane.state, "Btn_FdRgFoldUnused", [left_w, y],
                &format!("{} Unused ({count})", if pane.ui.unused_closed { "▸" } else { "▾" })),
            Lane::Empty => {
                let row = positioned_row(tree, labels, "FdRgNoMatchingResources", [left_w, y], pk::EDITOR, pk::CLEAR, 0.0);
                caption(tree, row, "FdRgNoMatchingResources::Label", "No matches", pk::DIM, None, FontKind::Sans);
            }
        }
    }
    if let Some(step) = pane.step {
        let left = step as f32 * columns - x;
        if left + columns > 0.0 && left < width {
            line(tree, section, "FdRgLifetimeScroll::Cursor", [left, 0.0], [2.0, viewport], pk::PINK);
        }
    }
}

fn rows<'a>(pane: &GraphPane<'a>) -> Vec<Lane<'a>> {
    let graph = pane.data.graph;
    let mut out = Vec::new();
    if pane.ui.grouping == RgGrouping::Slots {
        out.extend(graph.transient_slots.iter().filter(|slot| pane.data.slot(slot)).map(Lane::Slot));
        out.extend(graph.resources.iter().filter(|r| r.kind == GraphResourceKind::External && r.live_lifetime.is_some() && pane.data.resource(r)).map(Lane::Resource));
        let unused: Vec<_> = graph.resources.iter().filter(|r| r.unused_reason.is_some() && pane.data.resource(r)).collect();
        if !unused.is_empty() {
            out.push(Lane::Unused(unused.len()));
            if !pane.ui.unused_closed || pane.data.searching() { out.extend(unused.into_iter().map(Lane::Resource)); }
        }
    } else {
        out.extend(graph.resources.iter().filter(|r| pane.data.resource(r)).map(Lane::Resource));
    }
    if out.is_empty() { out.push(Lane::Empty); }
    out
}

fn slot_row(tree: &mut UiTree, parent: UiNodeId, pane: &GraphPane<'_>, [w, y]: [f32; 2], slot: &TransientSlotRecord) {
    let id = format!("FdRgSlotRow_{}", slot.slot_index);
    let chosen = pane.ui.selection == Some(RgSelection::Slot(slot.slot_index)) || pane.state.hovered == id;
    let row = positioned_row(tree, parent, &id, [w, y], if slot.reused { GREEN } else { pk::ZEBRA }, pk::INFO, if chosen { 1.0 } else { 0.0 });
    let label = if slot.reused { format!("Slot #{}  REUSED ×{}", slot.slot_index, slot.occupants.len()) }
        else { format!("Slot #{}  {}×{} {}", slot.slot_index, slot.desc.width, slot.desc.height, slot.desc.format) };
    caption(tree, row, format!("{id}::Label"), &label, if slot.reused { pk::OK } else { pk::TEXT }, None, FontKind::Mono);
}

fn resource_row(tree: &mut UiTree, parent: UiNodeId, pane: &GraphPane<'_>, [w, y]: [f32; 2], r: &GraphResourceRecord) {
    let id = format!("FdRgResourceRow_{}", r.resource_id);
    let (prefix, bg, fg) = if let Some(reason) = r.unused_reason { (format!("[Unused: {reason:?}] "), AMBER, pk::WARN) }
        else if r.kind == GraphResourceKind::External { (if r.is_terminal_output { "[Ext·Out] ".into() } else { "[Ext] ".into() }, BLUE, pk::INFO) }
        else { (format!("R{} ", r.resource_id), pk::ZEBRA, pk::IC_CANVAS) };
    let chosen = pane.ui.selection == Some(RgSelection::Resource(r.resource_id));
    let row = positioned_row(tree, parent, &id, [w, y], bg, pk::INFO, if chosen { 1.0 } else { 0.0 });
    if r.has_explicit_label {
        caption(tree, row, format!("{id}::Label"), &format!("{prefix}{}", r.label), fg, None, FontKind::Mono);
    } else {
        let status = if r.unused_reason.is_some() && w < 150.0 { "[Unused]" } else { &prefix };
        caption(tree, row, format!("{id}::Status"), status, fg, Some((w * 0.47).min(90.0)), FontKind::Mono);
        caption(tree, row, format!("{id}::Label"), &format!("{} [Unnamed]", r.label), pk::MUTED, None, FontKind::SansItalic);
    }
}

fn occupant(tree: &mut UiTree, parent: UiNodeId, pane: &GraphPane<'_>, r: &GraphResourceRecord, [offset, width, y, step_w]: [f32; 4]) {
    let Some((first, last)) = r.live_lifetime else { return; };
    let left = first as f32 * step_w - offset;
    let span = (last - first + 1) as f32 * step_w;
    if left + span <= 0.0 || left >= width { return; }
    let id = format!("FdRgOcc_{}", r.resource_id);
    let resident = pane.step.is_some_and(|s| (first..=last).contains(&s));
    let selected = pane.ui.selection == Some(RgSelection::Resource(r.resource_id));
    let linked = matches!(pane.ui.selection, Some(RgSelection::Node(id)) if r.declared_readers.contains(&id) || r.declared_writers.contains(&id));
    let pending = pane.step.is_some_and(|step| step < first);
    let external = r.kind == GraphResourceKind::External;
    let fg = if resident { pk::HI } else if pending { pk::DIM } else if external { pk::INFO } else { pk::IC_CANVAS };
    let tint = if resident { pk::SEL } else if pending { pk::EDITOR } else if external { BLUE } else { with_alpha(pk::IC_CANVAS, 0.16) };
    let compact = pane.ui.zoom_at(pane.narrow) == RgZoom::Compact;
    let item = node(tree, parent, &id, UiStyle { absolute_pos: Some([left, y + 2.0]), direction: FlexDir::Row, align_items: Some(Align::Center),
        fill_color: tint, border_color: if resident { pk::PINK } else { fg },
        border_width: if resident { 2.0 } else if selected || linked { 1.0 } else { 0.0 }, ..section_style(span.max(1.0), ROW - 4.0) });
    let label = if compact { format!("{first}–{last}") } else { format!("{}  [{first}..{last}]", r.label) };
    caption(tree, item, format!("{id}::SpanLabel"), &label, fg, None, FontKind::Mono);
    if compact { line(tree, item, &format!("{id}::Lifetime"), [0.0, ROW - 8.0], [span, 4.0], fg); }
    if pane.ui.grouping == RgGrouping::Resources {
        for n in pane.data.graph.nodes.iter().filter(|n| r.live_readers.contains(&n.node_id) || r.live_writers.contains(&n.node_id)) {
            let GraphNodeStatus::Live { exec_step } = n.status else { continue };
            let mark = match (r.live_readers.contains(&n.node_id), r.live_writers.contains(&n.node_id)) {
                (true, true) => "R+W", (true, false) => "R", _ => "W",
            };
            let x = (exec_step - first) as f32 * step_w;
            let tag_w = if compact { step_w } else { 24.0 };
            let tag = node(tree, item, format!("{id}::Access_{exec_step}"), UiStyle { absolute_pos: Some([x + step_w - tag_w, 0.0]),
                width: Some(tag_w), height: Some(if compact { 12.0 } else { ROW - 4.0 }), direction: FlexDir::Row,
                align_items: Some(Align::Center), fill_color: tint, ..Default::default() });
            caption(tree, tag, format!("{id}::Access_{exec_step}::Label"), mark, fg, None, FontKind::Mono);
        }
    }
}
