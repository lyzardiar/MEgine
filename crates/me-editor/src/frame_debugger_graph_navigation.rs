//! Keyboard navigation across the Frame Debugger focus domains.

use super::*;

pub(in super::super) fn key(code: KeyCode, state: &mut EditorState, ctrl: bool, shift: bool, alt: bool) -> bool {
    if code == KeyCode::Escape {
        match state.focused_input {
            FocusedInput::FrameDebugGraphSearch => return search_key(Some(code), state),
            FocusedInput::FrameDebugSearch => return super::super::frame_debugger_actions::search_key(Some(code), state),
            _ => {}
        }
        let fd = &mut state.tools.frame_dbg;
        if fd.graph.menu.take().is_none() { fd.menu = None; }
        return true;
    }
    if code == KeyCode::Delete { return true; }
    if state.focused_input != FocusedInput::None { return false; }
    let fd = &mut state.tools.frame_dbg;
    if fd.session.is_none() { return false; }
    let graph = graph_visible(fd);
    if (code == KeyCode::Slash && !ctrl || code == KeyCode::KeyF && ctrl) && !alt && !shift {
        if graph && graph_for_view(fd).is_some() {
            focus_graph_search(state);
        } else {
            fd.search_cursor = fd.search.len();
            state.focused_input = FocusedInput::FrameDebugSearch;
            focus(fd, RgFocus::Tree);
        }
        return true;
    }
    if !ctrl && !alt {
        if code == KeyCode::Tab {
            let next = match (fd.graph.focus, shift) {
                (RgFocus::Tree, false) | (RgFocus::State, true) => RgFocus::Graph,
                (RgFocus::Graph, false) | (RgFocus::Tree, true) => RgFocus::State,
                (RgFocus::State, false) | (RgFocus::Graph, true) => RgFocus::Tree,
            };
            fd.graph.menu = None;
            fd.menu = None;
            focus(fd, next);
            return true;
        }
        if code == KeyCode::KeyG && !shift {
            fd.graph.view = if graph { RgView::Preview } else { RgView::Graph };
            fd.details = false;
            fd.pixel_history.cancel_pick();
            fd.pixel_history.focus = super::super::frame_debugger_pixel_history::PixelFocus::None;
            fd.graph.menu = None;
            fd.menu = None;
            focus(fd, if graph { RgFocus::Tree } else { RgFocus::Graph });
            return true;
        }
        if !shift && graph && fd.graph.focus == RgFocus::Graph {
            match code {
                KeyCode::ArrowUp | KeyCode::ArrowDown => move_selection(fd, code == KeyCode::ArrowDown),
                KeyCode::Enter | KeyCode::NumpadEnter => jump_node(fd, false),
                KeyCode::Space => toggle_row(fd),
                _ => return false,
            }
            return true;
        }
    }
    false
}

fn move_selection(fd: &mut FrameDebuggerUiState, down: bool) {
    let Some((graph, report)) = graph_for_view(fd).zip(shared(fd)) else { return; };
    let data = GraphFilter::new(graph, report, &fd.graph);
    let submit = graph.submit_index;
    let rows: Vec<_> = match fd.graph.section {
        RgSection::Nodes => node_rows(&data, &fd.graph).iter().filter_map(|row| row.selection(submit)).collect(),
        RgSection::Slots => lane_rows(&data, &fd.graph).iter().filter_map(|row| row.selection(submit)).collect(),
    };
    if rows.is_empty() { return; }
    let last = rows.len() - 1;
    let next = match (fd.graph.selection.and_then(|selected| rows.iter().position(|&row| row == selected)), down) {
        (Some(index), true) => (index + 1).min(last),
        (Some(index), false) => index.saturating_sub(1),
        (None, true) => 0,
        (None, false) => last,
    };
    fd.graph.select(rows[next], true);
}

fn toggle_row(fd: &mut FrameDebuggerUiState) {
    match fd.graph.selection {
        Some(RgSelection::Node(submit, id)) if selected_node(fd).is_some_and(|node| node.pass_indices.len() > 1) => fd.graph.toggle_node(submit, id),
        Some(RgSelection::Culled(_)) => fd.graph.culled_closed = !fd.graph.culled_closed,
        Some(RgSelection::Unused(_)) => fd.graph.unused_closed = !fd.graph.unused_closed,
        _ => return,
    }
    fd.graph.reveal_row.set(fd.graph.selection);
}
