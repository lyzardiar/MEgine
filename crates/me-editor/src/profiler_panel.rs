//! Unity-aligned Profiler panel (`BottomTab::Profiler`):
//! - Toolbar: Record toggle, Clear, Target FPS budget (60 / 120 FPS), live FPS + CPU ms + GPU label
//! - Left KPI summary: real ECS entity count, Render draws & point lights, Rapier 3D bodies/colliders, Audio state
//! - Right Frame-Time Bar Chart plotting `state.frame_ms_history` against the target budget line.

use crate::kit;
use crate::state::EditorState;
use crate::theme_ext::{pk, with_alpha};
use me_app::App;
use me_physics::PhysicsWorld3D;
use me_render::ExtractedScene;
use me_ui::icons::lucide as ic;
use me_ui::{FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const BAR_H: f32 = 30.0;
const LEFT_W: f32 = 240.0;

pub fn build_profiler_body(tree: &mut UiTree, app: &App, state: &EditorState, w: f32, h: f32) -> UiNodeId {
    let root = tree.spawn(
        "ProfilerBody",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(w),
            height: Some(h),
            gap: 0.0,
            corner_radius: 0.0,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    // Toolbar
    let bar = kit::row(tree, "ProfilerBar", BAR_H, 6.0, [10.0, 10.0]);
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
    tree.add_child(bar, rec);
    let clr = kit::text_btn(tree, state, "ProfClearBtn", Some(ic::TRASH_2), "Clear", false, 22.0, true, false, pk::TEXT);
    tree.add_child(bar, clr);
    let budget_ms = 1000.0 / state.profiler_target_fps.max(1.0);
    let target_lbl = format!("Target {:.0} FPS ({:.1} ms)", state.profiler_target_fps, budget_ms);
    let tgt = kit::text_btn(tree, state, "ProfTargetBtn", Some(ic::ACTIVITY), &target_lbl, false, 22.0, true, false, pk::HI);
    tree.add_child(bar, tgt);

    let sp = kit::spacer(tree, "ProfilerBar::sp");
    tree.add_child(bar, sp);

    let cur_ms = state.frame_ms_history.back().copied().unwrap_or(state.render_cpu_ms);
    let avg_ms = if state.frame_ms_history.is_empty() {
        cur_ms
    } else {
        state.frame_ms_history.iter().sum::<f32>() / state.frame_ms_history.len() as f32
    };
    let peak_ms = state.frame_ms_history.iter().copied().fold(0.0f32, f32::max);
    let fps = if state.fps_ewma > 0.5 {
        state.fps_ewma
    } else if avg_ms > 0.01 {
        1000.0 / avg_ms
    } else {
        0.0
    };
    let summary = format!("{:.0} FPS  ·  Cur {:.2} ms  ·  Avg {:.2} ms  ·  Peak {:.2} ms", fps, cur_ms, avg_ms, peak_ms);
    let sum_lbl = kit::text(tree, "ProfilerBar::sum", &summary, 11.5, pk::TEXT, FontKind::Mono, None);
    tree.add_child(bar, sum_lbl);
    tree.add_child(root, bar);
    let l = kit::hline(tree, "ProfilerBar::line");
    tree.add_child(root, l);

    // Split row: Left real engine KPIs | Right Frame-Time Bar Chart
    let content_h = (h - BAR_H - 1.0).max(60.0);
    let row = tree.spawn(
        "ProfilerSplit",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Row,
            width: Some(w),
            height: Some(content_h),
            gap: 0.0,
            corner_radius: 0.0,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    // Left KPI column
    let kpis = tree.spawn(
        "ProfilerKpis",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(LEFT_W),
            height: Some(content_h),
            gap: 4.0,
            pad: Some([12.0, 8.0, 12.0, 8.0]),
            corner_radius: 0.0,
            fill_color: pk::SIDE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let khdr = kit::text(tree, "ProfilerKpis::hdr", "ENGINE MODULES", 10.5, pk::MUTED, FontKind::SansSemibold, None);
    tree.add_child(kpis, khdr);

    let scene = app.world.resource::<ExtractedScene>();
    let entities = app.world.entities().len();
    let (rb_n, col_n) = app
        .world
        .get_resource::<PhysicsWorld3D>()
        .map(|p| (p.rigid_body_set.len(), p.collider_set.len()))
        .unwrap_or((0, 0));

    let rows: [(&str, char, [f32; 4], String); 6] = [
        ("CPU Frame", ic::ACTIVITY, pk::PINK, format!("{cur_ms:.2} ms")),
        ("Render Draws", ic::HEXAGON, pk::IC_MESH, format!("{} batches", scene.draws.len())),
        ("Point Lights", ic::LIGHTBULB, pk::IC_LIGHT, format!("{} active", scene.point_lights.len())),
        ("ECS Entities", ic::BOX, pk::IC_NODE, format!("{entities}")),
        ("Physics 3D", ic::PACKAGE, pk::IC_PHYSICS, format!("{rb_n} RB / {col_n} Col")),
        ("Audio Mixer", ic::MUSIC, pk::IC_AUDIO, if state.game_mute_audio { "Muted".into() } else { "Active".into() }),
    ];
    for (i, (label, glyph, col, val)) in rows.iter().enumerate() {
        let r = kit::row(tree, format!("ProfKpi_{i}"), 22.0, 6.0, [6.0, 6.0]);
        tree.set_style(
            r,
            UiStyle {
                corner_radius: 4.0,
                fill_color: if i % 2 == 0 { pk::ZEBRA } else { pk::CLEAR },
                ..tree.get(r).unwrap().style
            },
        );
        let ic_n = kit::icon(tree, format!("ProfKpi_{i}::ic"), *glyph, 12.5, *col);
        let kl = kit::text(tree, format!("ProfKpi_{i}::k"), label, 11.5, pk::TEXT, FontKind::Sans, Some(86.0));
        let vl = kit::text_grow(tree, format!("ProfKpi_{i}::v"), val, 11.5, pk::HI, FontKind::Mono);
        tree.add_child(r, ic_n);
        tree.add_child(r, kl);
        tree.add_child(r, vl);
        tree.add_child(kpis, r);
    }
    tree.add_child(row, kpis);

    let vsplit = tree.spawn(
        "ProfilerSplit::line",
        WidgetKind::Panel,
        UiStyle { width: Some(1.0), height: Some(content_h), fill_color: pk::LINE, flex_shrink: 0.0, ..Default::default() },
    );
    tree.add_child(row, vsplit);

    // Right Frame-Time Bar Chart
    let chart_w = (w - LEFT_W - 1.0).max(160.0);
    let right = tree.spawn(
        "ProfilerChartPane",
        WidgetKind::Panel,
        UiStyle {
            direction: FlexDir::Column,
            width: Some(chart_w),
            height: Some(content_h),
            gap: 6.0,
            pad: Some([12.0, 8.0, 12.0, 8.0]),
            corner_radius: 0.0,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );
    let hdr = kit::row(tree, "ProfilerChart::hdr", 18.0, 10.0, [0.0, 0.0]);
    let title = kit::text(
        tree,
        "ProfilerChart::title",
        &format!("CPU Frame Timeline ({} samples)", state.frame_ms_history.len()),
        11.5,
        pk::HI,
        FontKind::SansSemibold,
        None,
    );
    tree.add_child(hdr, title);
    let sp2 = kit::spacer(tree, "ProfilerChart::sp");
    tree.add_child(hdr, sp2);
    for (i, (col, lbl)) in [(pk::OK, "< 8.3ms"), (pk::WARN, "< 16.6ms"), (pk::ERR, ">= 16.6ms")].iter().enumerate() {
        let dot = tree.spawn(
            format!("ProfLeg_{i}::dot"),
            WidgetKind::Panel,
            UiStyle { width: Some(8.0), height: Some(8.0), corner_radius: 4.0, fill_color: *col, flex_shrink: 0.0, ..Default::default() },
        );
        let t = kit::text(tree, format!("ProfLeg_{i}::lbl"), lbl, 10.5, pk::MUTED, FontKind::Sans, None);
        tree.add_child(hdr, dot);
        tree.add_child(hdr, t);
    }
    tree.add_child(right, hdr);

    let plot_w = (chart_w - 24.0).max(80.0);
    let plot_h = (content_h - 42.0).max(40.0);
    let plot = tree.spawn(
        "ProfilerChartPlot",
        WidgetKind::Panel,
        UiStyle {
            width: Some(plot_w),
            height: Some(plot_h),
            corner_radius: 5.0,
            border_width: 1.0,
            border_color: pk::LINE,
            fill_color: pk::TITLE,
            clip_children: true,
            flex_shrink: 0.0,
            ..Default::default()
        },
    );

    let max_scale = (budget_ms * 1.4).max(peak_ms * 1.15).max(8.0);
    let ref_y = (plot_h - (budget_ms / max_scale).clamp(0.05, 0.95) * (plot_h - 12.0) - 6.0).clamp(4.0, plot_h - 4.0);
    let ref_line = tree.spawn(
        "ProfilerChart::ref",
        WidgetKind::Panel,
        UiStyle {
            width: Some(plot_w),
            height: Some(1.0),
            fill_color: with_alpha(pk::PINK, 0.55),
            absolute_pos: Some([0.0, ref_y]),
            ..Default::default()
        },
    );
    tree.add_child(plot, ref_line);
    let ref_tag = tree.spawn(
        "ProfilerChart::reftag",
        WidgetKind::Label { text: format!("{budget_ms:.1} ms"), font_size: 9.5 },
        UiStyle {
            width: Some(54.0),
            height: Some(14.0),
            text_color: pk::PINK,
            font: FontKind::Mono,
            text_align: TextAlign::Right,
            absolute_pos: Some([(plot_w - 58.0).max(4.0), (ref_y - 14.0).max(2.0)]),
            ..Default::default()
        },
    );
    tree.add_child(plot, ref_tag);

    if state.frame_ms_history.is_empty() {
        let empty = tree.spawn(
            "ProfilerChart::empty",
            WidgetKind::Label { text: "Waiting for live frame samples...".into(), font_size: 12.0 },
            UiStyle {
                width: Some(plot_w),
                height: Some(22.0),
                text_color: pk::MUTED,
                text_align: TextAlign::Center,
                absolute_pos: Some([0.0, (plot_h * 0.5 - 11.0).max(4.0)]),
                ..Default::default()
            },
        );
        tree.add_child(plot, empty);
    } else {
        let slots = 60usize;
        let inner_w = (plot_w - 12.0).max(40.0);
        let slot_w = inner_w / slots as f32;
        let bar_w = (slot_w - 2.0).max(2.0);
        let offset = slots.saturating_sub(state.frame_ms_history.len());
        for (i, &ms) in state.frame_ms_history.iter().enumerate() {
            let frac = (ms / max_scale).clamp(0.03, 1.0);
            let bh = (frac * (plot_h - 14.0)).max(3.0);
            let col = if ms < 8.33 {
                pk::OK
            } else if ms < 16.67 {
                pk::WARN
            } else {
                pk::ERR
            };
            let bx = 6.0 + (offset + i) as f32 * slot_w;
            let by = plot_h - bh - 4.0;
            let bar_node = tree.spawn(
                format!("ProfBar_{i}"),
                WidgetKind::Panel,
                UiStyle {
                    width: Some(bar_w),
                    height: Some(bh),
                    corner_radius: 1.5,
                    fill_color: col,
                    absolute_pos: Some([bx, by]),
                    ..Default::default()
                },
            );
            tree.add_child(plot, bar_node);
        }
    }

    tree.add_child(right, plot);
    tree.add_child(row, right);
    tree.add_child(root, row);
    root
}
