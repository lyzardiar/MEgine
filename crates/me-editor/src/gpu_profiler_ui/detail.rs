use super::*;
use me_ui::{Align, FlexDir};

const ROW_H: f32 = 22.0;

struct Row<'a> {
    id: String,
    pass: &'a Pass,
    calls: usize,
    elapsed: Option<f64>,
    children: Vec<Row<'a>>,
}

impl<'a> Row<'a> {
    fn window_key(&self) -> PassWindowKey<'a> {
        if self.id.ends_with("_bloom_pyramid") { PassWindowKey::Bloom } else { PassWindowKey::Exact(&self.pass.label) }
    }
}

#[derive(Clone, Copy)]
enum PassWindowKey<'a> { Exact(&'a str), Bloom }

#[derive(Default)]
pub(super) struct FramePassTimings {
    exact: std::cell::OnceCell<Box<[(usize, f64)]>>,
    bloom: std::cell::OnceCell<Option<f64>>,
}

impl FramePassTimings {
    fn exact(&self, passes: &[Pass]) -> &[(usize, f64)] {
        self.exact.get_or_init(|| {
            let mut measured: Vec<_> = passes.iter().enumerate().filter_map(|(index, pass)| pass.ms.map(|ms| (index, ms))).collect();
            // Preserve encoded order when summing duplicate labels.
            measured.sort_unstable_by(|a, b| passes[a.0].label.cmp(&passes[b.0].label).then_with(|| a.0.cmp(&b.0)));
            measured.dedup_by(|later, earlier| {
                if passes[later.0].label != passes[earlier.0].label { return false; }
                earlier.1 += later.1;
                true
            });
            measured.into_boxed_slice()
        })
    }

    fn bloom(&self, passes: &[Pass]) -> Option<f64> {
        *self.bloom.get_or_init(|| passes.iter().filter_map(|pass| pass.ms.filter(|_| pass.label.starts_with("bloom_"))).reduce(|a, b| a + b))
    }
}

#[derive(Default)]
struct WindowSamples {
    frames: Vec<f64>,
}

impl WindowSamples {
    fn add(&mut self, ms: f64) {
        if self.frames.is_empty() { self.frames.reserve_exact(me_render::gpu_profiler_stats::GPU_PROFILER_WINDOW); }
        self.frames.push(ms);
    }

    fn percentiles(&mut self) -> [Option<f64>; 2] {
        let count = self.frames.len();
        if count == 0 { return [None; 2]; }
        let i50 = (50 * count).div_ceil(100) - 1;
        let i95 = (95 * count).div_ceil(100) - 1;
        let (_, p50, upper) = self.frames.select_nth_unstable_by(i50, f64::total_cmp);
        let p95 = if i50 == i95 { *p50 } else { *upper.select_nth_unstable_by(i95 - i50 - 1, f64::total_cmp).1 };
        [Some(*p50), Some(p95)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pass_cells_match_fixed_width_kit_labels() {
        for new_tree in [UiTree::new as fn() -> UiTree, UiTree::new_reusing_layout] {
            let build = |fixed_width: bool| {
                let mut tree = new_tree();
                let parent = tree.spawn("row", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, ..Default::default() });
                tree.set_root(parent);
                for (id, text, width, color, align) in [
                    ("name", "▾ bloom_pyramid", 130.0, pk::INFO, TextAlign::Left),
                    ("type", "Compute", 60.0, pk::WHITE, TextAlign::Left),
                    ("window", "1.000 ms / N/A", 105.0, pk::MUTED, TextAlign::Right),
                    ("calls", "2", 46.0, pk::TEXT, TextAlign::Right),
                ] {
                    if fixed_width {
                        pass_cell(&mut tree, parent, id, text, width, color, align);
                    } else {
                        let cell = kit::text(&mut tree, id, text, 10.0, color, FontKind::Mono, Some(width));
                        let style = tree.get(cell).unwrap().style;
                        let pad = (align == TextAlign::Right).then_some([0.0, 0.0, 4.0, 0.0]);
                        tree.set_style(cell, UiStyle { height: Some(ROW_H), text_align: align, pad, ellipsis: true, flex_shrink: 0.0, ..style });
                        tree.add_child(parent, cell);
                    }
                }
                tree.compute_layout(600.0, 40.0);
                tree
            };
            let original = build(false);
            let fixed_width = build(true);
            assert_eq!(fixed_width.len(), original.len());
            for ((_, actual), (_, expected)) in fixed_width.iter().zip(original.iter()) {
                assert_eq!(actual.name, expected.name);
                assert_eq!(actual.kind, expected.kind);
                assert_eq!(actual.style, expected.style);
                assert_eq!(actual.computed_rect, expected.computed_rect);
            }
        }
    }

    #[test]
    fn pass_timing_cache_keeps_encoded_duplicate_totals_on_first_and_warm_scan() {
        let large = 4096.0_f64;
        let half_ulp = f64::EPSILON * 2048.0;
        assert_ne!((large + (half_ulp + half_ulp)).to_bits(), large.to_bits());
        let passes = [("shade", Some(large)), ("bloom_z", Some(large)), ("shade", Some(half_ulp)),
                      ("bloom_a", Some(half_ulp)), ("shade", Some(half_ulp)), ("bloom_z", Some(half_ulp)), ("shade", None)]
            .map(|(label, ms)| Pass { label: label.into(), compute: false, ms, interval_ms: None, reason: None, tint: [0.0; 4] });
        let timings = FramePassTimings::default();
        assert!(timings.exact.get().is_none() && timings.bloom.get().is_none());
        assert_eq!(timings.bloom(&passes), Some(large));
        assert!(timings.exact.get().is_none());
        let exact = timings.exact(&passes);
        assert_eq!(exact, &[(3, half_ulp), (1, large), (0, large)]);
        assert!(std::ptr::eq(exact, timings.exact(&passes)));
        assert_eq!(timings.bloom(&passes), Some(large));
    }

    #[test]
    fn gpu_pass_windows_stay_lazy_across_page_changes_and_follow_latest_ready() {
        let mut state = EditorState::default();
        let app = crate::build_editor_app(true);
        let data = |ms| Frame::Ready(Ready { span_ms: Some(ms), sum_ms: Some(ms), passes: vec![
            Pass { label: "shade".into(), compute: false, ms: Some(ms), interval_ms: Some([0.0, ms]), reason: None, tint: pk::INFO },
        ], ..Default::default() });
        state.tools.gpu_profiler.record(1, Target::Scene, data(1.0));
        for no in 2..=4 { state.tools.gpu_profiler.record(no, Target::Scene, Frame::Pending); }
        let build = |state: &EditorState, width| {
            let mut tree = UiTree::new();
            crate::profiler_panel::build_profiler_body(&mut tree, &app, state, width, 260.0);
            tree
        };
        let stats = |tree: &UiTree| tree.iter().find_map(|(_, node)| match &node.kind {
            WidgetKind::Label { text, .. } if node.name == "ProfGpuPassRow_0::window" => Some(text.clone()),
            _ => None,
        });
        let cold = |state: &EditorState, no| state.tools.gpu_profiler.frames[&no].pass_timings.exact.get().is_none();

        assert_eq!(stats(&build(&state, 660.0)), None);
        assert!(command("ProfDetailTab_Gpu", &mut state));
        assert_eq!(stats(&build(&state, 600.0)), None);
        assert!(command("ProfGpuView_Intervals", &mut state));
        let intervals = build(&state, 660.0);
        assert!(intervals.iter().any(|(_, node)| node.name == "ProfGpuColHdr::interval"));
        assert_eq!(stats(&intervals), None);
        assert!(cold(&state, 1));

        assert!(command("ProfGpuView_Table", &mut state));
        assert_eq!(stats(&build(&state, 660.0)).as_deref(), Some("1.000 ms / 1.000 ms"));
        assert!(!cold(&state, 1));
        assert!(command("ProfDetailTab_Cpu", &mut state));
        let view = &mut state.tools.gpu_profiler;
        assert!(view.complete(view.epoch, 3, data(3.0)));
        assert!(view.complete(view.epoch, 2, data(2.0)));
        assert_eq!(stats(&build(&state, 660.0)), None);
        assert!(cold(&state, 2) && cold(&state, 3));

        assert!(command("ProfDetailTab_Gpu", &mut state));
        let tree = build(&state, 660.0);
        assert_eq!(stats(&tree).as_deref(), Some("2.000 ms / 3.000 ms"));
        assert!(tree.iter().any(|(_, node)| node.name == "ProfDetailBar::frame"
            && matches!(&node.kind, WidgetKind::Label { text, .. } if text.contains("Scene #3"))));
        assert_eq!(state.tools.gpu_profiler.latest_ready, Some(3));
        assert!(matches!(state.tools.gpu_profiler.selected(None), Some((3, Frame::Ready(_)))));
        assert!(!cold(&state, 2) && !cold(&state, 3));
    }

    #[test]
    fn pass_window_uses_nearest_rank_over_frame_totals() {
        let mut samples = WindowSamples::default();
        assert_eq!(samples.percentiles(), [None; 2]);
        samples.add(1.0);
        assert_eq!(samples.percentiles(), [Some(1.0); 2]);
        for frame in 1..20 {
            let ms = ((frame * 7) % 20 + 1) as f64;
            samples.add(ms);
        }
        assert_eq!(samples.percentiles(), [Some(10.0), Some(19.0)]);
    }
}

#[derive(Default)]
struct PassWindows<'a> {
    exact: BTreeMap<&'a str, [Option<f64>; 2]>,
    bloom: Option<[Option<f64>; 2]>,
}

impl<'a> PassWindows<'a> {
    fn collect(view: &View, target: Target, keys: impl Iterator<Item = PassWindowKey<'a>>) -> Self {
        let mut exact = BTreeMap::<&str, WindowSamples>::new();
        let mut bloom = None::<WindowSamples>;
        for key in keys {
            match key {
                PassWindowKey::Exact(label) => { exact.entry(label).or_default(); }
                PassWindowKey::Bloom => { bloom.get_or_insert_with(WindowSamples::default); }
            }
        }
        if exact.is_empty() && bloom.is_none() { return Self::default(); }
        for row in view.window(target) {
            let Frame::Ready(frame) = &row.data else { continue };
            if !exact.is_empty() {
                let mut timed = row.pass_timings.exact(&frame.passes);
                for (&label, samples) in &mut exact {
                    while let Some((&(index, ms), rest)) = timed.split_first() {
                        match frame.passes[index].label.as_str().cmp(label) {
                            std::cmp::Ordering::Less => timed = rest,
                            std::cmp::Ordering::Equal => { samples.add(ms); timed = rest; break; }
                            std::cmp::Ordering::Greater => break,
                        }
                    }
                }
            }
            if let Some(samples) = &mut bloom && let Some(ms) = row.pass_timings.bloom(&frame.passes) { samples.add(ms); }
        }
        Self {
            exact: exact.into_iter().map(|(label, mut samples)| (label, samples.percentiles())).collect(),
            bloom: bloom.map(|mut samples| samples.percentiles()),
        }
    }

    fn percentiles(&self, key: PassWindowKey<'_>) -> [Option<f64>; 2] {
        match key {
            PassWindowKey::Exact(label) => self.exact.get(label).copied().unwrap_or([None; 2]),
            PassWindowKey::Bloom => self.bloom.unwrap_or([None; 2]),
        }
    }
}

fn rows_for<'a>(ready: &'a Ready, view: &View) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    let mut mips = Vec::new();
    for (i, pass) in ready.passes.iter().enumerate() {
        if pass.reason == Some("Culled (0 queries)") && !view.show_culled { continue; }
        let row = Row { id: format!("ProfGpuPassRow_{i}"), pass, calls: usize::from(pass.reason != Some("Culled (0 queries)")), elapsed: pass.ms, children: Vec::new() };
        if view.group_mips && !view.intervals && row.calls > 0 && pass.label.starts_with("bloom_") { mips.push(row); } else { rows.push(row); }
    }
    if let Some(first) = mips.first() {
        let elapsed = mips.iter().filter_map(|row| row.elapsed).reduce(|a, b| a + b);
        rows.push(Row { id: "ProfGpuPassRow_bloom_pyramid".into(), pass: first.pass, calls: mips.len(), elapsed, children: mips });
    }
    if view.intervals {
        rows.sort_by(|a, b| compare(a.pass.interval_ms.map(|v| v[0]), b.pass.interval_ms.map(|v| v[0]), false));
    } else {
        let value = |row: &Row<'_>| match view.sort { Sort::Calls => row.elapsed.map(|_| row.calls as f64), Sort::Share | Sort::Ms => row.elapsed };
        rows.sort_by(|a, b| compare(value(a), value(b), view.descending));
    }
    if view.expanded.contains("bloom_pyramid") {
        let mut expanded = Vec::new();
        for mut row in rows {
            let children = std::mem::take(&mut row.children);
            expanded.push(row);
            expanded.extend(children);
        }
        expanded
    } else {
        rows
    }
}

fn compare(a: Option<f64>, b: Option<f64>, descending: bool) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) if descending => b.total_cmp(&a),
        (Some(a), Some(b)) => a.total_cmp(&b),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    }
}

fn summary(state: &EditorState, no: u64, target: Target, frame: &Ready) -> String {
    let target = target_name(target);
    let pct = frame.span_ms.map_or_else(|| "N/A".into(), |span| format!("{:.1}%", span * f64::from(state.frame_timing.profiler_target_fps) * 0.1));
    format!("{target} #{no} · Active Span {} ({pct}) · Pass Sum {} · Bubble {} · Envelope {}",
        ms(frame.span_ms), ms(frame.sum_ms), ms(frame.bubble_ms), ms(frame.envelope_ms))
}

fn summary_lines(tree: &mut UiTree, node: UiNodeId, state: &EditorState, w: f32, selected: Option<(u64, &CapturedFrame)>) {
    let view = &state.tools.gpu_profiler;
    let target = selected.map_or(view.actual, |(_, row)| row.target);
    if let Some((no, CapturedFrame { data: Frame::Ready(frame), .. })) = selected {
        label(tree, node, "ProfGpuSummaryStrip", &summary(state, no, target, frame), w, 22.0, pk::TEXT);
        if view.show_culled && frame.culled > 0 {
            label(tree, node, "ProfGpuCulledCount", &format!("{} Culled (0 queries)", frame.culled), w, 20.0, pk::MUTED);
        }
    }
    let stats = view.window_stats(target);
    let drop = stats.drop_rate_pct.map_or_else(|| "N/A".into(), |pct| format!("{pct:.1}%"));
    label(tree, node, "ProfGpuWindowStats", &format!("{} · 120f (N={}) · Mean {} · P50 {} · P95 {} · Max {} · Drop {drop}",
        target_name(target), stats.valid_count, ms(stats.mean), ms(stats.p50), ms(stats.p95), ms(stats.max)), w, 20.0, pk::MUTED);
    label(tree, node, "ProfGpuCounters", &format!("Late Discarded: {} · Overhead: {} µs", view.late, view.overhead_us), w, 20.0, pk::MUTED);
}

fn sub_bar(tree: &mut UiTree, parent: UiNodeId, state: &EditorState) {
    let view = &state.tools.gpu_profiler;
    let sub = kit::row(tree, "ProfGpuSubBar", 22.0, 4.0, [6.0, 6.0]);
    tree.set_style(sub, UiStyle { fill_color: pk::EDITOR, ..tree.get(sub).unwrap().style });
    for (id, text, w, active) in [
        ("ProfGpuView_Table", "Pass Table", 68.0, !view.intervals),
        ("ProfGpuView_Intervals", "Queue Intervals", 92.0, view.intervals),
        ("ProfGroupMipsToggle", "Group Mips", 73.0, view.group_mips),
        ("ProfShowCulledToggle", "Show Culled", 77.0, view.show_culled),
    ] { button(tree, sub, state, id, text, w, 22.0, active); }
    tree.add_child(parent, sub);
}

fn hdr_label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: f32) -> UiNodeId {
    let node = kit::text(tree, id, text, 10.0, pk::MUTED, FontKind::SansSemibold, Some(width));
    tree.set_style(node, UiStyle { height: Some(20.0), ellipsis: true, flex_shrink: 0.0, ..tree.get(node).unwrap().style });
    tree.add_child(parent, node);
    node
}

fn pass_cell(tree: &mut UiTree, parent: UiNodeId, id: impl Into<String>, text: impl Into<String>, width: f32, color: [f32; 4], align: TextAlign) {
    let cell = tree.spawn(id, WidgetKind::Label { text: text.into(), font_size: 10.0 }, UiStyle {
        width: Some(width), height: Some(ROW_H), font: FontKind::Mono, text_color: color, text_align: align,
        pad: (align == TextAlign::Right).then_some([0.0, 0.0, 4.0, 0.0]), ellipsis: true, flex_shrink: 0.0, ..Default::default()
    });
    tree.add_child(parent, cell);
}

fn unavailable(view: &View, selected: Option<(u64, &Frame)>) -> (&'static str, String, [f32; 4]) {
    match selected {
        Some((no, Frame::Pending)) => ("ProfGpuPendingCard", format!("Waiting for GPU readback (Frame #{no})"), pk::INFO),
        Some((_, Frame::Dropped("AnomalousCounterDelta"))) => ("ProfGpuDropCard", "Invalid GPU timestamp delta (AnomalousCounterDelta) · N/A".into(), pk::ERR),
        Some((_, Frame::Dropped("ReadbackAborted"))) => ("ProfGpuDropCard", "GPU readback canceled (ReadbackAborted) · N/A".into(), pk::WARN),
        Some((_, Frame::Dropped(_))) => ("ProfGpuDropCard", "GPU sample skipped (SlotExhausted) · 4 slots in flight · N/A".into(), pk::WARN),
        Some((_, Frame::NotSampled(reason))) => ("ProfGpuNotSampledCard", format!("NotSampled({reason}) · N/A"), pk::MUTED),
        _ => ("ProfGpuEmptyCard", match view.mode {
            Mode::Disabled => "Disabled (Flag) · GPU N/A",
            Mode::Unsupported => "TIMESTAMP_QUERY unsupported · GPU N/A",
            _ => "Waiting for GPU samples · N/A",
        }.into(), pk::INFO),
    }
}

pub(super) fn build(tree: &mut UiTree, parent: UiNodeId, state: &EditorState, width: f32, height: f32, compact: bool) {
    let view = &state.tools.gpu_profiler;
    let selected = view.selected_row(state.tools.prof_selected_frame_no);
    let Some((no, CapturedFrame { target, data: Frame::Ready(ready), .. })) = selected else {
        rows(view, std::iter::empty(), 0);
        let (id, mut text, tint) = unavailable(view, selected.map(|(no, row)| (no, &row.data)));
        if selected.is_none() && let Some(no) = state.tools.prof_selected_frame_no {
            text = format!("No GPU sample for frame #{no}");
        }
        label(tree, parent, id, &text, width, 22.0, tint);
        return;
    };
    let target = *target;
    let extra = if compact { 0.0 } else { 42.0 };
    if !compact {
        let strip = kit::text(tree, "ProfGpuSummaryStrip", &summary(state, no, target, ready), 10.0, pk::TEXT, FontKind::Mono, Some(width));
        tree.set_style(strip, UiStyle { height: Some(20.0), pad: Some([8.0, 0.0, 8.0, 0.0]), fill_color: pk::EDITOR, ellipsis: true, flex_shrink: 0.0, ..tree.get(strip).unwrap().style });
        tree.add_child(parent, strip);
        sub_bar(tree, parent, state);
    }
    let full = width >= 460.0 && !view.intervals;
    let name_w = (width - if full { 355.0 } else if view.intervals { 286.0 } else { 204.0 }).max(20.0);
    let hdr = kit::row(tree, "ProfGpuColHdr", 20.0, 0.0, [4.0, 4.0]);
    tree.set_style(hdr, UiStyle { fill_color: pk::ZEBRA, ..tree.get(hdr).unwrap().style });
    hdr_label(tree, hdr, "ProfGpuColHdr::name", "Pass Label", name_w);
    hdr_label(tree, hdr, "ProfGpuColHdr::type", "Type", 60.0);
    if full { button(tree, hdr, state, "ProfGpuSort_Calls", "Calls", 46.0, 20.0, view.sort == Sort::Calls); }
    if !view.intervals { button(tree, hdr, state, "ProfGpuSort_Share", "Share %", 58.0, 20.0, view.sort == Sort::Share); }
    button(tree, hdr, state, "ProfGpuSort_Ms", "GPU ms", 78.0, 20.0, !view.intervals && view.sort == Sort::Ms);
    if full {
        let id = hdr_label(tree, hdr, "ProfGpuColHdr::window", "Win P50 / P95 ms", 105.0);
        let st = tree.get(id).unwrap().style;
        tree.set_style(id, UiStyle { text_align: TextAlign::Right, pad: Some([0.0, 0.0, 4.0, 0.0]), ..st });
    }
    if view.intervals { hdr_label(tree, hdr, "ProfGpuColHdr::interval", "Queue Intervals (ms)", 140.0); }
    tree.add_child(parent, hdr);

    let list_h = (height - extra - 20.0).max(0.0);
    let truncated_h = if ready.truncated > 0 && list_h >= ROW_H * 3.0 { ROW_H } else { 0.0 };
    if truncated_h > 0.0 {
        label(tree, parent, "ProfTruncatedBanner", &format!("Timestamp pool truncated after 128 passes ({} untimed in Frame #{no})", ready.truncated), width, truncated_h, pk::WARN);
    }
    let body = tree.spawn("ProfGpuTableBody", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, height: Some(list_h - truncated_h), gap: 0.0, clip_children: true, flex_shrink: 0.0, ..Default::default() });
    tree.add_child(parent, body);
    let table_rows = rows_for(ready, view);
    let visible = ((list_h - truncated_h) / ROW_H).floor() as usize;
    rows(view, table_rows.iter().map(|row| row.id.clone()), visible);
    let first = view.table_scroll.min(table_rows.len().saturating_sub(visible));
    if table_rows.is_empty() {
        label(tree, body, "ProfGpuEmptyPasses", "No encoded GPU passes", width, ROW_H, pk::MUTED);
    }
    let visible_rows = table_rows.iter().enumerate().skip(first).take(visible);
    let windows = full.then(|| PassWindows::collect(view, target, visible_rows.clone().map(|(_, row)| row.window_key())));
    for (i, row) in visible_rows {
        let id = &row.id;
        let pass = row.pass;
        let window_key = row.window_key();
        let group = matches!(window_key, PassWindowKey::Bloom);
        let focused = state.focus_panel == crate::state::FocusPanel::Profiler && view.focus == *id;
        let fill = if focused { pk::SEL } else if state.hovered == *id { pk::HOVER } else if i % 2 == 1 { pk::ZEBRA } else { pk::CLEAR };
        let node = tree.spawn(id, WidgetKind::Button { label: String::new(), hovered: false, pressed: false }, UiStyle { direction: FlexDir::Row, align_items: Some(Align::Center),
            height: Some(ROW_H), width: Some(width), gap: 0.0, pad: Some([4.0, 0.0, 4.0, 0.0]), flex_shrink: 0.0, fill_color: fill, corner_radius: 0.0, ..Default::default() });
        tree.add_child(body, node);
        let swatch_wrap = tree.spawn(format!("{id}::swatch_wrap"), WidgetKind::Panel, UiStyle {
            direction: FlexDir::Row, align_items: Some(Align::Center), width: Some(10.0), height: Some(ROW_H),
            flex_shrink: 0.0, hit_test_transparent: true, ..Default::default()
        });
        let swatch = tree.spawn(format!("{id}::swatch"), WidgetKind::Panel, UiStyle {
            width: Some(6.0), height: Some(6.0), corner_radius: 1.0, fill_color: pass.tint,
            flex_shrink: 0.0, hit_test_transparent: true, ..Default::default()
        });
        tree.add_child(swatch_wrap, swatch);
        tree.add_child(node, swatch_wrap);
        let title = if group {
            format!("{} bloom_pyramid", if view.expanded.contains("bloom_pyramid") { "▾" } else { "▸" })
        } else if row.elapsed.is_none() { format!("{} · {}", pass.label, pass.reason.unwrap_or("N/A")) } else { pass.label.clone() };
        pass_cell(tree, node, format!("{id}::name"), title, (name_w - 10.0).max(10.0), if focused { pk::WHITE } else { pass.tint }, TextAlign::Left);
        pass_cell(tree, node, format!("{id}::type"), if pass.compute { "Compute" } else { "Render" }, 60.0, if focused { pk::WHITE } else { pk::MUTED }, TextAlign::Left);
        let rlabel = |tree: &mut UiTree, lid: String, txt: String, cw: f32, col: [f32; 4]| {
            pass_cell(tree, node, lid, txt, cw, if focused { pk::WHITE } else { col }, TextAlign::Right);
        };
        if full { rlabel(tree, format!("{id}::calls"), row.calls.to_string(), 46.0, pk::TEXT); }
        if !view.intervals {
            let share = row.elapsed.zip(ready.sum_ms.filter(|&sum| sum > 0.0)).map_or_else(|| "N/A".into(), |(x, sum)| format!("{:.1}%", x * 100.0 / sum));
            rlabel(tree, format!("{id}::share"), share, 58.0, pk::TEXT);
        }
        rlabel(tree, format!("{id}::ms"), ms(row.elapsed), 78.0, pk::HI);
        if let Some(windows) = &windows {
            let [p50, p95] = windows.percentiles(window_key);
            rlabel(tree, format!("{id}::window"), format!("{} / {}", ms(p50), ms(p95)), 105.0, pk::MUTED);
        }
        if view.intervals {
            let track_x = name_w + 142.0;
            let interval_w = (width - name_w - 146.0).max(1.0);
            let track = tree.spawn(format!("{id}::track"), WidgetKind::Panel, UiStyle {
                absolute_pos: Some([track_x, 5.0]), width: Some(interval_w), height: Some(12.0),
                fill_color: hex(0x232323), corner_radius: 2.0, hit_test_transparent: true, ..Default::default()
            });
            tree.add_child(node, track);
            if let Some([start, end]) = pass.interval_ms && let Some(envelope) = ready.envelope_ms.filter(|v| *v > 0.0) {
                let start_x = ((start / envelope).clamp(0.0, 1.0) as f32 * interval_w).min((interval_w - 1.0).max(0.0));
                let end_x = (end / envelope).clamp(0.0, 1.0) as f32 * interval_w;
                let bar = tree.spawn(format!("{id}::interval"), WidgetKind::Panel, UiStyle {
                    absolute_pos: Some([track_x + start_x, 6.0]), width: Some((end_x - start_x).max(1.0)), height: Some(10.0),
                    fill_color: pass.tint, corner_radius: 1.5, hit_test_transparent: true, ..Default::default()
                });
                tree.add_child(node, bar);
            }
        }
    }
}

pub(super) fn popup(tree: &mut UiTree, root: UiNodeId, bar: UiNodeId, state: &EditorState, w: f32, h: f32) {
    let view = &state.tools.gpu_profiler;
    let Some(popup) = view.popup else {
        if !toolbar_tooltip(tree, root, bar, state, w, h) { tooltip(tree, root, state, w); }
        return;
    };
    const TARGET_ROW_H: f32 = 22.0;
    const FALLBACK_H: f32 = 20.0;
    const POPUP_GAP: f32 = 2.0;
    const POPUP_PAD_Y: f32 = 3.0;
    let target_height = TARGET_ROW_H * 2.0 + POPUP_GAP + POPUP_PAD_Y * 2.0
        + if view.fallback { FALLBACK_H + POPUP_GAP } else { 0.0 };
    let mut row_height = TARGET_ROW_H;
    let mut hint_height = FALLBACK_H;
    let mut pad_y = POPUP_PAD_Y;
    let (at, width) = match popup {
        Popup::Target => {
            let edge = 4.0;
            let bar = tree.get(bar).unwrap();
            // The toolbar items before the target are fixed-width. Their order varies with the panel size.
            let mut x = bar.style.padding_sides()[0];
            let mut trigger_width = 0.0;
            for item in bar.children.iter().filter_map(|&id| tree.get(id)) {
                if item.name == "ProfTargetViewportBtn" {
                    trigger_width = item.style.width.unwrap_or_default();
                    break;
                }
                x += item.style.width.unwrap_or_default() + bar.style.gap;
            }
            let bar_height = bar.style.height.unwrap_or_default();
            let mut y = bar_height + 1.0;
            let mut width = if view.fallback { 206.0 } else { trigger_width };
            let mut side_x = None;
            if h < y + target_height {
                row_height = 20.0;
                hint_height = 12.0;
                pad_y = 2.0;
                width = width.max(120.0);
                let compact_height = row_height + pad_y * 2.0 + if view.fallback { hint_height + POPUP_GAP } else { 0.0 };
                if h < y + compact_height {
                    let right_x = x + trigger_width + edge;
                    let left_room = x - edge * 2.0;
                    let right_room = w - right_x - edge;
                    let room = left_room.max(right_room);
                    if room >= 72.0 {
                        y = 0.0;
                        width = width.min(room);
                        side_x = Some(if left_room > right_room { x - edge - width } else { right_x });
                    } else {
                        // At the smallest dock size, the reported 48 px body can have only 39 px visible.
                        let visible_h = if h == 48.0 { 39.0 } else { h };
                        y = (bar_height + TARGET_ROW_H) * 0.5;
                        pad_y = 1.0;
                        row_height = (visible_h - y - pad_y * 2.0).clamp(1.0, row_height);
                        hint_height = 0.0;
                    }
                }
            }
            width = width.min((w - edge * 2.0).max(8.0));
            ([side_x.unwrap_or_else(|| x.min(w - width - edge).max(0.0)), y], width)
        }
        Popup::Details => ([4.0, 29.0], (w - 8.0).min(620.0)),
    };
    let backdrop = tree.spawn("ProfPopupBackdrop", WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(w), height: Some(h), popup: true, ..Default::default() });
    tree.add_child(root, backdrop);
    let panel = tree.spawn("ProfPopup", WidgetKind::Panel, UiStyle { absolute_pos: Some(at), width: Some(width),
        direction: FlexDir::Column, pad: Some([4.0, pad_y, 4.0, pad_y]), gap: POPUP_GAP, fill_color: pk::POPOVER, popup: true,
        border_width: 1.0, border_color: pk::FLOAT_BORDER, corner_radius: 3.0, shadow_blur: 6.0, ..Default::default() });
    tree.add_child(root, panel);
    match popup {
        Popup::Target => {
            let (choices, option_width) = if row_height < TARGET_ROW_H {
                let row = kit::row(tree, "ProfTargetChoices", row_height, POPUP_GAP, [0.0, 0.0]);
                tree.add_child(panel, row);
                (row, ((width - 8.0 - POPUP_GAP) * 0.5).max(1.0))
            } else { (panel, width - 8.0) };
            for (id, text, target) in [("ProfTargetVp_Game", "Game", Target::Game), ("ProfTargetVp_Scene", "Scene", Target::Scene)] {
                button(tree, choices, state, id, text, option_width, row_height, target == view.requested);
            }
            if view.fallback && hint_height > 0.0 {
                let text = if width < 206.0 { "Using Scene" } else { "Game unavailable · using Scene" };
                label(tree, panel, "ProfTargetFallback", text, width - 8.0, hint_height, pk::INFO);
            }
        }
        Popup::Details => {
            let selected = view.selected_row(state.tools.prof_selected_frame_no);
            sub_bar(tree, panel, state);
            summary_lines(tree, panel, state, width - 8.0, selected);
            if let Some((no, CapturedFrame { data: Frame::Ready(ready), .. })) = selected && ready.truncated > 0 {
                label(tree, panel, "ProfTruncatedBanner", &format!("Timestamp pool truncated after 128 passes ({} untimed in Frame #{no})", ready.truncated), width - 8.0, 22.0, pk::WARN);
            }
        }
    }
}

fn toolbar_tooltip(tree: &mut UiTree, root: UiNodeId, bar: UiNodeId, state: &EditorState, width: f32, height: f32) -> bool {
    if height < 51.0 || state.hovered.starts_with("ProfGpuPassRow_") { return false; }
    let bar = tree.get(bar).unwrap();
    let mut x = bar.style.padding_sides()[0];
    let mut focused = None;
    let mut hovered = None;
    for node in bar.children.iter().filter_map(|&id| tree.get(id)) {
        if let WidgetKind::Button { label, .. } = &node.kind && label.is_empty()
            && let Some(title) = &node.accessible_label {
            if node.name == state.hovered { hovered = Some((title, x)); }
            if state.focus_panel == crate::state::FocusPanel::Profiler && node.name == state.tools.gpu_profiler.focus {
                focused = Some((title, x));
            }
        }
        x += node.style.width.unwrap_or_default() + bar.style.gap;
    }
    let Some((title, x)) = hovered.or(focused) else { return false; };
    let title = title.clone();
    let w = (kit::measure(&title, 10.0, FontKind::Sans) + 12.0).min(width - 8.0);
    draw_tooltip(tree, root, "ProfilerBody::toolbar-tooltip", &title, FontKind::Sans, x.min(width - w - 4.0), w);
    true
}

fn tooltip(tree: &mut UiTree, root: UiNodeId, state: &EditorState, width: f32) {
    let focus = &state.tools.gpu_profiler.focus;
    let name = if state.hovered.starts_with("ProfGpuPassRow_") { &state.hovered } else if state.focus_panel == crate::state::FocusPanel::Profiler { focus } else { return };
    if !name.starts_with("ProfGpuPassRow_") { return; }
    let cell = format!("{name}::name");
    let Some((title, available)) = tree.iter().find(|(_, n)| n.name == cell).and_then(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } => Some((text.clone(), n.style.width.unwrap_or(0.0))), _ => None,
    }) else { return };
    let needed = kit::measure(&title, 10.0, FontKind::Mono) + 12.0;
    if needed <= available { return; }
    let w = needed.min(width - 8.0);
    draw_tooltip(tree, root, "ProfilerBody::pass-tooltip", &title, FontKind::Mono, width - w - 4.0, w);
}

fn draw_tooltip(tree: &mut UiTree, root: UiNodeId, id: &str, title: &str, font: FontKind, x: f32, width: f32) {
    let id = kit::text(tree, id, title, 10.0, pk::TEXT, font, Some(width));
    tree.set_style(id, UiStyle { absolute_pos: Some([x, 29.0]), height: Some(22.0), pad: Some([4.0, 0.0, 4.0, 0.0]), ellipsis: true,
        popup: true, hit_test_transparent: true, fill_color: pk::POPOVER, border_color: pk::FLOAT_BORDER, border_width: 1.0, corner_radius: 3.0, shadow_blur: 6.0, ..tree.get(id).unwrap().style });
    tree.add_child(root, id);
}
