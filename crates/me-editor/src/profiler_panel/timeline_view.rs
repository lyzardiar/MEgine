//! Unity-style horizontal CPU Timeline flame-bar view for the selected Profiler frame.

use crate::{
    gpu_profiler_ui as gpu_ui,
    kit,
    profiler_cpu::{Scope, workers::Interval},
    profiler_panel::stage_color,
    state::EditorState,
    theme_ext::{hex, pk},
    tool_state::{CpuStage, ProfilerFrameSample},
};
use me_ui::{Align, FlexDir, FontKind, TextAlign, UiNodeId, UiStyle, UiTree, WidgetKind};

const THREAD_W: f32 = 88.0;
const RULER_H: f32 = 18.0;
const FOOTER_H: f32 = 18.0;
const WORKER_H: f32 = 20.0;
const CANVAS_BG: [f32; 4] = hex(0x232323);
const GRID_LINE: [f32; 4] = hex(0x2F2F2F);
const ROOT_FILL: [f32; 4] = hex(0x4A4A4A);
const WORKER_FILL: [f32; 4] = hex(0x527B9C);
const BLOCK_BORDER: [f32; 4] = hex(0x191919);

fn short_stage(stage: CpuStage) -> &'static str {
    match stage {
        CpuStage::Update => "Update",
        CpuStage::Ui => "UI",
        CpuStage::PrepareViews => "PrepareViews",
        CpuStage::Acquire => "Acquire",
        CpuStage::EncodeSubmit => "EncodeSubmit",
        CpuStage::Present => "Present",
    }
}

fn shade(c: [f32; 4], k: f32) -> [f32; 4] {
    [(c[0] * k).clamp(0.0, 1.0), (c[1] * k).clamp(0.0, 1.0), (c[2] * k).clamp(0.0, 1.0), c[3]]
}

fn block(tree: &mut UiTree, parent: UiNodeId, id: String, [x, y, w, h]: [f32; 4], fill: [f32; 4], label: Option<String>) {
    if w < 1.0 { return; }
    let label = label.filter(|_| w >= 36.0);
    let node = tree.spawn(id.clone(), WidgetKind::Panel, UiStyle {
        absolute_pos: Some([x, y]), width: Some(w), height: Some(h), fill_color: fill,
        border_width: if w >= 3.0 { 1.0 } else { 0.0 }, border_color: BLOCK_BORDER,
        corner_radius: 1.0, clip_children: true, align_items: Some(Align::Center),
        direction: FlexDir::Row, pad: label.as_ref().map(|_| [4.0, 0.0, 3.0, 0.0]), ..Default::default()
    });
    if let Some(text) = label {
        let lbl = tree.spawn(format!("{id}::lbl"), WidgetKind::Label { text, font_size: 10.0 }, UiStyle {
            flex_grow: 1.0, width: Some(0.0), height: Some(h - 2.0), text_color: pk::WHITE,
            text_align: TextAlign::Left, font: FontKind::Sans, ellipsis: true,
            hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(node, lbl);
    }
    tree.add_child(parent, node);
}

fn scope_label(scope: Scope, ms: f32, calls: u32, w: f32) -> Option<String> {
    if w < 36.0 { return None; }
    let info = scope.info();
    let suffix = if calls > 1 { format!(" ×{calls}") } else { String::new() };
    if w >= 120.0 { Some(format!("{}{suffix}  {ms:.2} ms", info.name)) } else { Some(format!("{}{suffix}", info.id)) }
}

pub(super) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, sample: &ProfilerFrameSample, w: f32, h: f32) {
    gpu_ui::rows(&state.tools.gpu_profiler, std::iter::empty(), 0);
    if h < 36.0 {
        gpu_ui::label(tree, parent, "ProfTimelineEmpty", "Expand panel to view CPU Timeline", w, h.max(16.0), pk::MUTED);
        return;
    }

    let mut workers: Vec<Vec<&Interval>> = Vec::new();
    let total_ms = sample.times.workers.as_ref().map_or(sample.total_ms, |frame| {
        for interval in &frame.intervals {
            if let Some(lane) = workers.iter_mut().find(|lane| lane[0].thread == interval.thread) { lane.push(interval); }
            else { workers.push(vec![interval]); }
        }
        frame.duration_ms
    }).max(0.001);
    workers.sort_by_key(|lane| lane[0].job);
    let thread_w = THREAD_W.min((w * 0.55).max(1.0));
    let canvas_w = (w - thread_w - 1.0).max(1.0);
    let footer_h = if h >= RULER_H + 1.0 + 96.0 + WORKER_H * workers.len().min(3) as f32 + FOOTER_H { FOOTER_H } else { 0.0 };
    let body_h = (h - RULER_H - 1.0 - footer_h).max(0.0);
    let workers_with_stages = ((body_h - 48.0).max(0.0) / WORKER_H) as usize;
    let visible_workers = workers_with_stages.max(usize::from(body_h >= 24.0 + WORKER_H)).min(workers.len());
    let hidden_workers = workers.len() - visible_workers;
    let main_h = body_h - WORKER_H * visible_workers as f32;

    // Millisecond ruler
    let ruler = tree.spawn("ProfTimelineRuler", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, width: Some(w), height: Some(RULER_H), gap: 0.0, fill_color: pk::ZEBRA,
        align_items: Some(Align::Center), flex_shrink: 0.0, ..Default::default()
    });
    let thread_heading = if hidden_workers == 0 { "Thread".into() } else { format!("Thread +{hidden_workers}") };
    let thread_hdr = tree.spawn("ProfTimelineRuler::hdr", WidgetKind::Label { text: thread_heading, font_size: 10.0 }, UiStyle {
        width: Some(thread_w), height: Some(RULER_H), pad: Some([8.0, 0.0, 4.0, 0.0]), ellipsis: true,
        text_color: pk::MUTED, font: FontKind::SansSemibold, text_align: TextAlign::Left,
        flex_shrink: 0.0, ..Default::default()
    });
    let rsep = kit::vsep(tree, "ProfTimelineRuler::sep", RULER_H);
    let ticks = tree.spawn("ProfTimelineRuler::ticks", WidgetKind::Panel, UiStyle {
        width: Some(canvas_w), height: Some(RULER_H), clip_children: true, flex_shrink: 0.0, ..Default::default()
    });
    let tw = 64.0_f32.min(canvas_w / 2.0);
    for (idx, frac) in [0.0_f32, 0.25, 0.5, 0.75, 1.0].into_iter().enumerate() {
        if idx != 0 && idx != 4 && (canvas_w < 128.0 || canvas_w < 272.0 && idx != 2) { continue; }
        let (tx, align) = match idx {
            0 => (4.0, TextAlign::Left),
            4 => ((canvas_w - tw - 4.0).max(0.0), TextAlign::Right),
            _ => ((canvas_w * frac - tw * 0.5).clamp(0.0, (canvas_w - tw).max(0.0)), TextAlign::Center),
        };
        let lbl = tree.spawn(format!("ProfTimelineRuler::t{idx}"),
            WidgetKind::Label { text: format!("{:.2} ms", total_ms * frac), font_size: 9.5 }, UiStyle {
                absolute_pos: Some([tx, 2.0]), width: Some(tw), height: Some(RULER_H - 4.0),
                text_color: pk::MUTED, font: FontKind::Mono, text_align: align, ellipsis: true,
                hit_test_transparent: true, ..Default::default()
            });
        tree.add_child(ticks, lbl);
    }
    tree.add_child(ruler, thread_hdr);
    tree.add_child(ruler, rsep);
    tree.add_child(ruler, ticks);
    tree.add_child(parent, ruler);
    let rline = kit::hline(tree, "ProfTimelineRuler::line");
    tree.add_child(parent, rline);

    // Main flame-bar canvas
    let body = tree.spawn("ProfTimelineBody", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Row, width: Some(w), height: Some(body_h), gap: 0.0, fill_color: CANVAS_BG,
        flex_shrink: 0.0, clip_children: true, ..Default::default()
    });
    let lane = tree.spawn("ProfTimelineLane", WidgetKind::Panel, UiStyle {
        direction: FlexDir::Column, width: Some(thread_w), height: Some(body_h), fill_color: pk::EDITOR,
        pad: Some([8.0, 6.0, 4.0, 4.0]), gap: 2.0, flex_shrink: 0.0, ..Default::default()
    });
    let name_w = (thread_w - 12.0).max(0.0);
    let main_lbl = kit::text(tree, "ProfTimelineLane::name", "Main Thread", 10.0, pk::HI, FontKind::SansSemibold, Some(name_w));
    tree.add_child(lane, main_lbl);
    if main_h >= 40.0 {
        let sub_lbl = kit::text(tree, "ProfTimelineLane::sub", "Redraw", 9.0, pk::MUTED, FontKind::Sans, Some(name_w));
        tree.add_child(lane, sub_lbl);
    }
    let vsep = kit::vsep(tree, "ProfTimelineBody::vsep", body_h);
    let canvas = tree.spawn("ProfTimelineCanvas", WidgetKind::Panel, UiStyle {
        width: Some(canvas_w), height: Some(body_h), fill_color: CANVAS_BG,
        clip_children: true, flex_shrink: 0.0, ..Default::default()
    });
    for (idx, frac) in [0.25_f32, 0.5, 0.75].into_iter().enumerate() {
        let grid = tree.spawn(format!("ProfTimelineGrid::{idx}"), WidgetKind::Panel, UiStyle {
            absolute_pos: Some([canvas_w * frac, 0.0]), width: Some(1.0), height: Some(body_h),
            fill_color: GRID_LINE, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(canvas, grid);
    }

    block(tree, canvas, "ProfTl_Redraw".into(), [0.0, 4.0, canvas_w, 20.0], ROOT_FILL,
        Some(format!("Editor redraw (main thread) — {:.2} ms", sample.total_ms)));

    let details = &sample.times.details;
    let mut stage_x = 0.0_f32;
    for (stage, elapsed) in sample.times.stages() {
        let sw = ((elapsed / total_ms) * canvas_w).min((canvas_w - stage_x).max(0.0));
        let base = stage_color(stage);
        let lbl = if sw >= 96.0 { Some(format!("{} {:.2} ms", short_stage(stage), elapsed)) }
            else if sw >= 36.0 { Some(short_stage(stage).to_owned()) } else { None };
        if main_h >= if visible_workers == 0 { 28.0 } else { 48.0 } {
            block(tree, canvas, format!("ProfTl_{}", stage.id()), [stage_x, 26.0, sw, 22.0], base, lbl);
        }
        if main_h >= if visible_workers == 0 { 52.0 } else { 70.0 } {
            let mut child_x = stage_x;
            let stage_end = (stage_x + sw).min(canvas_w);
            for scope in Scope::ALL {
                let info = scope.info();
                if info.stage != stage || info.parent.is_some() { continue; }
                let Some(s) = details.get(scope) else { continue };
                let cw = ((s.ms / total_ms) * canvas_w).min((stage_end - child_x).max(0.0));
                block(tree, canvas, format!("ProfTl_{}", info.id), [child_x, 50.0, cw, 20.0],
                    shade(base, 0.84), scope_label(scope, s.ms, s.calls, cw));
                if main_h >= if visible_workers == 0 { 74.0 } else { 92.0 } {
                    let mut sub_x = child_x;
                    let child_end = (child_x + cw).min(canvas_w);
                    for sub in Scope::ALL {
                        let sinfo = sub.info();
                        if sinfo.parent != Some(scope) { continue; }
                        let Some(ss) = details.get(sub) else { continue };
                        let sub_w = ((ss.ms / total_ms) * canvas_w).min((child_end - sub_x).max(0.0));
                        block(tree, canvas, format!("ProfTl_{}", sinfo.id), [sub_x, 72.0, sub_w, 20.0],
                            shade(base, 1.12), scope_label(sub, ss.ms, ss.calls, sub_w));
                        sub_x += sub_w;
                    }
                }
                child_x += cw;
            }
        }
        stage_x += sw;
    }

    for (index, intervals) in workers.into_iter().take(visible_workers).enumerate() {
        let y = main_h.min(96.0) + WORKER_H * index as f32;
        let name = tree.spawn(format!("ProfTimelineLane::worker{index}"), WidgetKind::Label { text: intervals[0].job.label().into(), font_size: 9.5 }, UiStyle {
            absolute_pos: Some([8.0, y + 3.0]), width: Some(name_w), height: Some(WORKER_H - 4.0),
            text_color: pk::HI, font: FontKind::SansSemibold, ellipsis: true, ..Default::default()
        });
        tree.add_child(lane, name);
        for (segment, interval) in intervals.into_iter().enumerate() {
            let x = (interval.start_ms / total_ms * canvas_w).min(canvas_w - 1.0);
            let end_x = (interval.end_ms / total_ms * canvas_w).min(canvas_w);
            let width = (end_x - x).max(1.0);
            let label = (width >= 56.0).then(|| format!("{:.2} ms", interval.end_ms - interval.start_ms));
            block(tree, canvas, format!("ProfTl_Worker_{index}_{segment}"), [x, y + 2.0, width, WORKER_H - 4.0], WORKER_FILL, label);
        }
    }

    tree.add_child(body, lane);
    tree.add_child(body, vsep);
    tree.add_child(body, canvas);
    tree.add_child(parent, body);

    if footer_h > 0.0 {
        let budget_ms = 1000.0 / state.frame_timing.profiler_target_fps.max(1.0);
        let pct = 100.0 * sample.total_ms / budget_ms;
        let fbar = kit::row(tree, "ProfTimelineFooter", footer_h, 4.0, [8.0, 8.0]);
        tree.set_style(fbar, UiStyle { fill_color: pk::ZEBRA, ..tree.get(fbar).unwrap().style });
        let ftxt = kit::text_grow(tree, "ProfTimelineFooter::txt",
            &format!("Frame #{} · Total {:.2} ms / {:.2} ms budget ({pct:.1}%)", sample.frame_no, sample.total_ms, budget_ms),
            9.5, pk::MUTED, FontKind::Mono);
        tree.add_child(fbar, ftxt);
        tree.add_child(parent, fbar);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{controls_ctx::find_named_rect, profiler_cpu::workers::{Frame, Job}, tool_state::CpuStageTimes};

    #[test]
    fn profiler_worker_intervals_share_the_cpu_ruler_and_use_distinct_rows() {
        let frame_ms = 10.0;
        let mut times = CpuStageTimes::first_stage(8.0);
        let import_thread = std::thread::spawn(|| std::thread::current().id()).join().unwrap();
        times.workers = Some(Frame { duration_ms: frame_ms, intervals: vec![
            Interval { thread: std::thread::current().id(), job: Job::ProjectScan, start_ms: 0.0, end_ms: 6.0 },
            Interval { thread: import_thread, job: Job::FileImport, start_ms: 2.0, end_ms: frame_ms },
            Interval { thread: std::thread::current().id(), job: Job::ProjectScan, start_ms: 7.5, end_ms: 7.7 },
        ] });
        let sample = ProfilerFrameSample::new(1, times, Default::default());
        let state = EditorState::default();
        for h in [144.0, 86.0] {
            let w = 240.0;
            let mut tree = UiTree::new();
            let root = tree.spawn("Profiler", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(w), height: Some(h), gap: 0.0, ..Default::default() });
            build(&mut tree, root, &state, &sample, w, h);
            tree.set_root(root);
            tree.compute_layout(w, h);
            let canvas = find_named_rect(&tree, "ProfTimelineCanvas").unwrap();
            let ruler = find_named_rect(&tree, "ProfTimelineRuler::ticks").unwrap();
            assert_eq!((ruler.x, ruler.width), (canvas.x, canvas.width));
            // Taffy rounds each edge in viewport coordinates.
            let pixel_at = |ms: f32| (ruler.x + ruler.width * (ms / frame_ms)).round();
            let scan = find_named_rect(&tree, "ProfTl_Worker_0_0").unwrap();
            assert_eq!([scan.x, scan.x + scan.width], [pixel_at(0.0), pixel_at(6.0)]);
            let short_scan = find_named_rect(&tree, "ProfTl_Worker_0_1").unwrap();
            assert_eq!([short_scan.x, short_scan.x + short_scan.width], [pixel_at(7.5), pixel_at(7.7)]);
            assert_eq!(short_scan.x, find_named_rect(&tree, "ProfTimelineGrid::2").unwrap().x);
            if h == 144.0 {
                let import = find_named_rect(&tree, "ProfTl_Worker_1_0").unwrap();
                assert_eq!([import.x, import.x + import.width], [pixel_at(2.0), pixel_at(frame_ms)]);
                assert!(scan.y + scan.height < import.y && import.y + import.height <= h);
            } else {
                assert!(find_named_rect(&tree, "ProfTl_Worker_1_0").is_none());
                assert!(tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Thread +1")));
            }
        }
    }
}
