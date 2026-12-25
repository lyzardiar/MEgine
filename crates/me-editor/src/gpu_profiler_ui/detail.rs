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

fn summary(state: &EditorState, no: u64, frame: &Ready) -> String {
    let view = &state.tools.gpu_profiler;
    let target = target_name(view.frame_target(no).unwrap_or(view.actual));
    let pct = frame.span_ms.map_or_else(|| "N/A".into(), |span| format!("{:.1}%", span * f64::from(state.profiler_target_fps) * 0.1));
    format!("{target} #{no} · Active Span {} ({pct}) · Pass Sum {} · Bubble {} · Envelope {}",
        ms(frame.span_ms), ms(frame.sum_ms), ms(frame.bubble_ms), ms(frame.envelope_ms))
}

fn summary_lines(tree: &mut UiTree, node: UiNodeId, state: &EditorState, w: f32) {
    let view = &state.tools.gpu_profiler;
    if let Some((no, Frame::Ready(frame))) = view.selected(state.tools.prof_selected_frame_no) {
        label(tree, node, "ProfGpuSummaryStrip", &summary(state, no, frame), w, 22.0, pk::TEXT);
    }
    if view.show_culled && let Some((_, Frame::Ready(frame))) = view.selected(state.tools.prof_selected_frame_no) && frame.culled > 0 {
        label(tree, node, "ProfGpuCulledCount", &format!("{} Culled (0 queries)", frame.culled), w, 20.0, pk::MUTED);
    }
    let target = view.selected(state.tools.prof_selected_frame_no).and_then(|(no, _)| view.frame_target(no)).unwrap_or(view.actual);
    let stats = view.window_stats(target, None);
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

fn hdr_label(tree: &mut UiTree, parent: UiNodeId, id: &str, text: &str, width: f32) {
    let node = kit::text(tree, id, text, 10.0, pk::MUTED, FontKind::SansSemibold, Some(width));
    tree.set_style(node, UiStyle { height: Some(20.0), ellipsis: true, flex_shrink: 0.0, ..tree.get(node).unwrap().style });
    tree.add_child(parent, node);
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
    let selected = view.selected(state.tools.prof_selected_frame_no);
    let Some((no, Frame::Ready(ready))) = selected else {
        rows(view, std::iter::empty(), 0);
        let (id, mut text, tint) = unavailable(view, selected);
        if selected.is_none() && let Some(no) = state.tools.prof_selected_frame_no {
            text = format!("No GPU sample for frame #{no}");
        }
        label(tree, parent, id, &text, width, 22.0, tint);
        return;
    };
    let target = view.frame_target(no).unwrap_or(view.actual);
    let extra = if compact { 0.0 } else { 42.0 };
    if !compact {
        let strip = kit::text(tree, "ProfGpuSummaryStrip", &summary(state, no, ready), 10.0, pk::TEXT, FontKind::Mono, Some(width));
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
        hdr_label(tree, hdr, "ProfGpuColHdr::window", "Win P50 / P95 ms", 105.0);
        let win_id = tree.iter().find(|(_, n)| n.name == "ProfGpuColHdr::window").map(|(id, _)| id);
        if let Some(id) = win_id {
            let st = tree.get(id).unwrap().style;
            tree.set_style(id, UiStyle { text_align: TextAlign::Right, pad: Some([0.0, 0.0, 4.0, 0.0]), ..st });
        }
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
    for (i, row) in table_rows.iter().enumerate().skip(first).take(visible) {
        let id = &row.id;
        let pass = row.pass;
        let reason = pass.reason;
        let group = id.ends_with("_bloom_pyramid");
        let name = if group { format!("{} bloom_pyramid", if view.expanded.contains("bloom_pyramid") { "▾" } else { "▸" }) } else { pass.label.clone() };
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
        let title = if row.elapsed.is_none() && !group { format!("{name} · {}", reason.unwrap_or("N/A")) } else { name };
        label(tree, node, &format!("{id}::name"), &title, (name_w - 10.0).max(10.0), ROW_H, if focused { pk::WHITE } else { pass.tint });
        label(tree, node, &format!("{id}::type"), if pass.compute { "Compute" } else { "Render" }, 60.0, ROW_H, if focused { pk::WHITE } else { pk::MUTED });
        let rlabel = |tree: &mut UiTree, lid: String, txt: &str, cw: f32, col: [f32; 4]| {
            let cell = kit::text(tree, lid, txt, 10.0, col, FontKind::Mono, Some(cw));
            tree.set_style(cell, UiStyle { height: Some(ROW_H), text_align: TextAlign::Right, pad: Some([0.0, 0.0, 4.0, 0.0]), ellipsis: true, flex_shrink: 0.0, ..tree.get(cell).unwrap().style });
            tree.add_child(node, cell);
        };
        if full { rlabel(tree, format!("{id}::calls"), &row.calls.to_string(), 46.0, if focused { pk::WHITE } else { pk::TEXT }); }
        if !view.intervals {
            let share = row.elapsed.zip(ready.sum_ms.filter(|&sum| sum > 0.0)).map_or_else(|| "N/A".into(), |(x, sum)| format!("{:.1}%", x * 100.0 / sum));
            rlabel(tree, format!("{id}::share"), &share, 58.0, if focused { pk::WHITE } else { pk::TEXT });
        }
        rlabel(tree, format!("{id}::ms"), &ms(row.elapsed), 78.0, if focused { pk::WHITE } else { pk::HI });
        if full {
            let stats = view.window_stats(target, Some(if group { ("bloom_", true) } else { (&pass.label, false) }));
            rlabel(tree, format!("{id}::window"), &format!("{} / {}", ms(stats.p50), ms(stats.p95)), 105.0, if focused { pk::WHITE } else { pk::MUTED });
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

pub(super) fn popup(tree: &mut UiTree, root: UiNodeId, state: &EditorState, w: f32, h: f32) {
    let view = &state.tools.gpu_profiler;
    let Some(popup) = view.popup else { tooltip(tree, root, state, w); return };
    let backdrop = tree.spawn("ProfPopupBackdrop", WidgetKind::Button { label: String::new(), hovered: false, pressed: false },
        UiStyle { absolute_pos: Some([0.0, 0.0]), width: Some(w), height: Some(h), popup: true, ..Default::default() });
    tree.add_child(root, backdrop);
    let width = if popup == Popup::Target { 206.0 } else { (w - 8.0).min(620.0) };
    let panel = tree.spawn("ProfPopup", WidgetKind::Panel, UiStyle { absolute_pos: Some([4.0, 29.0]), width: Some(width),
        direction: FlexDir::Column, pad: Some([4.0, 3.0, 4.0, 3.0]), gap: 2.0, fill_color: pk::POPOVER, popup: true,
        border_width: 1.0, border_color: pk::FLOAT_BORDER, corner_radius: 3.0, shadow_blur: 6.0, ..Default::default() });
    tree.add_child(root, panel);
    match popup {
        Popup::Target => {
            for (id, text, target) in [("ProfTargetVp_Game", "Game", Target::Game), ("ProfTargetVp_Scene", "Scene", Target::Scene)] {
                button(tree, panel, state, id, text, width - 8.0, 22.0, target == view.requested);
            }
            if view.fallback { label(tree, panel, "ProfTargetFallback", "Game unavailable · using Scene", width - 8.0, 20.0, pk::INFO); }
        }
        Popup::Details => {
            sub_bar(tree, panel, state);
            summary_lines(tree, panel, state, width - 8.0);
            if let Some((no, Frame::Ready(ready))) = view.selected(state.tools.prof_selected_frame_no) && ready.truncated > 0 {
                label(tree, panel, "ProfTruncatedBanner", &format!("Timestamp pool truncated after 128 passes ({} untimed in Frame #{no})", ready.truncated), width - 8.0, 22.0, pk::WARN);
            }
        }
    }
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
    let id = kit::text(tree, "ProfilerBody::pass-tooltip", &title, 10.0, pk::TEXT, FontKind::Mono, Some(w));
    tree.set_style(id, UiStyle { absolute_pos: Some([width - w - 4.0, 29.0]), height: Some(22.0), pad: Some([4.0, 0.0, 4.0, 0.0]), ellipsis: true,
        popup: true, hit_test_transparent: true, fill_color: pk::POPOVER, border_color: pk::FLOAT_BORDER, border_width: 1.0, corner_radius: 3.0, shadow_blur: 6.0, ..tree.get(id).unwrap().style });
    tree.add_child(root, id);
}
