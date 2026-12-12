//! CPU call tree, module cards and shared CPU/GPU Profiler dock.

use crate::gpu_profiler_ui as gpu_ui;
use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::{pk, with_alpha};
use crate::tool_state::{ProfileCallRow, ProfilerFrameSample, ProfilerSortCol, ProfilerViewMode};
use me_app::App;
use me_physics::PhysicsWorld3D;
use me_render::ExtractedScene;
use me_ui::icons::lucide as ic;
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 28.0;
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
    let selected = state.tools.prof_selected_frame_no;
    let sample = selected.and_then(|no| state.tools.prof_frames.iter().find(|frame| frame.frame_no == no))
        .or_else(|| state.tools.prof_frames.back()).unwrap_or(&fallback);
    let compact = w < 720.0 || h < 250.0;
    let bar = kit::row(tree, "ProfilerBar", BAR_H, 4.0, [4.0, 4.0]);
    let fps = state.profiler_target_fps.max(1.0);
    let budget_ms = 1000.0 / fps;
    for (id, title, width, active) in [
        ("ProfRecordBtn", if state.profiler_recording { "● Record" } else { "Paused" }, 58.0, state.profiler_recording),
        ("ProfPrevFrameBtn", "◄", 22.0, false),
        ("ProfNextFrameBtn", "►", 22.0, false),
        ("ProfCurrentBtn", "Current", 51.0, selected.is_some()),
        ("ProfClearBtn", "Clear", 36.0, false),
    ] { gpu_ui::button(tree, bar, state, id, title, width, 22.0, active); }
    gpu_ui::toolbar(tree, bar, state, compact);
    let single_pane = h < 160.0;
    if single_pane {
        gpu_ui::button(tree, bar, state, "ProfCompactTimeline", if state.tools.gpu_profiler.compact_timeline { "Details" } else { "Timeline" }, 58.0, 22.0, false);
    }
    if w >= 510.0 && !single_pane {
        gpu_ui::button(tree, bar, state, "ProfDeepToggle", if compact { "Deep" } else { "Deep Profile" }, if compact { 38.0 } else { 74.0 }, 22.0, state.tools.prof_deep);
        gpu_ui::button(tree, bar, state, "ProfTargetBtn", &format!("{fps:.0} FPS"), 54.0, 22.0, false);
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
    let left_w = if w < 520.0 || h < 160.0 { 0.0 } else if compact { 168.0 } else { MOD_W };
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
    } else if compact { 64.0 } else { (content_h * 0.42).clamp(64.0, 165.0) };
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
    s: &ProfilerFrameSample,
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
    let modules = [
        ("ProfMod_Cpu", state.tools.prof_mod_cpu, CAT_SCRIPT, "CPU Usage", format!("{:.2} ms", s.total_ms)),
        ("ProfMod_Render", state.tools.prof_mod_render, CAT_RENDER, "Rendering", format!("{} dc · {}t", s.draw_calls, s.triangles)),
        ("ProfMod_Mem", state.tools.prof_mod_mem, CAT_UI, "VRAM / Pool", format!("{:.1} MB", s.vram_kb / 1024.0 + 4.2)),
        ("ProfMod_Phys", state.tools.prof_mod_phys, CAT_PHYS, "Physics 3D", format!("{} RB · {:.2}ms", s.rb_count, s.physics_ms)),
        ("ProfMod_Gpu", state.tools.gpu_profiler.gpu_tab, CAT_RENDER, "GPU Usage", gpu_ui::card_value(state)),
        ("ProfMod_Audio", state.audio.profiler_open, pk::IC_AUDIO, "Audio Mixer", if state.game_mute_audio { format!("Editor Muted · {voices} voices active") } else { format!("{voices} voices active") }),
    ];

    let row_h = if compact { 22.0 } else { 36.0 };
    let visible = ((h - 4.0) / (row_h + 2.0)).floor().max(1.0) as usize;
    let limit = modules.len().saturating_sub(visible);
    state.tools.gpu_profiler.module_limit.set(limit);
    for (id, enabled, dot_col, name, metric) in modules.into_iter().skip(state.tools.gpu_profiler.module_scroll.min(limit)).take(visible) {
        if compact {
            gpu_ui::button(tree, col, state, id, &format!("● {name}  {metric}"), w - 8.0, row_h, enabled);
            continue;
        }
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
    let sub_h = if h >= 88.0 { 24.0 } else { 0.0 };
    if sub_h > 0.0 {
        let sub = kit::row(tree, "ProfTreeBar", sub_h, 6.0, [10.0, 10.0]);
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
            &format!("#{} · Draws {} · Tris {} · Entities {}", sample.frame_no, sample.draw_calls, sample.triangles, sample.entities),
            10.5,
            pk::MUTED,
            FontKind::Mono,
            None,
        );
        tree.add_child(sub, info);
        tree.add_child(sec, sub);
        let sl1 = kit::hline(tree, "ProfTreeBar::l");
        tree.add_child(sec, sl1);
    }

    // Column Header Row
    let narrow = w < 570.0;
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
        if narrow && matches!(id, "ProfCol_SelfPct" | "ProfCol_Gc") { continue; }
        if w < 400.0 && matches!(id, "ProfSort_Calls" | "ProfSort_Self") { continue; }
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

    let list_h = (h - 23.0 - if sub_h > 0.0 { sub_h + 1.0 } else { 0.0 }).max(0.0);
    let max_rows = (list_h / 22.0).floor() as usize;
    let tot_denom = sample.total_ms.max(0.01);

    gpu_ui::rows(&state.tools.gpu_profiler, rows.iter().map(|row| format!("ProfScope_{}", row.id)), max_rows);
    let first = state.tools.gpu_profiler.cpu_scroll.min(rows.len().saturating_sub(max_rows));
    for (ri, r) in rows.into_iter().enumerate().skip(first).take(max_rows) {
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
            if narrow && matches!(ci, 1 | 3) { continue; }
            if w < 400.0 && matches!(ci, 2 | 5) { continue; }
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
