use crate::{
    compositor::EditorCompositor,
    gpu_profiler_ui::{Frame, Mode, Pass, Ready},
    profiler_cpu::{Details, Scope},
    state::{EditorState, FocusPanel},
    theme_ext::pk,
    tool_state::{CpuStageTimes, ProfilerFrameSample, ProfilerViewMode, frame_debugger_actions::Target},
};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_ui::{FlexDir, FontKind, TextAlign, UiNode, UiRect, UiStyle, UiTree, WidgetKind};
use std::{fs, path::PathBuf, sync::Arc};

const PANEL_HEIGHT: f32 = 336.0;
const FOOTER_HEIGHT: f32 = 68.0;

fn frozen_state() -> EditorState {
    let mut state = EditorState::default();
    state.frame_timing.profiler_recording = false;
    for frame in 1..14 {
        state.tools.push_profiler_frame(ProfilerFrameSample::new(frame, CpuStageTimes::first_stage(4.0), Default::default()));
    }
    let view = &mut state.tools.gpu_profiler;
    view.mode = Mode::Hardware;
    view.requested = Target::Scene;
    view.actual = Target::Scene;
    view.show_culled = true;
    view.focus = "ProfGpuPassRow_0".into();
    for (frame, factor) in [(14, 1.0_f64), (15, 2.0)] {
        let passes = [
            ("汉字 · 日本語 · 한글 · Forward Lighting / Transparent geometry", false, Some([0.0, 1.5]), pk::INFO),
            ("Compute · العربية · Café e\u{301} · Shadow Filter", true, Some([1.5, 2.5]), pk::OK),
            ("Москва · Post-processing", false, Some([2.5, 3.0]), pk::WARN),
            ("Shadow history", false, None, pk::DIM),
        ].into_iter().map(|(label, compute, interval, tint)| Pass {
            label: label.into(),
            compute,
            ms: interval.map(|[start, end]| (end - start) * factor),
            interval_ms: interval.map(|[start, end]| [start * factor, end * factor]),
            reason: interval.is_none().then_some("Culled (0 queries)"),
            tint,
        }).collect();
        view.record(frame, Target::Scene, Frame::Ready(Ready {
            span_ms: Some(3.0 * factor),
            sum_ms: Some(3.0 * factor),
            envelope_ms: Some(3.0 * factor),
            bubble_ms: Some(0.0),
            passes,
            culled: 1,
            ..Default::default()
        }));
    }
    for (frame, factor, calls) in [(14, 1.0_f32, 2), (15, 2.0, 3)] {
        let mut details = Details::default();
        details.set(Scope::PrepareViewportScenes, 1.4 * factor, calls);
        let stages = [Some(factor), Some(3.0 * factor), Some(3.0 * factor), None, Some(3.0 * factor), None];
        state.tools.push_profiler_frame(ProfilerFrameSample::new(frame, CpuStageTimes::from_stages(stages, details), Default::default()));
    }
    state.focus_panel = FocusPanel::Profiler;
    state.hovered = "ProfGpuPassRow_1".into();
    state.tools.prof_view = ProfilerViewMode::Timeline;
    state
}

fn frozen_tree(state: &EditorState, app: &me_app::App, width: f32, scale: f32) -> UiTree {
    let mut tree = UiTree::new();
    tree.set_scale_factor(scale);
    let root = tree.spawn("ProfilerPixelRoot", WidgetKind::Panel, UiStyle {
        width: Some(width), height: Some(PANEL_HEIGHT + FOOTER_HEIGHT), direction: FlexDir::Column,
        fill_color: pk::EDITOR, clip_children: true, ..Default::default()
    });
    tree.set_root(root);
    let panel = crate::profiler_panel::build_profiler_body(&mut tree, app, state, width, PANEL_HEIGHT);
    tree.add_child(root, panel);

    for (index, (font, title, color)) in [
        (FontKind::Sans, "汉字 日本語 한글 — Café e\u{301} · Москва", pk::ZEBRA),
        (FontKind::SansSemibold, "العربية — Typography · Overlay", pk::SEL),
        (FontKind::Mono, "Ω 012.30 ms · Popup", pk::POPOVER),
    ].into_iter().enumerate() {
        let plate = crate::kit::text(&mut tree, format!("ProfilerFontLayer{index}"), title, 14.0, pk::WHITE, font, Some(185.0));
        let style = tree.get(plate).unwrap().style;
        tree.set_style(plate, UiStyle {
            absolute_pos: Some([10.0 + index as f32 * 51.0, PANEL_HEIGHT + 4.0 + index as f32 * 12.0]),
            height: Some(25.0), pad: Some([6.0, 0.0, 6.0, 0.0]), fill_color: color,
            overlay: index == 1, popup: index == 2, text_align: TextAlign::Left,
            clip_children: true, flex_shrink: 0.0, ..style
        });
        tree.add_child(root, plate);
    }
    tree.compute_layout(width, PANEL_HEIGHT + FOOTER_HEIGHT);
    tree
}

fn named_node<'a>(tree: &'a UiTree, name: &str) -> &'a UiNode {
    tree.iter().find(|(_, node)| node.name == name).unwrap_or_else(|| panic!("missing {name}")).1
}

fn render_pixels(compositor: &mut EditorCompositor, tree: &UiTree, target: &OffscreenCaptureTarget, gpu: &GpuDevice) -> Vec<u8> {
    let paint = compositor.collect_ui_paint(tree);
    assert!(paint.viewports.is_empty(), "unexpected live surface");
    assert!(!paint.text_quads.is_empty() && !paint.overlay_text_quads.is_empty() && !paint.popup_text_quads.is_empty());
    compositor.render_frame(&[], Default::default(), false, &paint, &target.view, [target.width, target.height]);
    compositor.recycle_paint(paint);
    target.readback_rgba8(gpu).unwrap()
}

fn region_differs(a: &[u8], b: &[u8], stride_pixels: u32, rect: UiRect, scale: f32) -> bool {
    let [left, top, right, bottom] = [
        (rect.x * scale).ceil(), (rect.y * scale).ceil(),
        ((rect.x + rect.width) * scale).floor(), ((rect.y + rect.height) * scale).floor(),
    ].map(|coord| coord as usize);
    assert!(right > left && bottom > top && right <= stride_pixels as usize);
    (top..bottom).any(|y| {
        let row = y * stride_pixels as usize;
        a[4 * (row + left)..4 * (row + right)] != b[4 * (row + left)..4 * (row + right)]
    })
}

#[test]
#[ignore = "explicit same-host offscreen pixel equivalence probe"]
fn profiler_ui_pixel_equivalence() {
    let output = PathBuf::from(std::env::var_os("ME_PROFILER_UI_CAPTURE").expect("set ME_PROFILER_UI_CAPTURE to a new artifact directory"));
    fs::create_dir_all(&output).unwrap();
    assert!(fs::read_dir(&output).unwrap().next().is_none(), "capture directory must be empty");
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() }).unwrap();
    let adapter = gpu.adapter.get_info();
    println!("Profiler UI probe adapter: {adapter:?}");
    let app = crate::build_editor_app(true);

    for (name, width, scale, gpu_tab, intervals, full_table) in [
        ("gpu-pass-wide", 880.0_f32, 1.0_f32, true, false, true),
        ("gpu-pass-narrow", 430.0, 1.5, true, false, false),
        ("gpu-intervals", 660.0, 1.0, true, true, false),
        ("cpu-timeline-narrow", 430.0, 1.5, false, false, false),
        ("cpu-timeline-wide", 1920.0, 1.0, false, false, false),
    ] {
        let mut state = frozen_state();
        state.tools.gpu_profiler.gpu_tab = gpu_tab;
        state.tools.gpu_profiler.intervals = intervals;
        let size = [(width * scale).round() as u32, ((PANEL_HEIGHT + FOOTER_HEIGHT) * scale).round() as u32];
        let target = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
        let mut compositor = EditorCompositor::new(Arc::clone(&gpu), target.format);
        let mut first = Vec::new();
        let first_draw_rect = if gpu_tab { "ProfGpuPassRow_0::ms" } else { "ProfTl_Redraw::lbl" };
        for (sequence, frame) in [14_u64, 15, 14].into_iter().enumerate() {
            state.tools.prof_selected_frame_no = Some(frame);
            let mut tree = frozen_tree(&state, &app, width, scale);
            let rect = named_node(&tree, first_draw_rect).computed_rect;
            assert!(rect.width >= 10.0 && rect.height >= 8.0, "{name} {rect:?}");
            if gpu_tab {
                let title = named_node(&tree, "ProfGpuPassRow_0::name");
                assert!(title.style.ellipsis && title.computed_rect.width > 20.0);
                assert_eq!(named_node(&tree, first_draw_rect).style.text_align, TextAlign::Right);
                assert_eq!(tree.iter().any(|(_, node)| node.name == "ProfGpuPassRow_0::window"), full_table, "{name}");
                assert_eq!(tree.iter().any(|(_, node)| node.name == "ProfGpuPassRow_0::interval"), intervals, "{name}");
            } else {
                let label = named_node(&tree, "ProfTl_PrepareViewportScenes::lbl");
                let WidgetKind::Label { text, font_size } = &label.kind else { panic!("expected Timeline label") };
                let natural_width = compositor.text_engine.measure_with(text, *font_size * scale, label.style.font, 4096.0).width;
                assert!(label.style.ellipsis && label.computed_rect.width > 20.0, "{name}");
                assert_eq!(natural_width > label.computed_rect.width * scale, width < 500.0, "{name}: {text}, {natural_width}, {:?}", label.computed_rect);
            }
            let pixels = render_pixels(&mut compositor, &tree, &target, &gpu);
            assert_eq!(pixels.len(), size[0] as usize * size[1] as usize * 4);
            let file = output.join(format!("{name}-{frame}.png"));
            if sequence < 2 {
                image::save_buffer(file, &pixels, size[0], size[1], image::ColorType::Rgba8).unwrap();
                if sequence == 0 { first = pixels; }
                else { assert!(region_differs(&first, &pixels, size[0], rect, scale), "{name}: frame change did not reach its label"); }
            } else {
                assert!(first == pixels, "{name}: frame 14 produced different pixels after frame 15");
                println!("{name}: frames 14, 15 captured; frame 14 repeat identical");
                if name == "cpu-timeline-narrow" {
                    let (id, label) = tree.iter().find(|(_, node)| node.name == "ProfTl_PrepareViewportScenes::lbl").unwrap();
                    let (rect, style) = (label.computed_rect, label.style);
                    tree.set_style(id, UiStyle { ellipsis: false, ..style });
                    let control = render_pixels(&mut compositor, &tree, &target, &gpu);
                    assert!(region_differs(&first, &control, size[0], rect, scale), "{name}: disabling ellipsis did not change the label");
                }
            }
        }
    }
}
