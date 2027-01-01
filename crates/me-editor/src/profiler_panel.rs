//! Measured CPU redraw stages and shared CPU/GPU Profiler dock (Unity 1:1 style).

pub(crate) mod memory;
mod timeline_view;

use crate::gpu_profiler_ui as gpu_ui;
use crate::kit;
use crate::profiler_cpu::{Details, Scope};
use crate::state::EditorState;
use crate::theme_ext::{hex, pk, with_alpha};
use crate::tool_state::{CpuStage, ProfilerFrameSample, ProfilerViewMode};
use me_app::App;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 28.0;
const MOD_W: f32 = 216.0;
const COMPACT_CHART_H: f32 = 64.0;
const CPU_HEADER_H: f32 = 40.0;
const CPU_ROW_H: f32 = 22.0;
// Toolbar and divider, chart and divider, detail tabs, then one complete CPU row.
const MIN_SPLIT_H: f32 = BAR_H + 1.0 + COMPACT_CHART_H + 1.0 + 20.0 + CPU_HEADER_H + CPU_ROW_H;
const CARD_ACTIVE_BG: [f32; 4] = hex(0x364554);

pub(crate) fn stage_color(stage: CpuStage) -> [f32; 4] {
    match stage {
        CpuStage::Update => hex(0x3F8CE0),
        CpuStage::Ui => hex(0x47B8B8),
        CpuStage::PrepareViews => hex(0x986FD8),
        CpuStage::Acquire => hex(0xD49B42),
        CpuStage::EncodeSubmit => hex(0x56AE52),
        CpuStage::Present => hex(0x8A9098),
    }
}

pub fn build_profiler_body(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn("ProfilerBody", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0,
        clip_children: true, flex_shrink: 0.0, ..Default::default()
    });
    let selected = state.tools.prof_selected_frame_no;
    let sample = if let Some(no) = selected {
        state.tools.prof_frames.iter().find(|frame| frame.frame_no == no)
    } else {
        state.tools.prof_frames.back()
    };
    let compact = w < 720.0 || h < 215.0;
    let single_pane = h < MIN_SPLIT_H;
    let narrow = w < if single_pane { 420.0 } else { 372.0 };
    let gap = if narrow || single_pane && w < 434.0 { 2.0 } else { 4.0 };
    let bar = kit::row(tree, "ProfilerBar", BAR_H, gap, [4.0, 4.0]);
    tree.set_style(bar, UiStyle { fill_color: pk::SUB_BAR, ..tree.get(bar).unwrap().style });
    let fps = state.frame_timing.profiler_target_fps.max(1.0);
    let budget_ms = 1000.0 / fps;
    let show_remote_bar = !compact && !single_pane && h >= 238.0;
    if narrow { narrow_toolbar(tree, bar, state, w, single_pane); }
    else { toolbar(tree, bar, state, compact, single_pane); }
    if !show_remote_bar {
        crate::tool_state::remote_profiler_client::build_compact_controls(tree, bar, state);
    }
    if w >= 510.0 && !single_pane {
        gpu_ui::button(tree, bar, state, "ProfTargetBtn", &format!("{fps:.0} FPS budget"), 94.0, 22.0, false);
    }
    if w >= 650.0 {
        let status = gpu_ui::status(state, sample);
        let tint = if selected.is_some() { pk::WARN } else if state.frame_timing.profiler_recording { pk::OK } else { pk::MUTED };
        let badge = kit::text_grow(tree, "ProfilerBar::status", &status, 10.0, tint, FontKind::Mono);
        tree.set_style(badge, UiStyle { ellipsis: true, text_align: TextAlign::Right, ..tree.get(badge).unwrap().style });
        tree.add_child(bar, badge);
    }
    tree.add_child(root, bar);
    let bar_line = kit::hline(tree, "ProfilerBar::line");
    tree.add_child(root, bar_line);
    let remote_h = if show_remote_bar {
        crate::tool_state::remote_profiler_client::build_remote_bar(tree, state, root);
        crate::tool_state::remote_profiler_client::REMOTE_BAR_HEIGHT
    } else { 0.0 };

    let content_h = (h - BAR_H - 1.0 - remote_h).max(0.0);
    let left_w = if w < 520.0 || single_pane { 0.0 } else if compact { 168.0 } else { MOD_W };
    let right_w = w - if left_w > 0.0 { left_w + 1.0 } else { 0.0 };
    let split = tree.spawn("ProfilerSplit", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, width: Some(w), height: Some(content_h), gap: 0.0, flex_shrink: 0.0, ..Default::default()
    });
    if left_w > 0.0 {
        let mods = build_modules_sidebar(tree, app, state, sample, left_w, content_h, compact);
        tree.add_child(split, mods);
        let divider = tree.spawn("ProfilerSplit::v", WidgetKind::Panel, UiStyle {
            width: Some(1.0), height: Some(content_h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default()
        });
        tree.add_child(split, divider);
    }
    let right = tree.spawn("ProfilerRight", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(right_w), height: Some(content_h), gap: 0.0,
        clip_children: true, flex_shrink: 0.0, ..Default::default()
    });
    let view = &state.tools.gpu_profiler;
    let memory_details = view.memory_tab && (!single_pane || !view.compact_timeline);
    let chart_h = if memory_details { 0.0 } else if single_pane { if state.tools.gpu_profiler.compact_timeline { content_h } else { 0.0 } }
        else if compact { COMPACT_CHART_H } else { (content_h * 0.40).clamp(84.0, 195.0) };
    let mut focus_plots = [None; 2];
    if state.audio.profiler_open {
        crate::state::audio::ui::profiler(tree, app, state, right, right_w);
        gpu_ui::rows(&state.tools.gpu_profiler, std::iter::empty(), 0);
    } else if memory_details {
        gpu_ui::tabs(tree, right, state, sample, right_w, left_w == 0.0);
        memory::build(tree, right, view, right_w, (content_h - 20.0).max(0.0));
        gpu_ui::rows(view, std::iter::empty(), 0);
    } else {
        if chart_h > 0.0 { focus_plots = gpu_ui::timeline(tree, right, state, right_w, chart_h, budget_ms); }
        if !single_pane { let midline = kit::hline(tree, "ProfilerRight::midline"); tree.add_child(right, midline); }
        if !single_pane || chart_h == 0.0 {
            gpu_ui::tabs(tree, right, state, sample, right_w, left_w == 0.0);
            let detail_h = (content_h - chart_h - if single_pane { 20.0 } else { 21.0 }).max(0.0);
            if state.tools.gpu_profiler.gpu_tab { gpu_ui::details(tree, right, state, right_w, detail_h, compact); }
            else { build_call_tree_section(tree, right, state, sample, right_w, detail_h); }
        } else { gpu_ui::rows(&state.tools.gpu_profiler, std::iter::empty(), 0); }
    }
    tree.add_child(split, right);
    tree.add_child(root, split);
    gpu_ui::finish(tree, root, bar, state, w, h, focus_plots);
    root
}

fn toolbar(tree: &mut UiTree, bar: UiNodeId, state: &EditorState, compact: bool, single_pane: bool) {
    let sep = |tree: &mut UiTree, id: &str| {
        if compact { return; }
        let node = kit::vsep(tree, id, 16.0);
        tree.add_child(bar, node);
    };
    gpu_ui::button(tree, bar, state, "ProfRecordBtn", if state.frame_timing.profiler_recording { "● Record" } else { "Paused" }, 58.0, 22.0, state.frame_timing.profiler_recording);
    sep(tree, "ProfilerBar::s1");
    for (id, title, width, active) in [("ProfPrevFrameBtn", "◄", 22.0, false), ("ProfNextFrameBtn", "►", 22.0, false), ("ProfCurrentBtn", "Current", 51.0, state.tools.prof_selected_frame_no.is_some())] {
        gpu_ui::button(tree, bar, state, id, title, width, 22.0, active);
    }
    sep(tree, "ProfilerBar::s2");
    gpu_ui::button(tree, bar, state, "ProfClearBtn", "Clear", 36.0, 22.0, false);
    sep(tree, "ProfilerBar::s3");
    gpu_ui::target_button(tree, bar, state, compact);
    gpu_ui::button(tree, bar, state, "ProfInspectFrameDbgBtn", "Capture Next", if compact { 77.0 } else { 92.0 }, 22.0, false);
    if single_pane {
        gpu_ui::button(tree, bar, state, "ProfCompactTimeline", if state.tools.gpu_profiler.compact_timeline { "Details" } else { "Timeline" }, 58.0, 22.0, false);
    }
}

fn narrow_toolbar(tree: &mut UiTree, bar: UiNodeId, state: &EditorState, width: f32, single_pane: bool) {
    // Keep the selector and its fallback message against the same edge, even in a detached 260 px panel.
    gpu_ui::target_button(tree, bar, state, true);
    let mut room = width - 8.0 - 74.0;
    let mut icon = |id: &str, label: &str, glyph, active, color| {
        if room < 24.0 { return; }
        let node = kit::icon_btn(tree, state, id, glyph, 22.0, 13.0, active, color);
        tree.get_mut(node).unwrap().accessible_label = Some(label.into());
        tree.add_child(bar, node);
        room -= 24.0;
    };
    let recording = state.frame_timing.profiler_recording;
    icon("ProfRecordBtn", if recording { "Pause recording" } else { "Record" }, if recording { ic::PAUSE } else { ic::CIRCLE }, recording, if recording { pk::ERR } else { pk::TEXT });
    if single_pane {
        let chart = state.tools.gpu_profiler.compact_timeline;
        icon("ProfCompactTimeline", if chart { "Details" } else { "Timeline" }, if chart { ic::LIST_TREE } else { ic::ACTIVITY }, false, pk::TEXT);
    }
    icon("ProfCurrentBtn", "Current", ic::LOCATE_FIXED, state.tools.prof_selected_frame_no.is_some(), pk::TEXT);
    icon("ProfInspectFrameDbgBtn", "Capture Next", ic::VIDEO, false, pk::TEXT);
    icon("ProfClearBtn", "Clear", ic::TRASH_2, false, pk::TEXT);
    if room >= 48.0 {
        gpu_ui::button(tree, bar, state, "ProfPrevFrameBtn", "◄", 22.0, 22.0, false);
        gpu_ui::button(tree, bar, state, "ProfNextFrameBtn", "►", 22.0, 22.0, false);
    }
}

fn spawn_legend_row(tree: &mut UiTree, id: &str, items: &[(&str, [f32; 4])]) -> UiNodeId {
    let row = tree.spawn(format!("{id}::leg"), WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, height: Some(14.0), gap: 6.0, pad: Some([8.0, 0.0, 6.0, 0.0]),
        align_items: Some(Align::Center), hit_test_transparent: true, flex_shrink: 0.0, ..Default::default()
    });
    for (idx, &(lbl, col)) in items.iter().enumerate() {
        let item = tree.spawn(format!("{id}::l{idx}"), WidgetKind::Panel, UiStyle {
            direction: FlexDir::Row, gap: 3.0, align_items: Some(Align::Center),
            hit_test_transparent: true, flex_shrink: 0.0, ..Default::default()
        });
        let sw = tree.spawn(format!("{id}::ls{idx}"), WidgetKind::Panel, UiStyle {
            width: Some(5.0), height: Some(5.0), corner_radius: 1.0, fill_color: col,
            hit_test_transparent: true, flex_shrink: 0.0, ..Default::default()
        });
        let tx = kit::text(tree, format!("{id}::lt{idx}"), lbl, 9.0, pk::MUTED, FontKind::Sans, None);
        tree.set_style(tx, UiStyle { height: Some(12.0), hit_test_transparent: true, ..tree.get(tx).unwrap().style });
        tree.add_child(item, sw);
        tree.add_child(item, tx);
        tree.add_child(row, item);
    }
    row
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
    let gap = if compact { 2.0 } else { 3.0 };
    let col = tree.spawn("ProfilerModules", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), gap,
        pad: Some([4.0, 4.0, 4.0, 4.0]), fill_color: pk::EDITOR, clip_children: true,
        flex_shrink: 0.0, ..Default::default()
    });
    let voices = crate::state::audio::host(app).map_or(0, |host| host.bus(app, crate::state::audio::Bus::Master).voices);
    let counters = sample.map(|s| s.counters);
    let metric = |value: Option<String>| value.unwrap_or_else(|| "—".into());
    let gpu_ready = matches!(state.tools.gpu_profiler.mode, gpu_ui::Mode::Hardware)
        && state.tools.gpu_profiler.selected(state.tools.prof_selected_frame_no)
            .is_some_and(|(_, frame)| matches!(frame, gpu_ui::Frame::Ready(_)));
    let gpu_mode_txt = match state.tools.gpu_profiler.mode {
        gpu_ui::Mode::Hardware => "Hardware",
        gpu_ui::Mode::Disabled => "Disabled",
        gpu_ui::Mode::Unsupported => "Unsupported",
        gpu_ui::Mode::Unknown => "No GPU data",
    };
    let view = &state.tools.gpu_profiler;
    let memory_on = view.memory_tab && !state.audio.profiler_open;
    let gpu_on = view.gpu_tab && !view.memory_tab && !state.audio.profiler_open;
    let cpu_on = !view.gpu_tab && !view.memory_tab && !state.audio.profiler_open;
    let mesh_bytes = if memory_on { view.memory_sample.map(|sample| sample.mesh_bytes) } else { counters.map(|counters| counters.mesh_bytes) };
    let render_sub = counters.map_or_else(|| "No scene data".into(), |c| format!("{} entities", c.entities));
    let audio_sub = if state.game_mute_audio { "Editor muted" } else { "Master bus" };
    let modules = [
        ("ProfMod_Cpu", cpu_on, true, stage_color(CpuStage::Update), "CPU Usage",
            metric(sample.map(|s| format!("{:.2} ms", s.total_ms))), String::new()),
        ("ProfMod_Gpu", gpu_on, true, pk::IC_CANVAS, "GPU Usage",
            gpu_ui::card_value(state), gpu_mode_txt.to_owned()),
        ("ProfMod_Render", false, false, hex(0xD49B42), "Rendering",
            metric(counters.map(|c| format!("{} draws", c.draw_items))), render_sub),
        ("ProfMod_Mem", memory_on, true, hex(0xD16B86), "Memory",
            metric(mesh_bytes.map(memory::bytes)), if memory_on { "Live tracked mesh" } else { "Frame mesh VRAM" }.into()),
        ("ProfMod_Phys", false, false, hex(0x63C29B), "Physics 3D",
            metric(counters.and_then(|c| c.rigid_bodies_3d).map(|n| format!("{n} bodies"))), "Active bodies".into()),
        ("ProfMod_Audio", state.audio.profiler_open, true, pk::IC_AUDIO, "Audio",
            format!("{voices} voices"), audio_sub.into()),
    ];

    let row_h = if compact { 22.0 } else { 38.0 };
    let visible = ((h - 8.0 + gap) / (row_h + gap)).floor().max(1.0) as usize;
    let limit = modules.len().saturating_sub(visible);
    state.tools.gpu_profiler.module_limit.set(limit);
    for (id, enabled, actionable, dot_col, name, val, sub) in modules.into_iter().skip(state.tools.gpu_profiler.module_scroll.min(limit)).take(visible) {
        let fill = if enabled { CARD_ACTIVE_BG } else if actionable && state.hovered == id { pk::HOVER } else { pk::SUB_BAR };
        let bar_col = if enabled { dot_col } else { with_alpha(dot_col, 0.78) };
        let kind = if actionable { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel };
        let card = tree.spawn(id, kind, UiStyle {
            direction: if compact { FlexDir::Row } else { FlexDir::Column },
            height: Some(row_h), gap: if compact { 4.0 } else { 2.0 },
            pad: if compact { Some([7.0, 0.0, 5.0, 0.0]) } else { Some([0.0, 3.0, 0.0, 2.0]) },
            align_items: if compact { Some(Align::Center) } else { None },
            corner_radius: 2.0, border_width: 1.0,
            border_color: if enabled { pk::SEL_BORDER } else { pk::LINE },
            fill_color: fill, clip_children: true, flex_shrink: 0.0, ..Default::default()
        });
        if id == "ProfMod_Mem" { tree.get_mut(card).unwrap().accessible_label = Some(name.into()); }
        let accent = tree.spawn(format!("{id}::bar"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([0.0, 0.0]), width: Some(3.0), height: Some(row_h),
            fill_color: bar_col, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(card, accent);
        if compact {
            let nl = kit::text_grow(tree, format!("{id}::n"), name, 10.0, if enabled { pk::WHITE } else { pk::HI }, FontKind::SansSemibold);
            tree.set_style(nl, UiStyle { hit_test_transparent: true, ..tree.get(nl).unwrap().style });
            let vl = module_value(tree, id, name, &val, if enabled { pk::HI } else { pk::TEXT }, w, compact);
            tree.add_child(card, nl);
            tree.add_child(card, vl);
            tree.add_child(col, card);
            continue;
        }
        let top = kit::row(tree, format!("{id}::t"), 16.0, 4.0, [8.0, 6.0]);
        tree.set_style(top, UiStyle { hit_test_transparent: true, ..tree.get(top).unwrap().style });
        let nl = kit::text_grow(tree, format!("{id}::n"), name, 11.0, if enabled { pk::WHITE } else { pk::HI }, FontKind::SansSemibold);
        tree.set_style(nl, UiStyle { hit_test_transparent: true, ..tree.get(nl).unwrap().style });
        let vl = module_value(tree, id, name, &val, if enabled { pk::HI } else { pk::TEXT }, w, compact);
        tree.add_child(top, nl);
        tree.add_child(top, vl);
        tree.add_child(card, top);
        let bot = match id {
            "ProfMod_Cpu" => spawn_legend_row(tree, id, &[
                ("Upd", stage_color(CpuStage::Update)), ("UI", stage_color(CpuStage::Ui)),
                ("View", stage_color(CpuStage::PrepareViews)), ("Sub", stage_color(CpuStage::EncodeSubmit)),
            ]),
            "ProfMod_Gpu" if gpu_ready => spawn_legend_row(tree, id, &[
                ("Shd", hex(0x986FD8)), ("Opq", hex(0x3F8CE0)), ("Post", hex(0x6E8EB8)), ("UI", hex(0x47B8B8)),
            ]),
            _ => tree.spawn(format!("{id}::sub"), WidgetKind::Label { text: sub, font_size: 9.5 }, UiStyle {
                height: Some(14.0), pad: Some([8.0, 0.0, 6.0, 0.0]), text_color: pk::MUTED,
                font: FontKind::Sans, ellipsis: true, hit_test_transparent: true, flex_shrink: 0.0, ..Default::default()
            }),
        };
        tree.add_child(card, bot);
        tree.add_child(col, card);
    }
    col
}

fn module_value(tree: &mut UiTree, id: &str, title: &str, text: &str, color: [f32; 4], sidebar_width: f32, compact: bool) -> UiNodeId {
    let (size, title_size, row_padding) = if compact { (9.5, 10.0, 12.0) } else { (10.5, 11.0, 14.0) };
    let width = module_time_exemplar(id, text).and_then(|exemplar| {
        let value_width = kit::measure(exemplar, size, FontKind::Mono) + 2.0;
        let title_width = kit::measure(title, title_size, FontKind::SansSemibold);
        // The sidebar's 8 px padding and 4 px title gap are common to both rows.
        (value_width + title_width <= sidebar_width - 8.0 - 4.0 - row_padding).then_some(value_width)
    });
    let node = kit::text(tree, format!("{id}::v"), text, size, color, FontKind::Mono, width);
    tree.set_style(node, UiStyle { flex_shrink: 0.0, hit_test_transparent: true,
        text_align: if width.is_some() { TextAlign::Right } else { TextAlign::Left },
        pad: width.map(|_| [0.0, 0.0, 2.0, 0.0]), ..tree.get(node).unwrap().style });
    node
}

fn module_time_exemplar(id: &str, text: &str) -> Option<&'static str> {
    let (number, decimals, exemplar) = match id {
        "ProfMod_Cpu" => (text, 2, "99.99 ms"),
        "ProfMod_Gpu" => {
            if let Some(number) = text.strip_prefix("Game ") { (number, 3, "Game 99.999 ms") }
            else { (text.strip_prefix("Scene ")?, 3, "Scene 99.999 ms") }
        }
        _ => return None,
    };
    let (whole, fraction) = number.strip_suffix(" ms")?.split_once('.')?;
    ((1..=2).contains(&whole.len()) && fraction.len() == decimals
        && whole.bytes().chain(fraction.bytes()).all(|digit| digit.is_ascii_digit())).then_some(exemplar)
}

fn build_call_tree_section(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    sample: Option<&ProfilerFrameSample>,
    w: f32,
    h: f32,
) {
    let sec = tree.spawn("ProfilerCallTree", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0,
        clip_children: true, flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(parent, sec);

    let Some(sample) = sample else {
        gpu_ui::rows(&state.tools.gpu_profiler, std::iter::empty(), 0);
        gpu_ui::label(tree, sec, "ProfCpuEmpty", "No recorded CPU frames", w, 22.0, pk::MUTED);
        return;
    };
    let notice = if sample.demo { "Demo data" } else { "Recorded redraw wall time · per-system timing and GC unavailable" };
    let mode = state.tools.prof_view;
    let hierarchy = mode == ProfilerViewMode::Hierarchy;
    let sub_h = if h >= 84.0 { 22.0 } else { 0.0 };

    if sub_h > 0.0 {
        let sub = kit::row(tree, "ProfTreeBar", sub_h - 1.0, 4.0, [6.0, 8.0]);
        tree.set_style(sub, UiStyle { fill_color: pk::EDITOR, ..tree.get(sub).unwrap().style });
        for (id, label, bw, active) in [
            ("ProfView_Hier", "Hierarchy", 68.0, mode == ProfilerViewMode::Hierarchy),
            ("ProfView_Timeline", "Timeline", 62.0, mode == ProfilerViewMode::Timeline),
            ("ProfView_Bars", "Phases", 58.0, mode == ProfilerViewMode::Flat),
        ] {
            gpu_ui::button(tree, sub, state, id, label, bw, 18.0, active);
        }
        let nlbl = kit::text_grow(tree, "ProfCpuScopeNotice", notice, 9.5, pk::MUTED, FontKind::Sans);
        tree.set_style(nlbl, UiStyle { text_align: TextAlign::Right, ellipsis: true, ..tree.get(nlbl).unwrap().style });
        tree.add_child(sub, nlbl);
        let info = kit::text(tree, "ProfTreeBar::info", &format!("Frame #{}", sample.frame_no), 10.0, pk::TEXT, FontKind::Mono, None);
        tree.add_child(sub, info);
        tree.add_child(sec, sub);
        let tline = kit::hline(tree, "ProfTreeBar::line");
        tree.add_child(sec, tline);
    } else {
        gpu_ui::label(tree, sec, "ProfCpuScopeNotice", notice, w, 18.0, pk::MUTED);
    }

    if mode == ProfilerViewMode::Timeline {
        timeline_view::build(tree, sec, state, sample, w, (h - sub_h).max(0.0));
        return;
    }

    let wide = w >= 540.0;
    let col_h = if sub_h > 0.0 { 20.0 } else { 22.0 };
    let header = kit::row(tree, "ProfColHdr", col_h, 4.0, [10.0, 10.0]);
    tree.set_style(header, UiStyle { fill_color: pk::ZEBRA, ..tree.get(header).unwrap().style });
    let title = kit::text_grow(tree, "ProfColHdr::ov", "Overview", 10.5, pk::MUTED, FontKind::SansSemibold);
    tree.add_child(header, title);
    let cols: &[(&str, &str, f32)] = if wide {
        &[("ProfCol_Pct", "Total", 58.0), ("ProfCol_SelfPct", "Self", 54.0), ("ProfCol_Calls", "Calls", 44.0),
          ("ProfCol_Time", "Time ms", 68.0), ("ProfCol_SelfTime", "Self ms", 68.0)]
    } else {
        &[("ProfCol_Pct", "Total", 70.0), ("ProfCol_Time", "Time ms", 72.0)]
    };
    for &(id, text, cw) in cols {
        let label = tree.spawn(id, WidgetKind::Label { text: text.into(), font_size: 10.5 }, UiStyle {
            width: Some(cw), height: Some(20.0), text_color: pk::MUTED, font: FontKind::SansSemibold,
            text_align: TextAlign::Right, flex_shrink: 0.0, ..Default::default()
        });
        tree.add_child(header, label);
    }
    tree.add_child(sec, header);

    let rows = cpu_rows(sample, hierarchy, &state.tools.prof_collapsed);
    let hdr_h = if sub_h > 0.0 { col_h } else { CPU_HEADER_H };
    let max_rows = ((h - hdr_h - sub_h).max(0.0) / CPU_ROW_H).floor() as usize;
    gpu_ui::rows(&state.tools.gpu_profiler, rows.iter().map(|row| format!("ProfScope_{}", row.id)), max_rows);
    let first = state.tools.gpu_profiler.cpu_scroll.min(rows.len().saturating_sub(max_rows));
    for (index, info) in rows.iter().enumerate().skip(first).take(max_rows) {
        let row_id = format!("ProfScope_{}", info.id);
        let fill = if state.tools.gpu_profiler.focus() == row_id { pk::SEL }
            else if state.hovered == row_id { pk::HOVER }
            else if index % 2 == 1 { pk::ZEBRA } else { pk::CLEAR };
        let row = tree.spawn(&row_id,
            if info.foldable { WidgetKind::Button { label: String::new(), hovered: false, pressed: false } } else { WidgetKind::Panel },
            UiStyle {
                direction: FlexDir::Row, width: Some(w), height: Some(CPU_ROW_H), gap: 4.0,
                pad: Some([10.0 + f32::from(info.depth) * 14.0, 0.0, 10.0, 0.0]),
                fill_color: fill, align_items: Some(Align::Center), flex_shrink: 0.0, ..Default::default()
            });
        let frac = if sample.total_ms > 0.0 { (info.elapsed / sample.total_ms).clamp(0.0, 1.0) } else { 0.0 };
        if frac > 0.005 {
            let meter = tree.spawn(format!("{row_id}::bar"), WidgetKind::Panel, UiStyle {
                absolute_pos: Some([0.0, CPU_ROW_H - 2.0]), width: Some((w * frac).max(2.0)), height: Some(2.0),
                fill_color: with_alpha(info.color, 0.45), hit_test_transparent: true, ..Default::default()
            });
            tree.add_child(row, meter);
        }
        if info.foldable {
            let collapsed = state.tools.prof_collapsed.contains(info.id);
            let icon = kit::icon(tree, format!("{row_id}::ch"), if collapsed { ic::CHEVRON_RIGHT } else { ic::CHEVRON_DOWN }, 11.0, pk::MUTED);
            tree.add_child(row, icon);
        }
        let dot = tree.spawn(format!("{row_id}::dot"), WidgetKind::Panel, UiStyle {
            width: Some(6.0), height: Some(6.0), corner_radius: 1.0, fill_color: info.color,
            hit_test_transparent: true, flex_shrink: 0.0, ..Default::default()
        });
        let label = if info.calls > 1 { format!("{} ×{}", info.name, info.calls) } else { info.name.to_owned() };
        let name = kit::text_grow(tree, format!("{row_id}::nm"), &label, 11.0, pk::HI, FontKind::Sans);
        tree.set_style(name, UiStyle { ellipsis: true, hit_test_transparent: true, ..tree.get(name).unwrap().style });
        tree.add_child(row, dot);
        tree.add_child(row, name);

        let pct = |v: f32| if sample.total_ms > 0.0 { format!("{:.1}%", 100.0 * v / sample.total_ms) } else { "—".into() };
        let cells: Vec<(&str, String, f32, [f32; 4])> = if wide {
            vec![
                ("c0", pct(info.elapsed), 58.0, info.color),
                ("c_self_pct", pct(info.self_ms), 54.0, pk::MUTED),
                ("c_calls", info.calls.to_string(), 44.0, pk::MUTED),
                ("c1", format!("{:.3}", info.elapsed), 68.0, pk::HI),
                ("c_self_ms", format!("{:.3}", info.self_ms), 68.0, pk::TEXT),
            ]
        } else {
            vec![("c0", pct(info.elapsed), 70.0, info.color), ("c1", format!("{:.3}", info.elapsed), 72.0, pk::HI)]
        };
        for (suffix, text, cw, tint) in cells {
            let cell = tree.spawn(format!("{row_id}::{suffix}"), WidgetKind::Label { text, font_size: 10.5 }, UiStyle {
                width: Some(cw), height: Some(20.0), text_color: tint, font: FontKind::Mono,
                text_align: TextAlign::Right, hit_test_transparent: true, flex_shrink: 0.0, ..Default::default()
            });
            tree.add_child(row, cell);
        }
        tree.add_child(sec, row);
    }
}

struct CpuRow { id: &'static str, name: &'static str, elapsed: f32, self_ms: f32, calls: u32, color: [f32; 4], depth: u8, foldable: bool }

fn cpu_rows(sample: &ProfilerFrameSample, hierarchy: bool, collapsed: &std::collections::HashSet<String>) -> Vec<CpuRow> {
    let mut rows = Vec::new();
    let stage_sum: f32 = sample.times.stages().map(|(_, ms)| ms).sum();
    if hierarchy {
        rows.push(CpuRow {
            id: "Redraw", name: "Editor redraw (main thread)", elapsed: sample.total_ms,
            self_ms: (sample.total_ms - stage_sum).max(0.0), calls: 1, color: pk::HI, depth: 0,
            foldable: sample.times.stages().next().is_some(),
        });
        if collapsed.contains("Redraw") { return rows; }
    }
    for (stage, elapsed) in sample.times.stages() {
        let id = stage.id();
        let color = stage_color(stage);
        let child_sum: f32 = Scope::ALL.into_iter()
            .filter(|scope| scope.info().parent_id() == id)
            .filter_map(|scope| sample.times.details.get(scope).map(|s| s.ms))
            .sum();
        let has_children = Scope::ALL.into_iter().any(|scope| {
            scope.info().parent_id() == id && sample.times.details.get(scope).is_some()
        });
        let foldable = hierarchy && has_children;
        rows.push(CpuRow {
            id, name: stage.name(), elapsed, self_ms: (elapsed - child_sum).max(0.0),
            calls: 1, color, depth: u8::from(hierarchy), foldable,
        });
        if foldable && !collapsed.contains(id) {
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
        let child_sum: f32 = Scope::ALL.into_iter()
            .filter(|child| child.info().parent == Some(scope))
            .filter_map(|child| details.get(child).map(|s| s.ms))
            .sum();
        let foldable = Scope::ALL.into_iter().any(|child| child.info().parent == Some(scope) && details.get(child).is_some());
        rows.push(CpuRow {
            id: info.id, name: info.name, elapsed: sample.ms, self_ms: (sample.ms - child_sum).max(0.0),
            calls: sample.calls, color, depth, foldable,
        });
        if foldable && !collapsed.contains(info.id) {
            append_scope_rows(rows, details, collapsed, info.id, color, depth + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool_state::{CpuStageTimes, frame_debugger_actions::Target};

    #[test]
    fn profiler_time_slots_keep_width_and_fit_the_sidebar() {
        let app = crate::build_editor_app(true);
        for w in [520.0, 700.0, 945.0] {
            for (target, target_name) in [(Target::Game, "Game"), (Target::Scene, "Scene")] {
                let slots = [6.36264, 17.16891].map(|ms| {
                    let mut state = EditorState::default();
                    state.tools.push_profiler_frame(ProfilerFrameSample::new(1, CpuStageTimes::first_stage(ms as f32), Default::default()));
                    state.tools.gpu_profiler.record(1, target, gpu_ui::Frame::Ready(gpu_ui::Ready { span_ms: Some(ms), ..Default::default() }));
                    let mut tree = UiTree::new();
                    let root = build_profiler_body(&mut tree, &app, &state, w, 237.0);
                    tree.set_root(root);
                    tree.compute_layout(w, 237.0);
                    [("ProfMod_Cpu", format!("{ms:.2} ms")), ("ProfMod_Gpu", format!("{target_name} {ms:.3} ms"))].map(|(id, expected)| {
                        let node = |suffix: &str| {
                            let name = format!("{id}::{suffix}");
                            tree.iter().find(|(_, node)| node.name == name).unwrap().1
                        };
                        let title = node("n");
                        let reading = node("v");
                        let WidgetKind::Label { text: title_text, font_size: title_size } = &title.kind else { panic!("expected title") };
                        let WidgetKind::Label { text, font_size } = &reading.kind else { panic!("expected reading") };
                        assert_eq!(text, &expected);
                        assert_eq!(reading.style.font, FontKind::Mono);
                        assert_eq!(*font_size, if w < 720.0 { 9.5 } else { 10.5 });
                        assert_eq!(reading.style.text_align, TextAlign::Right);
                        assert_eq!(reading.style.flex_shrink, 0.0);
                        assert_eq!(reading.style.padding_sides(), [0.0, 0.0, 2.0, 0.0]);
                        assert!(title.computed_rect.width >= kit::measure(title_text, *title_size, title.style.font), "{id} title at {w}");
                        assert!(reading.computed_rect.width - 2.0 >= kit::measure(text, *font_size, FontKind::Mono), "{expected} at {w}");
                        reading.style.width
                    })
                });
                assert_eq!(slots[0], slots[1], "{target_name} at {w}");
            }
        }
    }

    #[test]
    fn profiler_time_slots_keep_natural_width_for_fallbacks() {
        let mut tree = UiTree::new();
        for (id, title, text, width) in [
            ("ProfMod_Cpu", "CPU Usage", "100.00 ms", 168.0),
            ("ProfMod_Gpu", "GPU Usage", "Scene 100.000 ms", 168.0),
            ("ProfMod_Gpu", "GPU Usage", "Game Pending", 168.0),
            ("ProfMod_Gpu", "GPU Usage", "Scene <0.001 ms", 168.0),
            ("ProfMod_Gpu", "GPU Usage", "Scene 6.363 ms", 45.0),
        ] {
            let node = module_value(&mut tree, id, title, text, pk::TEXT, width, true);
            let node = tree.get(node).unwrap();
            assert_eq!(node.style.width, Some(kit::measure(text, 9.5, FontKind::Mono) + 2.0));
            assert_eq!(node.style.text_align, TextAlign::Left);
            assert_eq!(node.style.padding_sides(), [0.0; 4]);
        }
    }
}
