use super::*;
use crate::{controls_ctx::region_at, state::{FocusPanel, FocusedInput}};
use me_app::App;
use winit::keyboard::KeyCode;

fn freeze(state: &mut EditorState, frame: u64) {
    if state.tools.prof_selected_frame_no != Some(frame) {
        state.tools.gpu_profiler.table_scroll = 0;
        state.tools.gpu_profiler.cpu_scroll = 0;
    }
    state.frame_timing.profiler_recording = false;
    state.tools.prof_selected_frame_no = Some(frame);
    crate::tool_state::remote_profiler_client::sync_recording(state);
}

fn adjacent_frame(state: &EditorState, delta: isize) -> Option<u64> {
    let frames = &state.tools.prof_frames;
    let last = frames.len().checked_sub(1)?;
    let current = state.tools.prof_selected_frame_no.and_then(|no| frames.iter().position(|frame| frame.frame_no == no)).unwrap_or(last);
    let next = current.saturating_add_signed(delta).min(last);
    (next != current).then(|| frames[next].frame_no)
}

fn step(state: &mut EditorState, delta: isize) {
    let Some(frame) = adjacent_frame(state, delta) else { return; };
    freeze(state, frame);
    let focus = &mut state.tools.gpu_profiler.focus;
    if is_timeline(focus) {
        let lane = if focus.starts_with("ProfGpuBar_") { "ProfGpuBar" } else { "ProfCpuBar" };
        *focus = format!("{lane}_{frame}");
    }
}

fn follow(state: &mut EditorState) {
    state.tools.prof_selected_frame_no = None;
    state.frame_timing.profiler_recording = true;
    crate::tool_state::remote_profiler_client::sync_recording(state);
}

fn close_popup(view: &mut View) -> bool {
    let Some(popup) = view.popup.take() else { return false };
    view.focus = match popup { Popup::Target => "ProfTargetViewportBtn", Popup::Details => "ProfGpuDetails" }.into();
    true
}

pub(crate) fn command(name: &str, state: &mut EditorState) -> bool {
    if crate::tool_state::remote_profiler_client::handle_command(name, state) {
        return true;
    }
    if let Some(frame) = name.strip_prefix("ProfCpuBar_").or_else(|| name.strip_prefix("ProfGpuBar_")).and_then(|s| s.parse::<u64>().ok())
        && state.tools.prof_frames.iter().any(|cpu| cpu.frame_no == frame) {
        freeze(state, frame);
        state.audio.profiler_open = false;
        state.tools.gpu_profiler.gpu_tab = name.starts_with("ProfGpuBar_");
        state.tools.gpu_profiler.memory_tab = false;
        return true;
    }
    if let Some(index) = name.strip_prefix("ProfBar_").and_then(|s| s.parse::<usize>().ok()) {
        if let Some(frame) = state.tools.prof_frames.get(index) { freeze(state, frame.frame_no); }
        return true;
    }
    let view = &mut state.tools.gpu_profiler;
    match name {
        "ProfRecordBtn" => {
            if state.frame_timing.profiler_recording {
                state.frame_timing.profiler_recording = false;
                crate::tool_state::remote_profiler_client::sync_recording(state);
            } else {
                follow(state);
            }
        }
        "ProfCurrentBtn" => follow(state),
        "ProfPrevFrameBtn" => step(state, -1),
        "ProfNextFrameBtn" => step(state, 1),
        "ProfClearBtn" => clear_history(state),
        "ProfMod_Gpu" | "ProfDetailTab_Gpu" => { state.audio.profiler_open = false; view.memory_tab = false; view.gpu_tab = true; }
        "ProfMod_Cpu" | "ProfDetailTab_Cpu" => { state.audio.profiler_open = false; view.memory_tab = false; view.gpu_tab = false; view.popup = None; }
        "ProfMod_Mem" => { state.audio.profiler_open = false; view.memory_tab = true; view.compact_timeline = false; view.popup = None; }
        "ProfMod_Audio" => { state.audio.profiler_open = !state.audio.profiler_open; view.memory_tab = false; view.popup = None; }
        "ProfTargetViewportBtn" | "ProfGpuDetails" => {
            let popup = if name == "ProfTargetViewportBtn" { Popup::Target } else { Popup::Details };
            if view.popup == Some(popup) { close_popup(view); } else { view.popup = Some(popup); view.focus = String::new(); }
        }
        "ProfTargetVp_Game" | "ProfTargetVp_Scene" => {
            view.requested = if name.ends_with("Game") { Target::Game } else { Target::Scene };
            close_popup(view);
        }
        "ProfPopupBackdrop" => { close_popup(view); }
        "ProfCompactTimeline" => view.compact_timeline = !view.compact_timeline,
        "ProfGpuView_Table" | "ProfGpuView_Intervals" => view.intervals = name.ends_with("Intervals"),
        "ProfGroupMipsToggle" => { view.group_mips = !view.group_mips; view.table_scroll = 0; }
        "ProfShowCulledToggle" => { view.show_culled = !view.show_culled; view.table_scroll = 0; }
        "ProfGpuSort_Calls" | "ProfGpuSort_Share" | "ProfGpuSort_Ms" => {
            let sort = match name { "ProfGpuSort_Calls" => Sort::Calls, "ProfGpuSort_Ms" => Sort::Ms, _ => Sort::Share };
            view.descending = view.sort != sort || !view.descending;
            view.sort = sort;
            view.table_scroll = 0;
        }
        "ProfInspectFrameDbgBtn" => {
            let target = view.actual;
            state.open_frame_debugger();
            state.tools.frame_dbg.target = target;
            state.arm_frame_debugger();
        }
        _ => {
            let Some(row) = name.strip_prefix("ProfGpuPassRow_") else { return false };
            if row == "bloom_pyramid" && !view.expanded.remove(row) { view.expanded.insert(row.into()); }
        }
    }
    true
}

pub(crate) fn press(tree: &UiTree, [x, y]: [f32; 2], name: &str, state: &mut EditorState, app: &mut App) -> bool {
    if region_at(tree, x, y, &["ProfilerBody"]).is_none() {
        close_popup(&mut state.tools.gpu_profiler);
        if state.focus_panel == FocusPanel::Profiler { state.focus_panel = FocusPanel::Hierarchy; }
        return false;
    }
    if state.focused_input != FocusedInput::None
        && !(name == "ProfRemoteAddr" && state.focused_input == FocusedInput::ProfRemoteAddr)
    {
        crate::keyboard::finish_text_focus(state, app);
    }
    state.close_menus();
    state.focus_panel = FocusPanel::Profiler;
    let view = &mut state.tools.gpu_profiler;
    let actionable = is_timeline(name) || view.focus_order.borrow().iter().any(|id| id == name);
    view.focus = if actionable { name.into() } else { String::new() };
    crate::tool_actions::handle_tool_command(name, state, app);
    true
}

pub(super) fn enabled(state: &EditorState, name: &str) -> bool {
    match name {
        "ProfPrevFrameBtn" => adjacent_frame(state, -1).is_some(),
        "ProfNextFrameBtn" => adjacent_frame(state, 1).is_some(),
        _ => true,
    }
}

pub(crate) fn is_timeline(name: &str) -> bool { name.starts_with("ProfCpuBar_") || name.starts_with("ProfGpuBar_") }

fn is_control(name: &str) -> bool {
    name.starts_with("Prof") && !name.starts_with("ProfCol_") && !matches!(name, "ProfPopupBackdrop")
}

pub(super) fn remember_focus(tree: &mut UiTree, root: UiNodeId, state: &EditorState, focus_plots: [Option<TimelineFocus>; 2]) {
    let view = &state.tools.gpu_profiler;
    let mut pending = vec![root];
    let mut order = view.focus_order.borrow_mut();
    order.clear();
    let mut focus_nodes = Vec::new();
    while let Some(id) = pending.pop() {
        let node = tree.get(id).unwrap();
        let name = node.name.as_str();
        if view.popup.is_some() && id == root {
            pending.extend(node.children.iter().rev().copied().filter(|&child| tree.get(child).unwrap().name == "ProfPopup"));
            continue;
        }
        if let Some(plot) = focus_plots.iter().flatten().find(|plot| plot.plot == id) {
            pending.extend(plot.button);
            continue;
        }
        if matches!(node.kind, WidgetKind::Button { .. }) && !name.contains("::") && is_control(name) && enabled(state, name) {
            order.push(name.to_owned());
            focus_nodes.push(id);
        }
        pending.extend(node.children.iter().rev().copied());
    }
    if state.focus_panel == FocusPanel::Profiler && let Some(index) = active_focus_index(view, &order) {
        let id = focus_nodes[index];
        let mut style = tree.get(id).unwrap().style.clone();
        style.border_width = 1.0;
        style.border_color = pk::PINK;
        tree.set_style(id, style);
    }
}

fn active_focus_index(view: &View, order: &[String]) -> Option<usize> {
    order.iter().position(|name| name == &view.focus)
        .or_else(|| {
            if view.popup.is_some() { return (!order.is_empty()).then_some(0); }
            if view.focus.is_empty() { return None; }
            order.iter().position(|name| name == tab_name(view))
        })
}

pub(crate) fn focused_node(tree: &UiTree, state: &EditorState) -> Option<UiNodeId> {
    if state.focus_panel != FocusPanel::Profiler || state.focused_input != FocusedInput::None
        || !state.dock.is_tab_active("profiler") || crate::modal_windows::blocks_workspace(state) { return None; }
    let view = &state.tools.gpu_profiler;
    let order = view.focus_order.borrow();
    let name = &order[active_focus_index(view, &order)?];
    tree.iter().find_map(|(id, node)| (&node.name == name && matches!(node.kind, WidgetKind::Button { .. })).then_some(id))
}

fn tab_name(view: &View) -> &'static str { if view.memory_tab { "ProfMod_Mem" } else if view.gpu_tab { "ProfDetailTab_Gpu" } else { "ProfDetailTab_Cpu" } }

fn focus_row(view: &mut View, delta: isize) {
    let rows = view.row_ids.borrow();
    if rows.is_empty() { return; }
    let offset = if view.gpu_tab { &mut view.table_scroll } else { &mut view.cpu_scroll };
    let index = rows.iter().position(|row| row == &view.focus).map_or(*offset, |i| i.saturating_add_signed(delta)).min(rows.len() - 1);
    let visible = view.visible_rows.get().max(1);
    *offset = (*offset).clamp((index + 1).saturating_sub(visible), index);
    view.focus.clone_from(&rows[index]);
}

pub(crate) fn key(code: KeyCode, state: &mut EditorState, app: &mut App, shift: bool) -> bool {
    let view = &mut state.tools.gpu_profiler;
    if code == KeyCode::Escape && close_popup(view) { return true; }
    if code == KeyCode::Tab {
        let order = view.focus_order.borrow();
        if order.is_empty() { return true; }
        let focused = if view.popup.is_some() { order.iter().position(|id| id == &view.focus) } else { active_focus_index(view, &order) };
        let index = focused.map_or(if shift { order.len() - 1 } else { 0 }, |idx| (idx + if shift { order.len() - 1 } else { 1 }) % order.len());
        view.focus.clone_from(&order[index]);
        return true;
    }
    if view.popup.is_some() {
        if matches!(code, KeyCode::Enter | KeyCode::Space) {
            let name = {
                let order = view.focus_order.borrow();
                active_focus_index(view, &order).map(|index| order[index].clone())
            };
            if let Some(name) = name { command(&name, state); }
        }
        return true;
    }
    match code {
        KeyCode::Enter | KeyCode::Space => {
            let name = {
                let order = view.focus_order.borrow();
                active_focus_index(view, &order).map(|index| order[index].clone())
            };
            match name {
                Some(name) if code == KeyCode::Enter || !is_timeline(&name) => {
                    view.focus.clone_from(&name);
                    crate::tool_actions::handle_tool_command(&name, state, app);
                }
                _ if code == KeyCode::Space => { command("ProfRecordBtn", state); }
                _ => return false,
            }
        }
        KeyCode::ArrowLeft | KeyCode::ArrowRight => {
            let step_size = if shift { 10 } else { 1 };
            step(state, if code == KeyCode::ArrowLeft { -step_size } else { step_size });
        }
        KeyCode::ArrowUp | KeyCode::ArrowDown if view.memory_tab => {
            view.memory_scroll = view.memory_scroll.min(view.memory_limit.get()).saturating_add_signed(if code == KeyCode::ArrowUp { -1 } else { 1 }).min(view.memory_limit.get());
        }
        KeyCode::ArrowUp | KeyCode::ArrowDown => focus_row(view, if code == KeyCode::ArrowUp { -1 } else { 1 }),
        KeyCode::Home | KeyCode::Escape if state.tools.prof_selected_frame_no.is_some() => {
            follow(state);
            state.tools.gpu_profiler.focus = "ProfCurrentBtn".into();
        }
        KeyCode::KeyC | KeyCode::KeyG | KeyCode::KeyM => {
            let tab = match code { KeyCode::KeyC => "ProfDetailTab_Cpu", KeyCode::KeyG => "ProfDetailTab_Gpu", _ => "ProfMod_Mem" };
            command(tab, state);
            let view = &mut state.tools.gpu_profiler;
            view.compact_timeline = false;
            view.focus = tab_name(view).into();
        }
        _ => return false,
    }
    true
}

pub(crate) fn scroll(state: &mut EditorState, tree: &UiTree, [x, y]: [f32; 2], [horizontal, vertical]: [f32; 2]) -> bool {
    match region_at(tree, x, y, &["ProfilerBody", "ProfGpuTableBody", "ProfilerCallTree", "ProfCpuChartPlot", "ProfGpuChartPlot", "ProfilerModules", "ProfMemoryBody"]).as_deref() {
        Some("ProfCpuChartPlot" | "ProfGpuChartPlot") => {
            state.tools.gpu_profiler.set_timeline_pointer([x, y]);
            if horizontal != 0.0 { step(state, -(horizontal.round() as isize)); }
        }
        Some("ProfGpuTableBody" | "ProfilerCallTree") => {
            let view = &mut state.tools.gpu_profiler;
            let limit = view.row_count.get().saturating_sub(view.visible_rows.get());
            let offset = if view.gpu_tab { &mut view.table_scroll } else { &mut view.cpu_scroll };
            *offset = offset.saturating_add_signed(-vertical.round() as isize).min(limit);
        }
        Some("ProfMemoryBody") => {
            let view = &mut state.tools.gpu_profiler;
            let limit = view.memory_limit.get();
            view.memory_scroll = view.memory_scroll.min(limit).saturating_add_signed(-vertical.round() as isize).min(limit);
        }
        Some("ProfilerModules") => {
            let view = &mut state.tools.gpu_profiler;
            view.module_scroll = view.module_scroll.saturating_add_signed(-vertical.round() as isize).min(view.module_limit.get());
        }
        Some(_) => {}
        None => return false,
    }
    true
}
