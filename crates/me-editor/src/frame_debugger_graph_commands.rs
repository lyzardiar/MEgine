//! Pointer actions for the RenderGraph controls.

use super::*;

pub(in super::super) fn command(name: &str, state: &mut EditorState, double: bool) -> bool {
    let fd = &mut state.tools.frame_dbg;
    let index = |prefix| name.strip_prefix(prefix).and_then(|value| value.parse::<u32>().ok());
    let menu = fd.graph.menu.take();
    match name {
        "Tab_FdGraph" | "Tab_FdViewGraph" => {
            fd.graph.view = RgView::Graph;
            focus(fd, RgFocus::Graph);
        }
        "Tab_FdViewPreview" | "Btn_FdRgBackToPreview" => {
            fd.graph.view = RgView::Preview; fd.details = false; focus(fd, RgFocus::Tree);
        }
        "Tab_FdViewSplit" => {
            fd.graph.view = RgView::Split;
            focus(fd, RgFocus::Graph);
        }
        "Btn_FdRgFocusTree" => focus(fd, RgFocus::Tree),
        "Btn_FdRgNodes" => fd.graph.section = RgSection::Nodes,
        "Btn_FdRgSlots" => fd.graph.section = RgSection::Slots,
        "Btn_FdRgGroupSlots" | "Btn_FdRgGroupResources" => {
            fd.graph.grouping = if name.ends_with("Resources") { RgGrouping::Resources } else { RgGrouping::Slots };
            fd.graph.lane_scroll.set(0.0);
        }
        "Btn_FdRgFollowStep" => {
            fd.graph.follow_step = !fd.graph.follow_step;
            fd.graph.node_follow.set(None);
            fd.graph.timeline_follow.set(None);
        }
        "Drop_FdRgFilter" | "Drop_FdRgSubmit" => {
            let next = if name.ends_with("Filter") { RgMenu::Filter } else { RgMenu::Submit };
            fd.graph.menu = (menu != Some(next)).then_some(next);
        }
        "Input_FdRgSearch" => focus_graph_search(state),
        "Btn_FdRgFoldCulled" | "Btn_FdRgFoldUnused" => {
            if let Some(submit) = graph_for_view(fd).map(|graph| graph.submit_index) {
                let row = if name.ends_with("Culled") {
                    fd.graph.culled_closed = !fd.graph.culled_closed;
                    RgSelection::Culled(submit)
                } else {
                    fd.graph.unused_closed = !fd.graph.unused_closed;
                    RgSelection::Unused(submit)
                };
                fd.graph.select(row, true);
            }
        }
        "Btn_FdOpenInGraph" => {
            if let Some((submit, id)) = current_node(fd) {
                fd.graph.view = RgView::Graph;
                focus(fd, RgFocus::Graph);
                fd.graph.section = RgSection::Nodes;
                // A tree jump should reveal the node even if a prior filter hid it.
                if let Some((graph, report)) = shared(fd).and_then(|r| r.graph_for_submit(submit).map(|g| (g, r)))
                    && graph.node(id).is_some_and(|n| !GraphFilter::new(graph, report, &fd.graph).node(n)) {
                    fd.graph.filter = RgFilter::All;
                    fd.graph.search.clear();
                    fd.graph.search_cursor = 0;
                    fd.graph.reset_lists();
                }
                fd.graph.select(RgSelection::Node(submit, id), true);
            }
        }
        "Btn_FdRgJumpStart" | "Btn_FdRgJumpEnd" => jump_node(fd, name.ends_with("Start")),
        _ => {
            if let Some((filter, ..)) = FILTERS.iter().find(|(_, id, ..)| *id == name) {
                fd.graph.filter = *filter; fd.graph.reset_lists();
            } else if let Some((zoom, ..)) = ZOOMS.iter().find(|(_, id, _)| *id == name) {
                fd.graph.zoom = Some(*zoom); fd.graph.timeline_follow.set(None);
            } else if let Some(submit) = index("FdRgSubmit_") {
                if shared(fd).and_then(|report| report.graph_for_submit(submit)).is_some() { fd.graph.switch_submit(submit); }
            } else if let Some(id) = index("FdRgNodeRow_").or_else(|| index("Btn_FdRgWriter_")).or_else(|| index("Btn_FdRgReader_")) {
                if let Some(submit) = graph_for_view(fd).filter(|graph| graph.node(id).is_some()).map(|graph| graph.submit_index) {
                    fd.graph.section = RgSection::Nodes;
                    fd.graph.select(RgSelection::Node(submit, id), false);
                    focus(fd, RgFocus::Graph);
                    if double || name.starts_with("Btn_") {
                        fd.graph.reveal_row.set(fd.graph.selection);
                        jump_node(fd, false);
                    }
                }
            } else if let Some(id) = index("FdRgExpand_") {
                if let Some(submit) = graph_for_view(fd).filter(|graph| graph.node(id).is_some_and(|n| n.pass_indices.len() > 1)).map(|graph| graph.submit_index) {
                    fd.graph.toggle_node(submit, id);
                    fd.graph.select(RgSelection::Node(submit, id), true);
                }
            } else if let Some(id) = index("FdRgSubPass_") {
                if let Some(step) = graph_for_view(fd).and_then(|graph| shared(fd)?.passes.get(id as usize)
                    .filter(|pass| pass.graph_submit_index == Some(graph.submit_index) && pass.event_range.0 < pass.event_range.1)
                    .map(|pass| pass.event_range.1 as usize - 1)) {
                    jump(fd, step);
                }
            } else if let Some(id) = index("FdRgOcc_").or_else(|| index("FdRgResourceRow_")) {
                if let Some(submit) = graph_for_view(fd).filter(|graph| graph.resources.get(id as usize).is_some()).map(|graph| graph.submit_index) {
                    fd.graph.section = RgSection::Slots;
                    fd.graph.select(RgSelection::Resource(submit, id), false);
                }
            } else if let Some(id) = index("FdRgSlotRow_") {
                if let Some(submit) = graph_for_view(fd).filter(|graph| graph.transient_slots.get(id as usize).is_some()).map(|graph| graph.submit_index) {
                    fd.graph.section = RgSection::Slots;
                    fd.graph.select(RgSelection::Slot(submit, id), false);
                }
            } else { return false; }
        }
    }
    state.tools.frame_dbg.menu = None;
    true
}
