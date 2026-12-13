//! Measured CPU redraw stages and shared CPU/GPU Profiler dock.

use crate::gpu_profiler_ui as gpu_ui;
use crate::kit;
use crate::profiler_cpu::{Details, Scope};
use crate::state::EditorState;
use crate::theme_ext::{pk, with_alpha};
use crate::tool_state::{CpuStage, ProfilerFrameSample, ProfilerViewMode};
use me_app::App;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 28.0;
const MOD_W: f32 = 224.0;
const COMPACT_CHART_H: f32 = 64.0;
const CPU_HEADER_H: f32 = 40.0;
const CPU_ROW_H: f32 = 22.0;
// Toolbar and divider, chart and divider, detail tabs, then one complete CPU row.
const MIN_SPLIT_H: f32 = BAR_H + 1.0 + COMPACT_CHART_H + 1.0 + 20.0 + CPU_HEADER_H + CPU_ROW_H;

pub(crate) fn stage_color(stage: CpuStage) -> [f32; 4] {
    match stage {
        CpuStage::Update => pk::OK,
        CpuStage::Ui => pk::PINK,
        CpuStage::PrepareViews => pk::IC_MESH,
        CpuStage::Acquire => pk::WARN,
        CpuStage::EncodeSubmit => pk::IC_CANVAS,
        CpuStage::Present => pk::INFO,
    }
}

pub fn build_profiler_body(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn(
        "ProfilerBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 0.0,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let selected = state.tools.prof_selected_frame_no;
    let sample = if let Some(no) = selected {
        state.tools.prof_frames.iter().find(|frame| frame.frame_no == no)
    } else {
        state.tools.prof_frames.back()
    };
    let compact = w < 720.0 || h < 250.0;
    let single_pane = h < MIN_SPLIT_H;
    let gap = if single_pane && w < 434.0 { 2.0 } else { 4.0 };
    let bar = kit::row(tree, "ProfilerBar", BAR_H, gap, [4.0, 4.0]);
    let fps = state.profiler_target_fps.max(1.0);
    let budget_ms = 1000.0 / fps;
    for (id, title, width, active) in [
        ("ProfRecordBtn", if state.profiler_recording { "● Record" } else { "Paused" }, 58.0, state.profiler_recording),
        ("ProfPrevFrameBtn", "◄", 22.0, false),
        ("ProfNextFrameBtn", "►", 22.0, false),
        ("ProfCurrentBtn", "Current", 51.0, selected.is_some()),
        ("ProfClearBtn", "Clear", 36.0, false),
    ] { gpu_ui::button(tree, bar, state, id, title, width, 22.0, active); }
    if !single_pane || w >= 420.0 { gpu_ui::toolbar(tree, bar, state, compact); }
    if single_pane {
        gpu_ui::button(tree, bar, state, "ProfCompactTimeline", if state.tools.gpu_profiler.compact_timeline { "Details" } else { "Timeline" }, 58.0, 22.0, false);
    }
    if single_pane && w < 420.0 { gpu_ui::toolbar(tree, bar, state, compact); }
    if w >= 510.0 && !single_pane {
        gpu_ui::button(tree, bar, state, "ProfTargetBtn", &format!("{fps:.0} FPS budget"), 94.0, 22.0, false);
    }
    if w >= 650.0 {
        let status = gpu_ui::status(state, sample);
        let badge = kit::text_grow(tree, "ProfilerBar::status", &status, 10.0, if selected.is_some() { pk::WARN } else if state.profiler_recording { pk::OK } else { pk::MUTED }, FontKind::Mono);
        tree.set_style(badge, UiStyle { ellipsis: true, ..tree.get(badge).unwrap().style.clone() });
        tree.add_child(bar, badge);
    }
    tree.add_child(root, bar);
    let line = kit::hline(tree, "ProfilerBar::line");
    tree.add_child(root, line);

    let content_h = (h - BAR_H - 1.0).max(0.0);
    let left_w = if w < 520.0 || single_pane { 0.0 } else if compact { 168.0 } else { MOD_W };
    let right_w = w - if left_w > 0.0 { left_w + 1.0 } else { 0.0 };
    let split = tree.spawn("ProfilerSplit", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, width: Some(w), height: Some(content_h), gap: 0.0, flex_shrink: 0.0, ..Default::default() });
    if left_w > 0.0 {
        let mods = build_modules_sidebar(tree, app, state, sample, left_w, content_h, compact);
        tree.add_child(split, mods);
        let divider = tree.spawn("ProfilerSplit::v", WidgetKind::Panel, UiStyle { width: Some(1.0), height: Some(content_h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(split, divider);
    }
    let right = tree.spawn("ProfilerRight", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(right_w), height: Some(content_h), gap: 0.0,
        clip_children: true, flex_shrink: 0.0, ..Default::default() });
    let chart_h = if single_pane {
        if state.tools.gpu_profiler.compact_timeline { content_h } else { 0.0 }
    } else if compact { COMPACT_CHART_H } else { (content_h * 0.42).clamp(COMPACT_CHART_H, 165.0) };
    if state.audio.profiler_open {
        crate::state::audio::ui::profiler(tree, app, state, right, right_w);
        gpu_ui::rows(&state.tools.gpu_profiler, std::iter::empty(), 0);
    } else {
        if chart_h > 0.0 { gpu_ui::timeline(tree, right, state, right_w, chart_h, budget_ms); }
        if !single_pane {
            let line = kit::hline(tree, "ProfilerRight::midline");
            tree.add_child(right, line);
        }
        if !single_pane || chart_h == 0.0 {
            gpu_ui::tabs(tree, right, state, right_w, left_w == 0.0);
            let detail_h = (content_h - chart_h - if single_pane { 20.0 } else { 21.0 }).max(0.0);
            if state.tools.gpu_profiler.gpu_tab { gpu_ui::details(tree, right, state, right_w, detail_h, compact); }
            else { build_call_tree_section(tree, right, state, sample, right_w, detail_h); }
        } else {
            gpu_ui::rows(&state.tools.gpu_profiler, std::iter::empty(), 0);
        }
    }
    tree.add_child(split, right);
    tree.add_child(root, split);
    gpu_ui::finish(tree, root, state, w, h);
    root
}

fn build_modules_sidebar(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    sample: Option<&ProfilerFrameSample>,
    w: f32,
    h: f32,
    compact: bool,
) -> UiNodeId {
    let col = tree.spawn(
        "ProfilerModules",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 2.0,
            pad: Some([4.0, 3.0, 4.0, 3.0]),
            fill_color: pk::SIDE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let voices = crate::state::audio::host(app).map_or(0, |host| host.bus(app, crate::state::audio::Bus::Master).voices);
    let counters = sample.map(|sample| sample.counters);
    let metric = |value: Option<String>| value.unwrap_or_else(|| "—".into());
    let modules = [
        ("ProfMod_Cpu", !state.tools.gpu_profiler.gpu_tab && !state.audio.profiler_open, true, pk::OK, "CPU Redraw", metric(sample.map(|sample| format!("{:.2} ms", sample.total_ms)))),
        ("ProfMod_Render", false, false, pk::IC_CANVAS, "Extracted Scene", metric(counters.map(|counts| format!("{} draw items · {} entities", counts.draw_items, counts.entities)))),
        ("ProfMod_Mem", false, false, pk::PINK, "Mesh Buffer Data", metric(counters.map(|counts| format!("{:.1} MiB", counts.mesh_bytes as f64 / 1_048_576.0)))),
        ("ProfMod_Phys", false, false, pk::WARN, "Physics 3D", metric(counters.and_then(|counts| counts.rigid_bodies_3d).map(|count| format!("{count} rigid bodies")))),
        ("ProfMod_Gpu", state.tools.gpu_profiler.gpu_tab && !state.audio.profiler_open, true, pk::IC_CANVAS, "GPU Usage", gpu_ui::card_value(state)),
        ("ProfMod_Audio", state.audio.profiler_open, true, pk::IC_AUDIO, "Audio Mixer", if state.game_mute_audio { format!("Editor Muted · {voices} voices active") } else { format!("{voices} voices active") }),
    ];

    let row_h = if compact { 22.0 } else { 36.0 };
    let visible = ((h - 4.0) / (row_h + 2.0)).floor().max(1.0) as usize;
    let limit = modules.len().saturating_sub(visible);
    state.tools.gpu_profiler.module_limit.set(limit);
    for (id, enabled, actionable, dot_col, name, metric) in modules.into_iter().skip(state.tools.gpu_profiler.module_scroll.min(limit)).take(visible) {
        if compact {
            let title = format!("{name}  {metric}");
            if actionable {
                gpu_ui::button(tree, col, state, id, &title, w - 8.0, row_h, enabled);
            } else {
                let label = kit::text(tree, id, &title, 10.0, pk::MUTED, FontKind::Sans, Some(w - 8.0));
                tree.set_style(label, UiStyle { height: Some(row_h), ellipsis: true, flex_shrink: 0.0, ..tree.get(label).unwrap().style });
                tree.add_child(col, label);
            }
            continue;
        }
        let r = tree.spawn(
            id,
            if actionable { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel },
            UiStyle {
                direction: FlexDir::Column,
                height: Some(36.0),
                gap: 2.0,
                pad: Some([8.0, 4.0, 8.0, 4.0]),
                corner_radius: 4.0,
                border_width: 1.0,
                border_color: if enabled { with_alpha(dot_col, 0.45) } else { pk::LINE },
                fill_color: if actionable && state.hovered == id { pk::HOVER } else if enabled { pk::ZEBRA } else { pk::CLEAR },
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        let top = kit::row(tree, format!("{id}::t"), 15.0, 6.0, [0.0, 0.0]);
        let dot = tree.spawn(
            format!("{id}::dot"),
            WidgetKind::Panel,
            UiStyle { width: Some(8.0), height: Some(8.0), corner_radius: 4.0, fill_color: if enabled { dot_col } else { pk::MUTED }, flex_shrink: 0.0, ..Default::default() },
        );
        let nl = kit::text_grow(tree, format!("{id}::n"), name, 11.5, if enabled { pk::HI } else { pk::MUTED }, FontKind::SansSemibold);
        tree.add_child(top, dot);
        tree.add_child(top, nl);
        let bot = kit::text(tree, format!("{id}::v"), &metric, 10.0, pk::MUTED, FontKind::Mono, None);
        tree.add_child(r, top);
        tree.add_child(r, bot);
        tree.add_child(col, r);
    }
    col
}

fn build_call_tree_section(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    sample: Option<&ProfilerFrameSample>,
    w: f32,
    h: f32,
) {
    let sec = tree.spawn(
        "ProfilerCallTree",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );
    tree.add_child(parent, sec);

    let Some(sample) = sample else {
        gpu_ui::rows(&state.tools.gpu_profiler, std::iter::empty(), 0);
        gpu_ui::label(tree, sec, "ProfCpuEmpty", "No recorded CPU frames", w, 22.0, pk::MUTED);
        return;
    };
    let notice = if sample.demo { "Demo data" } else { "Recorded redraw wall time · per-system timing and GC unavailable" };
    gpu_ui::label(tree, sec, "ProfCpuScopeNotice", notice, w, 18.0, pk::MUTED);

    let sub_h = if h >= 102.0 { 24.0 } else { 0.0 };
    let hierarchy = state.tools.prof_view == ProfilerViewMode::Hierarchy;
    if sub_h > 0.0 {
        let sub = kit::row(tree, "ProfTreeBar", sub_h, 6.0, [10.0, 10.0]);
        tree.set_style(sub, UiStyle { fill_color: pk::SIDE, ..tree.get(sub).unwrap().style });
        for (id, name, active) in [
            ("ProfView_Hier", "Hierarchy", hierarchy),
            ("ProfView_Bars", "Phases by time", !hierarchy),
        ] {
            let button = kit::text_btn(tree, state, id, None, name, false, 19.0, true, active, if active { pk::PINK } else { pk::MUTED });
            tree.add_child(sub, button);
        }
        let spacer = kit::spacer(tree, "ProfTreeBar::sp");
        tree.add_child(sub, spacer);
        let info = kit::text(tree, "ProfTreeBar::info", &format!("Frame #{}", sample.frame_no), 10.5, pk::MUTED, FontKind::Mono, None);
        tree.add_child(sub, info);
        tree.add_child(sec, sub);
    }

    let header = kit::row(tree, "ProfColHdr", 22.0, 4.0, [10.0, 10.0]);
    tree.set_style(header, UiStyle { fill_color: pk::TITLE, ..tree.get(header).unwrap().style });
    let title = kit::text_grow(tree, "ProfColHdr::ov", "Redraw phase", 10.5, pk::MUTED, FontKind::SansSemibold);
    tree.add_child(header, title);
    for (id, text) in [("ProfCol_Pct", "% of redraw"), ("ProfCol_Time", "Inclusive ms")] {
        let label = tree.spawn(id, WidgetKind::Label { text: text.into(), font_size: 10.5 },
            UiStyle { width: Some(80.0), height: Some(20.0), text_color: pk::MUTED, font: FontKind::SansSemibold, text_align: TextAlign::Right, flex_shrink: 0.0, ..Default::default() });
        tree.add_child(header, label);
    }
    tree.add_child(sec, header);

    let rows = cpu_rows(sample, hierarchy, &state.tools.prof_collapsed);
    let max_rows = ((h - CPU_HEADER_H - sub_h).max(0.0) / CPU_ROW_H).floor() as usize;
    gpu_ui::rows(&state.tools.gpu_profiler, rows.iter().map(|row| format!("ProfScope_{}", row.id)), max_rows);
    let first = state.tools.gpu_profiler.cpu_scroll.min(rows.len().saturating_sub(max_rows));
    for (index, info) in rows.iter().enumerate().skip(first).take(max_rows) {
        let row_id = format!("ProfScope_{}", info.id);
        let color = info.color;
        let elapsed = info.elapsed;
        let row = tree.spawn(
            &row_id,
            if info.foldable { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel },
            UiStyle {
                direction: FlexDir::Row,
                width: Some(w),
                height: Some(CPU_ROW_H),
                gap: 4.0,
                pad: Some([10.0 + f32::from(info.depth) * 14.0, 0.0, 10.0, 0.0]),
                fill_color: if state.hovered == row_id || state.tools.gpu_profiler.focus() == row_id { pk::HOVER } else if index % 2 == 1 { pk::ZEBRA } else { pk::CLEAR },
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        if info.foldable {
            let collapsed = state.tools.prof_collapsed.contains(info.id);
            let icon = kit::icon(tree, format!("{row_id}::ch"), if collapsed { ic::CHEVRON_RIGHT } else { ic::CHEVRON_DOWN }, 11.0, pk::MUTED);
            tree.add_child(row, icon);
        }
        let dot = tree.spawn(format!("{row_id}::dot"), WidgetKind::Panel,
            UiStyle { width: Some(7.0), height: Some(7.0), corner_radius: 3.5, fill_color: color, flex_shrink: 0.0, ..Default::default() });
        let label = if info.calls > 1 { format!("{} ×{}", info.name, info.calls) } else { info.name.to_owned() };
        let name = kit::text_grow(tree, format!("{row_id}::nm"), &label, 11.0, pk::HI, FontKind::Sans);
        tree.set_style(name, UiStyle { ellipsis: true, ..tree.get(name).unwrap().style });
        tree.add_child(row, dot);
        tree.add_child(row, name);

        let percent = if sample.total_ms > 0.0 { format!("{:.1}%", 100.0 * elapsed / sample.total_ms) } else { "—".into() };
        for (column, (text, tint)) in [(percent, color), (format!("{elapsed:.3}"), pk::HI)].into_iter().enumerate() {
            let cell = tree.spawn(format!("{row_id}::c{column}"), WidgetKind::Label { text, font_size: 10.5 },
                UiStyle { width: Some(80.0), height: Some(20.0), text_color: tint, font: FontKind::Mono, text_align: TextAlign::Right, flex_shrink: 0.0, ..Default::default() });
            tree.add_child(row, cell);
        }
        tree.add_child(sec, row);
    }
}

struct CpuRow {
    id: &'static str,
    name: &'static str,
    elapsed: f32,
    calls: u32,
    color: [f32; 4],
    depth: u8,
    foldable: bool,
}

fn cpu_rows(sample: &ProfilerFrameSample, hierarchy: bool, collapsed: &std::collections::HashSet<String>) -> Vec<CpuRow> {
    let mut rows = Vec::new();
    if hierarchy {
        rows.push(CpuRow { id: "Redraw", name: "Editor redraw (main thread)", elapsed: sample.total_ms,
            calls: 1, color: pk::HI, depth: 0, foldable: sample.times.stages().next().is_some() });
        if collapsed.contains("Redraw") { return rows; }
    }
    for (stage, elapsed) in sample.times.stages() {
        let id = stage.id();
        let color = stage_color(stage);
        let children = hierarchy && Scope::ALL.into_iter().any(|scope| {
            scope.info().parent_id() == id && sample.times.details.get(scope).is_some()
        });
        rows.push(CpuRow { id, name: stage.name(), elapsed, calls: 1, color, depth: u8::from(hierarchy), foldable: children });
        if children && !collapsed.contains(id) {
            append_scope_rows(&mut rows, &sample.times.details, collapsed, id, color, 2);
        }
    }
    if !hierarchy { rows.sort_by(|a, b| b.elapsed.total_cmp(&a.elapsed)); }
    rows
}

fn append_scope_rows(rows: &mut Vec<CpuRow>, details: &Details, collapsed: &std::collections::HashSet<String>, parent: &str, color: [f32; 4], depth: u8) {
    for scope in Scope::ALL {
        let info = scope.info();
        if info.parent_id() != parent { continue; }
        let Some(sample) = details.get(scope) else { continue };
        let foldable = Scope::ALL.into_iter().any(|child| child.info().parent == Some(scope) && details.get(child).is_some());
        rows.push(CpuRow { id: info.id, name: info.name, elapsed: sample.ms, calls: sample.calls, color, depth, foldable });
        if foldable && !collapsed.contains(info.id) {
            append_scope_rows(rows, details, collapsed, info.id, color, depth + 1);
        }
    }
}
