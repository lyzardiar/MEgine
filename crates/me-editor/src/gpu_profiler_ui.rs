//! Live GPU Profiler presentation and input, joined to CPU history by host frame number.

mod detail;
mod input;
#[cfg(test)]
mod tests;
pub(crate) use input::{command, key, press, scroll};

use crate::{kit, state::EditorState, theme_ext::{pk, with_alpha}, tool_state::frame_debugger_actions::Target};
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{cell::{Cell, RefCell}, collections::{BTreeMap, HashSet}};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Mode { #[default] Unknown, Hardware, Disabled, Unsupported }

#[derive(Clone, Debug)]
pub(crate) enum Frame { Pending, NotSampled(&'static str), Dropped(&'static str), Ready(Ready) }

pub(crate) struct CapturedFrame {
    pub(crate) target: Target,
    pub(crate) data: Frame,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Ready {
    pub span_ms: Option<f64>,
    pub sum_ms: Option<f64>,
    pub envelope_ms: Option<f64>,
    pub bubble_ms: Option<f64>,
    pub truncated: usize,
    pub culled: usize,
    pub passes: Vec<Pass>,
}

#[derive(Clone, Debug)]
pub(crate) struct Pass {
    pub label: String,
    pub compute: bool,
    pub ms: Option<f64>,
    pub interval_ms: Option<[f64; 2]>,
    pub reason: Option<&'static str>,
    pub tint: [f32; 4],
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Sort { Calls, #[default] Share, Ms }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Popup { Target, Details }

pub(crate) struct View {
    pub mode: Mode,
    pub adapter: String,
    pub requested: Target,
    pub actual: Target,
    pub fallback: bool,
    pub epoch: u64,
    pub device_generation: Option<u64>,
    pub frames: BTreeMap<u64, CapturedFrame>,
    pub latest_ready: Option<u64>,
    pub late: u64,
    pub overhead_us: u64,
    pub gpu_tab: bool,
    pub compact_timeline: bool,
    sort: Sort,
    descending: bool,
    intervals: bool,
    group_mips: bool,
    show_culled: bool,
    expanded: HashSet<String>,
    table_scroll: usize,
    pub(crate) cpu_scroll: usize,
    pub(crate) module_scroll: usize,
    pub(crate) module_limit: Cell<usize>,
    row_ids: RefCell<Vec<String>>,
    row_count: Cell<usize>,
    visible_rows: Cell<usize>,
    popup: Option<Popup>,
    focus: String,
    focus_order: RefCell<Vec<String>>,
}

impl Default for View {
    fn default() -> Self {
        Self { mode: Mode::Unknown, adapter: String::new(), requested: Target::Game, actual: Target::Game,
            fallback: false, epoch: 0, device_generation: None, frames: BTreeMap::new(), latest_ready: None, late: 0, overhead_us: 0, gpu_tab: false, compact_timeline: true, sort: Sort::Share, descending: true,
            intervals: false, group_mips: true, show_culled: false, expanded: HashSet::new(), table_scroll: 0, row_count: Cell::new(0),
            visible_rows: Cell::new(0), cpu_scroll: 0, module_scroll: 0, module_limit: Cell::new(0), row_ids: RefCell::new(Vec::new()), popup: None, focus: String::new(), focus_order: RefCell::new(Vec::new()) }
    }
}

impl View {
    fn window_stats(&self, target: Target, label: Option<(&str, bool)>) -> me_render::gpu_profiler::GpuWindowStats {
        use me_render::gpu_profiler::GpuWindowStats;
        use me_render::gpu_profiler_stats::GPU_PROFILER_WINDOW;

        let first = self.frames.last_key_value().map_or(0, |(&frame, _)| frame.saturating_sub(GPU_PROFILER_WINDOW as u64 - 1));
        let mut values = [0.0; GPU_PROFILER_WINDOW];
        let mut stats = GpuWindowStats::default();
        for (_, row) in self.frames.range(first..).rev().filter(|(_, row)| row.target == target) {
            match &row.data {
                Frame::Ready(frame) => {
                    stats.ready_count += 1;
                    let value = match label {
                        None => frame.span_ms,
                        Some((label, prefix)) => frame.passes.iter().filter(|pass| {
                            if prefix { pass.label.starts_with(label) } else { pass.label == label }
                        }).filter_map(|pass| pass.ms).reduce(|sum, value| sum + value),
                    };
                    if let Some(value) = value {
                        values[stats.valid_count] = value;
                        stats.valid_count += 1;
                    }
                }
                Frame::Dropped(_) => stats.dropped_count += 1,
                _ => {}
            }
        }
        let completed = stats.ready_count + stats.dropped_count;
        if completed > 0 { stats.drop_rate_pct = Some(100.0 * stats.dropped_count as f64 / completed as f64); }
        let values = &mut values[..stats.valid_count];
        stats.latest = values.first().copied();
        values.sort_unstable_by(f64::total_cmp);
        if !values.is_empty() {
            stats.min = values.first().copied();
            stats.max = values.last().copied();
            stats.mean = Some(values.iter().sum::<f64>() / values.len() as f64);
            let rank = |percent: usize| (percent * values.len()).div_ceil(100) - 1;
            stats.p50 = Some(values[rank(50)]);
            stats.p95 = Some(values[rank(95)]);
        }
        stats
    }

    pub(crate) fn clear(&mut self) {
        self.epoch += 1;
        self.frames.clear();
        self.latest_ready = None;
        self.table_scroll = 0;
        self.cpu_scroll = 0;
    }

    pub(crate) fn selected(&self, selected: Option<u64>) -> Option<(u64, &Frame)> {
        let frame = selected.or(self.latest_ready).or_else(|| self.frames.last_key_value().map(|(&key, _)| key))?;
        self.frame(frame).map(|sample| (frame, sample))
    }

    pub(crate) fn focus(&self) -> &str { &self.focus }

    pub(crate) fn frame(&self, frame: u64) -> Option<&Frame> { self.frames.get(&frame).map(|row| &row.data) }

    pub(crate) fn frame_target(&self, frame: u64) -> Option<Target> { self.frames.get(&frame).map(|row| row.target) }

    pub(crate) fn prune_before(&mut self, frame: u64) {
        while self.frames.first_key_value().is_some_and(|(&no, _)| no < frame) {
            self.frames.pop_first();
        }
        self.reset_evicted_latest();
    }

    fn reset_evicted_latest(&mut self) {
        if self.latest_ready.is_some_and(|frame| !self.frames.contains_key(&frame)) { self.latest_ready = None; }
    }

    pub(crate) fn discard_pending(&mut self) {
        for row in self.frames.values_mut() {
            if matches!(row.data, Frame::Pending) { row.data = Frame::Dropped("ReadbackAborted"); }
        }
    }

    pub(crate) fn record(&mut self, frame: u64, target: Target, sample: Frame) {
        if matches!(sample, Frame::Ready(_)) { self.latest_ready = self.latest_ready.max(Some(frame)); }
        self.frames.insert(frame, CapturedFrame { target, data: sample });
        while self.frames.len() > crate::tool_state::MAX_PROFILER_FRAMES { self.frames.pop_first(); }
        self.reset_evicted_latest();
    }

    pub(crate) fn complete(&mut self, epoch: u64, frame: u64, data: Frame) -> bool {
        if epoch == self.epoch
            && let Some(row) = self.frames.get_mut(&frame)
            && matches!(row.data, Frame::Pending)
        {
            if matches!(data, Frame::Ready(_)) { self.latest_ready = self.latest_ready.max(Some(frame)); }
            row.data = data;
            true
        } else {
            self.late += 1;
            false
        }
    }
}

pub(crate) fn clear_history(state: &mut EditorState) {
    state.tools.live_gpu_profiler.clear();
    state.frame_ms_history.clear();
    state.tools.prof_frames.clear();
    state.tools.prof_selected_frame_no = None;
    state.tools.gpu_profiler.clear();
}

pub(crate) fn ms(value: Option<f64>) -> String {
    match value.filter(|value| value.is_finite()) {
        Some(value) if value > 0.0 && value < 0.0005 => "<0.001 ms".into(),
        Some(value) => format!("{value:.3} ms"),
        None => "N/A".into(),
    }
}

pub(crate) fn target_name(target: Target) -> &'static str { if target == Target::Game { "Game" } else { "Scene" } }

fn frame_value(view: &View, frame: u64, data: &Frame) -> String {
    let target = target_name(view.frame_target(frame).unwrap_or(view.actual));
    let value = match data {
        Frame::Ready(data) => ms(data.span_ms),
        Frame::Pending => "Pending".into(),
        Frame::Dropped(reason) | Frame::NotSampled(reason) => (*reason).into(),
    };
    format!("{target} {value}")
}

pub(crate) fn card_value(state: &EditorState) -> String {
    let view = &state.tools.gpu_profiler;
    if let Some((frame, data)) = view.selected(state.tools.prof_selected_frame_no) {
        return frame_value(view, frame, data);
    }
    match view.mode {
        Mode::Disabled => "Disabled (Flag)".into(),
        Mode::Unsupported => "Unsupported".into(),
        _ => "N/A".into(),
    }
}

pub(crate) fn status(state: &EditorState, cpu: Option<&crate::tool_state::ProfilerFrameSample>) -> String {
    let view = &state.tools.gpu_profiler;
    let Some(cpu) = cpu else {
        return if state.profiler_recording { "Waiting for first frame" } else { "Paused · Empty" }.into();
    };
    let gpu = view.selected(state.tools.prof_selected_frame_no)
        .map_or_else(|| "N/A".into(), |(no, data)| format!("#{no} {}", frame_value(view, no, data)));
    let mode = if cpu.demo { "DEMO" } else if state.tools.prof_selected_frame_no.is_some() { "FROZEN" }
        else if state.profiler_recording { "LIVE" } else { "PAUSED" };
    format!("{mode} CPU #{} ({:.2} ms) · GPU {gpu}", cpu.frame_no, cpu.total_ms)
}

pub(crate) fn toolbar(tree: &mut UiTree, bar: UiNodeId, state: &EditorState, compact: bool) {
    let view = &state.tools.gpu_profiler;
    let target = target_name(view.actual);
    let label = if compact { if view.fallback { format!("{target} fallback ▾") } else { format!("{target} ▾") } } else if view.fallback { format!("Target: {target} (fallback) ▾") } else { format!("Target: {target} ▾") };
    button(tree, bar, state, "ProfTargetViewportBtn", &label, if compact { 74.0 } else { 133.0 }, 22.0, view.popup == Some(Popup::Target));
    button(tree, bar, state, "ProfInspectFrameDbgBtn", "Capture Next", if compact { 77.0 } else { 92.0 }, 22.0, false);
}

pub(crate) fn timeline(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32, height: f32, budget: f32) {
    let view = &state.tools.gpu_profiler;
    let gpu_on = !view.frames.is_empty() || matches!(view.mode, Mode::Hardware | Mode::Unknown);
    let banner = if gpu_on { 0.0 } else { 22.0_f32.min((height - 24.0).max(0.0)) };
    let lane_h = (height - 12.0 - banner).max(0.0) / if gpu_on { 2.0 } else { 1.0 };
    let cpu_peak = state.tools.prof_frames.iter().map(|f| f.total_ms).fold(0.0, f32::max);
    let gpu_peak = view.frames.values().filter_map(|sample| if let Frame::Ready(sample) = &sample.data { sample.span_ms } else { None }).fold(0.0, f64::max) as f32;
    let scale = [(budget * 1.25).max(cpu_peak * 1.15).max(6.0), (budget * 1.25).max(gpu_peak * 1.15).max(2.0)];
    let slot = ((width - 8.0) / crate::tool_state::MAX_PROFILER_FRAMES as f32).max(3.0);
    let frames = &state.tools.prof_frames;
    let visible = (((width - 8.0) / slot) as usize).min(frames.len());
    let max_start = frames.len().saturating_sub(visible);
    let start = state.tools.prof_selected_frame_no.and_then(|f| frames.iter().position(|sample| sample.frame_no == f))
        .map_or(max_start, |index| index.saturating_sub(visible / 2).min(max_start));
    for lane in 0..if gpu_on { 2 } else { 1 } {
        let (id, label, bar) = if lane == 0 { ("ProfCpuChartPlot", "CPU Redraw · Main Thread · ms", "ProfCpuBar") }
            else { ("ProfGpuChartPlot", "GPU · Game / Scene · Active Span ms", "ProfGpuBar") };
        let plot = tree.spawn(id, WidgetKind::Panel, UiStyle { height: Some(lane_h), flex_shrink: 0.0, clip_children: true, fill_color: pk::SIDE, ..Default::default() });
        tree.add_child(parent, plot);
        let plot_h = (lane_h - 12.0).max(1.0);
        rect(tree, plot, format!("{id}::budget"), [4.0, lane_h - plot_h * (budget / scale[lane])], [width - 8.0, 1.0], pk::DIM);
        for (i, cpu) in frames.iter().skip(start).take(visible).enumerate() {
            let frame = cpu.frame_no;
            let name = format!("{bar}_{frame}");
            let style = UiStyle { absolute_pos: Some([width - 4.0 - (visible - i) as f32 * slot, 0.0]), width: Some(slot), height: Some(lane_h), corner_radius: 0.0, ..Default::default() };
            let node = tree.spawn(&name, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, style);
            tree.add_child(plot, node);
            if state.tools.prof_selected_frame_no == Some(frame) { rect(tree, node, format!("{name}::selection"), [0.0, 0.0], [slot, lane_h], with_alpha(pk::HI, 0.12)); }
            if lane == 0 {
                let mut bottom = lane_h;
                for (index, (stage, time)) in cpu.times.stages().enumerate() {
                    let tint = crate::profiler_panel::stage_color(stage);
                    let size = plot_h * (time / scale[lane]);
                    bottom -= size;
                    if size > 0.0 { rect(tree, node, format!("{name}::cpu{index}"), [0.0, bottom], [(slot - 0.8).max(2.0), size], tint); }
                }
            } else {
                let sample = view.frame(frame);
                let measured_tint = if view.frame_target(frame) == Some(Target::Scene) { pk::IC_MESH } else { pk::IC_CANVAS };
                let (size, tint) = match sample {
                    Some(Frame::Ready(data)) => match data.span_ms {
                        Some(ms) => ((plot_h * ms as f32 / scale[lane]).clamp(1.0, plot_h), measured_tint),
                        None => (4.0, pk::DIM),
                    },
                    Some(Frame::Pending) => (6.0, with_alpha(measured_tint, 0.5)),
                    Some(Frame::Dropped("AnomalousCounterDelta")) => (6.0, pk::ERR),
                    Some(Frame::Dropped("ReadbackAborted")) => (5.0, with_alpha(pk::WARN, 0.55)),
                    Some(Frame::Dropped(_)) => (5.0, pk::DIM),
                    _ => (4.0, with_alpha(pk::MUTED, 0.45)),
                };
                let bar_w = (slot - 0.8).max(2.0);
                rect(tree, node, format!("{name}::gpu"), [0.0, lane_h - size], [bar_w, size], tint);
                if matches!(sample, Some(Frame::Ready(data)) if data.truncated > 0) { rect(tree, node, format!("{name}::cap"), [0.0, (lane_h - size - 2.0).max(0.0)], [slot, 2.0], pk::WARN); }
            }
            if state.tools.prof_selected_frame_no == Some(frame) { rect(tree, node, format!("{name}::cur"), [(slot - 1.5) * 0.5, 0.0], [1.5, lane_h], pk::HI); }
        }
        let text = kit::text(tree, format!("{id}::title"), label, 9.0, pk::TEXT, FontKind::Mono, Some((width - 8.0).max(1.0)));
        tree.set_style(text, UiStyle { absolute_pos: Some([4.0, 0.0]), height: Some(12.0), ..tree.get(text).unwrap().style });
        // The title is painted behind the full-height frame hit targets.
        tree.add_child(plot, text);
        let plot_node = tree.get_mut(plot).unwrap();
        let title = plot_node.children.pop().unwrap();
        plot_node.children.insert(0, title);
    }
    if !gpu_on {
        let (id, message) = match view.mode {
            Mode::Disabled => ("ProfDisabledBanner", "GPU timestamps disabled by --no-gpu-timestamps · 0 KiB · N/A".into()),
            _ => ("ProfUnsupportedBanner", format!("{} · TIMESTAMP_QUERY unsupported · 0 KiB · N/A", view.adapter)),
        };
        label(tree, parent, id, &message, width, banner, pk::INFO);
    }
    let axis = if let Some(first) = frames.get(start) { format!("#{}     ·     Budget {budget:.2} ms     ·     #{}", first.frame_no, frames.get(start + visible.saturating_sub(1)).map_or(first.frame_no, |f| f.frame_no)) } else { "Waiting for host frames".into() };
    label(tree, parent, "ProfSharedFrameAxis", &axis, width, 12.0, pk::MUTED);
}

pub(crate) fn tabs(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32, inline: bool) {
    let view = &state.tools.gpu_profiler;
    let row = kit::row(tree, "ProfDetailBar", 20.0, 4.0, [4.0, 4.0]);
    tree.add_child(parent, row);
    button(tree, row, state, "ProfDetailTab_Cpu", "CPU Redraw", 95.0, 20.0, !view.gpu_tab);
    button(tree, row, state, "ProfDetailTab_Gpu", "GPU Passes", 86.0, 20.0, view.gpu_tab);
    if inline {
        button(tree, row, state, "ProfMod_Gpu", &format!("GPU {}", card_value(state)), 100.0, 20.0, view.gpu_tab);
    }
    if view.gpu_tab {
        button(tree, row, state, "ProfGpuDetails", "Details", 54.0, 20.0, view.popup == Some(Popup::Details));
        if width >= 420.0 {
            let status = view.selected(state.tools.prof_selected_frame_no).map_or_else(|| "N/A".into(), |(no, data)| {
                let target = target_name(view.frame_target(no).unwrap_or(view.actual));
                let prefix = if state.tools.prof_selected_frame_no.is_none() && matches!(data, Frame::Ready(_)) { "Latest Ready" } else { "Frame" };
                format!("{prefix} · {target} #{no}")
            });
            let title = kit::text_grow(tree, "ProfDetailBar::frame", &status, 10.0, pk::MUTED, FontKind::Mono);
            tree.add_child(row, title);
        }
    }
}

pub(crate) fn details(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32, height: f32, compact: bool) {
    detail::build(tree, parent, state, width, height, compact);
}

pub(crate) fn rows(view: &View, ids: impl Iterator<Item = String>, visible: usize) {
    *view.row_ids.borrow_mut() = ids.collect();
    view.row_count.set(view.row_ids.borrow().len());
    view.visible_rows.set(visible);
}

pub(crate) fn finish(tree: &mut UiTree, root: UiNodeId, state: &EditorState, w: f32, h: f32) {
    detail::popup(tree, root, state, w, h);
    input::remember_focus(tree, root, state);
}

pub(crate) fn button(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, text: &str, w: f32, h: f32, active: bool) {
    let fill = if active { with_alpha(pk::PINK, 0.17) } else if state.hovered == id { pk::HOVER } else { pk::INPUT };
    let focused = state.focus_panel == crate::state::FocusPanel::Profiler && state.tools.gpu_profiler.focus == id;
    let node = tree.spawn(id, WidgetKind::Button { label: text.into(), hovered: false, pressed: false }, UiStyle {
        width: Some(w), height: Some(h), flex_shrink: 0.0, text_color: if !input::enabled(state, id) { pk::DIM } else if id == "ProfRecordBtn" { if active { pk::ERR } else { pk::MUTED } } else if active { pk::PINK } else { pk::TEXT }, text_align: TextAlign::Center,
        font_size: 10.5, font: FontKind::Sans, ellipsis: true, fill_color: fill, border_width: if focused { 1.0 } else { 0.0 }, border_color: pk::PINK,
        corner_radius: 2.0, ..Default::default()
    });
    tree.add_child(parent, node);
}

pub(crate) fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: f32, height: f32, color: [f32; 4]) {
    let node = kit::text(tree, id, text, 10.0, color, FontKind::Mono, Some(width));
    tree.set_style(node, UiStyle { height: Some(height), ellipsis: true, flex_shrink: 0.0, ..tree.get(node).unwrap().style });
    tree.add_child(parent, node);
}

fn rect(tree: &mut UiTree, parent: UiNodeId, id: String, at: [f32; 2], [width, height]: [f32; 2], fill_color: [f32; 4]) {
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some(at), width: Some(width), height: Some(height), fill_color, corner_radius: 0.0, ..Default::default() });
    tree.add_child(parent, node);
}
