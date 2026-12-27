//! Live GPU Profiler presentation and input, joined to CPU history by host frame number.

mod detail;
mod input;
#[cfg(test)]
mod tests;
pub(crate) use input::{command, focused_node, is_timeline, key, press, scroll};

use crate::{kit, state::EditorState, theme_ext::{hex, pk, with_alpha}, tool_state::{ProfilerFrameSample, frame_debugger_actions::Target}};
use me_ui::tree::UiPaintBand;
use me_ui::{FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};
use std::{cell::{Cell, OnceCell, RefCell}, collections::{BTreeMap, HashSet}, fmt::Write, time::Instant};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Mode { #[default] Unknown, Hardware, Disabled, Unsupported }

#[derive(Clone, Debug)]
pub(crate) enum Frame { Pending, NotSampled(&'static str), Dropped(&'static str), Ready(Ready) }

pub(crate) struct CapturedFrame {
    pub(crate) target: Target,
    pub(crate) data: Frame,
    pass_timings: detail::FramePassTimings,
    timeline_stack: OnceCell<Option<TimelineStack>>,
}

impl CapturedFrame {
    fn timeline_stack(&self) -> Option<&TimelineStack> {
        let Frame::Ready(ready) = &self.data else { return None; };
        self.timeline_stack.get_or_init(|| TimelineStack::new(ready)).as_ref()
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Ready {
    pub span_ms: Option<f64>,
    /// Aggregate measured pass time for this frame.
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

#[derive(Clone, Copy)]
struct HoverPlot {
    plot: UiNodeId,
    marker: UiNodeId,
    first: usize,
    count: usize,
    selected: Option<UiNodeId>,
}

#[derive(Clone, Copy)]
pub(crate) struct TimelineFocus {
    plot: UiNodeId,
    button: Option<UiNodeId>,
}

pub(crate) struct View {
    pub mode: Mode,
    pub adapter: String,
    pub requested: Target,
    pub actual: Target,
    pub fallback: bool,
    pub epoch: u64,
    pub device_generation: Option<u64>,
    pub(crate) live_sync: crate::gpu_profiler_host::FrameSync,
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
    timeline_pointer: Option<[f32; 2]>,
    hover_plots: Cell<[Option<HoverPlot>; 2]>,
}

impl Default for View {
    fn default() -> Self {
        Self { mode: Mode::Unknown, adapter: String::new(), requested: Target::Game, actual: Target::Game,
            fallback: false, epoch: 0, device_generation: None, live_sync: Default::default(), frames: BTreeMap::new(), latest_ready: None, late: 0, overhead_us: 0, gpu_tab: false, compact_timeline: true, sort: Sort::Share, descending: true,
            intervals: false, group_mips: true, show_culled: false, expanded: HashSet::new(), table_scroll: 0, row_count: Cell::new(0),
            visible_rows: Cell::new(0), cpu_scroll: 0, module_scroll: 0, module_limit: Cell::new(0), row_ids: RefCell::new(Vec::new()), popup: None, focus: String::new(), focus_order: RefCell::new(Vec::new()),
            timeline_pointer: None, hover_plots: Cell::new([None; 2]) }
    }
}

impl View {
    fn window(&self, target: Target) -> impl Iterator<Item = &CapturedFrame> {
        use me_render::gpu_profiler_stats::GPU_PROFILER_WINDOW;

        let first = self.frames.last_key_value().map_or(0, |(&frame, _)| frame.saturating_sub(GPU_PROFILER_WINDOW as u64 - 1));
        self.frames.range(first..).rev().filter_map(move |(_, row)| (row.target == target).then_some(row))
    }

    fn window_stats(&self, target: Target) -> me_render::gpu_profiler::GpuWindowStats {
        use me_render::gpu_profiler::GpuWindowStats;
        use me_render::gpu_profiler_stats::GPU_PROFILER_WINDOW;

        let mut values = [0.0; GPU_PROFILER_WINDOW];
        let mut stats = GpuWindowStats::default();
        for row in self.window(target) {
            match &row.data {
                Frame::Ready(frame) => {
                    stats.ready_count += 1;
                    if let Some(value) = frame.span_ms {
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
            [stats.p50, stats.p95] = percentiles(values);
        }
        stats
    }

    pub(crate) fn clear(&mut self) {
        self.epoch += 1;
        self.frames.clear();
        self.live_sync = Default::default();
        self.latest_ready = None;
        self.table_scroll = 0;
        self.cpu_scroll = 0;
    }

    pub(crate) fn selected(&self, selected: Option<u64>) -> Option<(u64, &Frame)> {
        self.selected_row(selected).map(|(no, row)| (no, &row.data))
    }

    fn selected_row(&self, selected: Option<u64>) -> Option<(u64, &CapturedFrame)> {
        let (&no, row) = match selected.or(self.latest_ready) {
            Some(no) => self.frames.get_key_value(&no)?,
            None => self.frames.last_key_value()?,
        };
        Some((no, row))
    }

    pub(crate) fn focus(&self) -> &str { &self.focus }

    pub(crate) fn set_timeline_pointer(&mut self, point: [f32; 2]) { self.timeline_pointer = Some(point); }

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
        self.frames.insert(frame, CapturedFrame { target, data: sample, pass_timings: Default::default(), timeline_stack: OnceCell::new() });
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

fn percentiles(sorted: &[f64]) -> [Option<f64>; 2] {
    if sorted.is_empty() { return [None; 2]; }
    [50, 95].map(|percent| Some(sorted[(percent * sorted.len()).div_ceil(100) - 1]))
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

fn frame_value(row: &CapturedFrame) -> String {
    let target = target_name(row.target);
    let value = match &row.data {
        Frame::Ready(data) => ms(data.span_ms),
        Frame::Pending => "Pending".into(),
        Frame::Dropped(reason) | Frame::NotSampled(reason) => (*reason).into(),
    };
    format!("{target} {value}")
}

pub(crate) fn card_value(state: &EditorState) -> String {
    let view = &state.tools.gpu_profiler;
    if let Some((_, row)) = view.selected_row(state.tools.prof_selected_frame_no) {
        return frame_value(row);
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
    let gpu = view.selected_row(state.tools.prof_selected_frame_no)
        .map_or_else(|| "N/A".into(), |(no, row)| format!("#{no} {}", frame_value(row)));
    let mode = if cpu.demo { "DEMO" } else if state.tools.prof_selected_frame_no.is_some() { "FROZEN" }
        else if state.profiler_recording { "LIVE" } else { "PAUSED" };
    format!("{mode} CPU #{} ({:.2} ms) · GPU {gpu}", cpu.frame_no, cpu.total_ms)
}

pub(crate) fn target_button(tree: &mut UiTree, bar: UiNodeId, state: &EditorState, compact: bool) {
    let view = &state.tools.gpu_profiler;
    let target = target_name(view.actual);
    let label = if compact { if view.fallback { format!("{target} fallback ▾") } else { format!("{target} ▾") } } else if view.fallback { format!("Target: {target} (fallback) ▾") } else { format!("Target: {target} ▾") };
    button(tree, bar, state, "ProfTargetViewportBtn", &label, if compact { 74.0 } else { 133.0 }, 22.0, view.popup == Some(Popup::Target));
}

pub(crate) fn timeline(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32, height: f32, budget: f32) -> [Option<TimelineFocus>; 2] {
    let view = &state.tools.gpu_profiler;
    let gpu_on = !view.frames.is_empty() || matches!(view.mode, Mode::Hardware | Mode::Unknown);
    let banner = if gpu_on { 0.0 } else { 22.0_f32.min((height - 24.0).max(0.0)) };
    let lane_h = (height - 12.0 - banner).max(0.0) / if gpu_on { 2.0 } else { 1.0 };
    let cpu_peak = state.tools.prof_frames.iter().map(|f| f.total_ms).fold(0.0, f32::max);
    let gpu_peak = view.frames.values().filter_map(|sample| if let Frame::Ready(sample) = &sample.data { sample.span_ms } else { None }).fold(0.0, f64::max) as f32;
    let cpu_scale = (cpu_peak * 1.18).max(if cpu_peak > budget * 0.55 { budget * 1.08 } else { 9.0 }).max(6.0);
    let gpu_scale = (gpu_peak * 1.22).max(4.5);
    let scale = [cpu_scale, gpu_scale];
    let slot = ((width - 8.0) / crate::tool_state::MAX_PROFILER_FRAMES as f32).max(3.0);
    let frames = &state.tools.prof_frames;
    let visible = (((width - 8.0) / slot) as usize).min(frames.len());
    let max_start = frames.len().saturating_sub(visible);
    let start = state.tools.prof_selected_frame_no.and_then(|f| frames.iter().position(|sample| sample.frame_no == f))
        .map_or(max_start, |index| index.saturating_sub(visible / 2).min(max_start));
    let mut bands = Vec::new();
    let mut hover_plots = [None; 2];
    let mut focus_plots = [None; 2];
    for lane in 0..if gpu_on { 2 } else { 1 } {
        let (id, label, bar) = if lane == 0 { ("ProfCpuChartPlot", "CPU Usage · Main Thread (ms)", "ProfCpuBar") }
            else { ("ProfGpuChartPlot", "GPU Usage · Game / Scene (ms)", "ProfGpuBar") };
        let plot = tree.spawn(id, WidgetKind::Panel, UiStyle { height: Some(lane_h), flex_shrink: 0.0, clip_children: true, fill_color: hex(0x232323), corner_radius: 0.0, ..Default::default() });
        tree.add_child(parent, plot);
        let plot_h = (lane_h - 12.0).max(1.0);
        let lbl_w = 108.0_f32.min((width - 12.0).max(1.0));
        let mut label_ys: Vec<f32> = Vec::new();
        let mut try_grid_lbl = |tree: &mut UiTree, lid: String, txt: &str, y: f32, col: [f32; 4]| {
            let ly = (y - 11.0).clamp(1.0, (lane_h - 12.0).max(1.0));
            if label_ys.iter().any(|&prev| (ly - prev).abs() < 12.5) { return; }
            label_ys.push(ly);
            let lbl = kit::text(tree, lid, txt, 9.0, col, FontKind::Mono, Some(lbl_w));
            tree.set_style(lbl, UiStyle { absolute_pos: Some([(width - lbl_w - 6.0).max(4.0), ly]), height: Some(11.0), text_align: TextAlign::Right, hit_test_transparent: true, ..tree.get(lbl).unwrap().style });
            tree.add_child(plot, lbl);
        };
        let budget_y = lane_h - plot_h * (budget / scale[lane]);
        if budget <= scale[lane] * 1.02 {
            rect(tree, plot, format!("{id}::budget"), [4.0, budget_y.max(0.0)], [(width - 8.0).max(0.0), 1.0], hex(0x5A5A5A));
            if lane_h >= 40.0 { try_grid_lbl(tree, format!("{id}::budget_lbl"), &format!("{budget:.1} ms ({:.0} FPS)", 1000.0 / budget.max(1.0)), budget_y, pk::MUTED); }
        } else {
            rect(tree, plot, format!("{id}::budget"), [4.0, 0.0], [(width - 8.0).max(0.0), 1.0], with_alpha(hex(0x5A5A5A), 0.35));
        }
        if lane_h >= 40.0 {
            for (idx, (thresh, text)) in [(33.33_f32, "33.3 ms (30 FPS)"), (16.67, "16.7 ms (60 FPS)"), (8.33, "8.3 ms (120 FPS)"), (4.17, "4.2 ms"), (2.0, "2.0 ms")].into_iter().enumerate() {
                if thresh < scale[lane] * 0.92 && (thresh - budget).abs() > 0.6 {
                    let y = lane_h - plot_h * (thresh / scale[lane]);
                    rect(tree, plot, format!("{id}::grid_{idx}"), [4.0, y], [(width - 8.0).max(0.0), 1.0], hex(0x303030));
                    try_grid_lbl(tree, format!("{id}::grid_lbl_{idx}"), text, y, pk::DIM);
                }
            }
        }
        let first = tree.get(plot).unwrap().children.len();
        let mut selected_bar = None;
        for (i, cpu) in frames.iter().skip(start).take(visible).enumerate() {
            bands.clear();
            let frame = cpu.frame_no;
            let name = format!("{bar}_{frame}");
            let style = UiStyle { absolute_pos: Some([width - 4.0 - (visible - i) as f32 * slot, 0.0]), width: Some(slot), height: Some(lane_h), corner_radius: 0.0, ..Default::default() };
            let selected = state.tools.prof_selected_frame_no == Some(frame);
            if lane == 0 {
                let mut bottom = lane_h;
                for (stage, time) in cpu.times.stages() {
                    let size = plot_h * (time / scale[lane]);
                    stack_band(&mut bands, bottom - size, bottom, crate::profiler_panel::stage_color(stage));
                    bottom -= size;
                }
                if lane_h - bottom > 1.5 {
                    let top = bottom.max(0.0);
                    bands.push(UiPaintBand { top, bottom: top + 1.0, color: with_alpha(pk::WHITE, 0.25) });
                }
            } else {
                let row = view.frames.get(&frame);
                let sample = row.map(|row| &row.data);
                let measured_tint = if row.is_some_and(|row| row.target == Target::Scene) { pk::IC_MESH } else { pk::IC_CANVAS };
                let top = if let Some(stack) = row.and_then(CapturedFrame::timeline_stack) {
                    stack.append_bands(&mut bands, lane_h, plot_h, scale[lane])
                } else {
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
                    let top = (lane_h - size).max(0.0);
                    bands.push(UiPaintBand { top: lane_h - size, bottom: lane_h, color: tint });
                    if matches!(sample, Some(Frame::Ready(_))) && size > 1.5 { bands.push(UiPaintBand { top, bottom: top + 1.0, color: with_alpha(pk::WHITE, 0.25) }); }
                    top
                };
                if matches!(sample, Some(Frame::Ready(data)) if data.truncated > 0) {
                    let cap = (top - 2.0).max(0.0);
                    bands.push(UiPaintBand { top: cap, bottom: cap + 2.0, color: pk::WARN });
                }
            }
            if selected {
                bands.push(UiPaintBand { top: 0.0, bottom: lane_h, color: with_alpha(pk::WHITE, 0.14) });
            }
            let cursor = selected.then(|| format!("{name}::cur"));
            let head = (selected && lane_h >= 36.0).then(|| format!("{name}::head"));
            let node = tree.spawn_with_paint_bands(name, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, style, &bands);
            tree.add_child(plot, node);
            if let Some(cursor) = cursor {
                selected_bar = Some(node);
                rect(tree, node, cursor, [(slot - 1.5) * 0.5, 0.0], [1.5, lane_h], pk::WHITE);
            }
            if let Some(head) = head {
                rect(tree, node, head, [(slot - 7.0) * 0.5, 0.0], [7.0, 4.0], pk::WHITE);
            }
        }
        let button = if state.tools.prof_selected_frame_no.is_some() { selected_bar }
            else if visible > 0 { Some(tree.get(plot).unwrap().children[first + visible - 1]) } else { None };
        focus_plots[lane] = Some(TimelineFocus { plot, button });
        if visible > 0 {
            let marker = rect(tree, plot, format!("{id}::hover"), [0.0; 2], [0.0; 2], pk::CLEAR);
            hover_plots[lane] = Some(HoverPlot { plot, marker, first, count: visible, selected: selected_bar });
        }
        let text = kit::text(tree, format!("{id}::title"), label, 9.5, pk::TEXT, FontKind::SansSemibold, Some((kit::measure(label, 9.5, FontKind::SansSemibold) + 8.0).min((width - 8.0).max(1.0))));
        tree.set_style(text, UiStyle { absolute_pos: Some([4.0, 1.0]), height: Some(12.0), pad: Some([3.0, 0.0, 3.0, 0.0]),
            fill_color: with_alpha(hex(0x232323), 0.72), corner_radius: 2.0, hit_test_transparent: true, ..tree.get(text).unwrap().style });
        tree.add_child(plot, text);
        if lane == 0 && gpu_on { rect(tree, plot, format!("{id}::sep"), [0.0, (lane_h - 1.0).max(0.0)], [width, 1.0], hex(0x161616)); }
    }
    view.hover_plots.set(hover_plots);
    if !gpu_on {
        let (id, message) = match view.mode {
            Mode::Disabled => ("ProfDisabledBanner", "GPU timestamps disabled by --no-gpu-timestamps · 0 KiB · N/A".into()),
            _ => ("ProfUnsupportedBanner", format!("{} · TIMESTAMP_QUERY unsupported · 0 KiB · N/A", view.adapter)),
        };
        label(tree, parent, id, &message, width, banner, pk::INFO);
    }
    let axis = if let Some(first) = frames.get(start) { format!("#{}     ·     Budget {budget:.2} ms     ·     #{}", first.frame_no, frames.get(start + visible.saturating_sub(1)).map_or(first.frame_no, |f| f.frame_no)) } else { "Waiting for host frames".into() };
    let axis_node = kit::text(tree, "ProfSharedFrameAxis", &axis, 9.5, pk::MUTED, FontKind::Mono, Some(width));
    tree.set_style(axis_node, UiStyle { height: Some(12.0), pad: Some([6.0, 0.0, 6.0, 0.0]), fill_color: hex(0x2B2B2B),
        corner_radius: 0.0, ellipsis: true, flex_shrink: 0.0, ..tree.get(axis_node).unwrap().style });
    tree.add_child(parent, axis_node);
    focus_plots
}

pub(crate) fn finalize_timeline_hover(tree: &mut UiTree, state: &EditorState) {
    let view = &state.tools.gpu_profiler;
    let plots = view.hover_plots.take();
    if !(input::is_timeline(&state.hovered) || matches!(state.hovered.as_str(), "ProfCpuChartPlot" | "ProfGpuChartPlot"))
        || view.popup.is_some() || state.open_menu != crate::state::OpenMenu::None || crate::modal_windows::blocks_workspace(state) { return; }
    let hit = if let Some([x, y]) = view.timeline_pointer {
        if !plots.iter().flatten().any(|plot| tree.get(plot.plot).is_some_and(|node| node.computed_rect.contains(x, y))) { return; }
        let Some(hit) = tree.hit_test(x, y) else { return };
        Some(hit)
    } else { None };
    for HoverPlot { plot, marker, first, count, selected } in plots.into_iter().flatten() {
        let Some(plot) = tree.get(plot) else { continue };
        if !matches!(plot.name.as_str(), "ProfCpuChartPlot" | "ProfGpuChartPlot") { continue; }
        let Some(bars) = plot.children.get(first..first + count) else { continue };
        let bar = if let Some(hit) = hit {
            if !bars.contains(&hit) { continue; }
            hit
        } else {
            // Capture mode names a control without moving a pointer.
            let Some(bar) = bars.iter().copied().find(|&id| tree.get(id).is_some_and(|node| node.name == state.hovered)) else { continue };
            bar
        };
        if Some(bar) == selected { return; }
        let r = tree.get(bar).unwrap().computed_rect;
        if let Some(node) = tree.get_mut(marker) {
            node.computed_rect = r;
            node.style.fill_color = with_alpha(pk::WHITE, 0.07);
        }
        return;
    }
}

struct TimelineStack {
    span_ms: f32,
    passes: Box<[(f32, [f32; 4])]>,
    projection: RefCell<StackProjection>,
}

#[derive(Default)]
struct StackProjection {
    heights: Option<[u32; 2]>,
    bands: Vec<UiPaintBand>,
}

impl TimelineStack {
    fn new(ready: &Ready) -> Option<Self> {
        let span_ms = ready.span_ms.filter(|&span| span > 0.0)? as f32;
        let timed_ms = |&ms: &f64| ms > 0.0 && ms.is_finite();
        let pass_sum = ready.sum_ms.filter(timed_ms).unwrap_or_else(|| ready.passes.iter().filter_map(|pass| pass.ms.filter(timed_ms)).sum());
        if !timed_ms(&pass_sum) { return None; }
        let passes = ready.passes.iter().filter_map(|pass| Some(((pass.ms.filter(timed_ms)? / pass_sum) as f32, pass.tint))).collect::<Box<[_]>>();
        if passes.is_empty() { return None; }
        Some(Self { span_ms, passes, projection: RefCell::default() })
    }

    fn append_bands(&self, bands: &mut Vec<UiPaintBand>, lane_h: f32, plot_h: f32, scale: f32) -> f32 {
        let total_bar_h = (plot_h * self.span_ms / scale).clamp(1.0, plot_h);
        let top = (lane_h - total_bar_h).max(0.0);
        let heights = Some([lane_h.to_bits(), total_bar_h.to_bits()]);
        // Keep only the latest projection. A changed peak can reuse the pass fractions and band storage.
        let mut projection = self.projection.borrow_mut();
        if projection.heights != heights {
            projection.bands.clear();
            let mut bottom = lane_h;
            for &(fraction, tint) in &self.passes {
                let size = total_bar_h * fraction;
                stack_band(&mut projection.bands, bottom - size, bottom, tint);
                bottom -= size;
            }
            projection.heights = heights;
        }
        bands.extend_from_slice(&projection.bands);
        if total_bar_h > 1.5 { bands.push(UiPaintBand { top, bottom: top + 1.0, color: with_alpha(pk::WHITE, 0.25) }); }
        top
    }
}

fn stack_band(bands: &mut Vec<UiPaintBand>, top: f32, bottom: f32, color: [f32; 4]) {
    if bottom <= top || !top.is_finite() || !bottom.is_finite() { return; }
    if let Some(last) = bands.last_mut() && last.top == bottom && last.color == color {
        last.top = top;
    } else {
        bands.push(UiPaintBand { top, bottom, color });
    }
}

pub(crate) fn tabs(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, cpu: Option<&ProfilerFrameSample>, width: f32, inline: bool) {
    let view = &state.tools.gpu_profiler;
    let (cpu_tab_w, gpu_tab_w, inline_tab_w) = (95.0, 86.0, 100.0);
    let gap = 4.0;
    let pad = 4.0;
    let row = kit::row(tree, "ProfDetailBar", 20.0, gap, [pad, pad]);
    tree.set_style(row, UiStyle { fill_color: pk::SUB_BAR, ..tree.get(row).unwrap().style });
    tree.add_child(parent, row);
    button(tree, row, state, "ProfDetailTab_Cpu", "CPU Usage", cpu_tab_w, 20.0, !view.gpu_tab);
    button(tree, row, state, "ProfDetailTab_Gpu", "GPU Passes", gpu_tab_w, 20.0, view.gpu_tab);
    if inline {
        button(tree, row, state, "ProfMod_Gpu", &format!("GPU {}", card_value(state)), inline_tab_w, 20.0, view.gpu_tab);
    }
    let (id, summary) = if view.gpu_tab {
        button(tree, row, state, "ProfGpuDetails", "Details", 54.0, 20.0, view.popup == Some(Popup::Details));
        if width < 420.0 { return; }
        ("ProfDetailBar::frame", view.selected_row(state.tools.prof_selected_frame_no).map_or_else(|| "N/A".into(), |(no, row)| {
            let prefix = if state.tools.prof_selected_frame_no.is_none() && matches!(row.data, Frame::Ready(_)) { "Latest Ready" } else { "Frame" };
            format!("{prefix} · {} #{no}", target_name(row.target))
        }))
    } else {
        let available = width - cpu_tab_w - gpu_tab_w - 2.0 * (gap + pad) - if inline { inline_tab_w + gap } else { 0.0 };
        if available < 96.0 { return; }
        let mut summary = cpu.map_or_else(|| "No frame".into(), |sample| {
            let prefix = if available < 144.0 { "" } else if state.tools.prof_selected_frame_no.is_some() { "Selected " }
                else if state.profiler_recording { "Frame " } else { "Paused " };
            format!("{prefix}#{} · {:.2} ms", sample.frame_no, sample.total_ms)
        });
        if available >= 280.0 {
            state.with_editor_fps_label(Instant::now(), |fps| {
                if let Some(fps) = fps { let _ = write!(summary, " · Editor {fps}"); }
            });
        }
        ("ProfDetailBar::cpu_frame", summary)
    };
    let title = kit::text_grow(tree, id, &summary, 10.0, pk::MUTED, FontKind::Mono);
    tree.set_style(title, UiStyle { text_align: TextAlign::Right, ..tree.get(title).unwrap().style });
    tree.add_child(row, title);
}

pub(crate) fn details(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32, height: f32, compact: bool) {
    detail::build(tree, parent, state, width, height, compact);
    if tracing::enabled!(target: "me_editor::native_profiler", tracing::Level::TRACE) {
        let tools = &state.tools;
        let view = &tools.gpu_profiler;
        let ready = view.selected_row(tools.prof_selected_frame_no).and_then(|(no, row)| {
            let Frame::Ready(ready) = &row.data else { return None };
            Some((no, target_name(row.target), ready.span_ms.unwrap_or(-1.0)))
        });
        let (ready_frame_no, ready_target, ready_gpu_ms) = ready.unwrap_or((0, "None", -1.0));
        let cpu = tools.prof_frames.back().filter(|sample| !sample.demo);
        tracing::trace!(target: "me_editor::native_profiler", host_frame_no = tools.prof_frame_counter,
            recording = state.profiler_recording, mode = ?view.mode, ready_frame_no, ready_target, ready_gpu_ms,
            gpu_history = view.frames.len(), cpu_history = tools.prof_frames.len(), visible_pass_rows = view.visible_rows.get().min(view.row_count.get()),
            cpu_frame_no = cpu.map_or(0, |sample| sample.frame_no),
            ui_ms = cpu.and_then(|sample| sample.times.stage_ms(crate::tool_state::CpuStage::Ui)).unwrap_or(-1.0), "editor gpu details");
    }
}

pub(crate) fn rows(view: &View, ids: impl Iterator<Item = String>, visible: usize) {
    *view.row_ids.borrow_mut() = ids.collect();
    view.row_count.set(view.row_ids.borrow().len());
    view.visible_rows.set(visible);
}

pub(crate) fn finish(tree: &mut UiTree, root: UiNodeId, bar: UiNodeId, state: &EditorState, w: f32, h: f32, focus_plots: [Option<TimelineFocus>; 2]) {
    detail::popup(tree, root, bar, state, w, h);
    input::remember_focus(tree, root, state, focus_plots);
}

pub(crate) fn button(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, id: &str, text: &str, w: f32, h: f32, active: bool) {
    let disabled = !input::enabled(state, id);
    let hovered = !active && !disabled && state.hovered == id;
    let fill = if active { if id == "ProfRecordBtn" { pk::PRESSED } else { pk::SEL } }
        else if hovered { pk::HOVER } else { pk::CLEAR };
    let text_color = if disabled { pk::DIM }
        else if active && id == "ProfRecordBtn" { pk::ERR }
        else if active { pk::WHITE }
        else if hovered { pk::HI } else { pk::TEXT };
    let (border_width, border_color) = if active { (1.0, if id == "ProfRecordBtn" { pk::LINE } else { pk::SEL_BORDER }) } else { (0.0, pk::CLEAR) };
    let node = tree.spawn(id, WidgetKind::Button { label: text.into(), hovered: false, pressed: false }, UiStyle {
        width: Some(w), height: Some(h), flex_shrink: 0.0, text_color, text_align: TextAlign::Center,
        font_size: 10.5, font: FontKind::Sans, ellipsis: true, fill_color: fill, border_width, border_color,
        corner_radius: 2.0, ..Default::default()
    });
    tree.add_child(parent, node);
}

pub(crate) fn label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: f32, height: f32, color: [f32; 4]) {
    let node = kit::text(tree, id, text, 10.0, color, FontKind::Mono, Some(width));
    tree.set_style(node, UiStyle { height: Some(height), ellipsis: true, flex_shrink: 0.0, ..tree.get(node).unwrap().style });
    tree.add_child(parent, node);
}

fn rect(tree: &mut UiTree, parent: UiNodeId, id: String, at: [f32; 2], [width, height]: [f32; 2], fill_color: [f32; 4]) -> UiNodeId {
    let node = tree.spawn(id, WidgetKind::Panel, UiStyle { absolute_pos: Some(at), width: Some(width), height: Some(height), fill_color, corner_radius: 0.0, hit_test_transparent: true, ..Default::default() });
    tree.add_child(parent, node);
    node
}
