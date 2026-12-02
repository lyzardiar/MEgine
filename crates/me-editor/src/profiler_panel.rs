//! Unity-aligned Profiler Window (Phase 2 Deep Alignment):
//! - Toolbar: `🔴 Record`, `◄` / `►` Frame Step, `Current` Live Resume, `Clear`, `Deep Profile`, `60/120 FPS` Budget, Frozen Frame Badge
//! - Left Profiler Modules list: toggleable `CPU Usage`, `Rendering`, `Memory / VRAM`, `Physics 3D`, `Audio`
//! - Top-Right Multi-Category Stacked Frame Chart (`Render`, `Scripts`, `Physics`, `Anim`, `UI`) — click any frame bar to FREEZE & inspect!
//! - Bottom-Right `Hierarchy | Timeline` Call Tree Table (`Overview`, `Total %`, `Self %`, `Calls`, `GC Alloc`, `Time ms`, `Self ms`) with sortable columns & expandable scopes.

use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::{pk, with_alpha};
use crate::tool_state::{ProfileCallRow, ProfilerFrameSample, ProfilerSortCol, ProfilerViewMode};
use me_app::App;
use me_physics::PhysicsWorld3D;
use me_render::ExtractedScene;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 30.0;
const MOD_W: f32 = 224.0;

const CAT_RENDER: [f32; 4] = [0.22, 0.74, 0.97, 1.0];
const CAT_SCRIPT: [f32; 4] = [0.18, 0.82, 0.46, 1.0];
const CAT_PHYS: [f32; 4] = [0.96, 0.62, 0.07, 1.0];
const CAT_ANIM: [f32; 4] = [0.68, 0.36, 0.96, 1.0];
const CAT_UI: [f32; 4] = [0.93, 0.30, 0.60, 1.0];

fn cat_color(cat: u8) -> [f32; 4] {
    match cat {
        1 => CAT_RENDER,
        2 => CAT_SCRIPT,
        3 => CAT_PHYS,
        4 => CAT_ANIM,
        5 => CAT_UI,
        _ => pk::HI,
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

    let fallback = build_fallback_sample(app, state);
    let total_samples = state.tools.prof_frames.len();
    let sel_idx = state
        .tools
        .prof_selected_frame
        .filter(|&i| i < total_samples)
        .or_else(|| total_samples.checked_sub(1));
    let active_sample: &ProfilerFrameSample = sel_idx
        .and_then(|i| state.tools.prof_frames.get(i))
        .unwrap_or(&fallback);
    let is_frozen = state.tools.prof_selected_frame.is_some();

    // 1. Unity Profiler Toolbar
    let bar = kit::row(tree, "ProfilerBar", BAR_H, 5.0, [8.0, 8.0]);
    let rec = kit::text_btn(
        tree,
        state,
        "ProfRecordBtn",
        Some(ic::CIRCLE),
        if state.profiler_recording { "Record" } else { "Paused" },
        false,
        22.0,
        true,
        state.profiler_recording,
        if state.profiler_recording { pk::ERR } else { pk::MUTED },
    );
    let prev_b = kit::icon_btn(tree, state, "ProfPrevFrameBtn", ic::ARROW_LEFT, 22.0, 12.5, false, pk::TEXT);
    let next_b = kit::icon_btn(tree, state, "ProfNextFrameBtn", ic::ARROW_RIGHT, 22.0, 12.5, false, pk::TEXT);
    let cur_b = kit::text_btn(
        tree,
        state,
        "ProfCurrentBtn",
        None,
        "Current",
        false,
        22.0,
        true,
        !is_frozen,
        if !is_frozen { pk::INFO } else { pk::TEXT },
    );
    let deep_b = kit::text_btn(
        tree,
        state,
        "ProfDeepToggle",
        None,
        "Deep Profile",
        false,
        22.0,
        true,
        state.tools.prof_deep,
        if state.tools.prof_deep { pk::PINK } else { pk::MUTED },
    );
    let clr_b = kit::text_btn(tree, state, "ProfClearBtn", Some(ic::TRASH_2), "Clear", false, 22.0, true, false, pk::TEXT);
    let budget_ms = 1000.0 / state.profiler_target_fps.max(1.0);
    let tgt_b = kit::text_btn(
        tree,
        state,
        "ProfTargetBtn",
        Some(ic::ACTIVITY),
        &format!("{:.0} FPS ({budget_ms:.1}ms)", state.profiler_target_fps),
        false,
        22.0,
        true,
        false,
        pk::HI,
    );
    for n in [rec, prev_b, next_b, cur_b, deep_b, clr_b, tgt_b] {
        tree.add_child(bar, n);
    }

    let sp = kit::spacer(tree, "ProfilerBar::sp");
    tree.add_child(bar, sp);

    let frame_tag = if is_frozen {
        format!("FROZEN Frame #{}  ·  {:.2} ms", active_sample.frame_no, active_sample.total_ms)
    } else {
        let fps = (1000.0 / active_sample.total_ms.max(0.05)).min(9999.0);
        format!("LIVE #{:<4} · {:.0} FPS · {:.2} ms", active_sample.frame_no, fps, active_sample.total_ms)
    };
    let badge = kit::text(
        tree,
        "ProfilerBar::status",
        &frame_tag,
        11.0,
        if is_frozen { pk::WARN } else { pk::OK },
        FontKind::Mono,
        None,
    );
    tree.add_child(bar, badge);
    tree.add_child(root, bar);
    let bl = kit::hline(tree, "ProfilerBar::line");
    tree.add_child(root, bl);

    // 2. Main Split: Left Profiler Modules | Right (Stacked Frame Chart + Call Tree Table)
    let content_h = (h - BAR_H - 1.0).max(80.0);
    let show_left = w >= 520.0;
    let left_w = if show_left { MOD_W } else { 0.0 };
    let split = tree.spawn(
        "ProfilerSplit",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Row, width: Some(w), height: Some(content_h), flex_shrink: 0.0, ..Default::default() },
    );

    if show_left {
        let mods = build_modules_sidebar(tree, app, state, active_sample, left_w, content_h);
        tree.add_child(split, mods);
        let vs = tree.spawn(
            "ProfilerSplit::v",
            WidgetKind::Panel,
            UiStyle { width: Some(1.0), height: Some(content_h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() },
        );
        tree.add_child(split, vs);
    }

    let right_w = (w - if show_left { left_w + 1.0 } else { 0.0 }).max(180.0);
    let right = tree.spawn(
        "ProfilerRight",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(right_w), height: Some(content_h), clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    let show_table = content_h >= 190.0;
    let chart_h = if show_table { (content_h * 0.42).clamp(86.0, 165.0) } else { content_h };
    if state.audio.profiler_open {
        crate::state::audio::ui::profiler(tree, app, state, right, right_w);
    } else { build_stacked_chart(tree, right, state, sel_idx, budget_ms, right_w, chart_h); }

    if show_table && !state.audio.profiler_open {
        let ml = kit::hline(tree, "ProfilerRight::midline");
        tree.add_child(right, ml);
        let table_h = (content_h - chart_h - 1.0).max(76.0);
        build_call_tree_section(tree, right, state, active_sample, right_w, table_h);
    }

    tree.add_child(split, right);
    tree.add_child(root, split);
    root
}

fn build_modules_sidebar(
    tree: &mut UiTree,
    app: &App,
    state: &EditorState,
    s: &ProfilerFrameSample,
    w: f32,
    h: f32,
) -> UiNodeId {
    let col = tree.spawn(
        "ProfilerModules",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 4.0,
            pad: Some([10.0, 8.0, 10.0, 8.0]),
            fill_color: pk::SIDE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let hdr = kit::text(tree, "ProfMod::hdr", "PROFILER MODULES", 10.0, pk::MUTED, FontKind::SansSemibold, None);
    tree.add_child(col, hdr);

    let voices = crate::state::audio::host(app).map_or(0, |host| host.bus(app, crate::state::audio::Bus::Master).voices);
    let modules = [
        ("ProfMod_Cpu", state.tools.prof_mod_cpu, CAT_SCRIPT, "CPU Usage", format!("{:.2} ms", s.total_ms)),
        ("ProfMod_Render", state.tools.prof_mod_render, CAT_RENDER, "Rendering", format!("{} dc · {}t", s.draw_calls, s.triangles)),
        ("ProfMod_Mem", state.tools.prof_mod_mem, CAT_UI, "VRAM / Pool", format!("{:.1} MB", s.vram_kb / 1024.0 + 4.2)),
        ("ProfMod_Phys", state.tools.prof_mod_phys, CAT_PHYS, "Physics 3D", format!("{} RB · {:.2}ms", s.rb_count, s.physics_ms)),
        ("ProfMod_Anim", true, CAT_ANIM, "Animation", format!("{} Ent · {:.2}ms", s.entities, s.anim_ms)),
        ("ProfMod_Audio", state.audio.profiler_open, pk::IC_AUDIO, "Audio Mixer", if state.game_mute_audio { format!("Editor Muted · {voices} voices active") } else { format!("{voices} voices active") }),
    ];

    for (id, enabled, dot_col, name, metric) in modules {
        let r = tree.spawn(
            id,
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Column,
                height: Some(36.0),
                gap: 2.0,
                pad: Some([8.0, 4.0, 8.0, 4.0]),
                corner_radius: 4.0,
                border_width: 1.0,
                border_color: if enabled { with_alpha(dot_col, 0.45) } else { pk::LINE },
                fill_color: if state.hovered == id { pk::HOVER } else if enabled { pk::ZEBRA } else { pk::CLEAR },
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

fn build_stacked_chart(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    sel_idx: Option<usize>,
    budget_ms: f32,
    w: f32,
    h: f32,
) {
    let wrap = tree.spawn(
        "ProfilerChartPane",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 4.0,
            pad: Some([10.0, 5.0, 10.0, 5.0]),
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let hdr = kit::row(tree, "ProfilerChart::hdr", 16.0, 8.0, [0.0, 0.0]);
    let title = kit::text(
        tree,
        "ProfilerChart::title",
        "CPU Usage Stacked Timeline (Click any frame bar to freeze & inspect)",
        10.5,
        pk::HI,
        FontKind::SansSemibold,
        None,
    );
    tree.add_child(hdr, title);
    let hsp = kit::spacer(tree, "ProfilerChart::sp");
    tree.add_child(hdr, hsp);
    for (i, (col, lbl)) in [
        (CAT_RENDER, "Render"),
        (CAT_SCRIPT, "Scripts"),
        (CAT_PHYS, "Physics"),
        (CAT_ANIM, "Anim"),
        (CAT_UI, "UI"),
    ]
    .iter()
    .enumerate()
    {
        let dot = tree.spawn(
            format!("ProfLeg_{i}::d"),
            WidgetKind::Panel,
            UiStyle { width: Some(7.0), height: Some(7.0), corner_radius: 3.5, fill_color: *col, flex_shrink: 0.0, ..Default::default() },
        );
        let t = kit::text(tree, format!("ProfLeg_{i}::l"), lbl, 10.0, pk::MUTED, FontKind::Sans, None);
        tree.add_child(hdr, dot);
        tree.add_child(hdr, t);
    }
    tree.add_child(wrap, hdr);

    let plot_w = (w - 20.0).max(80.0);
    let plot_h = (h - 30.0).max(36.0);
    let plot = tree.spawn(
        "ProfilerChartPlot",
        WidgetKind::Panel,
        UiStyle {
            width: Some(plot_w),
            height: Some(plot_h),
            corner_radius: 4.0,
            border_width: 1.0,
            border_color: pk::LINE,
            fill_color: pk::TITLE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let peak_ms = state.tools.prof_frames.iter().map(|f| f.total_ms).fold(4.0f32, f32::max);
    let max_scale = (budget_ms * 1.25).max(peak_ms * 1.15).max(6.0);
    let usable_h = (plot_h - 10.0).max(20.0);
    let ref_y = (plot_h - (budget_ms / max_scale).clamp(0.05, 0.95) * usable_h - 4.0).clamp(3.0, plot_h - 4.0);
    let ref_line = tree.spawn(
        "ProfilerChart::ref",
        WidgetKind::Panel,
        UiStyle { width: Some(plot_w), height: Some(1.0), fill_color: with_alpha(pk::PINK, 0.55), absolute_pos: Some([0.0, ref_y]), ..Default::default() },
    );
    tree.add_child(plot, ref_line);

    let frames = &state.tools.prof_frames;
    if !frames.is_empty() {
        let slots = crate::tool_state::MAX_PROFILER_FRAMES.max(frames.len());
        let slot_w = ((plot_w - 8.0) / slots as f32).max(2.0);
        let bar_w = (slot_w - 1.5).max(2.0);
        let offset = slots.saturating_sub(frames.len());

        for (i, f) in frames.iter().enumerate() {
            let bx = 4.0 + (offset + i) as f32 * slot_w;
            let selected = sel_idx == Some(i);
            // Interactive full-height hit column so even short fast frames are effortless to click!
            let hit = tree.spawn(
                format!("ProfBar_{i}"),
                WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
                UiStyle {
                    width: Some(slot_w),
                    height: Some(plot_h),
                    padding: 0.0,
                    corner_radius: 0.0,
                    fill_color: if selected { with_alpha(pk::WHITE, 0.12) } else if state.hovered == format!("ProfBar_{i}") { with_alpha(pk::WHITE, 0.05) } else { pk::CLEAR },
                    absolute_pos: Some([bx, 0.0]),
                    ..Default::default()
                },
            );
            let mut cur_bottom = plot_h - 3.0;
            for (seg_idx, (ms, col)) in [
                (f.render_ms, CAT_RENDER),
                (f.scripts_ms, CAT_SCRIPT),
                (f.physics_ms, CAT_PHYS),
                (f.anim_ms, CAT_ANIM),
                (f.ui_ms, CAT_UI),
            ]
            .into_iter()
            .enumerate()
            {
                let sh = ((ms / max_scale) * usable_h).max(1.2);
                cur_bottom -= sh;
                let seg = tree.spawn(
                    format!("ProfBar_{i}::s{seg_idx}"),
                    WidgetKind::Panel,
                    UiStyle {
                        width: Some(bar_w),
                        height: Some(sh + 0.4),
                        padding: 0.0,
                        corner_radius: 0.0,
                        fill_color: col,
                        absolute_pos: Some([0.5, cur_bottom.max(1.0)]),
                        ..Default::default()
                    },
                );
                tree.add_child(hit, seg);
            }
            if selected {
                let cur = tree.spawn(
                    format!("ProfBar_{i}::cur"),
                    WidgetKind::Panel,
                    UiStyle { width: Some(1.5), height: Some(plot_h), padding: 0.0, corner_radius: 0.0, fill_color: pk::WHITE, absolute_pos: Some([bar_w * 0.5, 0.0]), ..Default::default() },
                );
                tree.add_child(hit, cur);
            }
            tree.add_child(plot, hit);
        }
    }
    tree.add_child(wrap, plot);
    tree.add_child(parent, wrap);
}

fn build_call_tree_section(
    tree: &mut UiTree,
    parent: UiNodeId,
    state: &EditorState,
    sample: &ProfilerFrameSample,
    w: f32,
    h: f32,
) {
    let sec = tree.spawn(
        "ProfilerCallTree",
        WidgetKind::Panel,
        UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() },
    );

    // Sub-toolbar (`Hierarchy | Timeline` + Sort indicator)
    let sub = kit::row(tree, "ProfTreeBar", 24.0, 6.0, [10.0, 10.0]);
    tree.set_style(sub, UiStyle { fill_color: pk::SIDE, ..tree.get(sub).unwrap().style });
    for (id, lbl, mode) in [
        ("ProfView_Hier", "Hierarchy", ProfilerViewMode::Hierarchy),
        ("ProfView_Bars", "Timeline Breakdown", ProfilerViewMode::TimelineBars),
    ] {
        let act = state.tools.prof_view == mode;
        let b = kit::text_btn(tree, state, id, None, lbl, false, 19.0, true, act, if act { pk::PINK } else { pk::MUTED });
        tree.add_child(sub, b);
    }
    let ssp = kit::spacer(tree, "ProfTreeBar::sp");
    tree.add_child(sub, ssp);
    let info = kit::text(
        tree,
        "ProfTreeBar::info",
        &format!("Draws: {}  ·  Tris: {}  ·  Entities: {}", sample.draw_calls, sample.triangles, sample.entities),
        10.5,
        pk::MUTED,
        FontKind::Mono,
        None,
    );
    tree.add_child(sub, info);
    tree.add_child(sec, sub);
    let sl1 = kit::hline(tree, "ProfTreeBar::l");
    tree.add_child(sec, sl1);

    // Column Header Row
    let col_hdr = kit::row(tree, "ProfColHdr", 22.0, 4.0, [10.0, 10.0]);
    tree.set_style(col_hdr, UiStyle { fill_color: pk::TITLE, ..tree.get(col_hdr).unwrap().style });
    let ov_h = kit::text_grow(tree, "ProfColHdr::ov", "Overview (Scope)", 10.5, pk::MUTED, FontKind::SansSemibold);
    tree.add_child(col_hdr, ov_h);

    for (id, title, col_kind, cw) in [
        ("ProfSort_Total", "Total %", Some(ProfilerSortCol::TotalPct), 72.0),
        ("ProfCol_SelfPct", "Self %", None, 64.0),
        ("ProfSort_Calls", "Calls", Some(ProfilerSortCol::Calls), 56.0),
        ("ProfCol_Gc", "GC Alloc", None, 64.0),
        ("ProfCol_Time", "Time ms", None, 68.0),
        ("ProfSort_Self", "Self ms", Some(ProfilerSortCol::SelfMs), 68.0),
    ] {
        let active = col_kind.is_some_and(|c| c == state.tools.prof_sort);
        let label = if active { format!("{title} ▼") } else { title.into() };
        let cell = tree.spawn(
            id,
            WidgetKind::Button { label, hovered: false, pressed: false },
            UiStyle {
                width: Some(cw),
                height: Some(20.0),
                fill_color: if state.hovered == id && col_kind.is_some() { pk::HOVER } else { pk::CLEAR },
                text_color: if active { pk::PINK } else { pk::MUTED },
                font: FontKind::SansSemibold,
                font_size: 10.5,
                text_align: TextAlign::Right,
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        tree.add_child(col_hdr, cell);
    }
    tree.add_child(sec, col_hdr);
    let sl2 = kit::hline(tree, "ProfColHdr::l");
    tree.add_child(sec, sl2);

    let mut rows: Vec<&ProfileCallRow> = sample
        .call_tree
        .iter()
        .filter(|r| r.parent_id.is_none_or(|pid| !state.tools.prof_collapsed.contains(pid)))
        .collect();
    if state.tools.prof_sort != ProfilerSortCol::TotalPct || state.tools.prof_view == ProfilerViewMode::TimelineBars {
        rows.sort_by(|a, b| match state.tools.prof_sort {
            ProfilerSortCol::TotalPct => b.total_ms.partial_cmp(&a.total_ms).unwrap_or(std::cmp::Ordering::Equal),
            ProfilerSortCol::SelfMs => b.self_ms.partial_cmp(&a.self_ms).unwrap_or(std::cmp::Ordering::Equal),
            ProfilerSortCol::Calls => b.calls.cmp(&a.calls),
        });
    }

    let list_h = (h - 48.0).max(32.0);
    let max_rows = ((list_h / 22.0).floor() as usize).max(2);
    let tot_denom = sample.total_ms.max(0.01);

    for (ri, r) in rows.into_iter().take(max_rows).enumerate() {
        let row_id = format!("ProfScope_{}", r.id);
        let has_children = sample.call_tree.iter().any(|c| c.parent_id == Some(r.id));
        let collapsed = state.tools.prof_collapsed.contains(r.id);
        let indent = if state.tools.prof_view == ProfilerViewMode::Hierarchy { r.depth as f32 * 14.0 } else { 0.0 };
        let pct = ((r.total_ms / tot_denom) * 100.0).clamp(0.0, 100.0);
        let self_pct = ((r.self_ms / tot_denom) * 100.0).clamp(0.0, 100.0);

        let tr = tree.spawn(
            row_id.clone(),
            WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
            UiStyle {
                direction: FlexDir::Row,
                width: Some(w),
                height: Some(22.0),
                gap: 4.0,
                pad: Some([10.0 + indent, 0.0, 10.0, 0.0]),
                fill_color: if state.hovered == row_id { pk::HOVER } else if ri % 2 == 1 { pk::ZEBRA } else { pk::CLEAR },
                align_items: Some(Align::Center),
                flex_shrink: 0.0,
                ..Default::default()
            },
        );
        if has_children && state.tools.prof_view == ProfilerViewMode::Hierarchy {
            let ch = kit::icon(
                tree,
                format!("{row_id}::ch"),
                if collapsed { ic::CHEVRON_RIGHT } else { ic::CHEVRON_DOWN },
                11.0,
                pk::MUTED,
            );
            tree.add_child(tr, ch);
        }
        let dot = tree.spawn(
            format!("{row_id}::dot"),
            WidgetKind::Panel,
            UiStyle { width: Some(7.0), height: Some(7.0), corner_radius: 3.5, fill_color: cat_color(r.category), flex_shrink: 0.0, ..Default::default() },
        );
        let nm = kit::text_grow(tree, format!("{row_id}::nm"), r.name, 11.0, pk::HI, FontKind::Sans);
        tree.add_child(tr, dot);
        tree.add_child(tr, nm);

        for (ci, (txt, cw, col)) in [
            (format!("{pct:.1}%"), 72.0, cat_color(r.category)),
            (format!("{self_pct:.1}%"), 64.0, pk::TEXT),
            (format!("{}", r.calls), 56.0, pk::TEXT),
            (format!("{:.1} KB", r.gc_kb), 64.0, pk::MUTED),
            (format!("{:.3}", r.total_ms), 68.0, pk::HI),
            (format!("{:.3}", r.self_ms), 68.0, pk::INFO),
        ]
        .into_iter()
        .enumerate()
        {
            let c = tree.spawn(
                format!("{row_id}::c{ci}"),
                WidgetKind::Label { text: txt, font_size: 10.5 },
                UiStyle { width: Some(cw), height: Some(20.0), text_color: col, font: FontKind::Mono, text_align: TextAlign::Right, flex_shrink: 0.0, ..Default::default() },
            );
            tree.add_child(tr, c);
        }
        tree.add_child(sec, tr);
    }
    tree.add_child(parent, sec);
}

fn build_fallback_sample(app: &App, state: &EditorState) -> ProfilerFrameSample {
    let scene = app.world.resource::<ExtractedScene>();
    let rb = app.world.get_resource::<PhysicsWorld3D>().map(|p| p.rigid_body_set.len() as u32).unwrap_or(0);
    let tris: u32 = scene
        .draws
        .iter()
        .filter_map(|d| state.mesh_registry_snapshot.iter().find(|m| m.mesh_id == d.mesh_id))
        .map(|m| m.triangle_count)
        .sum();
    let vram_kb: f32 = state.mesh_registry_snapshot.iter().map(|m| m.vram_bytes as f32 / 1024.0).sum();
    let cur = state.frame_ms_history.back().copied().unwrap_or(state.render_cpu_ms.max(1.25));
    ProfilerFrameSample::from_live(
        state.tools.prof_frame_counter,
        cur,
        (cur * 0.22).max(0.12),
        scene.draws.len() as u32,
        tris,
        vram_kb,
        app.world.entities().len(),
        rb,
        state.is_playing,
    )
}
